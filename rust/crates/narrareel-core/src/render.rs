use crate::audio::{apply_no_window, find_ffmpeg, has_libass, run_ffmpeg_with_timeout};
use crate::captions::parse_hex;
use crate::error::{NarraReelError, Result};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct RenderSpec {
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    pub duration: f64,
    pub background: String, // "solid" | "transparent" | "image" | "video"
    pub color: String,
    pub background_file: Option<String>,
    pub blur: f64,
    pub darken: f64,
    pub container: String, // "mp4" | "webm" | "mov"
    pub quality: String,   // "fast" | "balanced" | "high"
    pub ass: String,
    pub fonts_dir: String,
    pub audio: Option<String>,
}

impl Default for RenderSpec {
    fn default() -> Self {
        Self {
            width: 1080,
            height: 1920,
            fps: 30,
            duration: 1.0,
            background: "solid".to_string(),
            color: "#101010".to_string(),
            background_file: None,
            blur: 0.0,
            darken: 0.0,
            container: "mp4".to_string(),
            quality: "balanced".to_string(),
            ass: "captions.ass".to_string(),
            fonts_dir: "fonts".to_string(),
            audio: Some("voice.wav".to_string()),
        }
    }
}

fn color_hex(value: &str) -> Result<String> {
    let (r, g, b, _) = parse_hex(value)?;
    Ok(format!("0x{r:02X}{g:02X}{b:02X}"))
}

fn bg_input(spec: &RenderSpec, duration: f64) -> Result<(Vec<String>, String)> {
    let size = format!("{}x{}", spec.width, spec.height);
    if spec.background == "transparent" {
        return Ok((
            vec![
                "-f".into(),
                "lavfi".into(),
                "-i".into(),
                format!(
                    "color=c=black@0.0:s={size}:r={}:d={duration:.3},format=rgba",
                    spec.fps
                ),
            ],
            String::new(),
        ));
    }
    if spec.background == "solid" {
        let hex = color_hex(&spec.color)?;
        return Ok((
            vec![
                "-f".into(),
                "lavfi".into(),
                "-i".into(),
                format!("color=c={hex}:s={size}:r={}:d={duration:.3}", spec.fps),
            ],
            String::new(),
        ));
    }
    let Some(bg_file) = &spec.background_file else {
        return Err(NarraReelError::FFmpeg(format!(
            "A {} background needs a file.",
            spec.background
        )));
    };
    let mut filter = format!(
        "scale={}:{}:force_original_aspect_ratio=increase,crop={}:{},setsar=1",
        spec.width, spec.height, spec.width, spec.height
    );
    if spec.blur > 0.0 {
        filter.push_str(&format!(",gblur=sigma={}", spec.blur));
    }
    if spec.darken > 0.0 {
        let bright = -spec.darken.min(1.0) * 0.5;
        filter.push_str(&format!(",eq=brightness={bright:.3}"));
    }
    filter.push_str(&format!(",fps={}", spec.fps));
    let args = if spec.background == "image" {
        vec![
            "-loop".into(),
            "1".into(),
            "-framerate".into(),
            spec.fps.to_string(),
            "-t".into(),
            format!("{duration:.3}"),
            "-i".into(),
            bg_file.clone(),
        ]
    } else {
        vec![
            "-stream_loop".into(),
            "-1".into(),
            "-t".into(),
            format!("{duration:.3}"),
            "-i".into(),
            bg_file.clone(),
        ]
    };
    Ok((args, filter))
}

fn subtitles_filter(spec: &RenderSpec) -> String {
    let mut f = format!("subtitles={}:fontsdir={}", spec.ass, spec.fonts_dir);
    if spec.background == "transparent" {
        f.push_str(":alpha=1");
    }
    f
}

pub fn build_command(spec: &RenderSpec, output: &str) -> Result<Vec<String>> {
    let (bg_args, bg_filter) = bg_input(spec, spec.duration)?;
    let mut chain = Vec::new();
    let trimmed_bg = bg_filter.trim_start_matches(',');
    if !trimmed_bg.is_empty() {
        chain.push(trimmed_bg.to_string());
    }
    chain.push(subtitles_filter(spec));
    let transparent = spec.background == "transparent";
    if transparent {
        chain.push(if spec.container == "webm" {
            "format=yuva420p".into()
        } else {
            "format=yuva444p10le".into()
        });
    }

    let mut args = bg_args;
    if let Some(audio) = &spec.audio {
        args.push("-i".into());
        args.push(audio.clone());
    }
    args.push("-vf".into());
    args.push(chain.join(","));

    let audio_codec: Vec<&str> = match spec.container.as_str() {
        "mp4" => {
            if transparent {
                return Err(NarraReelError::FFmpeg(
                    "MP4 cannot hold transparency. Use WebM or MOV for overlays.".to_string(),
                ));
            }
            let (preset, crf) = match spec.quality.as_str() {
                "fast" => ("veryfast", "23"),
                "high" => ("slow", "17"),
                _ => ("medium", "20"),
            };
            args.extend(
                [
                    "-c:v", "libx264", "-preset", preset, "-crf", crf, "-pix_fmt", "yuv420p",
                    "-movflags", "+faststart",
                ]
                .into_iter()
                .map(String::from),
            );
            vec!["-c:a", "aac", "-b:a", "192k"]
        }
        "webm" => {
            let pix = if transparent { "yuva420p" } else { "yuv420p" };
            let crf = match spec.quality.as_str() {
                "fast" => "36",
                "high" => "26",
                _ => "31",
            };
            args.extend(
                [
                    "-c:v", "libvpx-vp9", "-pix_fmt", pix, "-b:v", "0", "-crf", crf,
                    "-auto-alt-ref", "0", "-row-mt", "1",
                ]
                .into_iter()
                .map(String::from),
            );
            if spec.quality == "fast" {
                args.extend(
                    ["-deadline", "realtime", "-cpu-used", "8"]
                        .into_iter()
                        .map(String::from),
                );
            }
            vec!["-c:a", "libopus", "-b:a", "128k"]
        }
        _ => {
            let pix = if transparent {
                "yuva444p10le"
            } else {
                "yuv422p10le"
            };
            args.extend(
                ["-c:v", "prores_ks", "-profile:v", "4444", "-pix_fmt", pix]
                    .into_iter()
                    .map(String::from),
            );
            vec!["-c:a", "pcm_s16le"]
        }
    };

    if spec.audio.is_some() {
        args.extend(audio_codec.into_iter().map(String::from));
        args.push("-shortest".into());
    } else {
        args.push("-an".into());
    }
    args.extend([
        "-t".into(),
        format!("{:.3}", spec.duration),
        "-r".into(),
        spec.fps.to_string(),
        "-progress".into(),
        "pipe:1".into(),
        "-nostats".into(),
        output.to_string(),
    ]);
    Ok(args)
}
