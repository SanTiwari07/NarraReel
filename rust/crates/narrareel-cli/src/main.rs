use clap::{Parser, Subcommand};
use narrareel_core::analyze::analyze_script;
use narrareel_core::audio;
use narrareel_core::captions;
use narrareel_core::config;
use narrareel_core::director;
use narrareel_core::duration;
use narrareel_core::error::{NarraReelError, Result};
use narrareel_core::models::{
    BackgroundConfig, CaptionsConfig, DurationConfig, ExportConfig, ProgressEvent, ProjectConfig,
    VoiceSelection,
};
use narrareel_core::pipeline::{self, SentenceCache, SpeakOptions, Workspace};
use narrareel_core::voices;
use narrareel_core::worker::SpeechBackend;
use narrareel_server::{is_loopback_host, ServerOptions};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

const DEFAULT_VOICE: &str = "edge:en-US-AvaNeural";
const MAX_CLONE_BYTES: u64 = 25 * 1024 * 1024;
const VIDEO_SUFFIXES: &[&str] = &[".mp4", ".webm", ".mov"];
const IMAGE_SUFFIXES: &[&str] = &[".png", ".jpg", ".jpeg", ".webp", ".bmp"];
const BG_VIDEO_SUFFIXES: &[&str] = &[".mp4", ".mov", ".webm", ".mkv", ".m4v"];

static CTRL_C_FLAG: OnceLock<Arc<AtomicBool>> = OnceLock::new();

fn install_cancel_handler() -> Arc<AtomicBool> {
    let flag = CTRL_C_FLAG
        .get_or_init(|| {
            let f = Arc::new(AtomicBool::new(false));
            #[cfg(windows)]
            {
                extern "system" {
                    fn SetConsoleCtrlHandler(
                        handler: Option<extern "system" fn(u32) -> i32>,
                        add: i32,
                    ) -> i32;
                }
                extern "system" fn ctrl_handler(_ctrl_type: u32) -> i32 {
                    if let Some(fl) = CTRL_C_FLAG.get() {
                        fl.store(true, Ordering::Relaxed);
                    }
                    1 // handled -> allows running pipeline to cancel & drop MlWorker cleanly
                }
                unsafe {
                    SetConsoleCtrlHandler(Some(ctrl_handler), 1);
                }
            }
            f
        })
        .clone();
    flag.store(false, Ordering::Relaxed);
    flag
}

#[derive(Parser)]
#[command(
    name = "narrareel",
    version = narrareel_core::VERSION,
    about = "Turn your script into narration, timings and captions. Your script. Your voice.",
    arg_required_else_help = true
)]
struct Cli {
    /// Increase verbosity (-v info, -vv debug)
    #[arg(short, long, action = clap::ArgAction::Count, global = true)]
    verbose: u8,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Show NarraReel version and check FFmpeg, voice engines, disk space, GPU and data folder.
    Doctor {
        /// Machine-readable JSON output
        #[arg(long)]
        json: bool,
        /// Skip querying Python ML engines (instant check)
        #[arg(long)]
        fast: bool,
    },

    /// List voices as <engine>:<voice> references you can pass to --voice.
    Voices {
        /// Filter by engine: edge, kokoro, ollama, chatterbox or qwen
        #[arg(long)]
        engine: Option<String>,
        /// Language prefix, e.g. en, en-US, hi
        #[arg(long)]
        lang: Option<String>,
        /// Machine-readable JSON output
        #[arg(long)]
        json: bool,
    },

    /// Count words, estimate narration length and plan how to hit a target.
    Analyze {
        /// Script file ('-' reads stdin)
        script: String,
        /// Voice reference for the estimate
        #[arg(long, default_value = DEFAULT_VOICE)]
        voice: String,
        /// Target length: 90s, 6m, 1:30 ...
        #[arg(long)]
        target: Option<String>,
        /// Machine-readable JSON output
        #[arg(long)]
        json: bool,
    },

    /// Show the phrase-by-phrase conversational direction plan.
    Direct {
        /// Script file ('-' reads stdin)
        script: String,
        /// Reference mode ('auto', emotion name, or WAV path)
        #[arg(long, default_value = "auto")]
        emotion_ref: String,
        /// Machine-readable beat plan
        #[arg(long)]
        json: bool,
    },

