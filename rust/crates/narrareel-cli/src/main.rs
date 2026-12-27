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

fn run(cli: Cli) -> Result<i32> {
    if cli.verbose > 0 {
        let lvl = if cli.verbose == 1 { "INFO" } else { "DEBUG" };
        std::env::set_var("NARRAREEL_LOG_LEVEL", lvl);
    }

    match cli.command {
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
