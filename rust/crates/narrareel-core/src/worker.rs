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

// ------------------------------------------------------------------ Native HTTP Ollama client

struct ParsedHttpUrl {
    host: String,
    port: u16,
    base_path: String,
}

fn parse_plain_http(raw: &str) -> Option<ParsedHttpUrl> {
    let rest = raw.strip_prefix("http://")?;
    if rest.contains('@') || rest.contains('?') || rest.contains('#') {
        return None;
    }
    let (authority, base_path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].trim_end_matches('/').to_string()),
        None => (rest, String::new()),
    };
    let (host, port) = if let Some(bracketed) = authority.strip_prefix('[') {
        let end = bracketed.find(']')?;
        let h = &bracketed[..end];
        let after = &bracketed[end + 1..];
        let p = if after.is_empty() {
            80
        } else {
            let port_str = after.strip_prefix(':')?;
            port_str.parse::<u16>().ok()?
        };
        (h.to_string(), p)
    } else if let Some((h, p_str)) = authority.rsplit_once(':') {
        (h.to_string(), p_str.parse::<u16>().ok()?)
    } else {
        (authority.to_string(), 80)
    };
    if host.is_empty() {
        return None;
    }
    Some(ParsedHttpUrl {
        host,
        port,
        base_path,
    })
}

fn format_host_port(host: &str, port: u16) -> String {
    if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    }
}

fn is_local_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

fn ollama_language(model: &str) -> String {
    let tag = model.rsplit(':').next().unwrap_or("");
    let tag = tag.strip_prefix("40m-").unwrap_or(tag);
    if tag == "multilingual" {
        return "multi".to_string();
    }
    if matches!(tag, "de" | "es" | "fr" | "pt") {
        tag.to_string()
    } else {
        "en".to_string()
    }
}

fn http_request(
    base_url: &str,
    path: &str,
    body: Option<&Value>,
    speech: bool,
) -> Result<(u16, Vec<u8>)> {
    let parsed = parse_plain_http(base_url).ok_or_else(|| {
        NarraReelError::EngineUnavailable(
            "Set NARRAREEL_OLLAMA_HOST to an HTTP base URL without credentials, e.g. http://localhost:11434.".to_string(),
        )
    })?;
    let host_port = format_host_port(&parsed.host, parsed.port);
    let addrs: Vec<_> = host_port
        .to_socket_addrs()
        .map_err(|e| {
            NarraReelError::EngineUnavailable(format!(
                "Could not resolve speech server {base_url}: {e}"
            ))
        })?
        .collect();
    if addrs.is_empty() {
        return Err(NarraReelError::EngineUnavailable(format!(
            "Could not resolve {base_url}."
        )));
    }
    let connect_timeout = if is_local_host(&parsed.host) {
        Duration::from_millis(250)
    } else {
        Duration::from_secs(3)
    };
    let mut connected = None;
    for addr in addrs {
        if let Ok(s) = TcpStream::connect_timeout(&addr, connect_timeout) {
            connected = Some(s);
            break;
        }
    }
    let mut stream = connected.ok_or_else(|| {
        NarraReelError::EngineUnavailable(format!(
            "Could not reach the speech server at {base_url}. Check NARRAREEL_OLLAMA_HOST."
        ))
    })?;
    let io_timeout = if speech {
        Duration::from_secs(120)
    } else {
        Duration::from_secs(3)
    };
    let _ = stream.set_read_timeout(Some(io_timeout));
    let _ = stream.set_write_timeout(Some(io_timeout));

    let payload = body
        .map(|v| serde_json::to_vec(v).unwrap_or_default())
        .unwrap_or_default();
    let method = if body.is_some() { "POST" } else { "GET" };
    let full_path = format!("{}{}", parsed.base_path, path);
    let mut req = format!(
        "{method} {full_path} HTTP/1.1\r\nHost: {host_port}\r\nConnection: close\r\n"
    );
    if body.is_some() {
        req.push_str(&format!(
            "Content-Type: application/json\r\nContent-Length: {}\r\n",
            payload.len()
        ));
    }
    req.push_str("\r\n");
    stream.write_all(req.as_bytes()).map_err(|e| {
        NarraReelError::EngineUnavailable(format!("Speech server write failed: {e}"))
    })?;
    if !payload.is_empty() {
        stream.write_all(&payload).map_err(|e| {
            NarraReelError::EngineUnavailable(format!("Speech server body write failed: {e}"))
        })?;
    }

    let limit = if speech {
        MAX_WAV_BYTES
    } else {
        MAX_METADATA_BYTES
    };
    let wire_cap = limit + (limit / 8).max(262_144);
    let mut raw = Vec::new();
    stream
        .take((wire_cap + 1) as u64)
        .read_to_end(&mut raw)
        .map_err(|e| NarraReelError::Engine(format!("Speech server read failed: {e}")))?;

    let header_end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| NarraReelError::Engine("Invalid HTTP response from speech server.".into()))?;
    let header_str = String::from_utf8_lossy(&raw[..header_end]);
    let status_line = header_str.lines().next().unwrap_or("");
    let status = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| NarraReelError::Engine("Malformed HTTP status from speech server.".into()))?;

    let mut is_chunked = false;
    let mut content_length: Option<usize> = None;
    for line in header_str.lines().skip(1) {
        if let Some((k, v)) = line.split_once(':') {
            let kl = k.trim().to_ascii_lowercase();
            let vl = v.trim();
            if kl == "transfer-encoding" && vl.to_ascii_lowercase().contains("chunked") {
                is_chunked = true;
            } else if kl == "content-length" {
                content_length = vl.parse::<usize>().ok();
            }
        }
    }

    let body_slice = &raw[header_end + 4..];
    let decoded = if is_chunked {
        decode_chunked(body_slice, limit)?
    } else {
        if body_slice.len() > limit {
            return Err(NarraReelError::Engine(
                "The speech server response is too large.".to_string(),
            ));
        }
        if let Some(expected) = content_length {
            if body_slice.len() != expected {
                return Err(NarraReelError::Engine(
                    "The speech server closed the connection early. Try again.".to_string(),
                ));
            }
        }
        body_slice.to_vec()
    };
    Ok((status, decoded))
}

