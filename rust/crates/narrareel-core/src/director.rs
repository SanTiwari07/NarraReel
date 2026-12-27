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

pub fn infer_mood(text: &str, is_first: bool, is_last: bool) -> Option<&'static str> {
    let s = text.trim();
    if s.is_empty() {
        return None;
    }
    let words = s.split_whitespace().count();
    if s.contains("...") || s.contains('…') {
        return Some("suspense");
    }
    if s.ends_with('!') || s.ends_with("!\"") || s.ends_with("!\u{201d}") {
        return Some("excited");
    }
    if s.ends_with('?') || s.ends_with("?\"") || s.ends_with("?\u{201d}") {
        return Some("curious");
    }
    if APOLOGY_RE.is_match(s) {
        return Some("apology");
    }
    if RELIEF_RE.is_match(s) {
        return Some("relief");
    }
    if DISCOVERY_RE.is_match(s) {
        return Some("discovery");
    }
    if REASSURANCE_RE.is_match(s) {
        return Some("reassurance");
    }
    if words <= 5 && !is_last {
        return Some("dramatic");
    }
    if is_first {
        return Some("curious");
    }
    if is_last {
        return Some("warm");
    }
    None
}

pub fn get_mood_profile(mood: Option<&str>) -> MoodProfile {
    match mood.unwrap_or("neutral") {
        "curious" => MoodProfile {
            chatterbox_exag: 0.55, chatterbox_cfg: 0.45, chatterbox_temp: 0.84, chatterbox_top_p: 0.96,
            turbo_temp: 0.84, turbo_top_p: 0.95, qwen_temp: 0.92, qwen_top_p: 0.95, qwen_top_k: 50,
            tempo: 1.00, gain_db: 0.3, eq: "highpass=f=75,equalizer=f=3200:t=q:w=1.2:g=0.8",
            pause_after: 0.44, edge_delta: (0, 2, 0), emotion_ref_ratio: 0.45,
        },
        "suspense" => MoodProfile {
            chatterbox_exag: 0.26, chatterbox_cfg: 0.62, chatterbox_temp: 0.72, chatterbox_top_p: 0.92,
            turbo_temp: 0.72, turbo_top_p: 0.92, qwen_temp: 0.80, qwen_top_p: 0.92, qwen_top_k: 40,
            tempo: 0.94, gain_db: -1.6, eq: "highpass=f=70,equalizer=f=240:t=q:w=1.1:g=1.5,equalizer=f=4500:t=q:w=1.2:g=-1.2",
            pause_after: 0.62, edge_delta: (-7, -4, -5), emotion_ref_ratio: 0.50,
        },
        "whisper" => MoodProfile {
            chatterbox_exag: 0.22, chatterbox_cfg: 0.65, chatterbox_temp: 0.68, chatterbox_top_p: 0.90,
            turbo_temp: 0.68, turbo_top_p: 0.90, qwen_temp: 0.75, qwen_top_p: 0.90, qwen_top_k: 35,
            tempo: 0.92, gain_db: -3.4, eq: "highpass=f=70,equalizer=f=220:t=q:w=1.1:g=1.8,equalizer=f=5000:t=q:w=1.2:g=-1.5",
            pause_after: 0.62, edge_delta: (-9, -5, -8), emotion_ref_ratio: 0.50,
        },
        "excited" => MoodProfile {
            chatterbox_exag: 0.82, chatterbox_cfg: 0.28, chatterbox_temp: 0.92, chatterbox_top_p: 0.98,
            turbo_temp: 0.90, turbo_top_p: 0.96, qwen_temp: 1.02, qwen_top_p: 0.96, qwen_top_k: 65,
            tempo: 1.05, gain_db: 1.8, eq: "highpass=f=85,equalizer=f=3800:t=q:w=1.2:g=1.6",
            pause_after: 0.40, edge_delta: (6, 5, 5), emotion_ref_ratio: 0.50,
        },
        "warm" => MoodProfile {
            chatterbox_exag: 0.46, chatterbox_cfg: 0.48, chatterbox_temp: 0.78, chatterbox_top_p: 0.95,
            turbo_temp: 0.78, turbo_top_p: 0.94, qwen_temp: 0.86, qwen_top_p: 0.94, qwen_top_k: 45,
            tempo: 0.98, gain_db: -0.4, eq: "highpass=f=75,equalizer=f=260:t=q:w=1.1:g=1.0,equalizer=f=3500:t=q:w=1.2:g=0.6",
            pause_after: 0.42, edge_delta: (-2, 0, 0), emotion_ref_ratio: 0.45,
        },
        "calm" => MoodProfile {
            chatterbox_exag: 0.30, chatterbox_cfg: 0.55, chatterbox_temp: 0.72, chatterbox_top_p: 0.92,
            turbo_temp: 0.74, turbo_top_p: 0.92, qwen_temp: 0.80, qwen_top_p: 0.92, qwen_top_k: 40,
            tempo: 0.96, gain_db: -1.0, eq: "highpass=f=75,equalizer=f=250:t=q:w=1.1:g=0.8,equalizer=f=4200:t=q:w=1.2:g=-0.6",
            pause_after: 0.48, edge_delta: (-4, -2, -2), emotion_ref_ratio: 0.45,
        },
        "dramatic" => MoodProfile {
            chatterbox_exag: 0.72, chatterbox_cfg: 0.34, chatterbox_temp: 0.88, chatterbox_top_p: 0.96,
            turbo_temp: 0.86, turbo_top_p: 0.95, qwen_temp: 0.95, qwen_top_p: 0.95, qwen_top_k: 55,
            tempo: 0.97, gain_db: 1.0, eq: "highpass=f=75,equalizer=f=220:t=q:w=1.1:g=1.2,equalizer=f=3400:t=q:w=1.2:g=1.1",
            pause_after: 0.52, edge_delta: (-2, 2, 3), emotion_ref_ratio: 0.50,
        },
        "sad" => MoodProfile {
            chatterbox_exag: 0.28, chatterbox_cfg: 0.58, chatterbox_temp: 0.70, chatterbox_top_p: 0.91,
            turbo_temp: 0.70, turbo_top_p: 0.91, qwen_temp: 0.78, qwen_top_p: 0.91, qwen_top_k: 38,
            tempo: 0.93, gain_db: -2.2, eq: "highpass=f=70,equalizer=f=230:t=q:w=1.1:g=1.2,equalizer=f=4200:t=q:w=1.2:g=-1.0",
            pause_after: 0.58, edge_delta: (-6, -4, -4), emotion_ref_ratio: 0.50,
        },
        "reassurance" => MoodProfile {
            chatterbox_exag: 0.38, chatterbox_cfg: 0.54, chatterbox_temp: 0.74, chatterbox_top_p: 0.93,
            turbo_temp: 0.75, turbo_top_p: 0.93, qwen_temp: 0.82, qwen_top_p: 0.93, qwen_top_k: 42,
            tempo: 0.95, gain_db: -1.2, eq: "highpass=f=72,equalizer=f=250:t=q:w=1.1:g=1.3,equalizer=f=4400:t=q:w=1.2:g=-0.8",
            pause_after: 0.60, edge_delta: (-5, -1, -2), emotion_ref_ratio: 0.50,
        },
        "discovery" => MoodProfile {
            chatterbox_exag: 0.70, chatterbox_cfg: 0.36, chatterbox_temp: 0.90, chatterbox_top_p: 0.97,
            turbo_temp: 0.88, turbo_top_p: 0.96, qwen_temp: 0.98, qwen_top_p: 0.96, qwen_top_k: 60,
            tempo: 1.03, gain_db: 1.2, eq: "highpass=f=80,equalizer=f=3400:t=q:w=1.2:g=1.3",
            pause_after: 0.46, edge_delta: (4, 4, 3), emotion_ref_ratio: 0.50,
        },
        "joy" => MoodProfile {
            chatterbox_exag: 0.84, chatterbox_cfg: 0.28, chatterbox_temp: 0.94, chatterbox_top_p: 0.98,
            turbo_temp: 0.92, turbo_top_p: 0.97, qwen_temp: 1.04, qwen_top_p: 0.97, qwen_top_k: 68,
            tempo: 1.05, gain_db: 2.0, eq: "highpass=f=85,equalizer=f=3600:t=q:w=1.2:g=1.5",
            pause_after: 0.44, edge_delta: (6, 6, 5), emotion_ref_ratio: 0.50,
        },
        "nostalgia" => MoodProfile {
            chatterbox_exag: 0.32, chatterbox_cfg: 0.56, chatterbox_temp: 0.72, chatterbox_top_p: 0.92,
            turbo_temp: 0.72, turbo_top_p: 0.92, qwen_temp: 0.80, qwen_top_p: 0.92, qwen_top_k: 40,
            tempo: 0.94, gain_db: -2.0, eq: "highpass=f=70,equalizer=f=240:t=q:w=1.1:g=1.4,equalizer=f=4300:t=q:w=1.2:g=-1.1",
            pause_after: 0.64, edge_delta: (-6, -3, -4), emotion_ref_ratio: 0.50,
        },
        "amusement" => MoodProfile {
            chatterbox_exag: 0.62, chatterbox_cfg: 0.40, chatterbox_temp: 0.88, chatterbox_top_p: 0.96,
            turbo_temp: 0.88, turbo_top_p: 0.96, qwen_temp: 0.95, qwen_top_p: 0.95, qwen_top_k: 58,
            tempo: 1.01, gain_db: 0.5, eq: "highpass=f=80,equalizer=f=3000:t=q:w=1.2:g=0.9",
            pause_after: 0.48, edge_delta: (2, 2, 1), emotion_ref_ratio: 0.50,
        },
        "relief" => MoodProfile {
            chatterbox_exag: 0.42, chatterbox_cfg: 0.52, chatterbox_temp: 0.78, chatterbox_top_p: 0.94,
            turbo_temp: 0.76, turbo_top_p: 0.94, qwen_temp: 0.85, qwen_top_p: 0.94, qwen_top_k: 45,
            tempo: 0.96, gain_db: -1.0, eq: "highpass=f=74,equalizer=f=260:t=q:w=1.1:g=1.1,equalizer=f=4600:t=q:w=1.2:g=-0.5",
            pause_after: 0.56, edge_delta: (-3, -1, -2), emotion_ref_ratio: 0.50,
        },
        "frustration" => MoodProfile {
            chatterbox_exag: 0.74, chatterbox_cfg: 0.34, chatterbox_temp: 0.86, chatterbox_top_p: 0.95,
            turbo_temp: 0.85, turbo_top_p: 0.95, qwen_temp: 0.94, qwen_top_p: 0.94, qwen_top_k: 52,
            tempo: 1.02, gain_db: 1.3, eq: "highpass=f=85,equalizer=f=2800:t=q:w=1.2:g=1.5",
            pause_after: 0.66, edge_delta: (3, 2, 4), emotion_ref_ratio: 0.45,
        },
        "pride" => MoodProfile {
            chatterbox_exag: 0.56, chatterbox_cfg: 0.44, chatterbox_temp: 0.80, chatterbox_top_p: 0.95,
            turbo_temp: 0.80, turbo_top_p: 0.94, qwen_temp: 0.88, qwen_top_p: 0.94, qwen_top_k: 48,
            tempo: 0.95, gain_db: 0.8, eq: "highpass=f=72,equalizer=f=220:t=q:w=1.1:g=1.3,equalizer=f=3200:t=q:w=1.2:g=0.9",
            pause_after: 0.62, edge_delta: (-4, 0, 2), emotion_ref_ratio: 0.50,
        },
        "wonder" => MoodProfile {
            chatterbox_exag: 0.52, chatterbox_cfg: 0.46, chatterbox_temp: 0.84, chatterbox_top_p: 0.96,
            turbo_temp: 0.82, turbo_top_p: 0.95, qwen_temp: 0.90, qwen_top_p: 0.95, qwen_top_k: 52,
            tempo: 0.94, gain_db: -0.8, eq: "highpass=f=74,equalizer=f=280:t=q:w=1.1:g=0.9,equalizer=f=3800:t=q:w=1.2:g=0.8",
            pause_after: 0.54, edge_delta: (-4, 3, -1), emotion_ref_ratio: 0.50,
        },
        "apology" => MoodProfile {
            chatterbox_exag: 0.34, chatterbox_cfg: 0.56, chatterbox_temp: 0.72, chatterbox_top_p: 0.92,
            turbo_temp: 0.72, turbo_top_p: 0.92, qwen_temp: 0.80, qwen_top_p: 0.92, qwen_top_k: 40,
            tempo: 0.94, gain_db: -1.6, eq: "highpass=f=72,equalizer=f=250:t=q:w=1.1:g=1.2,equalizer=f=4400:t=q:w=1.2:g=-0.9",
            pause_after: 0.58, edge_delta: (-5, -3, -3), emotion_ref_ratio: 0.50,
        },
        "tender" => MoodProfile {
            chatterbox_exag: 0.28, chatterbox_cfg: 0.58, chatterbox_temp: 0.70, chatterbox_top_p: 0.91,
            turbo_temp: 0.70, turbo_top_p: 0.91, qwen_temp: 0.78, qwen_top_p: 0.91, qwen_top_k: 38,
            tempo: 0.93, gain_db: -2.6, eq: "highpass=f=70,equalizer=f=230:t=q:w=1.1:g=1.5,equalizer=f=4800:t=q:w=1.2:g=-1.2",
            pause_after: 0.60, edge_delta: (-7, -3, -5), emotion_ref_ratio: 0.50,
        },
        "urgent" => MoodProfile {
            chatterbox_exag: 0.72, chatterbox_cfg: 0.34, chatterbox_temp: 0.86, chatterbox_top_p: 0.96,
            turbo_temp: 0.86, turbo_top_p: 0.95, qwen_temp: 0.94, qwen_top_p: 0.95, qwen_top_k: 54,
            tempo: 1.05, gain_db: 1.2, eq: "highpass=f=85,equalizer=f=3200:t=q:w=1.2:g=1.3",
            pause_after: 0.32, edge_delta: (6, 3, 3), emotion_ref_ratio: 0.45,
        },
        "dry" => MoodProfile {
            chatterbox_exag: 0.34, chatterbox_cfg: 0.58, chatterbox_temp: 0.70, chatterbox_top_p: 0.90,
            turbo_temp: 0.72, turbo_top_p: 0.90, qwen_temp: 0.80, qwen_top_p: 0.90, qwen_top_k: 36,
            tempo: 0.99, gain_db: -0.4, eq: "highpass=f=80,equalizer=f=2600:t=q:w=1.2:g=0.5",
            pause_after: 0.46, edge_delta: (-1, -2, -1), emotion_ref_ratio: 0.45,
        },
        _ => MoodProfile {
            chatterbox_exag: 0.45, chatterbox_cfg: 0.50, chatterbox_temp: 0.80, chatterbox_top_p: 0.95,
            turbo_temp: 0.80, turbo_top_p: 0.95, qwen_temp: 0.88, qwen_top_p: 0.95, qwen_top_k: 50,
            tempo: 1.00, gain_db: 0.0, eq: "highpass=f=75",
            pause_after: 0.34, edge_delta: (0, 0, 0), emotion_ref_ratio: 0.0,
        },
    }
}