    /// Prepare/download a local voice model (e.g. kokoro, chatterbox, qwen).
    Prepare {
        /// Engine id to prepare
        engine: String,
        /// Don't ask before downloading
        #[arg(short, long)]
        yes: bool,
    },

    /// Narrate a script: writes voice.mp3, voice.wav, words.json and captions.srt.
    Speak {
        /// Script file ('-' reads stdin)
        script: String,
        /// <engine>:<voice>
        #[arg(long, default_value = DEFAULT_VOICE)]
        voice: String,
        /// 0.5 - 2.0 (not with --target)
        #[arg(long)]
        speed: Option<f64>,
        /// Exact length: 60s, 6m, 1:30 ...
        #[arg(long)]
        target: Option<String>,
        /// 0 calm .. 1 hype
        #[arg(long, default_value_t = 0.5)]
        energy: f64,
        /// default or turbo (Chatterbox)
        #[arg(long = "voice-style", default_value = "default")]
        voice_style: String,
        /// Use per-beat emotion cues, dynamic pauses and room tone
        #[arg(long)]
        expressive: bool,
        /// Emotion reference ('auto', emotion name like 'relief', or local WAV path)
        #[arg(long = "emotion-ref")]
        emotion_ref: Option<String>,
        /// Prosody transfer blend 0..1 (preserves target voice identity)
        #[arg(long = "emotion-strength", default_value_t = 0.5)]
        emotion_strength: f64,
        /// Output folder
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// auto, estimated or aligned
        #[arg(long, default_value = "auto")]
        timing: String,
        /// Download models without asking
        #[arg(short, long)]
        yes: bool,
        /// Machine-readable JSON output
        #[arg(long)]
        json: bool,
    },

    /// List caption fonts (use the id with --font).
    Fonts {
        #[arg(long)]
        json: bool,
    },

    /// List caption style presets (use the id with --style).
    Styles {
        #[arg(long)]
        json: bool,
    },

    /// List video formats (use the id with --format).
    Formats {
        #[arg(long)]
        json: bool,
    },

    /// Save a recording as a cloned voice.
    Clone {
        /// Recording file: WAV, MP3, M4A...
        recording: PathBuf,
        /// Name for this voice
        #[arg(long)]
        name: String,
        /// Language of the recording, e.g. en or hi
        #[arg(long, default_value = "en")]
        language: String,
        /// Confirm the voice is yours or you have explicit permission
        #[arg(long = "i-have-consent")]
        i_have_consent: bool,
        #[arg(long)]
        json: bool,
    },

}

fn read_script(path: &str) -> Result<String> {
    let raw = if path == "-" {
        let mut buf = String::new();
        io::stdin().read_to_string(&mut buf)?;
        buf
    } else {
        let p = Path::new(path);
        if !p.is_file() {
            return Err(NarraReelError::Script(format!(
                "Script file not found: {path}"
            )));
        }
        fs::read_to_string(p)?
    };
    let text = raw.strip_prefix('\u{feff}').unwrap_or(&raw).to_string();
    if text.trim().is_empty() {
        return Err(NarraReelError::Script(
            "The script is empty. Add some text first.".into(),
        ));
    }
    Ok(text)
}

fn emit_json<T: serde::Serialize>(val: &T) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(val)?);
    Ok(())
}

fn confirm(prompt: &str, default_yes: bool) -> Result<bool> {
    if !io::stdin().is_terminal() {
        return Ok(false);
    }
    let hint = if default_yes { "[Y/n]" } else { "[y/N]" };
    eprint!("{prompt} {hint}: ");
    io::stderr().flush()?;
    let mut line = String::new();
    let n = io::stdin().read_line(&mut line)?;
    if n == 0 {
        return Ok(false);
    }
    let low = line.trim().to_ascii_lowercase();
    if low.is_empty() {
        return Ok(default_yes);
    }
    Ok(matches!(low.as_str(), "y" | "yes"))
}

