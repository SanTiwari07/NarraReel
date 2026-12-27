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

// ------------------------------------------------------------------ ffmpeg discovery

pub fn find_ffmpeg() -> Result<PathBuf> {
    let settings = config::load_settings();
    if let Some(custom) = settings.ffmpeg {
        let p = PathBuf::from(&custom);
        if p.is_file() {
            return Ok(p);
        }
        if let Some(found) = config::find_on_path(&custom) {
            return Ok(found);
        }
        return Err(NarraReelError::DependencyMissing(
            "ffmpeg".to_string(),
            format!("Configured ffmpeg not found at '{custom}'."),
        ));
    }
    config::find_on_path("ffmpeg").ok_or_else(|| {
        NarraReelError::DependencyMissing(
            "ffmpeg".to_string(),
            "Install ffmpeg (Windows: `winget install Gyan.FFmpeg`; macOS: `brew install ffmpeg`)."
                .to_string(),
        )
    })
}

pub fn find_ffprobe() -> Result<PathBuf> {
    let settings = config::load_settings();
    if let Some(custom) = settings.ffprobe {
        let p = PathBuf::from(&custom);
        if p.is_file() {
            return Ok(p);
        }
        if let Some(found) = config::find_on_path(&custom) {
            return Ok(found);
        }
    }
    if let Some(p) = config::find_on_path("ffprobe") {
        return Ok(p);
    }
    if let Ok(ff) = find_ffmpeg() {
        if let Some(parent) = ff.parent() {
            for name in ["ffprobe.exe", "ffprobe"] {
                let cand = parent.join(name);
                if cand.is_file() {
                    return Ok(cand);
                }
            }
        }
    }
    Err(NarraReelError::DependencyMissing(
        "ffprobe".to_string(),
        "Install ffmpeg (which includes ffprobe).".to_string(),
    ))
}

pub fn ffmpeg_available() -> bool {
    find_ffmpeg().is_ok() && find_ffprobe().is_ok()
}

pub fn ffmpeg_version() -> Result<String> {
    let ff = find_ffmpeg()?;
    let mut cmd = Command::new(ff);
    cmd.arg("-version");
    apply_no_window(&mut cmd);
    let out = cmd.output()?;
    let first = String::from_utf8_lossy(&out.stdout)
        .lines()
        .next()
        .unwrap_or("")
        .to_string();
    let parts: Vec<&str> = first.split_whitespace().collect();
    if parts.len() >= 3 && parts[0].eq_ignore_ascii_case("ffmpeg") && parts[1] == "version" {
        Ok(parts[2].to_string())
    } else {
        Ok(first)
    }
}

pub fn has_libass() -> bool {
    let Ok(ff) = find_ffmpeg() else {
        return false;
    };
    if let Ok(guard) = LIBASS_CACHE.lock() {
        if let Some(&cached) = guard.get(&ff) {
            return cached;
        }
    }
    let mut cmd = Command::new(&ff);
    cmd.args(["-hide_banner", "-filters"]);
    apply_no_window(&mut cmd);
    let Ok(out) = cmd.output() else {
        return false;
    };
    let txt = String::from_utf8_lossy(&out.stdout);
    let ok = txt
        .lines()
        .any(|line| line.split_whitespace().nth(1) == Some("subtitles"));
    if let Ok(mut guard) = LIBASS_CACHE.lock() {
        guard.insert(ff, ok);
    }
    ok
}

pub fn probe_duration(path: &Path) -> Result<f64> {
    let probe = find_ffprobe()?;
    let mut cmd = Command::new(probe);
    cmd.args([
        "-v",
        "error",
        "-show_entries",
        "format=duration",
        "-of",
        "default=noprint_wrappers=1:nokey=1",
    ])
    .arg(path)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
    apply_no_window(&mut cmd);
    let mut child = cmd.spawn()?;
    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let t_out = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = stdout_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let t_err = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = stderr_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let deadline = Instant::now() + Duration::from_secs(15);
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break st;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = t_out.join();
            let _ = t_err.join();
            return Err(NarraReelError::FFmpeg("ffprobe timed out.".to_string()));
        }
        thread::sleep(Duration::from_millis(15));
    };
    let stdout = t_out.join().unwrap_or_default();
    let stderr = t_err.join().unwrap_or_default();
    if !status.success() {
        return Err(NarraReelError::FFmpeg(
            String::from_utf8_lossy(&stderr).trim().to_string(),
        ));
    }
    let s = String::from_utf8_lossy(&stdout);
    s.trim()
        .parse::<f64>()
        .map_err(|e| NarraReelError::FFmpeg(format!("Could not parse duration: {e}")))
}

