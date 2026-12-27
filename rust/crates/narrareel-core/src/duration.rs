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
