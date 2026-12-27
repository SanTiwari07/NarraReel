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

pub fn render(
    job_dir: &Path,
    spec: &RenderSpec,
    output: &str,
    progress: Option<&(dyn Fn(f64) + Sync)>,
    cancel: Option<&Arc<AtomicBool>>,
) -> Result<PathBuf> {
    if let Some(flag) = cancel {
        if flag.load(Ordering::Relaxed) {
            return Err(NarraReelError::Cancelled);
        }
    }
    if !has_libass() {
        return Err(NarraReelError::DependencyMissing(
            "libass support in ffmpeg".to_string(),
            "Captions need an ffmpeg build with the 'subtitles' filter. Windows: `winget install Gyan.FFmpeg`; macOS: `brew install ffmpeg`.".to_string(),
        ));
    }
    let out_path = job_dir.join(output);
    let _ = fs::remove_file(&out_path);
    let args = build_command(spec, output)?;
    let ff = find_ffmpeg()?;

    let mut cmd = Command::new(ff);
    cmd.args(["-hide_banner", "-nostdin", "-y"])
        .args(&args)
        .current_dir(job_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    apply_no_window(&mut cmd);
    let mut child = cmd.spawn()?;

    // Drain stderr lossily so non-UTF-8 bytes never drop the pipe or truncate error output.
    let stderr_tail = Arc::new(Mutex::new(Vec::<String>::new()));
    let stderr_clone = Arc::clone(&stderr_tail);
    let stderr_pipe = child.stderr.take();
    let t_err = thread::spawn(move || {
        if let Some(pipe) = stderr_pipe {
            let mut reader = BufReader::new(pipe);
            let mut buf = Vec::new();
            while reader.read_until(b'\n', &mut buf).unwrap_or(0) > 0 {
                let line = String::from_utf8_lossy(&buf)
                    .trim_end_matches(['\r', '\n'])
                    .to_string();
                buf.clear();
                if let Ok(mut tail) = stderr_clone.lock() {
                    tail.push(line);
                    if tail.len() > 60 {
                        let drop_n = tail.len() - 60;
                        tail.drain(0..drop_n);
                    }
                }
            }
        }
    });

    // Drain stdout progress in a dedicated thread; poll cancel/try_wait in parallel so cancel never blocks.
    let latest_fraction = Arc::new(Mutex::new(0.0_f64));
    let frac_clone = Arc::clone(&latest_fraction);
    let dur = spec.duration;
    let stdout_pipe = child.stdout.take();
    let t_out = thread::spawn(move || {
        if let Some(pipe) = stdout_pipe {
            let mut reader = BufReader::new(pipe);
            let mut buf = Vec::new();
            while reader.read_until(b'\n', &mut buf).unwrap_or(0) > 0 {
                let line = String::from_utf8_lossy(&buf);
                let trimmed = line.trim();
                if let Some(val) = trimmed
                    .strip_prefix("out_time_us=")
                    .or_else(|| trimmed.strip_prefix("out_time_ms="))
                {
                    if let Ok(micros) = val.parse::<f64>() {
                        if dur > 0.0 {
                            let f = (micros / 1_000_000.0 / dur).clamp(0.0, 1.0);
                            if let Ok(mut guard) = frac_clone.lock() {
                                *guard = f;
                            }
                        }
                    }
                }
                buf.clear();
            }
        }
    });

    let mut cancelled = false;
    let mut last_reported = -1.0_f64;
    let status = loop {
        if let Some(flag) = cancel {
            if flag.load(Ordering::Relaxed) {
                cancelled = true;
                let _ = child.kill();
                break child.wait()?;
            }
        }
        if let Some(cb) = progress {
            if let Ok(guard) = latest_fraction.lock() {
                let f = *guard;
                if (f - last_reported).abs() >= 0.01 {
                    cb(f);
                    last_reported = f;
                }
            }
        }
        if let Some(st) = child.try_wait()? {
            break st;
        }
        thread::sleep(Duration::from_millis(50));
    };

    let _ = t_out.join();
    let _ = t_err.join();

    if cancelled || cancel.map(|f| f.load(Ordering::Relaxed)).unwrap_or(false) {
        let _ = fs::remove_file(&out_path);
        return Err(NarraReelError::Cancelled);
    }
    if !status.success() {
        let lines = stderr_tail
            .lock()
            .map(|b| {
                let start = b.len().saturating_sub(30);
                b[start..].join("\n")
            })
            .unwrap_or_default();
        return Err(NarraReelError::FFmpeg(format!(
            "Rendering failed (ffmpeg exit {:?}).\n{lines}",
            status.code()
        )));
    }
    if let Some(cb) = progress {
        cb(1.0);
    }
    Ok(out_path)
}

pub fn render_frame(job_dir: &Path, spec: &RenderSpec, at: f64, output: &str) -> Result<PathBuf> {
    let mut frame_spec = spec.clone();
    frame_spec.duration = at + 0.5;
    frame_spec.audio = None;
    let (bg_args, bg_filter) = bg_input(&frame_spec, frame_spec.duration)?;
    let mut chain = Vec::new();
    let trimmed = bg_filter.trim_start_matches(',');
    if !trimmed.is_empty() {
        chain.push(trimmed.to_string());
    }
    chain.push(subtitles_filter(&frame_spec));
    let mut args = bg_args;
    args.extend([
        "-vf".into(),
        chain.join(","),
        "-ss".into(),
        format!("{at:.3}"),
        "-frames:v".into(),
        "1".into(),
        output.to_string(),
    ]);
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    run_ffmpeg_with_timeout(&refs, None, Some(job_dir), Some(Duration::from_secs(60)))?;
    Ok(job_dir.join(output))
}