fn free_disk_gb(path: &Path) -> Option<f64> {
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "kernel32")]
        extern "system" {
            fn GetDiskFreeSpaceExW(
                lp_directory_name: *const u16,
                lp_free_bytes_available_to_caller: *mut u64,
                lp_total_number_of_bytes: *mut u64,
                lp_total_number_of_free_bytes: *mut u64,
            ) -> i32;
        }
        let target = if path.exists() {
            path.to_path_buf()
        } else {
            path.ancestors()
                .find(|a| a.exists())
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| PathBuf::from("."))
        };
        let wide: Vec<u16> = OsStr::new(&target).encode_wide().chain([0]).collect();
        let mut avail = 0u64;
        let mut total = 0u64;
        let mut free = 0u64;
        let ok = unsafe { GetDiskFreeSpaceExW(wide.as_ptr(), &mut avail, &mut total, &mut free) };
        if ok != 0 {
            Some(avail as f64 / 1e9)
        } else {
            None
        }
    }
    #[cfg(not(windows))]
    {
        let _ = path;
        None
    }
}

fn ensure_engine_ready(
    backend: &SpeechBackend,
    engine_id: &str,
    yes: bool,
    json_out: bool,
) -> Result<()> {
    // Native plain-HTTP Ollama never needs a local model download.
    if engine_id == "ollama" && config::load_settings().ollama_host.starts_with("http://") {
        return Ok(());
    }
    let engines = backend.engines(&[])?;
    let Some(info) = engines.into_iter().find(|e| e.id == engine_id) else {
        return Err(NarraReelError::EngineUnavailable(format!(
            "Unknown voice engine '{engine_id}'."
        )));
    };
    if !info.status.available {
        return Err(NarraReelError::EngineUnavailable(
            info.status
                .reason
                .unwrap_or_else(|| format!("Voice engine '{engine_id}' is not available.")),
        ));
    }
    if info.status.needs_download {
        let mb = info.status.download_size_mb.unwrap_or(0);
        if !yes {
            let prompt = format!(
                "NarraReel needs to download the {engine_id} voice model (~{mb} MB). Download now?"
            );
            if !confirm(&prompt, true)? {
                return Err(NarraReelError::EngineUnavailable(format!(
                    "Model download required for '{engine_id}' (~{mb} MB). Re-run with --yes or `narrareel prepare {engine_id}`."
                )));
            }
        }
        let mut last_pct: i32 = -1;
        let _ = backend.call_op_progress(
            json!({"op": "engine_prepare", "engine_id": engine_id}),
            |fraction, message| {
                let pct = (fraction * 100.0) as i32;
                if !json_out && pct != last_pct && pct % 5 == 0 {
                    eprintln!("  {message}: {pct}%");
                    last_pct = pct;
                }
            },
        )?;
    }
    Ok(())
}

fn progress_printer(enabled: bool) -> impl Fn(ProgressEvent) + Sync {
    let last = Mutex::new(String::new());
    move |ev: ProgressEvent| {
        if !enabled {
            return;
        }
        let line = format!("[{:3}%] {}", (ev.fraction * 100.0) as u32, ev.message);
        if let Ok(mut guard) = last.lock() {
            if *guard != line {
                eprintln!("{line}");
                *guard = line;
            }
        }
    }
}

