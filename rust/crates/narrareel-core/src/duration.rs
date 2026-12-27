use crate::analyze::SynthUnit;
use crate::config;
use crate::director;
use crate::error::{NarraReelError, Result};
use crate::models::{DurationEstimate, DurationOption, DurationPlan, ScriptAnalysis};
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;

pub const FALLBACK_CPS: f64 = 14.0;
pub const PRESET_SPEEDS: [f64; 5] = [0.75, 1.0, 1.25, 1.5, 2.0];
pub const MIN_SPEED: f64 = 0.5;
pub const MAX_SPEED: f64 = 2.0;
pub const SCALE_MIN: f64 = 0.40;
pub const SCALE_MAX: f64 = 2.90;
pub const INTRA_PAUSE: f64 = 0.10;

#[derive(Debug, Clone, Copy)]
pub struct Pause {
    pub default: f64,
    pub min: f64,
    pub max: f64,
}

impl Pause {
    pub fn at(&self, scale: f64) -> f64 {
        (self.default * scale).clamp(self.min, self.max)
    }
}

pub const SENTENCE_PAUSE: Pause = Pause { default: 0.35, min: 0.15, max: 1.00 };
pub const PARAGRAPH_PAUSE: Pause = Pause { default: 0.80, min: 0.40, max: 1.80 };
pub const LEAD_PAUSE: Pause = Pause { default: 0.25, min: 0.10, max: 0.50 };
pub const TAIL_PAUSE: Pause = Pause { default: 0.40, min: 0.20, max: 1.00 };

static NUM_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d+(?:\.\d+)?$").unwrap());
static PART_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r"(?i)(\d+(?:\.\d+)?)\s*(hr|h|min|m|sec|s)").unwrap());

pub fn default_cps(language: &str) -> f64 {
    match language {
        "en" => 14.0,
        "hi" => 12.0,
        "ta" => 11.8,
        "ru" => 13.6,
        _ => FALLBACK_CPS,
    }
}

pub fn parse_duration(text: &str) -> Result<f64> {
    let raw = text.trim().to_ascii_lowercase();
    if raw.is_empty() {
        return Err(NarraReelError::Script(
            "Enter a duration like 90s, 6m, 1m30s or 6:00.".to_string(),
        ));
    }
    let seconds: f64 = if raw.contains(':') {
        let parts: Vec<&str> = raw.split(':').collect();
        if parts.len() > 3 || !parts.iter().all(|p| NUM_RE.is_match(p)) {
            return Err(NarraReelError::Script(format!(
                "'{text}' is not a valid duration. Try 6:00 or 1:02:00."
            )));
        }
        let mut acc = 0.0;
        for p in parts {
            acc = acc * 60.0 + p.parse::<f64>().unwrap_or(0.0);
        }
        acc
    } else if NUM_RE.is_match(&raw) {
        raw.parse::<f64>().unwrap_or(0.0)
    } else {
        let mut total = 0.0;
        let mut count = 0usize;
        let mut cursor = 0usize;
        let bytes = raw.as_bytes();
        let mut valid = true;
        for cap in PART_RE.captures_iter(&raw) {
            let m = cap.get(0).unwrap();
            // Only whitespace allowed between consecutive duration parts.
            if !raw[cursor..m.start()].chars().all(|c| c.is_whitespace()) {
                valid = false;
                break;
            }
            // Reject unit followed immediately by another letter (e.g. "10minx" or "5ms").
            if bytes
                .get(m.end())
                .map(|b| b.is_ascii_alphabetic())
                .unwrap_or(false)
            {
                valid = false;
                break;
            }
            let n: f64 = cap[1].parse().unwrap_or(0.0);
            let mult = match cap[2].to_ascii_lowercase().as_str() {
                "h" | "hr" => 3600.0,
                "m" | "min" => 60.0,
                "s" | "sec" => 1.0,
                _ => 0.0,
            };
            total += n * mult;
            count += 1;
            cursor = m.end();
        }
        if !raw[cursor..].chars().all(|c| c.is_whitespace()) {
            valid = false;
        }
        if !valid || count == 0 {
            return Err(NarraReelError::Script(format!(
                "'{text}' is not a valid duration. Try 90s, 6m or 1m30s."
            )));
        }
        total
    };
    if !seconds.is_finite() || seconds <= 0.0 {
        return Err(NarraReelError::Script(
            "The target duration must be longer than zero.".to_string(),
        ));
    }
    Ok(seconds)
}

