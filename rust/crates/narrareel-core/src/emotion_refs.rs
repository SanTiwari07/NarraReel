use crate::config;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmotionReference {
    pub emotion: String,
    pub speaker: String,
    pub wav_path: PathBuf,
    pub mp3_path: Option<PathBuf>,
    pub seconds: f64,
    pub script: String,
    pub direction: String,
}

#[derive(Debug, Deserialize)]
struct ManifestEntry {
    #[serde(default)]
    speaker: Option<String>,
    #[serde(default)]
    emotion: Option<String>,
    #[serde(default)]
    wav: Option<String>,
    #[serde(default)]
    mp3: Option<String>,
    #[serde(default)]
    seconds: Option<f64>,
    #[serde(default)]
    script: Option<String>,
    #[serde(default)]
    direction: Option<String>,
}

pub fn map_mood_to_emotion_ref(mood: &str) -> &str {
    match mood {
        "reassurance" => "reassurance",
        "discovery" => "discovery",
        "joy" => "joy",
        "nostalgia" => "nostalgia",
        "amusement" => "amusement",
        "relief" => "relief",
        "frustration" => "frustration",
        "pride" => "pride",
        "wonder" => "wonder",
        "apology" => "apology",
        "curious" | "suspense" => "wonder",
        "whisper" | "sad" | "tender" => "nostalgia",
        "excited" => "joy",
        "warm" | "calm" => "reassurance",
        "dramatic" => "pride",
        "urgent" => "relief",
        "dry" => "amusement",
        other => other,
    }
}

pub fn allowed_named_refs() -> HashSet<String> {
    let mut set: HashSet<String> = [
        "auto",
        "reassurance",
        "discovery",
        "joy",
        "nostalgia",
        "amusement",
        "relief",
        "frustration",
        "pride",
        "wonder",
        "apology",
        "curious",
        "suspense",
        "whisper",
        "excited",
        "warm",
        "calm",
        "dramatic",
        "sad",
        "tender",
        "urgent",
        "dry",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    for r in list_emotion_references() {
        set.insert(r.emotion);
    }
    set
}

fn candidate_dirs() -> Vec<PathBuf> {
    let mut raw = Vec::new();
    if let Ok(v) = env::var("NARRAREEL_EMOTION_REFS_DIR") {
        if !v.trim().is_empty() {
            raw.push(config::expand_tilde(v.trim()));
        }
    }
    raw.push(config::data_dir().join("emotion-references"));
    raw.push(config::data_dir().join("Emotion-References"));
    let root = config::repo_root();
    raw.push(root.join("Emotion-References"));
    raw.push(root.join("emotion-references"));
    if let Ok(cwd) = env::current_dir() {
        raw.push(cwd.join("Emotion-References"));
    }

    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for d in raw {
        if let Ok(canon) = d.canonicalize() {
            if canon.is_dir() && seen.insert(canon.clone()) {
                out.push(canon);
            }
        }
    }
    out
}

pub fn list_emotion_references() -> Vec<EmotionReference> {
    let mut by_emotion: BTreeMap<String, EmotionReference> = BTreeMap::new();
    for root in candidate_dirs() {
        let manifest = root.join("manifest.json");
        let Ok(raw) = fs::read_to_string(&manifest) else {
            continue;
        };
        let Ok(raw_items) = serde_json::from_str::<Vec<serde_json::Value>>(&raw) else {
            continue;
        };
        for raw_item in raw_items {
            let Ok(item) = serde_json::from_value::<ManifestEntry>(raw_item) else {
                continue;
            };
            let emotion = item.emotion.unwrap_or_default().trim().to_ascii_lowercase();
            let wav_rel = item.wav.unwrap_or_default();
            let wav_rel = wav_rel.trim();
            if emotion.is_empty() || wav_rel.is_empty() || by_emotion.contains_key(&emotion) {
                continue;
            }
            let Ok(wav_path) = root.join(wav_rel).canonicalize() else {
                continue;
            };
            if !wav_path.starts_with(&root) || !wav_path.is_file() {
                continue;
            }
            let mp3_rel = item.mp3.unwrap_or_default();
            let mp3_path = if !mp3_rel.trim().is_empty() {
                root.join(mp3_rel.trim())
                    .canonicalize()
                    .ok()
                    .filter(|p| p.starts_with(&root) && p.is_file())
            } else {
                None
            };
            by_emotion.insert(
                emotion.clone(),
                EmotionReference {
                    emotion,
                    speaker: item.speaker.unwrap_or_default(),
                    wav_path,
                    mp3_path,
                    seconds: item.seconds.unwrap_or(0.0),
                    script: item.script.unwrap_or_default(),
                    direction: item.direction.unwrap_or_default(),
                },
            );
        }
    }
    by_emotion.into_values().collect()
}

pub fn resolve_emotion_reference(
    spec: Option<&str>,
    mood: Option<&str>,
    allow_custom_path: bool,
) -> Option<EmotionReference> {
    let refs: BTreeMap<String, EmotionReference> = list_emotion_references()
        .into_iter()
        .map(|r| (r.emotion.clone(), r))
        .collect();
    resolve_emotion_reference_with_map(spec, mood, allow_custom_path, &refs)
}

pub fn resolve_emotion_reference_with_map(
    spec: Option<&str>,
    mood: Option<&str>,
    allow_custom_path: bool,
    refs: &BTreeMap<String, EmotionReference>,
) -> Option<EmotionReference> {
    let cleaned = spec?.trim();
    if cleaned.is_empty() {
        return None;
    }
    let low = cleaned.to_ascii_lowercase();
    if low == "auto" {
        let m = mood?.to_ascii_lowercase();
        let mapped = map_mood_to_emotion_ref(&m);
        return refs.get(mapped).cloned();
    }
    let mapped = map_mood_to_emotion_ref(&low);
    if let Some(found) = refs.get(mapped) {
        return Some(found.clone());
    }
    if allow_custom_path {
        let p = config::expand_tilde(cleaned);
        let ext = p
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase());
        if p.is_file()
            && matches!(
                ext.as_deref(),
                Some("wav" | "mp3" | "flac" | "ogg" | "m4a")
            )
        {
            if let Ok(resolved) = p.canonicalize() {
                let stem = resolved
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("custom")
                    .to_ascii_lowercase();
                return Some(EmotionReference {
                    emotion: stem,
                    speaker: "custom".to_string(),
                    wav_path: resolved,
                    mp3_path: None,
                    seconds: 0.0,
                    script: String::new(),
                    direction: String::new(),
                });
            }
        }
    }
    None
}