pub fn mood_tempo(mood: Option<&str>) -> f64 {
    get_mood_profile(mood).tempo
}

pub fn mood_gain_db(mood: Option<&str>) -> f64 {
    if mood.is_none() {
        return 0.0;
    }
    get_mood_profile(mood).gain_db
}

pub fn mood_eq_filter(mood: Option<&str>) -> Option<&'static str> {
    let m = mood?;
    if MOOD_TAGS.contains(&m) {
        Some(get_mood_profile(Some(m)).eq)
    } else {
        None
    }
}

pub fn transition_pause_bonus(prev_mood: Option<&str>, next_mood: Option<&str>) -> f64 {
    match (prev_mood, next_mood) {
        (Some(a), Some(b)) if a != b && !(a == "neutral" && b == "neutral") => {
            EMOTIONAL_TRANSITION_PAUSE_BONUS
        }
        _ => 0.0,
    }
}

pub fn expressive_pause_default(
    text: &str,
    mood: Option<&str>,
    ends_paragraph: bool,
    explicit_pause: Option<f64>,
    next_mood: Option<&str>,
) -> f64 {
    if let Some(p) = explicit_pause {
        return p.clamp(MIN_PAUSE_SECONDS, MAX_PAUSE_SECONDS);
    }
    if ends_paragraph {
        return 0.78;
    }
    let s = text.trim();
    let mut base = if let Some(m) = mood {
        if m != "neutral" {
            get_mood_profile(Some(m)).pause_after
        } else {
            0.34
        }
    } else {
        0.34
    };

    if s.contains("...") || s.contains('…') {
        base = base.max(0.58);
    } else if s.ends_with('?') || s.ends_with("?\"") || s.ends_with("?\u{201d}") {
        base = base.max(0.48);
    } else if s.ends_with('!') || s.ends_with("!\"") || s.ends_with("!\u{201d}") {
        base = base.max(0.42);
    }

    let bonus = transition_pause_bonus(mood, next_mood);
    ((base + bonus).min(1.10) * 1000.0).round() / 1000.0
}