pub fn format_duration(seconds: f64) -> String {
    let total = seconds.max(0.0).round() as u64;
    let h = total / 3600;
    let rem = total % 3600;
    let m = rem / 60;
    let s = rem % 60;
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn speed_quality(speed: f64) -> &'static str {
    if (0.90..=1.15).contains(&speed) {
        "natural"
    } else if (0.80..0.90).contains(&speed) || (1.15..=1.30).contains(&speed) {
        "noticeable"
    } else if (0.70..0.80).contains(&speed) || (1.30..=1.50).contains(&speed) {
        "strong"
    } else {
        "not_recommended"
    }
}

fn speed_message(speed: f64, quality: &str) -> String {
    match quality {
        "natural" => "Sounds natural.".to_string(),
        "noticeable" => "Listeners may notice, but it's fine.".to_string(),
        "strong" => {
            let dir = if speed < 1.0 { "slow" } else { "fast" };
            format!("Sounds noticeably {dir}. Editing the script is better.")
        }
        _ => "This will sound unnatural. Edit the script instead.".to_string(),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CalibrationEntry {
    cps: f64,
    n: usize,
}

fn read_calibration() -> HashMap<String, CalibrationEntry> {
    let p = config::cache_dir().join("calibration.json");
    fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn get_cps(voice_ref: Option<&str>, language: &str) -> (f64, &'static str) {
    if let Some(vr) = voice_ref {
        if let Some(entry) = read_calibration().get(vr) {
            if entry.cps > 1.0 {
                return (entry.cps, "calibrated");
            }
        }
    }
    (default_cps(language), "default")
}

pub fn update_calibration(voice_ref: &str, chars: usize, speech_seconds: f64, speed: f64) -> f64 {
    if chars == 0
        || !speech_seconds.is_finite()
        || speech_seconds <= 0.0
        || !speed.is_finite()
        || speed <= 0.0
    {
        return default_cps("en");
    }
    let measured = chars as f64 / (speech_seconds * speed);
    let mut data = read_calibration();
    let (old, n) = data
        .get(voice_ref)
        .map(|e| (e.cps, e.n.min(19)))
        .unwrap_or((measured, 0));
    let cps = (old * n as f64 + measured) / (n + 1) as f64;
    data.insert(
        voice_ref.to_string(),
        CalibrationEntry {
            cps: (cps * 1000.0).round() / 1000.0,
            n: n + 1,
        },
    );
    let p = config::cache_dir().join("calibration.json");
    if let Ok(json) = serde_json::to_string_pretty(&data) {
        let _ = fs::write(p, json);
    }
    cps
}

pub fn pause_seconds(analysis: &ScriptAnalysis, scale: f64) -> f64 {
    let mut total = LEAD_PAUSE.at(scale) + TAIL_PAUSE.at(scale);
    if analysis.sentences.len() > 1 {
        for s in &analysis.sentences[..analysis.sentences.len() - 1] {
            let p = if s.ends_paragraph {
                PARAGRAPH_PAUSE
            } else {
                SENTENCE_PAUSE
            };
            total += p.at(scale);
        }
    }
    total
}

pub fn speech_seconds(analysis: &ScriptAnalysis, cps: f64, speed: f64) -> f64 {
    analysis.char_count as f64 / (cps * speed)
}

pub fn estimate(
    analysis: &ScriptAnalysis,
    cps: Option<f64>,
    speed: f64,
    pause_scale: f64,
    basis: &str,
) -> DurationEstimate {
    let cps = cps
        .filter(|&c| c.is_finite() && c > 0.0)
        .unwrap_or_else(|| default_cps(&analysis.language_hint));
    let speech = speech_seconds(analysis, cps, speed);
    let pauses = pause_seconds(analysis, pause_scale);
    let total = speech + pauses;
    let wpm = if total > 0.0 {
        analysis.word_count as f64 / (total / 60.0)
    } else {
        0.0
    };
    DurationEstimate {
        speech_seconds: speech,
        pause_seconds: pauses,
        total_seconds: total,
        words_per_minute: wpm,
        basis: if basis == "calibrated" {
            "calibrated".to_string()
        } else {
            "default".to_string()
        },
    }
}
