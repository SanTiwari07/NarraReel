mod mcp;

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

    /// Narrate a script: writes voice.mp3, voice.wav, words.json, captions.srt and captions.vtt.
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

    /// Make the finished video: narration, word-synced captions, one ffmpeg render.
    Make {
        /// Script file ('-' reads stdin)
        script: Option<String>,
        /// A .narrareel.json project file
        #[arg(long = "project")]
        project_file: Option<PathBuf>,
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
        /// Emotion reference ('auto', emotion name, or local WAV path)
        #[arg(long = "emotion-ref")]
        emotion_ref: Option<String>,
        /// Prosody transfer blend 0..1
        #[arg(long = "emotion-strength", default_value_t = 0.5)]
        emotion_strength: f64,
        /// reels, youtube, square, portrait, audio
        #[arg(long, default_value = "reels")]
        format: String,
        /// Caption preset (see `narrareel styles`)
        #[arg(long, default_value = "bold-pop")]
        style: String,
        /// Font id (see `narrareel fonts`)
        #[arg(long)]
        font: Option<String>,
        /// Style tweak, e.g. colors.highlight=#FF4B4B
        #[arg(long = "set")]
        set_overrides: Vec<String>,
        /// #RRGGBB colour, an image/video path, or 'transparent'
        #[arg(long, default_value = "#101010")]
        background: String,
        /// fast, balanced or high
        #[arg(long, default_value = "balanced")]
        quality: String,
        /// video.mp4 (a file) or a folder
        #[arg(short, long)]
        output: Option<PathBuf>,
        /// Download models without asking
        #[arg(short, long)]
        yes: bool,
        /// Machine-readable JSON output
        #[arg(long)]
        json: bool,
    },

    /// Render one caption frame (no voice needed) to check how a style looks.
    Preview {
        /// Script file ('-' reads stdin)
        script: String,
        /// PNG to write
        #[arg(short, long, default_value = "preview.png")]
        output: PathBuf,
        #[arg(long, default_value = "reels")]
        format: String,
        #[arg(long, default_value = "bold-pop")]
        style: String,
        #[arg(long)]
        font: Option<String>,
        #[arg(long = "set")]
        set_overrides: Vec<String>,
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

    /// Start the NarraReel web app and HTTP/SSE API.
    Serve {
        /// Bind address (default 127.0.0.1)
        #[arg(long)]
        host: Option<String>,
        /// Port (default 8765)
        #[arg(long, value_parser = clap::value_parser!(u16).range(1..=65535))]
        port: Option<u16>,
        /// Open the app in your browser
        #[arg(long = "open")]
        open_browser: bool,
        /// Allow the Vite dev server (CORS)
        #[arg(long)]
        dev: bool,
        /// Public demo mode: short scripts, no uploads or cloning
        #[arg(long)]
        demo: bool,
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

    /// Delete old job folders and stale cached sentences.
    Clean {
        /// Always keep this many newest jobs
        #[arg(long)]
        keep: Option<usize>,
        /// Only delete jobs older than this many days
        #[arg(long, default_value_t = 7.0)]
        days: f64,
        /// Preview cleanup without changing files
        #[arg(long = "dry-run")]
        dry_run: bool,
    },

    /// Run the native stdio JSON-RPC MCP server for AI agents.
    Mcp,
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

fn parse_overrides(pairs: &[String]) -> Result<HashMap<String, Value>> {
    let mut root = serde_json::Map::new();
    for pair in pairs {
        let Some((key, raw)) = pair.split_once('=') else {
            return Err(NarraReelError::Script(format!(
                "--set expects key=value, got '{pair}'."
            )));
        };
        let value: Value =
            serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_string()));
        let parts: Vec<&str> = key.trim().split('.').map(|s| s.trim()).collect();
        if parts.is_empty() || parts.iter().any(|p| p.is_empty()) {
            return Err(NarraReelError::Script(format!(
                "--set key cannot have empty segments in '{pair}'."
            )));
        }
        let mut cur = &mut root;
        for &part in &parts[..parts.len() - 1] {
            let entry = cur
                .entry(part.to_string())
                .or_insert_with(|| Value::Object(serde_json::Map::new()));
            if !entry.is_object() {
                return Err(NarraReelError::Script(format!(
                    "--set key conflict at '{part}' in '{pair}'."
                )));
            }
            cur = entry.as_object_mut().unwrap();
        }
        cur.insert(parts[parts.len() - 1].to_string(), value);
    }
    Ok(root.into_iter().collect())
}

fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for &b in input.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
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

/// Safely open an http(s) URL in the user's browser without invoking any shell interpreter.
fn open_url_in_browser(url: &str) {
    if !url.starts_with("http://") && !url.starts_with("https://") {
        return;
    }
    #[cfg(windows)]
    {
        use std::ffi::OsStr;
        use std::os::windows::ffi::OsStrExt;
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *const std::ffi::c_void,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }
        let op: Vec<u16> = OsStr::new("open").encode_wide().chain([0]).collect();
        let file: Vec<u16> = OsStr::new(url).encode_wide().chain([0]).collect();
        unsafe {
            ShellExecuteW(
                std::ptr::null(),
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                1, // SW_SHOWNORMAL
            );
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(url).spawn();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(url).spawn();
    }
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
            for name in ["voice.mp3", "voice.wav", "words.json", "captions.srt", "captions.vtt"] {
                println!("  {}", ws.file(name).display());
            }
            if let Some(ref note) = result.note {
                eprintln!("{note}");
            }
            Ok(0)
        }

        Commands::Make {
            script,
            project_file,
            voice,
            speed,
            target,
            energy,
            voice_style,
            expressive,
            emotion_ref,
            emotion_strength,
            format,
            style,
            font,
            set_overrides,
            background,
            quality,
            output,
            yes,
            json: json_out,
        } => {
            let to_file = output
                .as_ref()
                .and_then(|p| p.extension())
                .and_then(|s| s.to_str())
                .map(|ext| VIDEO_SUFFIXES.contains(&format!(".{}", ext.to_ascii_lowercase()).as_str()))
                .unwrap_or(false);

            let mut project = if let Some(pf) = project_file {
                let raw = fs::read_to_string(&pf).map_err(|e| {
                    if e.kind() == io::ErrorKind::NotFound {
                        NarraReelError::Script(format!("Project file not found: {}", pf.display()))
                    } else {
                        NarraReelError::Script(format!(
                            "Could not read project file {}: {e}",
                            pf.display()
                        ))
                    }
                })?;
                let clean = raw.strip_prefix('\u{feff}').unwrap_or(&raw);
                serde_json::from_str::<ProjectConfig>(clean)?
            } else {
                let Some(script_arg) = script else {
                    return Err(NarraReelError::Script(
                        "Give a script file, or --project file.narrareel.json.".into(),
                    ));
                };
                if speed.is_some() && target.is_some() {
                    return Err(NarraReelError::Script(
                        "Use either --speed or --target, not both.".into(),
                    ));
                }
                let bg_ext = Path::new(&background)
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| format!(".{}", s.to_ascii_lowercase()))
                    .unwrap_or_default();
                let bg = if background.eq_ignore_ascii_case("transparent") {
                    BackgroundConfig {
                        kind: "transparent".into(),
                        ..Default::default()
                    }
                } else if IMAGE_SUFFIXES.contains(&bg_ext.as_str()) {
                    BackgroundConfig {
                        kind: "image".into(),
                        path: Some(background),
                        ..Default::default()
                    }
                } else if BG_VIDEO_SUFFIXES.contains(&bg_ext.as_str()) {
                    BackgroundConfig {
                        kind: "video".into(),
                        path: Some(background),
                        ..Default::default()
                    }
                } else {
                    BackgroundConfig {
                        kind: "solid".into(),
                        color: background,
                        ..Default::default()
                    }
                };
                let container = if to_file {
                    output
                        .as_ref()
                        .and_then(|p| p.extension())
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_ascii_lowercase())
                        .unwrap_or_else(|| "mp4".into())
                } else {
                    "mp4".into()
                };
                if to_file && bg.kind == "transparent" && container == "mp4" {
                    return Err(NarraReelError::Script(
                        "MP4 cannot hold transparency. Use a .webm or .mov output path.".into(),
                    ));
                }
                let eff_expressive = expressive
                    || emotion_ref
                        .as_deref()
                        .map(|s| !s.trim().is_empty())
                        .unwrap_or(false);
                ProjectConfig {
                    narrareel_version: narrareel_core::VERSION.to_string(),
                    script: read_script(&script_arg)?,
                    duration: DurationConfig {
                        target_seconds: target
                            .as_deref()
                            .map(duration::parse_duration)
                            .transpose()?,
                        ..Default::default()
                    },
                    voice: VoiceSelection::parse(
                        &voice,
                        speed.unwrap_or(1.0),
                        energy,
                        &voice_style,
                        eff_expressive,
                        emotion_ref,
                        emotion_strength,
                    )?,
                    format,
                    captions: CaptionsConfig {
                        preset: style,
                        font,
                        overrides: parse_overrides(&set_overrides)?,
                        keep_emoji: false,
                    },
                    background: bg,
                    export: ExportConfig {
                        video: container,
                        quality,
                        ..Default::default()
                    },
                }
            };

            // Normalize & validate BEFORE creating any workspace folder so transparent mp4 -> webm
            // is reflected in export_name and invalid inputs never leak empty job directories.
            if to_file
                && project.background.kind == "transparent"
                && output
                    .as_ref()
                    .and_then(|p| p.extension())
                    .and_then(|s| s.to_str())
                    .map(|s| s.eq_ignore_ascii_case("mp4"))
                    .unwrap_or(false)
            {
                return Err(NarraReelError::Script(
                    "MP4 cannot hold transparency. Use a .webm or .mov output path.".into(),
                ));
            }
            project.normalize_and_validate()?;
            if analyze_script(&project.script).word_count == 0 {
                return Err(NarraReelError::Script(
                    "Your script is empty. Paste or type some text first.".into(),
                ));
            }
            let _ = captions::get_format(&project.format)?;
            let _ = captions::resolve_style(
                &project.captions.preset,
                Some(&project.captions.overrides),
                project.captions.font.as_deref(),
            )?;

            let cancel = install_cancel_handler();
            let backend = SpeechBackend::new();
            ensure_engine_ready(&backend, &project.voice.engine, yes, json_out)?;

            let ws = match (&output, to_file) {
                (Some(dir), false) => Workspace::new(dir.clone())?,
                _ => Workspace::create(None)?,
            };
            let printer = progress_printer(!json_out && io::stderr().is_terminal());
            let res = pipeline::make_video(
                &project,
                &ws,
                &backend,
                Some(&printer),
                Some(&cancel),
                false,
            );
            backend.shutdown();
            let res = res?;

            let mut final_video = res.video.clone();
            if let (Some(ref vid), Some(ref out_p), true) = (&final_video, &output, to_file) {
                if let Some(parent) = out_p.parent() {
                    if !parent.as_os_str().is_empty() {
                        fs::create_dir_all(parent)?;
                    }
                }
                fs::copy(vid, out_p)?;
                final_video = Some(out_p.clone());
            }

            if json_out {
                let mut val = serde_json::to_value(&res)?;
                if let Some(obj) = val.as_object_mut() {
                    obj.insert(
                        "video".into(),
                        final_video
                            .as_ref()
                            .map(|p| Value::String(p.display().to_string()))
                            .unwrap_or(Value::Null),
                    );
                }
                emit_json(&val)?;
                return Ok(0);
            }

            println!("Done: {}", duration::format_duration(res.duration));
            if let Some(ref vid) = final_video {
                println!("  video: {}", vid.display());
                let name = pipeline::export_name(
                    &project.script,
                    &project.format,
                    &project.export.video,
                );
                println!("  suggested name: {name}");
            }
            println!("  folder: {}", res.folder.display());
            for w in &res.warnings {
                eprintln!("  ! {w}");
            }
            if let Some(ref note) = res.note {
                eprintln!("{note}");
            }
            Ok(0)
        }

        Commands::Preview {
            script,
            output,
            format,
            style,
            font,
            set_overrides,
        } => {
            let project = ProjectConfig {
                narrareel_version: narrareel_core::VERSION.to_string(),
                script: read_script(&script)?,
                duration: Default::default(),
                voice: VoiceSelection::default(),
                format,
                captions: CaptionsConfig {
                    preset: style,
                    font,
                    overrides: parse_overrides(&set_overrides)?,
                    keep_emoji: false,
                },
                background: Default::default(),
                export: Default::default(),
            };
            let png = pipeline::preview_frame(&project, None, None)?;
            fs::write(&output, png)?;
            println!("Wrote {}", output.display());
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

        Commands::Serve {
            host,
            port,
            open_browser,
            dev,
            demo,
        } => {
            let settings = config::load_settings();
            let bind = host.unwrap_or(settings.host);
            let number = port.unwrap_or(settings.port);
            let token = settings
                .token
                .map(|t| t.trim().to_string())
                .filter(|t| !t.is_empty());
            if !is_loopback_host(&bind) {
                if token.is_none() {
                    return Err(NarraReelError::Script(format!(
                        "Binding to {bind} exposes NarraReel to your network. Set NARRAREEL_TOKEN to a secret first, or use --host 127.0.0.1."
                    )));
                }
                eprintln!(
                    "Warning: listening on {bind}; anyone with the token can use this server."
                );
            }
            let bind_for_cb = bind.clone();
            let token_for_cb = token.clone();
            let on_ready = if open_browser {
                Some(move |bound: std::net::SocketAddr| {
                    let bare = bind_for_cb
                        .trim()
                        .trim_start_matches('[')
                        .trim_end_matches(']');
                    let host_part = if bare.contains(':') {
                        format!("[{bare}]")
                    } else {
                        bare.to_string()
                    };
                    let url = match &token_for_cb {
                        Some(t) => format!(
                            "http://{host_part}:{}/?token={}",
                            bound.port(),
                            percent_encode_query(t)
                        ),
                        None => format!("http://{host_part}:{}", bound.port()),
                    };
                    std::thread::spawn(move || open_url_in_browser(&url));
                })
            } else {
                None
            };
            let rt = tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()?;
            rt.block_on(narrareel_server::serve_with_ready(
                &bind,
                number,
                ServerOptions {
                    dev,
                    demo,
                    token,
                    ..Default::default()
                },
                on_ready,
            ))?;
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

        Commands::Clean {
            keep,
            days,
            dry_run,
        } => {
            if !days.is_finite() || days < 0.0 {
                return Err(NarraReelError::Script(
                    "--days must be a non-negative finite number.".into(),
                ));
            }
            let removed = pipeline::clean_jobs(keep, days, None, dry_run);
            let cache_removed = SentenceCache::new(None, !dry_run).clean(30.0, dry_run);
            if dry_run {
                for job in &removed {
                    if let Some(name) = job.file_name().and_then(|s| s.to_str()) {
                        println!("Would remove job {name}");
                    }
                }
                let job_label = if removed.len() == 1 {
                    "job folder"
                } else {
                    "job folders"
                };
                let cache_label = if cache_removed == 1 {
                    "cached sentence"
                } else {
                    "cached sentences"
                };
                println!(
                    "Would remove {} old {job_label} and {cache_removed} {cache_label}. Nothing was removed.",
                    removed.len()
                );
            } else {
                println!(
                    "Removed {} old job folders and {cache_removed} cached sentences.",
                    removed.len()
                );
            }
            Ok(0)
        }

        Commands::Mcp => {
            mcp::run_mcp_stdio()?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_overrides_and_percent_encode() {
        let ov = parse_overrides(&[
            "colors.highlight=#FF0000".into(),
            "font.size=96".into(),
        ])
        .unwrap();
        assert_eq!(ov["colors"]["highlight"], json!("#FF0000"));
        assert_eq!(ov["font"]["size"], json!(96));

        // Empty segment rejected
        assert!(parse_overrides(&["colors..highlight=#FF0000".into()]).is_err());
        // Conflicting scalar/object path rejected
        assert!(parse_overrides(&["colors=#FF0000".into(), "colors.highlight=#00FF00".into()]).is_err());

        // URL query token encoding escapes metacharacters
        assert_eq!(percent_encode_query("a+b#1&c=2"), "a%2Bb%231%26c%3D2");
    }
}