pub fn build_performance_plan(analysis: &ScriptAnalysis, emotion_ref: Option<&str>) -> Vec<BeatPlan> {
    let units = synthesis_units(analysis, 60, true, 34);
    // Load emotion reference manifest ONCE instead of once per beat!
    let refs_map: BTreeMap<String, EmotionReference> = if emotion_ref.is_some() {
        list_emotion_references()
            .into_iter()
            .map(|r| (r.emotion.clone(), r))
            .collect()
    } else {
        BTreeMap::new()
    };
    let mut out = Vec::with_capacity(units.len());
    for (i, u) in units.iter().enumerate() {
        let nxt = units.get(i + 1);
        let profile = get_mood_profile(u.mood.as_deref());
        let resolved_ref = emotion_ref.and_then(|spec| {
            resolve_emotion_reference_with_map(Some(spec), u.mood.as_deref(), true, &refs_map)
        });
        let pause_after_s = if let Some(n) = nxt {
            expressive_pause_default(
                &u.text,
                u.mood.as_deref(),
                u.ends_paragraph,
                u.pause_after,
                n.mood.as_deref(),
            )
        } else {
            0.0
        };
        let reactions = u
            .tts_text
            .as_deref()
            .map(|t| {
                BRACKET_RE
                    .find_iter(t)
                    .map(|m| m.as_str().to_string())
                    .collect()
            })
            .unwrap_or_default();
        let emphasis = u
            .emphasis_indices
            .iter()
            .filter_map(|&idx| analysis.tokens.get(idx).map(|tok| tok.text.clone()))
            .collect();
        out.push(BeatPlan {
            beat: i + 1,
            text: u.text.clone(),
            mood: u.mood.clone().unwrap_or_else(|| "neutral".to_string()),
            transition_after: nxt.map(|n| n.mood != u.mood).unwrap_or(false),
            pause_after_s,
            tempo: profile.tempo,
            gain_db: profile.gain_db,
            reactions,
            emphasis,
            emotion_reference: resolved_ref.map(|r| r.emotion),
        });
    }
    out
}