pub fn run_ffmpeg(
    args: &[&str],
    input: Option<&[u8]>,
    cwd: Option<&Path>,
) -> Result<(Vec<u8>, Vec<u8>)> {
    run_ffmpeg_with_timeout(args, input, cwd, None)
}

pub fn run_ffmpeg_with_timeout(
    args: &[&str],
    input: Option<&[u8]>,
    cwd: Option<&Path>,
    timeout: Option<Duration>,
) -> Result<(Vec<u8>, Vec<u8>)> {
    let ff = find_ffmpeg()?;
    let mut cmd = Command::new(ff);
    cmd.args(["-hide_banner", "-y"]);
    if input.is_none() {
        cmd.arg("-nostdin");
    }
    cmd.args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if input.is_some() {
        cmd.stdin(Stdio::piped());
    } else {
        cmd.stdin(Stdio::null());
    }
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    apply_no_window(&mut cmd);

    let mut child = cmd.spawn()?;
    let writer = if let Some(bytes) = input {
        let owned = bytes.to_vec();
        let mut stdin = child.stdin.take();
        Some(thread::spawn(move || {
            if let Some(ref mut s) = stdin {
                let _ = s.write_all(&owned);
            }
        }))
    } else {
        None
    };

    let mut stdout_pipe = child.stdout.take();
    let mut stderr_pipe = child.stderr.take();
    let t_out = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = stdout_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let t_err = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(ref mut p) = stderr_pipe {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });

    let deadline = timeout.map(|d| Instant::now() + d);
    let status = loop {
        if let Some(st) = child.try_wait()? {
            break st;
        }
        if let Some(dl) = deadline {
            if Instant::now() >= dl {
                let _ = child.kill();
                let _ = child.wait();
                if let Some(w) = writer {
                    let _ = w.join();
                }
                let _ = t_out.join();
                let _ = t_err.join();
                return Err(NarraReelError::FFmpeg(format!(
                    "ffmpeg timed out after {}s.",
                    timeout.unwrap().as_secs()
                )));
            }
        }
        thread::sleep(Duration::from_millis(15));
    };

    if let Some(w) = writer {
        let _ = w.join();
    }
    let stdout = t_out.join().unwrap_or_default();
    let stderr = t_err.join().unwrap_or_default();

    if !status.success() {
        let tail = String::from_utf8_lossy(&stderr);
        let msg = tail
            .lines()
            .rev()
            .take(15)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .collect::<Vec<_>>()
            .join("\n");
        return Err(NarraReelError::FFmpeg(format!(
            "ffmpeg failed (exit {:?}): {msg}",
            status.code()
        )));
    }
    Ok((stdout, stderr))
}