/// Select the highest dynamic-contrast contiguous speech window up to `max_sec`.
pub fn select_prosody_window(samples: &[f32], sr: u32, max_sec: f64) -> Vec<f32> {
    let max_n = ((max_sec * sr as f64).round() as usize).max(1);
    if samples.len() <= max_n {
        return samples.to_vec();
    }
    let frame = ((sr as f64 * 0.02) as usize).max(1);
    let n_frames = samples.len() / frame;
    if n_frames < 4 {
        return samples[..max_n].to_vec();
    }
    let mut db = Vec::with_capacity(n_frames);
    for f in 0..n_frames {
        let slice = &samples[f * frame..(f + 1) * frame];
        let sum_sq: f64 = slice.iter().map(|&x| (x as f64) * (x as f64)).sum();
        let rms = (sum_sq / frame as f64).sqrt().max(1e-6);
        db.push(20.0 * rms.log10());
    }
    let mut sorted = db.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let p90 = sorted[(sorted.len() * 90 / 100).min(sorted.len() - 1)];
    let speech_thresh = p90 - 26.0;

    let win_frames = (max_n / frame).max(1);
    let step = (0.5 / 0.02) as usize;
    let mut best_start = (samples.len() - max_n) / 2;
    let mut best_score = -1.0_f64;

    let mut f0 = 0usize;
    while f0 + win_frames <= n_frames {
        let seg = &db[f0..f0 + win_frames];
        let active: Vec<f64> = seg.iter().copied().filter(|&v| v > speech_thresh).collect();
        let speech_frac = active.len() as f64 / seg.len().max(1) as f64;
        if speech_frac >= 0.45 && active.len() >= 10 {
            let mean = active.iter().sum::<f64>() / active.len() as f64;
            let var = active
                .iter()
                .map(|v| (v - mean) * (v - mean))
                .sum::<f64>()
                / active.len() as f64;
            let score = var.sqrt() * (0.6 + 0.4 * speech_frac);
            if score > best_score {
                best_score = score;
                best_start = f0 * frame;
            }
        }
        f0 += step.max(1);
    }
    let end = (best_start + max_n).min(samples.len());
    samples[best_start..end].to_vec()
}

pub fn validate_http_emotion_ref(emotion_ref: Option<&str>) -> crate::error::Result<()> {
    let Some(raw) = emotion_ref else {
        return Ok(());
    };
    let low = raw.trim().to_ascii_lowercase();
    if low.is_empty() {
        return Ok(());
    }
    if !allowed_named_refs().contains(&low) {
        return Err(crate::error::NarraReelError::Script(format!(
            "Unknown emotion reference '{raw}'. Choose 'auto' or one of the bundled references."
        )));
    }
    Ok(())
}

pub fn is_valid_audio_path(p: &Path) -> bool {
    p.is_file()
}
