use crate::analyze::synthesis_units;
use crate::emotion_refs::{
    list_emotion_references, resolve_emotion_reference_with_map, EmotionReference,
};
use crate::models::ScriptAnalysis;
use once_cell::sync::Lazy;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const DEFAULT_PAUSE_SECONDS: f64 = 0.55;
pub const MIN_PAUSE_SECONDS: f64 = 0.15;
pub const MAX_PAUSE_SECONDS: f64 = 3.0;
pub const EMOTIONAL_TRANSITION_PAUSE_BONUS: f64 = 0.18;

pub const MOOD_TAGS: &[&str] = &[
    "curious",
    "suspense",
    "whisper",
    "excited",
    "warm",
    "calm",
    "dramatic",
    "sad",
    "neutral",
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
    "tender",
    "urgent",
    "dry",
];

pub const REACTION_TAGS: &[&str] = &[
    "clear throat",
    "chuckle",
    "laugh",
    "sigh",
    "gasp",
    "cough",
    "groan",
    "sniff",
    "shush",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CueKind {
    Mood,
    Reaction,
    Pause,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DirectorCue {
    /// Character index (Unicode scalar offset) in clean text.
    pub pos: usize,
    pub kind: CueKind,
    pub value: String,
}

#[derive(Debug, Clone, Copy)]
pub struct MoodProfile {
    pub chatterbox_exag: f64,
    pub chatterbox_cfg: f64,
    pub chatterbox_temp: f64,
    pub chatterbox_top_p: f64,
    pub turbo_temp: f64,
    pub turbo_top_p: f64,
    pub qwen_temp: f64,
    pub qwen_top_p: f64,
    pub qwen_top_k: u32,
    pub tempo: f64,
    pub gain_db: f64,
    pub eq: &'static str,
    pub pause_after: f64,
    pub edge_delta: (i32, i32, i32),
    pub emotion_ref_ratio: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BeatPlan {
    pub beat: usize,
    pub text: String,
    pub mood: String,
    pub transition_after: bool,
    pub pause_after_s: f64,
    pub tempo: f64,
    pub gain_db: f64,
    pub reactions: Vec<String>,
    pub emphasis: Vec<String>,
    pub emotion_reference: Option<String>,
}

static DIRECTOR_TAG_RE: Lazy<Regex> = Lazy::new(|| {
    let mut moods: Vec<&str> = MOOD_TAGS.to_vec();
    moods.sort_by_key(|tag| std::cmp::Reverse(tag.len()));
    let mut reactions: Vec<&str> = REACTION_TAGS.to_vec();
    reactions.sort_by_key(|tag| std::cmp::Reverse(tag.len()));
    let pat = format!(
        r"(?i)\[(?:(?P<mood>{})|(?P<reaction>{})|pause(?:\s+(?P<sec>\d+(?:\.\d+)?)s?)?)\]",
        moods.join("|"),
        reactions.join("|")
    );
    Regex::new(&pat).expect("valid director regex")
});

static APOLOGY_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)\b(i'?m sorry|so sorry|apologiz|apologis|my fault|forgive me)\b").unwrap()
});
static RELIEF_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(oh[,.\s]|phew\b|thank goodness|thank god|okay,?\s+give me a second)")
        .unwrap()
});
static DISCOVERY_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)^(wait[,.!]|hold on[,.!]|listen to this|you know what\b)").unwrap()
});
static REASSURANCE_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(
        r"(?i)\b(it'?s okay|take your time|no rush|happy to stay|we can go back|you'?re okay)\b",
    )
    .unwrap()
});
static MULTI_SPACE_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[ \t]{2,}").unwrap());
static BRACKET_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\[[^\]]+\]").unwrap());

pub fn strip_director_tags(text: &str) -> (String, Vec<DirectorCue>) {
    if !text.contains('[') {
        return (text.to_string(), Vec::new());
    }
    let mut out = String::with_capacity(text.len());
    let mut cues = Vec::new();
    let mut last = 0usize;
    let mut clean_chars = 0usize;

    for cap in DIRECTOR_TAG_RE.captures_iter(text) {
        let m = cap.get(0).unwrap();
        let mut chunk = &text[last..m.start()];
        if out.ends_with(' ') && chunk.starts_with(' ') {
            chunk = &chunk[1..];
        }
        out.push_str(chunk);
        clean_chars += chunk.chars().count();

        if let Some(mood) = cap.name("mood") {
            cues.push(DirectorCue {
                pos: clean_chars,
                kind: CueKind::Mood,
                value: mood.as_str().to_ascii_lowercase(),
            });
        } else if let Some(react) = cap.name("reaction") {
            cues.push(DirectorCue {
                pos: clean_chars,
                kind: CueKind::Reaction,
                value: format!("[{}]", react.as_str().to_ascii_lowercase()),
            });
        } else {
            let sec = cap
                .name("sec")
                .and_then(|s| s.as_str().parse::<f64>().ok())
                .unwrap_or(DEFAULT_PAUSE_SECONDS)
                .clamp(MIN_PAUSE_SECONDS, MAX_PAUSE_SECONDS);
            cues.push(DirectorCue {
                pos: clean_chars,
                kind: CueKind::Pause,
                value: format!("{sec:.3}"),
            });
        }

        last = m.end();
        if text.as_bytes().get(last) == Some(&b' ') {
            let prev_ch = out.chars().last();
            if prev_ch.is_none() || matches!(prev_ch, Some('\n' | ' ')) {
                last += 1;
            }
        }
    }

    let mut tail = &text[last..];
    if out.ends_with(' ') && tail.starts_with(' ') {
        tail = &tail[1..];
    }
    out.push_str(tail);
    (out, cues)
}

pub fn inject_reactions(
    segment_text: &str,
    seg_start: usize,
    seg_end: usize,
    cues: &[DirectorCue],
) -> Option<String> {
    let relevant: Vec<&DirectorCue> = cues
        .iter()
        .filter(|c| c.kind == CueKind::Reaction && c.pos >= seg_start && c.pos <= seg_end)
        .collect();
    if relevant.is_empty() {
        return None;
    }
    let chars: Vec<char> = segment_text.chars().collect();
    let mut out = String::with_capacity(segment_text.len() + 32);
    let mut cursor = 0usize;
    for cue in relevant {
        let rel = cue.pos.saturating_sub(seg_start).min(chars.len());
        if rel > cursor {
            for &ch in &chars[cursor..rel] {
                out.push(ch);
            }
        }
        if !out.is_empty() && !out.ends_with(' ') && !out.ends_with('\n') {
            out.push(' ');
        }
        out.push_str(&cue.value);
        if rel < chars.len() && !matches!(chars[rel], ' ' | '\n' | ',' | '.' | '!' | '?') {
            out.push(' ');
        }
        cursor = rel;
    }
    if cursor < chars.len() {
        for &ch in &chars[cursor..] {
            out.push(ch);
        }
    }
    let collapsed = MULTI_SPACE_RE.replace_all(&out, " ");
    Some(collapsed.trim().to_string())
}
