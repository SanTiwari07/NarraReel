use crate::analyze::{fold, is_digit_char, is_letter, spoken_char_count, synthesis_units};
use crate::duration;
use crate::models::{ScriptAnalysis, Token, WordTiming};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::HashMap;
use unicode_normalization::UnicodeNormalization;

pub const MIN_WORD_SECONDS: f64 = 0.06;

static VOWEL_GROUPS: Lazy<Regex> = Lazy::new(|| Regex::new(r"[aeiouy]+").unwrap());

fn is_russian_vowel(ch: char) -> bool {
    matches!(
        ch.to_lowercase().next().unwrap_or(' '),
        'а' | 'е' | 'ё' | 'и' | 'о' | 'у' | 'ы' | 'э' | 'ю' | 'я'
    )
}

pub fn syllable_estimate(text: &str) -> f64 {
    let letters: Vec<char> = text.chars().filter(|&c| is_letter(c)).collect();
    let digits = text.chars().filter(|&c| is_digit_char(c)).count() as f64;
    let indic_raw = letters
        .iter()
        .filter(|&&ch| {
            ('\u{0900}'..='\u{097F}').contains(&ch) || ('\u{0B80}'..='\u{0BFF}').contains(&ch)
        })
        .count();
    let indic = if indic_raw > 0 {
        let suppress = text
            .chars()
            .filter(|&c| c == '\u{094D}' || c == '\u{0BCD}')
            .count();
        indic_raw.saturating_sub(suppress).max(1) as f64
    } else {
        0.0
    };
    let russian = letters.iter().filter(|&&ch| is_russian_vowel(ch)).count() as f64;
    let letter_str: String = letters.iter().collect();
    let latin: String = letter_str
        .nfkd()
        .filter(|c| c.is_ascii())
        .collect::<String>()
        .to_ascii_lowercase();
    let mut count = VOWEL_GROUPS.find_iter(&latin).count();
    if count > 1
        && latin.ends_with('e')
        && !(latin.ends_with("le") || latin.ends_with("ee") || latin.ends_with("ie"))
    {
        count -= 1;
    }
    let base = if !latin.is_empty() {
        (count as f64).max(1.0)
    } else {
        0.0
    };
    (base + indic + russian + digits * 1.5).max(1.0)
}

fn punct_weight(text: &str) -> f64 {
    let stripped = text.trim_end_matches(['"', '\'', '”', '’', ')', ']']);
    if stripped.ends_with(['.', '!', '?', '…', '।', '॥']) {
        1.0
    } else if stripped.ends_with([',', ';', ':']) {
        0.5
    } else {
        0.0
    }
}

pub fn estimate_timings(
    tokens: &[Token],
    first_token_idx: usize,
    span: (f64, f64),
) -> Vec<WordTiming> {
    if tokens.is_empty() {
        return Vec::new();
    }
    let syl: Vec<f64> = tokens.iter().map(|t| syllable_estimate(&t.text)).collect();
    let mut gap: Vec<f64> = tokens.iter().map(|t| punct_weight(&t.text)).collect();
    if let Some(last) = gap.last_mut() {
        *last = 0.0;
    }
    let total: f64 = syl.iter().sum::<f64>() + gap.iter().sum::<f64>();
    let (start, end) = span;
    let unit = if total > 0.0 {
        (end - start) / total
    } else {
        0.0
    };
    let mut out = Vec::with_capacity(tokens.len());
    let mut cursor = start;
    for (k, tok) in tokens.iter().enumerate() {
        let w_start = cursor;
        let w_end = w_start + syl[k] * unit;
        cursor = w_end + gap[k] * unit;
        out.push(WordTiming {
            token_idx: first_token_idx + k,
            text: tok.text.clone(),
            start: w_start,
            end: w_end.min(end),
            source: "estimated".to_string(),
        });
    }
    out
}

pub fn estimate_script_timings(
    analysis: &ScriptAnalysis,
    cps: Option<f64>,
    speed: f64,
    pause_scale: f64,
) -> (Vec<WordTiming>, f64) {
    let cps = cps
        .filter(|&c| c.is_finite() && c > 0.0)
        .unwrap_or_else(|| duration::default_cps(&analysis.language_hint));
    let safe_speed = if speed.is_finite() && speed > 0.0 {
        speed.clamp(duration::MIN_SPEED, duration::MAX_SPEED)
    } else {
        1.0
    };
    let safe_scale = if pause_scale.is_finite() && pause_scale > 0.0 {
        pause_scale
    } else {
        1.0
    };
    let units = synthesis_units(analysis, 60, false, 34);
    let (lead, pauses, tail) = duration::pause_layout(analysis, &units, safe_scale, false);
    let mut cursor = lead;
    let mut words = Vec::new();
    for (i, unit) in units.iter().enumerate() {
        let tokens = &analysis.tokens[unit.token_start..unit.token_end];
        let chars = spoken_char_count(tokens);
        let seconds = (chars as f64 / (cps * safe_speed)).max(0.15);
        words.extend(estimate_timings(tokens, unit.token_start, (cursor, cursor + seconds)));
        cursor += seconds + pauses.get(i).copied().unwrap_or(0.0);
    }
    (words, cursor + tail)
}

// ------------------------------------------------------------------ global sequence alignment

fn token_weights(tokens: &[Token]) -> Vec<f64> {
    tokens
        .iter()
        .map(|t| t.norm.chars().count().max(1) as f64)
        .collect()
}
