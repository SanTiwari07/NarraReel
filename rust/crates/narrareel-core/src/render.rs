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
    Err(NarraReelError::FFmpeg("Unsupported background".into()))
}
