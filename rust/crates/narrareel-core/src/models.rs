use crate::error::{NarraReelError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Token {
    pub text: String,
    pub norm: String,
    pub start_char: usize,
    pub end_char: usize,
    pub sentence_idx: usize,
    #[serde(default)]
    pub emphasis: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Sentence {
    pub idx: usize,
    pub text: String,
    pub paragraph_idx: usize,
    pub token_start: usize,
    pub token_end: usize,
    #[serde(default)]
    pub ends_paragraph: bool,
    #[serde(default)]
    pub mood: Option<String>,
    #[serde(default)]
    pub pause_after: Option<f64>,
    #[serde(default)]
    pub tts_text: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ScriptWarning {
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub sentence_idx: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ScriptAnalysis {
    pub text: String,
    pub language_hint: String,
    pub tokens: Vec<Token>,
    pub sentences: Vec<Sentence>,
    pub word_count: usize,
    pub char_count: usize,
    pub paragraph_count: usize,
    #[serde(default)]
    pub warnings: Vec<ScriptWarning>,
    #[serde(default)]
    pub director_tags: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceInfo {
    pub engine: String,
    pub id: String,
    pub name: String,
    pub language: String,
    #[serde(default = "default_unknown")]
    pub gender: String,
    #[serde(default)]
    pub accent: Option<String>,
    #[serde(default)]
    pub offline: bool,
    #[serde(default)]
    pub custom: bool,
    #[serde(default)]
    pub sample_url: Option<String>,
}

fn default_unknown() -> String {
    "unknown".to_string()
}

impl VoiceInfo {
    pub fn voice_ref(&self) -> String {
        format!("{}:{}", self.engine, self.id)
    }
}

fn default_one() -> f64 {
    1.0
}
fn default_half() -> f64 {
    0.5
}
fn default_style() -> String {
    "default".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceSelection {
    pub engine: String,
    pub voice_id: String,
    #[serde(default = "default_one")]
    pub speed: f64,
    #[serde(default = "default_half")]
    pub energy: f64,
    #[serde(default = "default_style")]
    pub style: String,
    #[serde(default)]
    pub expressive: bool,
    #[serde(default)]
    pub emotion_ref: Option<String>,
    #[serde(default = "default_half")]
    pub emotion_strength: f64,
}

impl Default for VoiceSelection {
    fn default() -> Self {
        Self {
            engine: "edge".to_string(),
            voice_id: "en-US-AvaNeural".to_string(),
            speed: 1.0,
            energy: 0.5,
            style: "default".to_string(),
            expressive: false,
            emotion_ref: None,
            emotion_strength: 0.5,
        }
    }
}

impl VoiceSelection {
    pub fn parse(
        voice_ref: &str,
        speed: f64,
        energy: f64,
        style: &str,
        expressive: bool,
        emotion_ref: Option<String>,
        emotion_strength: f64,
    ) -> Result<Self> {
        let Some((engine, voice_id)) = voice_ref.split_once(':') else {
            return Err(NarraReelError::Script(format!(
                "Voice '{voice_ref}' must look like <engine>:<voice>, e.g. edge:en-US-JennyNeural."
            )));
        };
        if engine.is_empty() || voice_id.is_empty() {
            return Err(NarraReelError::Script(format!(
                "Voice '{voice_ref}' must look like <engine>:<voice>."
            )));
        }
        if !(0.5..=2.0).contains(&speed) {
            return Err(NarraReelError::Script(
                "Speed must be between 0.5 and 2.0.".to_string(),
            ));
        }
        if !(0.0..=1.0).contains(&energy) {
            return Err(NarraReelError::Script(
                "Energy must be between 0.0 and 1.0.".to_string(),
            ));
        }
        if !(0.0..=1.0).contains(&emotion_strength) {
            return Err(NarraReelError::Script(
                "Emotion strength must be between 0.0 and 1.0.".to_string(),
            ));
        }
        if style != "default" && style != "turbo" {
            return Err(NarraReelError::Script(
                "--voice-style must be default or turbo.".to_string(),
            ));
        }
        let cleaned_ref = emotion_ref.and_then(|s| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        });
        Ok(Self {
            engine: engine.to_string(),
            voice_id: voice_id.to_string(),
            speed,
            energy,
            style: style.to_string(),
            expressive,
            emotion_ref: cleaned_ref,
            emotion_strength,
        })
    }

    pub fn validate(&mut self) -> Result<()> {
        if self.engine.trim().is_empty() || self.voice_id.trim().is_empty() {
            return Err(NarraReelError::Script(
                "Voice must specify both engine and voice_id.".to_string(),
            ));
        }
        if !(0.5..=2.0).contains(&self.speed) {
            return Err(NarraReelError::Script(
                "Voice speed must be between 0.5 and 2.0.".to_string(),
            ));
        }
        if !(0.0..=1.0).contains(&self.energy) {
            return Err(NarraReelError::Script(
                "Voice energy must be between 0.0 and 1.0.".to_string(),
            ));
        }
        if !(0.0..=1.0).contains(&self.emotion_strength) {
            return Err(NarraReelError::Script(
                "Emotion strength must be between 0.0 and 1.0.".to_string(),
            ));
        }
        if self.style != "default" && self.style != "turbo" {
            return Err(NarraReelError::Script(
                "Voice style must be 'default' or 'turbo'.".to_string(),
            ));
        }
        self.emotion_ref = self.emotion_ref.take().and_then(|s| {
            let t = s.trim();
            if t.is_empty() {
                None
            } else {
                Some(t.to_string())
            }
        });
        Ok(())
    }

    pub fn voice_ref(&self) -> String {
        format!("{}:{}", self.engine, self.voice_id)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DurationEstimate {
    pub speech_seconds: f64,
    pub pause_seconds: f64,
    pub total_seconds: f64,
    pub words_per_minute: f64,
    pub basis: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DurationOption {
    pub kind: String,
    pub speed: Option<f64>,
    pub pause_scale: Option<f64>,
    pub words_delta: Option<i64>,
    pub resulting_seconds: f64,
    pub quality: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DurationPlan {
    pub estimate_1x: DurationEstimate,
    pub target_seconds: Option<f64>,
    pub options: Vec<DurationOption>,
    pub recommended: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WordTiming {
    pub token_idx: usize,
    pub text: String,
    pub start: f64,
    pub end: f64,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SynthesisResult {
    pub audio_wav: PathBuf,
    pub audio_mp3: Option<PathBuf>,
    pub duration: f64,
    pub sample_rate: u32,
    pub words: Vec<WordTiming>,
    pub sentence_spans: Vec<(f64, f64)>,
    pub target_seconds: Option<f64>,
    pub target_met: Option<bool>,
    pub note: Option<String>,
    pub speed: f64,
    pub pause_scale: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DurationConfig {
    #[serde(default)]
    pub target_seconds: Option<f64>,
    #[serde(default)]
    pub option: Option<String>,
    #[serde(default)]
    pub speed: Option<f64>,
    #[serde(default)]
    pub pause_scale: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CaptionsConfig {
    #[serde(default = "default_preset")]
    pub preset: String,
    #[serde(default)]
    pub overrides: HashMap<String, serde_json::Value>,
    #[serde(default)]
    pub font: Option<String>,
    #[serde(default)]
    pub keep_emoji: bool,
}

fn default_preset() -> String {
    "bold-pop".to_string()
}

impl Default for CaptionsConfig {
    fn default() -> Self {
        Self {
            preset: default_preset(),
            overrides: HashMap::new(),
            font: None,
            keep_emoji: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackgroundConfig {
    #[serde(rename = "type", default = "default_solid")]
    pub kind: String,
    #[serde(default = "default_bg_color")]
    pub color: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub blur: f64,
    #[serde(default)]
    pub darken: f64,
}

fn default_solid() -> String {
    "solid".to_string()
}
fn default_bg_color() -> String {
    "#101010".to_string()
}

impl Default for BackgroundConfig {
    fn default() -> Self {
        Self {
            kind: default_solid(),
            color: default_bg_color(),
            path: None,
            blur: 0.0,
            darken: 0.0,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportConfig {
    #[serde(default = "default_mp4")]
    pub video: String,
    #[serde(default)]
    pub fps: Option<u32>,
    #[serde(default)]
    pub loudness_lufs: Option<f64>,
    #[serde(default = "default_balanced")]
    pub quality: String,
}

fn default_mp4() -> String {
    "mp4".to_string()
}
fn default_balanced() -> String {
    "balanced".to_string()
}

impl Default for ExportConfig {
    fn default() -> Self {
        Self {
            video: default_mp4(),
            fps: None,
            loudness_lufs: None,
            quality: default_balanced(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProgressEvent {
    pub stage: String,
    pub fraction: f64,
    #[serde(default)]
    pub message: String,
    #[serde(default)]
    pub detail: HashMap<String, serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectConfig {
    #[serde(default = "default_version")]
    pub narrareel_version: String,
    pub script: String,
    #[serde(default)]
    pub duration: DurationConfig,
    #[serde(default)]
    pub voice: VoiceSelection,
    #[serde(default = "default_format")]
    pub format: String,
    #[serde(default)]
    pub captions: CaptionsConfig,
    #[serde(default)]
    pub background: BackgroundConfig,
    #[serde(default)]
    pub export: ExportConfig,
}

fn default_version() -> String {
    crate::VERSION.to_string()
}
fn default_format() -> String {
    "reels".to_string()
}

impl ProjectConfig {
    /// Enforce Pydantic-equivalent bounds and auto-promote transparent `mp4` -> `webm`.
    pub fn normalize_and_validate(&mut self) -> Result<()> {
        self.voice.validate()?;
        if let Some(t) = self.duration.target_seconds {
            if !t.is_finite() || t <= 0.0 {
                return Err(NarraReelError::Script(
                    "Target duration must be greater than zero.".to_string(),
                ));
            }
        }
        if let Some(sp) = self.duration.speed {
            if !(0.5..=2.0).contains(&sp) {
                return Err(NarraReelError::Script(
                    "Duration speed must be between 0.5 and 2.0.".to_string(),
                ));
            }
        }
        if let Some(ref opt) = self.duration.option {
            if !matches!(opt.as_str(), "edit_script" | "adjust_delivery" | "speed_only") {
                return Err(NarraReelError::Script(format!(
                    "Invalid duration option '{opt}'. Use edit_script, adjust_delivery or speed_only."
                )));
            }
        }
        if let Some(sc) = self.duration.pause_scale {
            if !sc.is_finite() || sc <= 0.0 {
                return Err(NarraReelError::Script(
                    "Pause scale must be greater than zero.".to_string(),
                ));
            }
        }
        if !matches!(
            self.background.kind.as_str(),
            "solid" | "transparent" | "image" | "video"
        ) {
            return Err(NarraReelError::Script(format!(
                "Invalid background type '{}'.",
                self.background.kind
            )));
        }
        if self.background.kind == "solid" {
            crate::captions::parse_hex(&self.background.color)?;
        }
        if !(0.0..=60.0).contains(&self.background.blur) {
            return Err(NarraReelError::Script(
                "Background blur must be between 0 and 60.".to_string(),
            ));
        }
        if !(0.0..=1.0).contains(&self.background.darken) {
            return Err(NarraReelError::Script(
                "Background darken must be between 0 and 1.".to_string(),
            ));
        }
        if !matches!(self.export.video.as_str(), "mp4" | "webm" | "mov") {
            return Err(NarraReelError::Script(format!(
                "Invalid export container '{}'. Use mp4, webm or mov.",
                self.export.video
            )));
        }
        if !matches!(self.export.quality.as_str(), "fast" | "balanced" | "high") {
            return Err(NarraReelError::Script(format!(
                "Invalid export quality '{}'. Use fast, balanced or high.",
                self.export.quality
            )));
        }
        if let Some(fps) = self.export.fps {
            if !(10..=60).contains(&fps) {
                return Err(NarraReelError::Script(
                    "Export FPS must be between 10 and 60.".to_string(),
                ));
            }
        }
        if let Some(lufs) = self.export.loudness_lufs {
            if !(-30.0..=-6.0).contains(&lufs) {
                return Err(NarraReelError::Script(
                    "Loudness target must be between -30 and -6 LUFS.".to_string(),
                ));
            }
        }
        if self.background.kind == "transparent" && self.export.video == "mp4" {
            self.export.video = "webm".to_string();
        }
        Ok(())
    }
}
