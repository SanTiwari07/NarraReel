use crate::config;
use crate::error::{NarraReelError, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

pub const CONSENT_TEXT: &str =
    "This is my voice, or I have explicit permission from the person whose voice this is. I won't use it to impersonate or deceive anyone.";

pub const GUIDED_ENERGETIC: &str =
    "Hey, welcome back! Today I'm going to show you something really exciting. It's quick, it's simple, and honestly, it changed how I work. Let's jump right in. You're going to love this.";
pub const GUIDED_CALM: &str =
    "Take a moment and settle in. What follows is a simple idea, explained slowly and clearly, so you can follow every step without any rush. There is plenty of time.";
pub const GUIDED_HINDI: &str =
    "नमस्ते दोस्तों, आज मैं आपको कुछ बहुत ही मज़ेदार दिखाने वाला हूँ। यह आसान है, तेज़ है, और सच कहूँ तो इसने मेरे काम करने का तरीका ही बदल दिया। चलिए शुरू करते हैं।";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Consent {
    pub accepted: bool,
    #[serde(default = "default_consent_text")]
    pub text: String,
    #[serde(default)]
    pub at: String,
}

fn default_consent_text() -> String {
    CONSENT_TEXT.to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityCheck {
    pub id: String,
    pub label: String,
    pub status: String,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VoiceProfile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default = "default_chatterbox")]
    pub engine: String,
    #[serde(default = "default_en")]
    pub language: String,
    pub consent: Consent,
    #[serde(default = "default_ref")]
    pub reference: String,
    #[serde(default)]
    pub duration: f64,
    #[serde(default)]
    pub quality: Vec<QualityCheck>,
    #[serde(default = "default_seed")]
    pub seed: u64,
}

fn default_chatterbox() -> String {
    "chatterbox".to_string()
}
fn default_en() -> String {
    "en".to_string()
}
fn default_ref() -> String {
    "reference.wav".to_string()
}
fn default_seed() -> u64 {
    1234
}

pub fn profile_dir(voice_id: &str) -> Result<PathBuf> {
    let bytes = voice_id.as_bytes();
    let valid = !bytes.is_empty()
        && bytes.len() <= 81
        && (bytes[0].is_ascii_lowercase() || bytes[0].is_ascii_digit())
        && bytes[1..]
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-');
    if !valid {
        return Err(NarraReelError::VoiceProfile(format!(
            "Invalid voice profile id '{voice_id}'."
        )));
    }
    Ok(config::voices_dir().join(voice_id))
}

pub fn list_profiles() -> Vec<VoiceProfile> {
    let root = config::voices_dir();
    let Ok(rd) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in rd.flatten() {
        let p = entry.path().join("profile.json");
        if let Ok(raw) = fs::read_to_string(&p) {
            if let Ok(prof) = serde_json::from_str::<VoiceProfile>(&raw) {
                out.push(prof);
            }
        }
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| a.id.cmp(&b.id)));
    out
}

pub fn get_profile(voice_id: &str) -> Result<VoiceProfile> {
    let dir = profile_dir(voice_id)?;
    let raw = fs::read_to_string(dir.join("profile.json")).map_err(|_| {
        NarraReelError::VoiceProfile(format!("There is no saved voice named '{voice_id}'."))
    })?;
    serde_json::from_str::<VoiceProfile>(&raw).map_err(|e| {
        NarraReelError::VoiceProfile(format!("Saved voice profile '{voice_id}' is corrupt: {e}"))
    })
}
