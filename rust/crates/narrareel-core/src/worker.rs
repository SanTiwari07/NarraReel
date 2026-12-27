use crate::analyze::SynthUnit;
use crate::audio::apply_no_window;
use crate::config;
use crate::error::{NarraReelError, Result};
use crate::models::{VoiceInfo, VoiceSelection};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, BufWriter, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

const MAX_PCM_BYTES: usize = 256 * 1024 * 1024;
const MAX_WAV_BYTES: usize = 64 * 1024 * 1024;
const MAX_METADATA_BYTES: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineCapabilities {
    #[serde(default)]
    pub offline: bool,
    #[serde(default)]
    pub native_word_timing: bool,
    #[serde(default)]
    pub native_speed: bool,
    #[serde(default)]
    pub languages: Vec<String>,
    #[serde(default = "default_none")]
    pub energy_control: String,
    #[serde(default)]
    pub cloning: bool,
    #[serde(default = "default_no")]
    pub needs_gpu: String,
}

fn default_none() -> String {
    "none".to_string()
}
fn default_no() -> String {
    "no".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineStatus {
    pub available: bool,
    #[serde(default)]
    pub needs_download: bool,
    #[serde(default)]
    pub download_size_mb: Option<u64>,
    #[serde(default)]
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EngineInfo {
    pub id: String,
    pub display_name: String,
    pub capabilities: EngineCapabilities,
    pub status: EngineStatus,
}

#[derive(Debug, Clone)]
pub struct VoiceMeta {
    pub native_speed: bool,
    pub engine_version: String,
    pub voice_key: String,
    pub energy_control: String,
    pub language: String,
}

#[derive(Debug, Clone)]
pub struct SentenceAudio {
    pub samples: Vec<f32>,
    pub sample_rate: u32,
    pub words: Option<Vec<(String, f64, f64)>>,
    pub native_speed: bool,
    pub engine_version: String,
    pub voice_key: String,
}

// ------------------------------------------------------------------ Persistent Python ML sidecar

enum RoundtripErr {
    App(NarraReelError),
    Transport(NarraReelError),
}

fn map_worker_error(err_type: &str, msg: String) -> NarraReelError {
    match err_type {
        "EngineUnavailable" => NarraReelError::EngineUnavailable(msg),
        "DependencyMissing" => NarraReelError::DependencyMissing(msg, String::new()),
        "ScriptError" | "ValidationError" | "ValueError" | "StorageError" => {
            NarraReelError::Script(msg)
        }
        "FontError" => NarraReelError::Font(msg),
        "VoiceProfileError" => NarraReelError::VoiceProfile(msg),
        "FFmpegError" => NarraReelError::FFmpeg(msg),
        "Forbidden" => NarraReelError::Forbidden(msg),
        "JobCancelled" => NarraReelError::Cancelled,
        _ => NarraReelError::Engine(msg),
    }
}

pub struct MlWorker {
    child: Child,
    stdin: Option<BufWriter<ChildStdin>>,
    stdout: BufReader<ChildStdout>,
    align_available: bool,
}

impl MlWorker {
    fn roundtrip(
        &mut self,
        req: &Value,
        extra_bytes: Option<&[u8]>,
        mut on_progress: Option<&mut dyn FnMut(f64, String)>,
    ) -> std::result::Result<(Value, Vec<u8>), RoundtripErr> {
        let stdin = self.stdin.as_mut().ok_or_else(|| {
            RoundtripErr::Transport(NarraReelError::Engine("ML worker stdin closed.".into()))
        })?;
        let line = serde_json::to_string(req)
            .map_err(|e| RoundtripErr::App(NarraReelError::Json(e)))?;
        stdin
            .write_all(line.as_bytes())
            .and_then(|_| stdin.write_all(b"\n"))
            .and_then(|_| {
                if let Some(payload) = extra_bytes {
                    stdin.write_all(payload)
                } else {
                    Ok(())
                }
            })
            .and_then(|_| stdin.flush())
            .map_err(|e| {
                RoundtripErr::Transport(NarraReelError::Engine(format!(
                    "ML worker write failed: {e}"
                )))
            })?;

        loop {
            let mut resp_line = String::new();
            let n = self.stdout.read_line(&mut resp_line).map_err(|e| {
                RoundtripErr::Transport(NarraReelError::Engine(format!(
                    "ML worker read failed: {e}"
                )))
            })?;
            if n == 0 {
                return Err(RoundtripErr::Transport(NarraReelError::Engine(
                    "ML worker exited unexpectedly.".to_string(),
                )));
            }
            let header: Value = serde_json::from_str(resp_line.trim()).map_err(|e| {
                RoundtripErr::Transport(NarraReelError::Engine(format!(
                    "ML worker sent invalid header ({e}): {resp_line}"
                )))
            })?;

            // Intermediate progress frame for long-running ops (prepare/install/storage_set).
            if header
                .get("progress")
                .and_then(|v| v.as_bool())
                .unwrap_or(false)
            {
                let frac = header
                    .get("fraction")
                    .and_then(|v| v.as_f64())
                    .unwrap_or(0.0);
                let msg = header
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if let Some(cb) = on_progress.as_deref_mut() {
                    cb(frac, msg);
                }
                continue;
            }

            let pcm_bytes_u64 = header
                .get("pcm_bytes")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            if pcm_bytes_u64 > MAX_PCM_BYTES as u64 {
                return Err(RoundtripErr::Transport(NarraReelError::Engine(format!(
                    "ML worker binary frame too large ({pcm_bytes_u64} bytes)."
                ))));
            }
            let pcm_bytes = pcm_bytes_u64 as usize;
            let mut pcm = vec![0u8; pcm_bytes];
            if pcm_bytes > 0 {
                self.stdout.read_exact(&mut pcm).map_err(|e| {
                    RoundtripErr::Transport(NarraReelError::Engine(format!(
                        "ML worker binary frame truncated: {e}"
                    )))
                })?;
            }
            if !header.get("ok").and_then(|v| v.as_bool()).unwrap_or(false) {
                let msg = header
                    .get("error")
                    .and_then(|v| v.as_str())
                    .unwrap_or("ML worker returned an error.")
                    .to_string();
                let err_type = header
                    .get("error_type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("EngineError");
                return Err(RoundtripErr::App(map_worker_error(err_type, msg)));
            }
            return Ok((header, pcm));
        }
    }

    pub fn align_available(&self) -> bool {
        self.align_available
    }

    fn engines(&mut self, exclude: &[&str]) -> std::result::Result<Vec<EngineInfo>, RoundtripErr> {
        let (header, _) = self.roundtrip(&json!({"op": "engines", "exclude": exclude}), None, None)?;
        let val = header.get("engines").cloned().unwrap_or_else(|| json!([]));
        serde_json::from_value(val).map_err(|e| RoundtripErr::App(NarraReelError::Json(e)))
    }

    fn voices(
        &mut self,
        engine: Option<&str>,
        language: Option<&str>,
        exclude: &[&str],
    ) -> std::result::Result<Vec<VoiceInfo>, RoundtripErr> {
        let (header, _) = self.roundtrip(
            &json!({"op": "voices", "engine": engine, "language": language, "exclude": exclude}),
            None,
            None,
        )?;
        let val = header.get("voices").cloned().unwrap_or_else(|| json!([]));
        serde_json::from_value(val).map_err(|e| RoundtripErr::App(NarraReelError::Json(e)))
    }

    fn voice_meta(
        &mut self,
        voice: &VoiceSelection,
    ) -> std::result::Result<VoiceMeta, RoundtripErr> {
        let (header, _) = self.roundtrip(&json!({"op": "voice_meta", "voice": voice}), None, None)?;
        Ok(VoiceMeta {
            native_speed: header
                .get("native_speed")
                .and_then(|v| v.as_bool())
                .unwrap_or(false),
            engine_version: header
                .get("engine_version")
                .and_then(|v| v.as_str())
                .unwrap_or("1")
                .to_string(),
            voice_key: header
                .get("voice_key")
                .and_then(|v| v.as_str())
                .unwrap_or(&voice.voice_id)
                .to_string(),
            energy_control: header
                .get("energy_control")
                .and_then(|v| v.as_str())
                .unwrap_or("none")
                .to_string(),
            language: header
                .get("language")
                .and_then(|v| v.as_str())
                .unwrap_or("en")
                .to_string(),
        })
    }

    fn synthesize(
        &mut self,
        unit: &SynthUnit,
        voice: &VoiceSelection,
        beat_idx: usize,
    ) -> std::result::Result<SentenceAudio, RoundtripErr> {
        let (header, pcm) = self.roundtrip(
            &json!({
                "op": "synthesize",
                "voice": voice,
                "text": unit.text,
                "mood": unit.mood,
                "tts_text": unit.tts_text,
                "sentence_idx": unit.sentence_idx,
                "beat_idx": beat_idx,
            }),
            None,
            None,
        )?;
        let sample_rate = header
            .get("sample_rate")
            .and_then(|v| v.as_u64())
            .unwrap_or(24_000) as u32;
        let native_speed = header
            .get("native_speed")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let engine_version = header
            .get("engine_version")
            .and_then(|v| v.as_str())
            .unwrap_or("1")
            .to_string();
        let voice_key = header
            .get("voice_key")
            .and_then(|v| v.as_str())
            .unwrap_or(&voice.voice_id)
            .to_string();
        let words = header.get("words").and_then(|v| v.as_array()).map(|arr| {
            arr.iter()
                .filter_map(|item| {
                    let a = item.as_array()?;
                    Some((
                        a.first()?.as_str()?.to_string(),
                        a.get(1)?.as_f64()?,
                        a.get(2)?.as_f64()?,
                    ))
                })
                .collect::<Vec<_>>()
        });
        let samples = crate::audio::le_bytes_to_samples(&pcm);
        Ok(SentenceAudio {
            samples,
            sample_rate,
            words,
            native_speed,
            engine_version,
            voice_key,
        })
    }

    fn align(
        &mut self,
        samples: &[f32],
        sample_rate: u32,
        language: Option<&str>,
    ) -> std::result::Result<Vec<(String, f64, f64)>, RoundtripErr> {
        let mut pcm = Vec::with_capacity(samples.len() * 4);
        for &s in samples {
            pcm.extend_from_slice(&s.to_le_bytes());
        }
        let (header, _) = self.roundtrip(
            &json!({
                "op": "align",
                "pcm_bytes": pcm.len(),
                "sample_rate": sample_rate,
                "language": language,
            }),
            Some(&pcm),
            None,
        )?;
        let words = header
            .get("words")
            .and_then(|v| v.as_array())
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let a = item.as_array()?;
                        Some((
                            a.first()?.as_str()?.to_string(),
                            a.get(1)?.as_f64()?,
                            a.get(2)?.as_f64()?,
                        ))
                    })
                    .collect()
            })
            .unwrap_or_default();
        Ok(words)
    }

}
