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