fn decode_chunked(data: &[u8], limit: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut saw_terminator = false;
    while i < data.len() {
        let Some(rel) = data[i..].windows(2).position(|w| w == b"\r\n") else {
            return Err(NarraReelError::Engine(
                "The speech server closed the connection early.".into(),
            ));
        };
        let line = std::str::from_utf8(&data[i..i + rel]).unwrap_or("").trim();
        let hex = line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(hex, 16)
            .map_err(|_| NarraReelError::Engine("Invalid chunked transfer encoding.".into()))?;
        i += rel + 2;
        if size == 0 {
            saw_terminator = true;
            break;
        }
        if out.len().saturating_add(size) > limit {
            return Err(NarraReelError::Engine(
                "The speech server response is too large.".into(),
            ));
        }
        if i + size + 2 > data.len() || &data[i + size..i + size + 2] != b"\r\n" {
            return Err(NarraReelError::Engine(
                "The speech server closed the connection early.".into(),
            ));
        }
        out.extend_from_slice(&data[i..i + size]);
        i += size + 2;
    }
    if !saw_terminator {
        return Err(NarraReelError::Engine(
            "The speech server closed the connection early.".into(),
        ));
    }
    Ok(out)
}

/// Decode 16-bit PCM WAV including Ollama's streaming WAV (chunk length set to 0xFFFFFFFF).
pub fn decode_pcm16_wav(data: &[u8]) -> Result<(Vec<f32>, u32)> {
    if data.len() < 44 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return Err(NarraReelError::Engine(
            "The speech server returned invalid or incomplete audio.".into(),
        ));
    }
    let mut i = 12usize;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits_per_sample = 0u16;
    let mut pcm_bytes: Option<&[u8]> = None;

    while i + 8 <= data.len() {
        let id = &data[i..i + 4];
        let size = u32::from_le_bytes([data[i + 4], data[i + 5], data[i + 6], data[i + 7]]);
        i += 8;
        if id == b"fmt " && i + 16 <= data.len() {
            let audio_fmt = u16::from_le_bytes([data[i], data[i + 1]]);
            if audio_fmt != 1 {
                return Err(NarraReelError::Engine(
                    "Use a model that returns 16-bit PCM WAV.".into(),
                ));
            }
            channels = u16::from_le_bytes([data[i + 2], data[i + 3]]);
            sample_rate =
                u32::from_le_bytes([data[i + 4], data[i + 5], data[i + 6], data[i + 7]]);
            bits_per_sample = u16::from_le_bytes([data[i + 14], data[i + 15]]);
        } else if id == b"data" {
            let end = if size == u32::MAX {
                data.len()
            } else {
                let expected_end = i.saturating_add(size as usize);
                if expected_end > data.len() {
                    return Err(NarraReelError::Engine(
                        "The speech server returned truncated audio.".into(),
                    ));
                }
                expected_end
            };
            pcm_bytes = Some(&data[i..end]);
            break;
        }
        let step = if size == u32::MAX {
            data.len().saturating_sub(i)
        } else {
            let padded = (size as usize).saturating_add(size as usize % 2);
            if i.saturating_add(padded) > data.len() {
                return Err(NarraReelError::Engine(
                    "The speech server returned truncated audio.".into(),
                ));
            }
            padded
        };
        i = i.saturating_add(step);
    }

    let Some(raw) = pcm_bytes else {
        return Err(NarraReelError::Engine(
            "WAV response contained no audio data.".into(),
        ));
    };
    if bits_per_sample != 16
        || !matches!(channels, 1 | 2)
        || !(8_000..=192_000).contains(&sample_rate)
    {
        return Err(NarraReelError::Engine(
            "The speech server returned invalid or incomplete audio.".into(),
        ));
    }
    let ch = channels as usize;
    let frame_bytes = ch * 2;
    if raw.len() < frame_bytes || raw.len() % frame_bytes != 0 {
        return Err(NarraReelError::Engine(
            "The speech server returned invalid or incomplete audio.".into(),
        ));
    }
    let mut out = Vec::with_capacity(raw.len() / frame_bytes);
    for frame in raw.chunks_exact(frame_bytes) {
        if ch == 1 {
            let s = i16::from_le_bytes([frame[0], frame[1]]) as f32 / 32768.0;
            out.push(s);
        } else {
            let l = i16::from_le_bytes([frame[0], frame[1]]) as f32 / 32768.0;
            let r = i16::from_le_bytes([frame[2], frame[3]]) as f32 / 32768.0;
            out.push(0.5 * (l + r));
        }
    }
    Ok((out, sample_rate))
}