fn run(cli: Cli) -> Result<i32> {
    if cli.verbose > 0 {
        let lvl = if cli.verbose == 1 { "INFO" } else { "DEBUG" };
        std::env::set_var("NARRAREEL_LOG_LEVEL", lvl);
    }

    match cli.command {
        Commands::Doctor { json: json_out, fast } => {
            let mut checks: Vec<Value> = Vec::new();
            let mut add = |name: &str, ok: Option<bool>, detail: String, core: bool| {
                checks.push(json!({"name": name, "ok": ok, "detail": detail, "core": core}));
            };

            add(
                "NarraReel",
                Some(true),
                format!("{} (Rust native)", narrareel_core::VERSION),
                true,
            );

            let py_found = config::find_python();
            if let Some(ref py) = py_found {
                add("Python ML worker", Some(true), py.to_string_lossy().into_owned(), false);
            } else {
                add(
                    "Python ML worker",
                    None,
                    "not found (set NARRAREEL_PYTHON or ./venv)".into(),
                    false,
                );
            }

            match audio::find_ffmpeg() {
                Ok(ff) => {
                    let ver = audio::ffmpeg_version().unwrap_or_else(|_| "unknown".into());
                    add("ffmpeg", Some(true), format!("{} (version {ver})", ff.display()), true);
                    match audio::find_ffprobe() {
                        Ok(fp) => add("ffprobe", Some(true), fp.display().to_string(), true),
                        Err(e) => add("ffprobe", Some(false), e.to_string(), true),
                    }
                    let libass = audio::has_libass();
                    add(
                        "libass (captions)",
                        Some(libass),
                        if libass {
                            "available".into()
                        } else {
                            "missing - captions need an ffmpeg build with libass".into()
                        },
                        true,
                    );
                }
                Err(e) => add("ffmpeg", Some(false), e.to_string(), true),
            }

            if !fast && py_found.is_some() {
                let backend = SpeechBackend::new();
                match backend.engines(&[]) {
                    Ok(engines) => {
                        for info in engines {
                            let s = info.status;
                            if s.available && !s.needs_download {
                                add(
                                    &info.display_name,
                                    Some(true),
                                    s.reason.unwrap_or_else(|| "ready".into()),
                                    info.id == "edge",
                                );
                            } else if s.available {
                                let mb = s.download_size_mb.unwrap_or(0);
                                add(
                                    &info.display_name,
                                    None,
                                    format!(
                                        "{} (~{mb} MB)",
                                        s.reason.unwrap_or_else(|| "download needed".into())
                                    ),
                                    false,
                                );
                            } else {
                                add(
                                    &info.display_name,
                                    None,
                                    s.reason.unwrap_or_else(|| "unavailable".into()),
                                    false,
                                );
                            }
                        }
                        if let Ok((hdr, _)) =
                            backend.call_op(json!({"op": "doctor_recommendation"}), None)
                        {
                            if let Some(d) = hdr.get("data") {
                                let choice = d["choice"].as_str().unwrap_or("none");
                                let reason = d["reason"].as_str().unwrap_or("");
                                add(
                                    "English personal voice",
                                    None,
                                    format!("{choice} · {reason}"),
                                    false,
                                );
                            }
                        }
                    }
                    Err(e) => {
                        add(
                            "Voice engines",
                            Some(false),
                            format!("ML worker failed: {e}"),
                            true,
                        );
                    }
                }
                backend.shutdown();
            }

            let data_dir = config::data_dir();
            if let Some(free) = free_disk_gb(&data_dir) {
                add("Disk space", Some(free > 2.0), format!("{free:.1} GB free"), true);
            }
            add("Data folder", Some(true), data_dir.display().to_string(), true);
            let gpu_detail = if config::find_on_path("nvidia-smi").is_some() {
                "NVIDIA GPU found"
            } else {
                "none detected (CPU only)"
            };
            add("GPU", None, gpu_detail.into(), false);

            if json_out {
                emit_json(&checks)?;
            } else {
                for c in &checks {
                    let mark = match c["ok"].as_bool() {
                        Some(true) => "OK  ",
                        Some(false) => "FAIL",
                        None => "info",
                    };
                    println!(
                        "[{mark}] {}: {}",
                        c["name"].as_str().unwrap_or(""),
                        c["detail"].as_str().unwrap_or("")
                    );
                }
            }
            let failed = checks
                .iter()
                .any(|c| c["ok"].as_bool() == Some(false) && c["core"].as_bool() == Some(true));
            Ok(if failed { 1 } else { 0 })
        }

        Commands::Voices {
            engine,
            lang,
            json: json_out,
        } => {
            let backend = SpeechBackend::new();
            let found = backend.voices(engine.as_deref(), lang.as_deref(), &[])?;
            backend.shutdown();
            if json_out {
                let items: Vec<Value> = found
                    .iter()
                    .map(|v| {
                        let mut val = serde_json::to_value(v).unwrap_or(json!({}));
                        if let Some(obj) = val.as_object_mut() {
                            obj.insert("ref".into(), Value::String(v.voice_ref()));
                        }
                        val
                    })
                    .collect();
                emit_json(&items)?;
                return Ok(0);
            }
            if found.is_empty() {
                println!("No voices found.");
                return Ok(0);
            }
            println!(
                "{:<38} {:<22} {:<8} {:<8} {:<6} OFFLINE",
                "VOICE", "NAME", "LANG", "GENDER", "ACCENT"
            );
            for v in &found {
                let short_name: String = v.name.chars().take(22).collect();
                println!(
                    "{:<38} {:<22} {:<8} {:<8} {:<6} {}",
                    v.voice_ref(),
                    short_name,
                    v.language,
                    v.gender,
                    v.accent.as_deref().unwrap_or("-"),
                    if v.offline { "yes" } else { "no" }
                );
            }
            Ok(0)
        }

        Commands::Analyze {
            script,
            voice,
            target,
            json: json_out,
        } => {
            let text = read_script(&script)?;
            let analysis = analyze_script(&text);
            let (cps, basis) = duration::get_cps(Some(&voice), &analysis.language_hint);
            let target_s = target
                .as_deref()
                .map(duration::parse_duration)
                .transpose()?;
            let the_plan = duration::plan(&analysis, Some(cps), target_s, basis);
            if json_out {
                emit_json(&json!({
                    "words": analysis.word_count,
                    "sentences": analysis.sentences.len(),
                    "paragraphs": analysis.paragraph_count,
                    "language_hint": analysis.language_hint,
                    "warnings": analysis.warnings,
                    "plan": the_plan,
                }))?;
                return Ok(0);
            }
            let est = &the_plan.estimate_1x;
            println!(
                "{} words, {} sentences, {} paragraphs  ->  about {} at 1.0x ({} speaking rate for {voice})",
                analysis.word_count,
                analysis.sentences.len(),
                analysis.paragraph_count,
                duration::format_duration(est.total_seconds),
                est.basis,
            );
            for w in &analysis.warnings {
                println!("  ! {}", w.message);
            }
            println!();
            for (i, o) in the_plan.options.iter().enumerate() {
                let star = if i == the_plan.recommended { "*" } else { " " };
                let label = match o.kind.as_str() {
                    "edit_script" => "edit script",
                    "adjust_delivery" => "adjust delivery",
                    _ => "speed only",
                };
                if o.kind != "edit_script" {
                    if let Some(sp) = o.speed {
                        let sc = o.pause_scale.unwrap_or(1.0);
                        println!(
                            "{star} {label:<16} [{}] speed {sp:.2}x, pauses x{sc:.2} -> {}",
                            o.quality,
                            duration::format_duration(o.resulting_seconds)
                        );
                        continue;
                    }
                }
                println!("{star} {label:<16} [{}] {}", o.quality, o.message);
            }
            Ok(0)
        }

        Commands::Direct {
            script,
            emotion_ref,
            json: json_out,
        } => {
            let text = read_script(&script)?;
            let analysis = analyze_script(&text);
            let beats = director::build_performance_plan(&analysis, Some(&emotion_ref));
            if json_out {
                emit_json(&json!({
                    "words": analysis.word_count,
                    "director_tags": analysis.director_tags,
                    "beats": beats,
                }))?;
                return Ok(0);
            }
            for b in &beats {
                let mut meta = vec![
                    format!("[{}]", b.mood),
                    format!("tempo {:.2}x", b.tempo),
                    format!("gain {:+.1}dB", b.gain_db),
                ];
                if let Some(ref er) = b.emotion_reference {
                    meta.push(format!("ref={er}"));
                }
                if !b.reactions.is_empty() {
                    meta.push(b.reactions.join(" "));
                }
                if !b.emphasis.is_empty() {
                    meta.push(format!("*{}*", b.emphasis.join(",")));
                }
                println!("{:2}. {}", b.beat, meta.join(" · "));
                println!("    {}", b.text);
                if b.pause_after_s > 0.0 {
                    let turn = if b.transition_after {
                        " (emotional turn)"
                    } else {
                        ""
                    };
                    println!("    -- pause {:.2}s{turn} --", b.pause_after_s);
                }
            }
            Ok(0)
        }

        Commands::Prepare { engine, yes } => {
            let backend = SpeechBackend::new();
            let engines = backend.engines(&[])?;
            let Some(info) = engines.into_iter().find(|e| e.id == engine) else {
                backend.shutdown();
                return Err(NarraReelError::EngineUnavailable(format!(
                    "Unknown voice engine '{engine}'."
                )));
            };
            if !info.status.available {
                backend.shutdown();
                return Err(NarraReelError::EngineUnavailable(
                    info.status
                        .reason
                        .unwrap_or_else(|| format!("{engine} is not available.")),
                ));
            }
            if info.status.needs_download && !yes {
                let mb = info.status.download_size_mb.unwrap_or(0);
                if !confirm(
                    &format!("NarraReel needs to download the {engine} voice model (~{mb} MB). Download now?"),
                    true,
                )? {
                    backend.shutdown();
                    println!("Cancelled.");
                    return Ok(1);
                }
            }
            let mut last_pct: i32 = -1;
            let _ = backend.call_op_progress(
                json!({"op": "engine_prepare", "engine_id": engine}),
                |fraction, message| {
                    let pct = (fraction * 100.0) as i32;
                    if pct != last_pct && pct % 5 == 0 {
                        eprintln!("  {message}: {pct}%");
                        last_pct = pct;
                    }
                },
            )?;
            backend.shutdown();
            println!("{} is ready.", info.display_name);
            Ok(0)
        }

        Commands::Speak {
            script,
            voice,
            speed,
            target,
            energy,
            voice_style,
            expressive,
            emotion_ref,
            emotion_strength,
            output,
            timing,
            yes,
            json: json_out,
        } => {
            if speed.is_some() && target.is_some() {
                return Err(NarraReelError::Script(
                    "Use either --speed or --target, not both.".into(),
                ));
            }
            if !matches!(timing.as_str(), "auto" | "estimated" | "aligned") {
                return Err(NarraReelError::Script(
                    "--timing must be auto, estimated or aligned.".into(),
                ));
            }
            let text = read_script(&script)?;
            let eff_expressive = expressive
                || emotion_ref
                    .as_deref()
                    .map(|s| !s.trim().is_empty())
                    .unwrap_or(false);
            let selection = VoiceSelection::parse(
                &voice,
                speed.unwrap_or(1.0),
                energy,
                &voice_style,
                eff_expressive,
                emotion_ref,
                emotion_strength,
            )?;
            let target_s = target
                .as_deref()
                .map(duration::parse_duration)
                .transpose()?;
            let analysis = analyze_script(&text);
            if analysis.word_count == 0 {
                return Err(NarraReelError::Script(
                    "Your script is empty. Paste or type some text first.".into(),
                ));
            }

            let cancel = install_cancel_handler();
            let backend = SpeechBackend::new();
            ensure_engine_ready(&backend, &selection.engine, yes, json_out)?;

            let ws = match output {
                Some(dir) => Workspace::new(dir)?,
                None => Workspace::create(None)?,
            };
            let opts = SpeakOptions {
                target_seconds: target_s,
                timing,
                ..SpeakOptions::default()
            };
            let printer = progress_printer(!json_out && io::stderr().is_terminal());
            let result = pipeline::speak_analysis(
                &analysis,
                &selection,
                &ws,
                &opts,
                &backend,
                Some(&printer),
                Some(&cancel),
            );
            backend.shutdown();
            let result = result?;

            if json_out {
                emit_json(&json!({
                    "folder": ws.path,
                    "audio_wav": result.audio_wav,
                    "audio_mp3": result.audio_mp3,
                    "duration": result.duration,
                    "sample_rate": result.sample_rate,
                    "words": result.words.len(),
                    "sentence_spans": result.sentence_spans,
                    "target_seconds": result.target_seconds,
                    "target_met": result.target_met,
                    "note": result.note,
                    "speed": result.speed,
                    "pause_scale": result.pause_scale,
                }))?;
                return Ok(0);
            }
            println!(
                "Done: {} of narration in {}",
                duration::format_duration(result.duration),
                ws.path.display()
            );
            for name in ["voice.mp3", "voice.wav", "words.json", "captions.srt"] {
                println!("  {}", ws.file(name).display());
            }
            if let Some(ref note) = result.note {
                eprintln!("{note}");
            }
            Ok(0)
        }

        Commands::Fonts { json: json_out } => {
            let found = captions::list_fonts(None)?;
            if json_out {
                emit_json(&found)?;
                return Ok(0);
            }
            println!("{:<30} {:<24} {:<10} TAGS", "ID", "FAMILY", "LICENSE");
            for f in &found {
                let short: String = f.name.chars().take(24).collect();
                println!(
                    "{:<30} {:<24} {:<10} {}",
                    f.id,
                    short,
                    f.license,
                    f.tags.join(", ")
                );
            }
            Ok(0)
        }

        Commands::Styles { json: json_out } => {
            let found = captions::list_styles()?;
            if json_out {
                emit_json(&found)?;
                return Ok(0);
            }
            for s in &found {
                println!(
                    "{:<18} {:<20} font {}, {} words/caption",
                    s.id, s.name, s.font.id, s.layout.words_per_chunk
                );
            }
            Ok(0)
        }

        Commands::Formats { json: json_out } => {
            let found = captions::list_formats()?;
            if json_out {
                emit_json(&found)?;
                return Ok(0);
            }
            for f in &found {
                let size = if f.is_video() {
                    format!("{}x{}", f.width.unwrap_or(0), f.height.unwrap_or(0))
                } else {
                    "audio only".to_string()
                };
                println!("{:<10} {:<28} {size}", f.id, f.name);
            }
            Ok(0)
        }

        Commands::Clone {
            recording,
            name,
            language,
            i_have_consent,
            json: json_out,
        } => {
            if !recording.is_file() {
                return Err(NarraReelError::Script(format!(
                    "Recording not found: {}",
                    recording.display()
                )));
            }
            let meta = fs::metadata(&recording)?;
            if meta.len() == 0 {
                return Err(NarraReelError::Script("The recording is empty.".into()));
            }
            if meta.len() > MAX_CLONE_BYTES {
                return Err(NarraReelError::Script(
                    "That recording is larger than 25 MB.".into(),
                ));
            }
            if !i_have_consent {
                println!("{}", voices::CONSENT_TEXT);
                if !confirm("Do you confirm this?", false)? {
                    return Err(NarraReelError::Script(
                        "Voice cloning needs your confirmation about whose voice this is.".into(),
                    ));
                }
            }
            let mut data = Vec::with_capacity(meta.len() as usize);
            File::open(&recording)?
                .take(MAX_CLONE_BYTES + 1)
                .read_to_end(&mut data)?;
            if data.len() as u64 > MAX_CLONE_BYTES {
                return Err(NarraReelError::Script(
                    "That recording is larger than 25 MB.".into(),
                ));
            }
            let backend = SpeechBackend::new();
            let (header, _) = backend.call_op(
                json!({
                    "op": "clone_create",
                    "name": name,
                    "consent": true,
                    "language": language,
                    "bin_bytes": data.len(),
                }),
                Some(&data),
            )?;
            backend.shutdown();
            let payload = header.get("data").cloned().unwrap_or(Value::Null);
            if json_out {
                emit_json(&payload)?;
                return Ok(0);
            }
            if let Some(checks) = payload
                .get("quality")
                .and_then(|q| q.get("checks"))
                .and_then(|c| c.as_array())
            {
                for c in checks {
                    let st = match c["status"].as_str().unwrap_or("") {
                        "ok" => "OK  ",
                        "warn" => "WARN",
                        _ => "FAIL",
                    };
                    println!(
                        "[{st}] {}: {}",
                        c["label"].as_str().unwrap_or(""),
                        c["detail"].as_str().unwrap_or("")
                    );
                }
            }
            let pid = payload["profile"]["id"].as_str().unwrap_or("");
            let pname = payload["profile"]["name"].as_str().unwrap_or("");
            println!("Saved voice '{pname}'. Use it with:  --voice chatterbox:{pid}");
            Ok(0)
        }

    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli) {
        Ok(code) => ExitCode::from(code as u8),
        Err(err) => {
            eprintln!("Error: {err}");
            ExitCode::from(1)
        }
    }
}
