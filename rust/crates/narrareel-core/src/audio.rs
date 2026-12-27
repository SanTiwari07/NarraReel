use crate::config;
use crate::director;
use crate::error::{NarraReelError, Result};
use crate::models::{Token, WordTiming};
use once_cell::sync::Lazy;
use regex::Regex;
use serde_json::Value;
use std::collections::HashMap;
use std::f64::consts::PI;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub const SAMPLE_RATE: u32 = 48_000;

static JSON_BLOCK_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"(?s)\{[^{}]*"input_i"[^{}]*\}"#).unwrap());

static LIBASS_CACHE: Lazy<Mutex<HashMap<PathBuf, bool>>> =
    Lazy::new(|| Mutex::new(HashMap::new()));

pub(crate) fn apply_no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

// ------------------------------------------------------------------ WAV & MP3

pub fn write_wav(path: &Path, samples: &[f32], sr: u32) -> Result<()> {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: sr,
        bits_per_sample: 16,
        sample_format: hound::SampleFormat::Int,
    };
    let mut writer = hound::WavWriter::create(path, spec)
        .map_err(|e| NarraReelError::FFmpeg(format!("Could not write WAV: {e}")))?;
    for &s in samples {
        let clamped = s.clamp(-1.0, 1.0);
        let q = (clamped * 32767.0) as i16;
        writer
            .write_sample(q)
            .map_err(|e| NarraReelError::FFmpeg(format!("WAV write failed: {e}")))?;
    }
    writer
        .finalize()
        .map_err(|e| NarraReelError::FFmpeg(format!("WAV finalize failed: {e}")))?;
    Ok(())
}

pub fn read_wav(path: &Path) -> Result<(Vec<f32>, u32)> {
    let mut reader = hound::WavReader::open(path)
        .map_err(|e| NarraReelError::FFmpeg(format!("Could not read WAV: {e}")))?;
    let spec = reader.spec();
    let ch = spec.channels.max(1) as usize;
    let raw: Vec<f32> = match spec.sample_format {
        hound::SampleFormat::Int => {
            let max_val = (1u64 << (spec.bits_per_sample.saturating_sub(1))) as f32;
            reader
                .samples::<i32>()
                .map(|r| {
                    r.map(|v| v as f32 / max_val)
                        .map_err(|e| NarraReelError::FFmpeg(format!("Truncated or corrupt WAV: {e}")))
                })
                .collect::<Result<Vec<f32>>>()?
        }
        hound::SampleFormat::Float => reader
            .samples::<f32>()
            .map(|r| {
                r.map_err(|e| NarraReelError::FFmpeg(format!("Truncated or corrupt WAV: {e}")))
            })
            .collect::<Result<Vec<f32>>>()?,
    };
    if ch == 1 {
        return Ok((raw, spec.sample_rate));
    }
    let mono = raw
        .chunks_exact(ch)
        .map(|frame| frame.iter().sum::<f32>() / ch as f32)
        .collect();
    Ok((mono, spec.sample_rate))
}