pub fn ollama_voice_meta_native(voice: &VoiceSelection) -> Result<VoiceMeta> {
    let settings = config::load_settings();
    if settings.ollama_model.trim().is_empty() {
        return Err(NarraReelError::EngineUnavailable(
            "Set NARRAREEL_OLLAMA_MODEL to a speech model such as phonon.".into(),
        ));
    }
    let voice_name = if voice.voice_id == "default" {
        settings.ollama_voice.clone()
    } else {
        voice.voice_id.clone()
    };
    let voice_key = serde_json::to_string(&[
        &settings.ollama_host,
        &settings.ollama_model,
        &voice_name,
    ])
    .unwrap_or_default();
    Ok(VoiceMeta {
        native_speed: false,
        engine_version: "1".to_string(),
        voice_key,
        energy_control: "none".to_string(),
        language: ollama_language(&settings.ollama_model),
    })
}

pub fn ollama_synthesize_native(text: &str, voice: &VoiceSelection) -> Result<SentenceAudio> {
    if text.trim().is_empty() || text.chars().count() > 4096 {
        return Err(NarraReelError::Engine(
            "Ollama needs 1 to 4,096 characters per request. Split long sentences.".into(),
        ));
    }
    let settings = config::load_settings();
    if settings.ollama_model.trim().is_empty() {
        return Err(NarraReelError::EngineUnavailable(
            "Set NARRAREEL_OLLAMA_MODEL to a speech model such as phonon.".into(),
        ));
    }
    let host = &settings.ollama_host;
    let voice_name = if voice.voice_id == "default" {
        settings.ollama_voice.clone()
    } else {
        voice.voice_id.clone()
    };
    let path = if host.ends_with("/v1") {
        "/audio/speech"
    } else {
        "/v1/audio/speech"
    };
    let (status, data) = http_request(
        host,
        path,
        Some(&json!({
            "model": settings.ollama_model,
            "voice": voice_name,
            "input": text,
            "response_format": "wav"
        })),
        true,
    )?;
    if status != 200 {
        if status == 404 && !host.ends_with("/v1") {
            return Err(NarraReelError::EngineUnavailable(format!(
                "Ollama speech was not found. Update Ollama and run `ollama pull {}`.",
                settings.ollama_model
            )));
        }
        return Err(NarraReelError::Engine(format!(
            "Speech failed (HTTP {status}). Check the model, platform support and voice with `narrareel voices --engine ollama`."
        )));
    }
    let (samples, sample_rate) = decode_pcm16_wav(&data)?;
    let voice_key =
        serde_json::to_string(&[host, &settings.ollama_model, &voice_name]).unwrap_or_default();
    Ok(SentenceAudio {
        samples,
        sample_rate,
        words: None,
        native_speed: false,
        engine_version: "1".to_string(),
        voice_key,
    })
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