fn samples_to_le_bytes(samples: &[f32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(samples.len() * 4);
    for &s in samples {
        out.extend_from_slice(&s.to_le_bytes());
    }
    out
}

pub(crate) fn le_bytes_to_samples(bytes: &[u8]) -> Vec<f32> {
    let (frames, _) = bytes.as_chunks::<4>();
    frames.iter().copied().map(f32::from_le_bytes).collect()
}

pub fn decode_to_float32_path(path: &Path, sr: u32) -> Result<Vec<f32>> {
    let p_str = path.to_string_lossy();
    let sr_str = sr.to_string();
    let (stdout, _) = run_ffmpeg(
        &[
            "-v", "error", "-i", &p_str, "-ac", "1", "-ar", &sr_str, "-f", "f32le", "pipe:1",
        ],
        None,
        None,
    )?;
    Ok(le_bytes_to_samples(&stdout))
}

pub fn decode_to_float32_bytes(data: &[u8], sr: u32) -> Result<Vec<f32>> {
    let sr_str = sr.to_string();
    let (stdout, _) = run_ffmpeg(
        &[
            "-v", "error", "-i", "pipe:0", "-ac", "1", "-ar", &sr_str, "-f", "f32le", "pipe:1",
        ],
        Some(data),
        None,
    )?;
    Ok(le_bytes_to_samples(&stdout))
}

fn pipe_filter(samples: &[f32], sr: u32, af: &str, out_sr: Option<u32>) -> Result<Vec<f32>> {
    if samples.is_empty() {
        return Ok(Vec::new());
    }
    let sr_str = sr.to_string();
    let out_sr_str = out_sr.unwrap_or(sr).to_string();
    let raw = samples_to_le_bytes(samples);
    let (stdout, _) = run_ffmpeg(
        &[
            "-v",
            "error",
            "-f",
            "f32le",
            "-ar",
            &sr_str,
            "-ac",
            "1",
            "-i",
            "pipe:0",
            "-af",
            af,
            "-ar",
            &out_sr_str,
            "-ac",
            "1",
            "-f",
            "f32le",
            "pipe:1",
        ],
        Some(&raw),
        None,
    )?;
    Ok(le_bytes_to_samples(&stdout))
}

pub fn resample(samples: &[f32], sr_from: u32, sr_to: u32) -> Result<Vec<f32>> {
    if sr_from == sr_to || samples.is_empty() {
        return Ok(samples.to_vec());
    }
    pipe_filter(samples, sr_from, "anull", Some(sr_to))
}

// ------------------------------------------------------------------ silence & room tone

pub fn trim_silence(
    samples: &[f32],
    sr: u32,
    threshold_db: f64,
    pad_ms: f64,
) -> (Vec<f32>, f64) {
    if samples.is_empty() {
        return (Vec::new(), 0.0);
    }
    let frame = ((sr as f64 * 0.010) as usize).max(1);
    let n = samples.len() / frame;
    if n == 0 {
        return (samples.to_vec(), 0.0);
    }
    let thresh = 10.0_f64.powf(threshold_db / 20.0);
    let mut first_loud: Option<usize> = None;
    let mut last_loud: Option<usize> = None;
    for f in 0..n {
        let slice = &samples[f * frame..(f + 1) * frame];
        let mean_sq = slice.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>() / frame as f64;
        if mean_sq.sqrt() > thresh {
            if first_loud.is_none() {
                first_loud = Some(f);
            }
            last_loud = Some(f);
        }
    }
    let (Some(lo_f), Some(hi_f)) = (first_loud, last_loud) else {
        let sliver = ((sr as f64 * 0.05) as usize).min(samples.len());
        return (samples[..sliver].to_vec(), 0.0);
    };
    let pad = (sr as f64 * pad_ms / 1000.0) as usize;
    let start = (lo_f * frame).saturating_sub(pad);
    let end = ((hi_f + 1) * frame + pad).min(samples.len());
    (samples[start..end].to_vec(), start as f64 / sr as f64)
}

/// Deterministic SplitMix64 PRNG for zero-dependency Gaussian room tone synthesis.
struct Rng(u64);

impl Rng {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn next_f64(&mut self) -> f64 {
        let u = (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
        u.max(1e-12)
    }

    fn next_gaussian(&mut self) -> f64 {
        let u1 = self.next_f64();
        let u2 = self.next_f64();
        (-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos()
    }
}

pub fn make_room_tone(n_samples: usize, sr: u32, level_db: f64, seed: u64) -> Vec<f32> {
    if n_samples == 0 {
        return Vec::new();
    }
    let mut rng = Rng(seed);
    let mut white = Vec::with_capacity(n_samples);
    for _ in 0..n_samples {
        white.push(rng.next_gaussian() as f32);
    }
    // O(N) centered sliding-window moving-average low-pass matching np.convolve(..., mode="same").
    let k = ((sr as f64 / 2000.0).round() as usize).max(4);
    let half = k / 2;
    let inv_k = 1.0 / k as f64;
    let mut prefix = Vec::with_capacity(n_samples + 1);
    prefix.push(0.0_f64);
    for &x in &white {
        prefix.push(prefix.last().unwrap() + x as f64);
    }
    let mut warm = Vec::with_capacity(n_samples);
    let mut sum_sq = 0.0_f64;
    for i in 0..n_samples {
        let lo = i.saturating_sub(half);
        let hi = (i + k - half).min(n_samples);
        let v = (prefix[hi] - prefix[lo]) * inv_k;
        sum_sq += v * v;
        warm.push(v as f32);
    }
    let rms = (sum_sq / n_samples as f64).sqrt() + 1e-9;
    let scale = (10.0_f64.powf(level_db / 20.0) / rms) as f32;
    for s in &mut warm {
        *s *= scale;
    }
    warm
}

pub fn estimate_ambient_floor_db(clips: &[&[f32]], sr: u32) -> f64 {
    let frame = ((sr as f64 * 0.02) as usize).max(1);
    let mut quiet_levels = Vec::new();
    for clip in clips {
        let n = clip.len() / frame;
        if n < 3 {
            continue;
        }
        let mut nz = Vec::with_capacity(n);
        for f in 0..n {
            let slice = &clip[f * frame..(f + 1) * frame];
            let rms = (slice.iter().map(|&x| (x as f64) * (x as f64)).sum::<f64>()
                / frame as f64)
                .sqrt();
            if rms > 1e-6 {
                nz.push(rms);
            }
        }
        if nz.len() >= 3 {
            nz.sort_by(|a, b| a.total_cmp(b));
            let pos = 0.05 * (nz.len() - 1) as f64;
            let lo = pos.floor() as usize;
            let hi = pos.ceil() as usize;
            let frac = pos - lo as f64;
            let q = nz[lo] * (1.0 - frac) + nz[hi] * frac;
            quiet_levels.push(20.0 * q.log10());
        }
    }
    if quiet_levels.is_empty() {
        return -56.0;
    }
    quiet_levels.sort_by(|a, b| a.total_cmp(b));
    let mid = quiet_levels.len() / 2;
    let med = if quiet_levels.len() % 2 == 1 {
        quiet_levels[mid]
    } else {
        0.5 * (quiet_levels[mid - 1] + quiet_levels[mid])
    };
    (med - 4.0).clamp(-62.0, -52.0)
}

/// Mono samples and the start and end times of each clip in seconds.
pub type AssembledAudio = (Vec<f32>, Vec<(f64, f64)>);

pub fn assemble(
    clips: &[&[f32]],
    pauses: &[f64],
    lead: f64,
    tail: f64,
    sr: u32,
    room_tone: bool,
) -> Result<AssembledAudio> {
    if pauses.len() != clips.len().saturating_sub(1) {
        return Err(NarraReelError::Script(
            "pauses must have exactly len(clips) - 1 entries".to_string(),
        ));
    }
    let lead_n = (lead * sr as f64).round().max(0.0) as usize;
    let pause_n: Vec<usize> = pauses
        .iter()
        .map(|&p| (p * sr as f64).round().max(0.0) as usize)
        .collect();
    let tail_n = (tail * sr as f64).round().max(0.0) as usize;
    let total = lead_n
        + clips.iter().map(|c| c.len()).sum::<usize>()
        + pause_n.iter().sum::<usize>()
        + tail_n;

    let mut out = if room_tone {
        let floor_db = estimate_ambient_floor_db(clips, sr);
        make_room_tone(total, sr, floor_db, 42)
    } else {
        vec![0.0_f32; total]
    };

    let fade = if room_tone {
        (sr as f64 * 0.018) as usize
    } else {
        0
    };
    let mut spans = Vec::with_capacity(clips.len());
    let mut pos = lead_n;

    for (i, clip) in clips.iter().enumerate() {
        if room_tone && !clip.is_empty() {
            let f = fade.min(clip.len() / 4);
            for (k, &sample) in clip.iter().enumerate() {
                let mut gain = 1.0_f32;
                if f > 1 {
                    if k < f {
                        let t = PI * (k as f64) / ((f - 1) as f64);
                        gain = (0.5 * (1.0 - t.cos())) as f32;
                    } else if k >= clip.len() - f {
                        let rk = clip.len() - 1 - k;
                        let t = PI * (rk as f64) / ((f - 1) as f64);
                        gain = (0.5 * (1.0 - t.cos())) as f32;
                    }
                }
                out[pos + k] += sample * gain;
            }
        } else {
            out[pos..pos + clip.len()].copy_from_slice(clip);
        }
        spans.push((pos as f64 / sr as f64, (pos + clip.len()) as f64 / sr as f64));
        pos += clip.len();
        if let Some(&pn) = pause_n.get(i) {
            pos += pn;
        }
    }
    Ok((out, spans))
}

// ------------------------------------------------------------------ tempo, energy, mood, emphasis

pub fn tempo_filter(factor: f64) -> Result<String> {
    if factor <= 0.0 || !factor.is_finite() {
        return Err(NarraReelError::Script(
            "tempo factor must be positive".to_string(),
        ));
    }
    let mut stages = Vec::new();
    let mut f = factor;
    while f > 2.0 {
        stages.push(2.0);
        f /= 2.0;
    }
    while f < 0.5 {
        stages.push(0.5);
        f /= 0.5;
    }
    stages.push(f);
    Ok(stages
        .into_iter()
        .map(|s| format!("atempo={s:.6}"))
        .collect::<Vec<_>>()
        .join(","))
}

pub fn change_tempo(samples: &[f32], factor: f64, sr: u32) -> Result<Vec<f32>> {
    if (factor - 1.0).abs() < 1e-4 || samples.is_empty() {
        return Ok(samples.to_vec());
    }
    let af = tempo_filter(factor)?;
    pipe_filter(samples, sr, &af, None)
}

pub fn energy_filter(energy: f64) -> String {
    let e = energy.clamp(0.0, 1.0);
    let ratio = 1.5 + 2.5 * e;
    let threshold_db = -16.0 - 6.0 * e;
    let eq_gain = -1.0 + 4.0 * e;
    format!(
        "highpass=f=80,acompressor=threshold={threshold_db:.1}dB:ratio={ratio:.2}:attack=5:release=60,equalizer=f=4000:t=q:w=1.2:g={eq_gain:.2}"
    )
}

pub fn apply_energy(samples: &[f32], energy: f64, sr: u32) -> Result<Vec<f32>> {
    if samples.is_empty() {
        return Ok(Vec::new());
    }
    pipe_filter(samples, sr, &energy_filter(energy), None)
}

pub fn apply_mood_eq(samples: &[f32], mood: Option<&str>, sr: u32) -> Result<Vec<f32>> {
    if samples.is_empty() {
        return Ok(Vec::new());
    }
    let Some(af) = director::mood_eq_filter(mood) else {
        return Ok(samples.to_vec());
    };
    pipe_filter(samples, sr, af, None)
}

pub fn apply_mood_gain(samples: &[f32], gain_db: f64) -> Vec<f32> {
    if samples.is_empty() || gain_db.abs() < 0.05 {
        return samples.to_vec();
    }
    let clamped = gain_db.clamp(-4.5, 3.0);
    let factor = 10.0_f64.powf(clamped / 20.0) as f32;
    samples.iter().map(|&s| s * factor).collect()
}

pub fn apply_word_emphasis(
    samples: &[f32],
    words: &[WordTiming],
    tokens: &[Token],
    sr: u32,
    boost_db: f64,
) -> Vec<f32> {
    if samples.is_empty() || words.is_empty() || tokens.is_empty() || boost_db <= 0.0 {
        return samples.to_vec();
    }
    let emph_spans: Vec<(f64, f64)> = words
        .iter()
        .filter(|w| {
            w.end > w.start
                && tokens
                    .get(w.token_idx)
                    .map(|t| t.emphasis)
                    .unwrap_or(false)
        })
        .map(|w| (w.start, w.end))
        .collect();
    if emph_spans.is_empty() {
        return samples.to_vec();
    }

    let mut gain = vec![1.0_f32; samples.len()];
    let extra = (10.0_f64.powf(boost_db.min(3.0) / 20.0) - 1.0) as f32;
    let pad = (sr as f64 * 0.025) as usize;

    for (start_s, end_s) in emph_spans {
        let lo = ((start_s * sr as f64).round() as usize).saturating_sub(pad);
        let hi = (((end_s * sr as f64).round() as usize) + pad).min(samples.len());
        let n = hi.saturating_sub(lo);
        if n < 8 {
            continue;
        }
        let denom = (n - 1) as f64;
        for (k, g) in gain[lo..hi].iter_mut().enumerate() {
            let s = (PI * k as f64 / denom).sin() as f32;
            let val = 1.0 + extra * s * s;
            if val > *g {
                *g = val;
            }
        }
    }

    samples
        .iter()
        .zip(gain.iter())
        .map(|(&s, &g)| s * g)
        .collect()
}

// ------------------------------------------------------------------ loudness

pub fn measure_loudness(samples: &[f32], sr: u32, target: f64) -> Result<Value> {
    let sr_str = sr.to_string();
    let af = format!("loudnorm=I={target}:TP=-1.0:LRA=11:print_format=json");
    let raw = samples_to_le_bytes(samples);
    let (_, stderr) = run_ffmpeg(
        &[
            "-v",
            "info",
            "-f",
            "f32le",
            "-ar",
            &sr_str,
            "-ac",
            "1",
            "-i",
            "pipe:0",
            "-af",
            &af,
            "-f",
            "null",
            "-",
        ],
        Some(&raw),
        None,
    )?;
    let err_txt = String::from_utf8_lossy(&stderr);
    let m = JSON_BLOCK_RE.find(&err_txt).ok_or_else(|| {
        NarraReelError::FFmpeg(
            "Could not measure loudness (ffmpeg printed no loudnorm result).".to_string(),
        )
    })?;
    Ok(serde_json::from_str(m.as_str())?)
}

pub fn loudnorm_two_pass(
    samples: &[f32],
    sr: u32,
    target: f64,
    true_peak: f64,
) -> Result<Vec<f32>> {
    if samples.is_empty() || !samples.iter().any(|&s| s.abs() > 1e-5) {
        return Ok(samples.to_vec());
    }
    let stats = measure_loudness(samples, sr, target)?;
    let get_str = |k: &str| stats.get(k).and_then(|v| v.as_str());
    let Some(in_i) = get_str("input_i") else {
        return Ok(samples.to_vec());
    };
    let Ok(measured_i) = in_i.parse::<f64>() else {
        return Ok(samples.to_vec());
    };
    if !measured_i.is_finite() {
        return Ok(samples.to_vec());
    }
    let (Some(in_tp), Some(in_lra), Some(in_thresh), Some(offset)) = (
        get_str("input_tp"),
        get_str("input_lra"),
        get_str("input_thresh"),
        get_str("target_offset"),
    ) else {
        return Ok(samples.to_vec());
    };
    let af = format!(
        "loudnorm=I={target}:TP={true_peak}:LRA=11:measured_I={in_i}:measured_TP={in_tp}:measured_LRA={in_lra}:measured_thresh={in_thresh}:offset={offset}:linear=true,aresample={sr}"
    );
    pipe_filter(samples, sr, &af, None)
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

pub fn encode_mp3(wav: &Path, mp3: &Path, bitrate: &str) -> Result<PathBuf> {
    let w = wav.to_string_lossy();
    let m = mp3.to_string_lossy();
    run_ffmpeg(
        &["-v", "error", "-i", &w, "-c:a", "libmp3lame", "-b:a", bitrate, &m],
        None,
        None,
    )?;
    Ok(mp3.to_path_buf())
}
