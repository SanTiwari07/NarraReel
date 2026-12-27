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
