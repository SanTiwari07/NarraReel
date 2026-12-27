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
    pub fn spawn() -> Result<Self> {
        let python = config::find_python().ok_or_else(|| {
            NarraReelError::DependencyMissing(
                "Python ML runtime".to_string(),
                "Set NARRAREEL_PYTHON or create ./venv with NarraReel ML dependencies.".to_string(),
            )
        })?;
        let root = config::repo_root();
        let mut cmd = Command::new(&python);
        cmd.args(["-B", "-u", "-m", "narrareel.engines.ml_worker"])
            .env("PYTHONUTF8", "1")
            .env("PYTHONPATH", &root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        apply_no_window(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| {
            NarraReelError::EngineUnavailable(format!(
                "Could not start ML worker ({}): {e}",
                python.display()
            ))
        })?;
        let stdin = BufWriter::new(child.stdin.take().ok_or_else(|| {
            NarraReelError::EngineUnavailable("ML worker stdin unavailable.".into())
        })?);
        let stdout = BufReader::new(child.stdout.take().ok_or_else(|| {
            NarraReelError::EngineUnavailable("ML worker stdout unavailable.".into())
        })?);
        let mut worker = Self {
            child,
            stdin: Some(stdin),
            stdout,
            align_available: false,
        };
        let (header, _) = worker
            .roundtrip(&json!({"op": "ping"}), None, None)
            .map_err(|e| match e {
                RoundtripErr::App(err) | RoundtripErr::Transport(err) => err,
            })?;
        worker.align_available = header
            .get("align_available")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        Ok(worker)
    }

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

    /// Gracefully stop Python so `personal.shutdown()` releases any Qwen subprocess GPU VRAM.
    pub fn shutdown_graceful(&mut self) {
        if let Some(mut stdin) = self.stdin.take() {
            let _ = stdin.write_all(b"{\"op\":\"shutdown\"}\n");
            let _ = stdin.flush();
            drop(stdin);
        }
        let deadline = Instant::now() + Duration::from_millis(1500);
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => return,
                Ok(None) if Instant::now() < deadline => {
                    thread::sleep(Duration::from_millis(25));
                }
                _ => {
                    let _ = self.child.kill();
                    let _ = self.child.wait();
                    return;
                }
            }
        }
    }
}

impl Drop for MlWorker {
    fn drop(&mut self) {
        self.shutdown_graceful();
    }
}

/// Thread-safe facade owning a lazy, warm `MlWorker` plus native HTTP Ollama dispatch.
#[derive(Default)]
pub struct SpeechBackend {
    worker: Mutex<Option<MlWorker>>,
    align_cached: Mutex<Option<bool>>,
}

impl SpeechBackend {
    pub fn new() -> Self {
        Self::default()
    }

    fn is_native_ollama(voice: &VoiceSelection) -> bool {
        voice.engine == "ollama" && config::load_settings().ollama_host.starts_with("http://")
    }

    fn with_worker<T>(
        &self,
        f: impl FnOnce(&mut MlWorker) -> std::result::Result<T, RoundtripErr>,
    ) -> Result<T> {
        let mut guard = self
            .worker
            .lock()
            .map_err(|_| NarraReelError::Engine("ML worker lock poisoned.".into()))?;
        if guard.is_none() {
            let w = MlWorker::spawn()?;
            if let Ok(mut cached) = self.align_cached.lock() {
                *cached = Some(w.align_available());
            }
            *guard = Some(w);
        }
        match f(guard.as_mut().unwrap()) {
            Ok(val) => Ok(val),
            Err(RoundtripErr::App(err)) => Err(err),
            Err(RoundtripErr::Transport(err)) => {
                *guard = None;
                Err(err)
            }
        }
    }

    /// Check faster-whisper availability. When `allow_spawn == false` (e.g. unauthenticated
    /// `/api/health`), returns the cached value without spawning a Python worker.
    pub fn align_available(&self, allow_spawn: bool) -> bool {
        if let Ok(guard) = self.align_cached.lock() {
            if let Some(flag) = *guard {
                return flag;
            }
        }
        if !allow_spawn {
            return false;
        }
        if config::find_python().is_none() {
            return false;
        }
        self.with_worker(|w| Ok(w.align_available())).unwrap_or_default()
    }

    pub fn engines(&self, exclude: &[&str]) -> Result<Vec<EngineInfo>> {
        self.with_worker(|w| w.engines(exclude))
    }

    pub fn voices(
        &self,
        engine: Option<&str>,
        language: Option<&str>,
        exclude: &[&str],
    ) -> Result<Vec<VoiceInfo>> {
        self.with_worker(|w| w.voices(engine, language, exclude))
    }

    pub fn voice_meta(&self, voice: &VoiceSelection) -> Result<VoiceMeta> {
        if Self::is_native_ollama(voice) {
            return ollama_voice_meta_native(voice);
        }
        self.with_worker(|w| w.voice_meta(voice))
    }

    pub fn synthesize(
        &self,
        unit: &SynthUnit,
        voice: &VoiceSelection,
        beat_idx: usize,
    ) -> Result<SentenceAudio> {
        if Self::is_native_ollama(voice) {
            return ollama_synthesize_native(&unit.text, voice);
        }
        self.with_worker(|w| w.synthesize(unit, voice, beat_idx))
    }

    pub fn align(
        &self,
        samples: &[f32],
        sample_rate: u32,
        language: Option<&str>,
    ) -> Result<Vec<(String, f64, f64)>> {
        self.with_worker(|w| w.align(samples, sample_rate, language))
    }

    /// Execute a JSON RPC op on the ML sidecar (returning `data` JSON + optional binary payload).
    pub fn call_op(
        &self,
        req: Value,
        bin_payload: Option<&[u8]>,
    ) -> Result<(Value, Vec<u8>)> {
        self.with_worker(|w| w.roundtrip(&req, bin_payload, None))
    }

    /// Execute a long-running JSON RPC op with live progress callback.
    pub fn call_op_progress(
        &self,
        req: Value,
        mut on_progress: impl FnMut(f64, String),
    ) -> Result<Value> {
        let (header, _) = self.with_worker(|w| w.roundtrip(&req, None, Some(&mut on_progress)))?;
        Ok(header.get("data").cloned().unwrap_or(Value::Null))
    }

    pub fn shutdown(&self) {
        if let Ok(mut guard) = self.worker.lock() {
            if let Some(mut w) = guard.take() {
                w.shutdown_graceful();
            }
        }
    }

    /// Shut down the worker while holding its mutex, then run `f` before any caller can respawn it.
    pub fn shutdown_and_run<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        let mut guard = self
            .worker
            .lock()
            .map_err(|_| NarraReelError::Engine("ML worker lock poisoned.".into()))?;
        if let Some(mut w) = guard.take() {
            w.shutdown_graceful();
        }
        f()
    }
}
