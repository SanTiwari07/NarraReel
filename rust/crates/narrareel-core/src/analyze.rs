use crate::director::{self, CueKind, DirectorCue};
use crate::models::{ScriptAnalysis, ScriptWarning, Sentence, Token};
use once_cell::sync::Lazy;
use regex::Regex;
use std::collections::{BTreeSet, HashMap};
use unicode_normalization::UnicodeNormalization;

pub const TERMINATORS: &str = ".!?…।॥";
pub const LONG_SENTENCE_WORDS: usize = 35;
pub const SPLIT_FOR_SYNTH_WORDS: usize = 60;
pub const VERY_LONG_SCRIPT_WORDS: usize = 3000;

const NEVER_SPLIT: &[&str] = &[
    "mr.", "mrs.", "ms.", "dr.", "prof.", "st.", "vs.", "e.g.", "i.e.", "u.s.", "u.k.",
];
const SPLIT_IF_CAPITAL: &[&str] = &["etc.", "a.m.", "p.m."];
const SYMBOLS: &str = "$%&@#→+=<>^~|\\€£¥₹©®™";

static TERM_RUN_RE: Lazy<Regex> =
    Lazy::new(|| Regex::new(r#"[.!?…।॥]+["'”’)\]\u{00bb}]*(?:\s|$)"#).unwrap());
static EMPHASIS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\*([^\s*\n](?:[^*\n]*?[^\s*\n])?)\*").unwrap());
static URL_RE: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"(?i)(https?://|www\.)\S+|\b[\w.+-]+@[\w-]+\.[\w.-]+\b").unwrap()
});
static SPACES_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"[ \t]+").unwrap());
static BLANK_LINES_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\n{3,}").unwrap());
static NON_WS_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"\S+").unwrap());
static LIST_NUM_RE: Lazy<Regex> = Lazy::new(|| Regex::new(r"^\d+\.$").unwrap());

pub fn normalize_text(raw: &str) -> String {
    let nfc: String = raw.nfc().collect();
    let lf = nfc
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\u{00a0}', " ")
        .replace(['\u{200b}', '\u{feff}'], "");
    let lines: Vec<String> = lf
        .split('\n')
        .map(|ln| SPACES_RE.replace_all(ln, " ").trim().to_string())
        .collect();
    let joined = lines.join("\n");
    BLANK_LINES_RE
        .replace_all(&joined, "\n\n")
        .trim_matches('\n')
        .to_string()
}

pub fn is_letter(ch: char) -> bool {
    ch.is_alphabetic() && !is_combining_mark(ch)
}

pub fn is_digit_char(ch: char) -> bool {
    ch.is_numeric()
}

pub fn is_wordlike(tok: &str) -> bool {
    tok.chars().any(|c| is_letter(c) || is_digit_char(c))
}

pub fn is_combining_mark(ch: char) -> bool {
    let cp = ch as u32;
    (0x0300..=0x036F).contains(&cp)
        || (0x0483..=0x0489).contains(&cp)
        || (0x0591..=0x05BD).contains(&cp)
        || (0x064B..=0x065F).contains(&cp)
        || cp == 0x0670
        || (0x0900..=0x0903).contains(&cp)
        || (0x093A..=0x094F).contains(&cp)
        || (0x0951..=0x0957).contains(&cp)
        || (0x0962..=0x0963).contains(&cp)
        || (0x0981..=0x0983).contains(&cp)
        || (0x09BC..=0x09CD).contains(&cp)
        || cp == 0x0B82
        || (0x0BBE..=0x0BCD).contains(&cp)
        || cp == 0x0BD7
        || (0x0C00..=0x0C04).contains(&cp)
        || (0x0C3E..=0x0C4D).contains(&cp)
        || (0x1AB0..=0x1AFF).contains(&cp)
        || (0x1DC0..=0x1DFF).contains(&cp)
        || (0x20D0..=0x20FF).contains(&cp)
        || (0xFE20..=0xFE2F).contains(&cp)
}

pub fn fold(token: &str) -> String {
    let mut out = String::new();
    for ch in token.nfkd() {
        if is_combining_mark(ch) {
            if out.chars().last().map(|c| c.is_ascii()).unwrap_or(false) {
                continue;
            }
            out.push(ch);
        } else if ch.is_alphanumeric() {
            for lc in ch.to_lowercase() {
                out.push(lc);
            }
        }
    }
    out
}

pub fn is_emoji(ch: char) -> bool {
    let cp = ch as u32;
    (0x1F300..=0x1FAFF).contains(&cp)
        || (0x2600..=0x27BF).contains(&cp)
        || (0x1F000..=0x1F2FF).contains(&cp)
        || matches!(cp, 0x2B50 | 0x2B55 | 0x231A | 0x231B | 0x203C | 0x2049)
}

fn script_counts(text: &str) -> [usize; 4] {
    // [en, hi, ta, ru]
    let mut c = [0usize; 4];
    for ch in text.chars() {
        if !is_letter(ch) {
            continue;
        }
        if ch.is_ascii() || ('\u{00C0}'..='\u{024F}').contains(&ch) {
            c[0] += 1;
        } else if ('\u{0900}'..='\u{097F}').contains(&ch) {
            c[1] += 1;
        } else if ('\u{0B80}'..='\u{0BFF}').contains(&ch) {
            c[2] += 1;
        } else if ('\u{0400}'..='\u{04FF}').contains(&ch) {
            c[3] += 1;
        }
    }
    c
}

pub fn detect_language(text: &str) -> String {
    let counts = script_counts(text);
    let keys = ["en", "hi", "ta", "ru"];
    let mut best_idx = 0usize;
    for i in 1..4 {
        if counts[i] > counts[best_idx] {
            best_idx = i;
        }
    }
    if counts[best_idx] == 0 {
        "unknown".to_string()
    } else {
        keys[best_idx].to_string()
    }
}

fn strip_emphasis(text: &str) -> (String, Vec<(usize, usize)>, Vec<usize>) {
    let mut spans = Vec::new();
    let mut removed = Vec::new();
    let mut out = String::with_capacity(text.len());
    let mut last_byte = 0usize;
    let mut clean_chars = 0usize;
    let mut orig_chars = 0usize;

    for cap in EMPHASIS_RE.captures_iter(text) {
        let m = cap.get(0).unwrap();
        let inner = cap.get(1).unwrap().as_str();
        let prefix = &text[last_byte..m.start()];
        let prefix_chars = prefix.chars().count();
        out.push_str(prefix);
        clean_chars += prefix_chars;
        orig_chars += prefix_chars;

        removed.push(orig_chars);
        orig_chars += 1; // opening *

        let inner_chars = inner.chars().count();
        spans.push((clean_chars, clean_chars + inner_chars));
        out.push_str(inner);
        clean_chars += inner_chars;
        orig_chars += inner_chars;

        removed.push(orig_chars);
        orig_chars += 1; // closing *

        last_byte = m.end();
    }
    out.push_str(&text[last_byte..]);
    (out, spans, removed)
}

fn shift_cues(cues: Vec<DirectorCue>, removed: &[usize]) -> Vec<DirectorCue> {
    if cues.is_empty() || removed.is_empty() {
        return cues;
    }
    cues.into_iter()
        .map(|c| {
            let delta = removed.iter().filter(|&&r| r < c.pos).count();
            DirectorCue {
                pos: c.pos.saturating_sub(delta),
                kind: c.kind,
                value: c.value,
            }
        })
        .collect()
}

fn byte_to_char_map(s: &str) -> Vec<usize> {
    let mut map = vec![0usize; s.len() + 1];
    let mut ci = 0usize;
    for (bi, ch) in s.char_indices() {
        let len = ch.len_utf8();
        for item in &mut map[bi..bi + len] {
            *item = ci;
        }
        ci += 1;
    }
    map[s.len()] = ci;
    map
}

fn split_line(line: &str) -> Vec<(usize, usize)> {
    let mut spans = Vec::new();
    let mut start = 0usize;
    for m in TERM_RUN_RE.find_iter(line) {
        let matched = m.as_str();
        let run = matched.trim_end();
        let end = m.start() + run.len();
        let core = run.trim_end_matches(['"', '\'', '”', '’', ')', ']', '»']);
        let rest = line[end..].trim_start();
        let nxt = rest
            .trim_start_matches(['"', '\'', '“', '‘', '«'])
            .chars()
            .next();
        let ws = line[..m.start()].rfind(' ');
        let word_start = ws.map(|i| i + 1).unwrap_or(0);
        let word = line[word_start..end]
            .trim_start_matches(['"', '\'', '“', '‘', '(', '[', '«']);
        let word_l = word
            .to_lowercase()
            .trim_end_matches(['"', '\'', '”', '’', ')', ']', '»'])
            .to_string();

        if core.contains('…')
            || core.ends_with("..")
            || (core.len() >= 2 && core.chars().all(|c| c == '.'))
        {
            if nxt.map(|c| c.is_lowercase()).unwrap_or(false) {
                continue;
            }
        } else if core == "." {
            if NEVER_SPLIT.contains(&word_l.as_str()) {
                continue;
            }
            if SPLIT_IF_CAPITAL.contains(&word_l.as_str())
                && !nxt.map(|c| c.is_uppercase()).unwrap_or(false)
            {
                continue;
            }
            let initial = word
                .trim_end_matches(['"', '\'', '”', '’', ')', ']', '»']);
            let mut ichars = initial.chars();
            if let (Some(c0), Some('.'), None) = (ichars.next(), ichars.next(), ichars.next()) {
                if c0.is_alphabetic()
                    && c0.is_uppercase()
                    && nxt.map(|c| c.is_uppercase()).unwrap_or(false)
                {
                    continue; // initials: "J. K. Rowling", "А. С. Пушкин"
                }
            }
            let prefix_blank = ws
                .map(|i| i < start || line[start..=i].trim().is_empty())
                .unwrap_or(true);
            if LIST_NUM_RE.is_match(&word_l) && prefix_blank && nxt.is_some() {
                continue; // list marker: "1. First"
            }
        }
        spans.push((start, end));
        start = end;
        while line.as_bytes().get(start) == Some(&b' ') {
            start += 1;
        }
    }
    if start < line.len() && !line[start..].trim().is_empty() {
        spans.push((start, line.len()));
    }
    spans
}

fn ends_with_terminator(text: &str) -> bool {
    let trimmed = text.trim_end_matches(['"', '\'', '”', '’', ')', ']', '»']);
    trimmed
        .chars()
        .last()
        .map(|c| TERMINATORS.contains(c))
        .unwrap_or(false)
}

#[derive(Debug, Clone)]
struct Seg {
    start_byte: usize,
    end_byte: usize,
    para: usize,
}

fn segments(text: &str) -> Vec<Seg> {
    let mut segs = Vec::new();
    let mut offset = 0usize;
    let mut para = 0usize;
    let mut started_any = false;
    let mut new_para = true;
    for line in text.split('\n') {
        let base = offset;
        offset += line.len() + 1;
        if line.trim().is_empty() {
            new_para = true;
            continue;
        }
        if new_para {
            if started_any {
                para += 1;
            }
            started_any = true;
            new_para = false;
        }
        for (s, e) in split_line(line) {
            segs.push(Seg {
                start_byte: base + s,
                end_byte: base + e,
                para,
            });
        }
    }
    segs
}

fn merge_fragments(text: &str, segs: Vec<Seg>) -> Vec<Seg> {
    let mut merged: Vec<Seg> = Vec::new();
    for seg in segs {
        let body = &text[seg.start_byte..seg.end_byte];
        let words = body.split_whitespace().filter(|w| is_wordlike(w)).count();
        if let Some(prev) = merged.last_mut() {
            if prev.para == seg.para && words < 2 && !ends_with_terminator(body) {
                prev.end_byte = seg.end_byte;
                continue;
            }
        }
        merged.push(seg);
    }
    merged
}

pub fn spoken_char_count(tokens: &[Token]) -> usize {
    tokens
        .iter()
        .flat_map(|t| t.text.chars())
        .filter(|&ch| ch.is_alphanumeric() || is_combining_mark(ch))
        .count()
}

pub fn analyze_script(raw: &str) -> ScriptAnalysis {
    let norm = normalize_text(raw);
    let (no_tags, raw_cues) = director::strip_director_tags(&norm);
    let director_tag_count = raw_cues.len();
    let (text, emphasis_spans, removed_stars) = strip_emphasis(&no_tags);
    let cues = shift_cues(raw_cues, &removed_stars);

    let b2c = byte_to_char_map(&text);
    let segs = merge_fragments(&text, segments(&text));
    let mut tokens: Vec<Token> = Vec::new();
    let mut sentences: Vec<Sentence> = Vec::new();

    let mut active_mood: Option<String> = None;
    let mut last_para: Option<usize> = None;
    let mut cue_idx = 0usize;

    for (seg_i, seg) in segs.iter().enumerate() {
        let seg_start_c = b2c[seg.start_byte];
        let seg_end_c = b2c[seg.end_byte];

        if last_para.map(|p| p != seg.para).unwrap_or(false) {
            active_mood = None;
        }
        last_para = Some(seg.para);

        while cue_idx < cues.len() && cues[cue_idx].pos <= seg_start_c {
            if cues[cue_idx].kind == CueKind::Mood {
                active_mood = if cues[cue_idx].value == "neutral" {
                    None
                } else {
                    Some(cues[cue_idx].value.clone())
                };
            }
            cue_idx += 1;
        }

        let mut seg_mood = active_mood.clone();
        let mut pause_after: Option<f64> = None;
        for c in &cues {
            if c.pos > seg_start_c && c.pos <= seg_end_c {
                match c.kind {
                    CueKind::Mood => {
                        active_mood = if c.value == "neutral" {
                            None
                        } else {
                            Some(c.value.clone())
                        };
                        seg_mood = active_mood.clone();
                    }
                    CueKind::Pause => {
                        pause_after = c.value.parse().ok();
                    }
                    CueKind::Reaction => {}
                }
            }
        }
        for c in &cues {
            if c.kind == CueKind::Pause && c.pos >= seg_end_c && c.pos <= seg_end_c + 2 {
                pause_after = c.value.parse().ok();
            }
        }

        let sidx = sentences.len();
        let t_start = tokens.len();
        let mut pending_prefix = String::new();
        let raw_seg = &text[seg.start_byte..seg.end_byte];

        for m in NON_WS_RE.find_iter(raw_seg) {
            let s_c = b2c[seg.start_byte + m.start()];
            let e_c = b2c[seg.start_byte + m.end()];
            let raw_tok = m.as_str();
            if !is_wordlike(raw_tok) {
                if tokens.len() > t_start {
                    if let Some(prev) = tokens.last_mut() {
                        prev.text = format!("{} {raw_tok}", prev.text);
                        prev.end_char = e_c;
                    }
                } else {
                    pending_prefix.push_str(raw_tok);
                    pending_prefix.push(' ');
                }
                continue;
            }
            let tok_text = format!("{pending_prefix}{raw_tok}");
            pending_prefix.clear();
            let emphasis = emphasis_spans.iter().any(|&(a, b)| s_c >= a && s_c < b);
            tokens.push(Token {
                text: tok_text,
                norm: fold(raw_tok),
                start_char: s_c,
                end_char: e_c,
                sentence_idx: sidx,
                emphasis,
            });
        }

        if tokens.len() == t_start {
            continue;
        }

        let clean_seg = raw_seg.replace('\n', " ").trim().to_string();
        let next_start_c = segs.get(seg_i + 1).map(|ns| b2c[ns.start_byte]);
        let trailing_space = text.as_bytes().get(seg.end_byte) == Some(&b' ');
        let is_trailing_gap = trailing_space && next_start_c != Some(seg_end_c + 1);
        let react_end = if is_trailing_gap {
            seg_end_c + 1
        } else {
            seg_end_c
        };
        let tts_text = director::inject_reactions(raw_seg, seg_start_c, react_end, &cues)
            .map(|t| t.replace('\n', " ").trim().to_string());

        sentences.push(Sentence {
            idx: sidx,
            text: clean_seg,
            paragraph_idx: seg.para,
            token_start: t_start,
            token_end: tokens.len(),
            ends_paragraph: false,
            mood: seg_mood,
            pause_after,
            tts_text,
        });
    }

    // Re-number paragraphs densely and mark paragraph endings.
    let para_ids: BTreeSet<usize> = sentences.iter().map(|s| s.paragraph_idx).collect();
    let remap: HashMap<usize, usize> = para_ids
        .iter()
        .enumerate()
        .map(|(new, &old)| (old, new))
        .collect();
    let n_sent = sentences.len();
    for i in 0..n_sent {
        sentences[i].paragraph_idx = remap[&sentences[i].paragraph_idx];
    }
    for i in 0..n_sent {
        sentences[i].ends_paragraph =
            i + 1 >= n_sent || sentences[i + 1].paragraph_idx != sentences[i].paragraph_idx;
    }

    let word_count = tokens.len();
    let char_count = spoken_char_count(&tokens);
    let language_hint = detect_language(&text);
    let mut analysis = ScriptAnalysis {
        text,
        language_hint,
        tokens,
        sentences,
        word_count,
        char_count,
        paragraph_count: para_ids.len(),
        warnings: Vec::new(),
        director_tags: director_tag_count,
    };
    analysis.warnings = collect_warnings(&analysis);
    analysis
}

fn collect_warnings(a: &ScriptAnalysis) -> Vec<ScriptWarning> {
    let mut out = Vec::new();
    for s in &a.sentences {
        let n = s.token_end - s.token_start;
        if n > LONG_SENTENCE_WORDS {
            out.push(ScriptWarning {
                code: "long_sentence".to_string(),
                sentence_idx: Some(s.idx),
                message: format!(
                    "Sentence {} has {n} words. Long sentences sound rushed and make captions harder to read. Consider splitting it.",
                    s.idx + 1
                ),
            });
        }
    }
    if a.text.chars().any(is_digit_char) {
        out.push(ScriptWarning {
            code: "contains_numbers".to_string(),
            sentence_idx: None,
            message: "Numbers may be read differently than you expect. Preview the voice to check."
                .to_string(),
        });
    }
    if URL_RE.is_match(&a.text) {
        out.push(ScriptWarning {
            code: "contains_url_or_email".to_string(),
            sentence_idx: None,
            message: "URLs and email addresses are read out letter by letter. Consider spelling them out."
                .to_string(),
        });
    }
    if a.text.chars().any(|c| SYMBOLS.contains(c)) {
        out.push(ScriptWarning {
            code: "contains_symbols".to_string(),
            sentence_idx: None,
            message: "Symbols like $ % & @ may be read oddly. Preview the voice to check."
                .to_string(),
        });
    }
    if a.text.chars().any(is_emoji) {
        out.push(ScriptWarning {
            code: "contains_emoji".to_string(),
            sentence_idx: None,
            message: "Emoji are usually skipped by voices and may not render in captions."
                .to_string(),
        });
    }
    if a.word_count > VERY_LONG_SCRIPT_WORDS {
        out.push(ScriptWarning {
            code: "very_long_script".to_string(),
            sentence_idx: None,
            message: format!("{} words is a long script. Generation may take a while.", a.word_count),
        });
    }
    let counts = script_counts(&a.text);
    let names = [
        ("Hindi (Devanagari)", counts[1]),
        ("Tamil", counts[2]),
        ("Cyrillic", counts[3]),
        ("Latin", counts[0]),
    ];
    let present: Vec<&str> = names
        .iter()
        .filter(|&&(_, c)| c > 0)
        .map(|&(n, _)| n)
        .collect();
    if present.len() > 1 {
        let mixed = format!(
            "{} and {}",
            present[..present.len() - 1].join(", "),
            present[present.len() - 1]
        );
        let coverage = if present.len() == 2 {
            "both"
        } else {
            "all of them"
        };
        out.push(ScriptWarning {
            code: "mixed_scripts".to_string(),
            sentence_idx: None,
            message: format!(
                "Your script mixes {mixed} text. Pick a voice and font that cover {coverage}."
            ),
        });
    }
    out
}

// ------------------------------------------------------------------ synthesis units

#[derive(Debug, Clone)]
pub struct SynthUnit {
    pub sentence_idx: usize,
    pub token_start: usize,
    pub token_end: usize,
    pub text: String,
    pub mood: Option<String>,
    pub tts_text: Option<String>,
    pub pause_after: Option<f64>,
    pub ends_paragraph: bool,
    pub sentence_indices: Vec<usize>,
    pub emphasis_indices: Vec<usize>,
}

impl SynthUnit {
    pub fn all_sentences(&self) -> &[usize] {
        &self.sentence_indices
    }
}

fn best_split(tokens: &[Token], lo: usize, hi: usize) -> usize {
    let mid = (lo + hi) / 2;
    let mut best: Option<usize> = None;
    let mut best_dist: Option<usize> = None;
    for i in (lo + 1)..hi {
        let prev = tokens[i - 1].text.trim_end();
        if prev.ends_with([';', ':', '—', ',', '–']) {
            let dist = i.abs_diff(mid);
            if best_dist.map(|bd| dist < bd).unwrap_or(true) {
                best = Some(i);
                best_dist = Some(dist);
            }
        }
    }
    best.unwrap_or(mid)
}

fn split_range(tokens: &[Token], lo: usize, hi: usize, limit: usize) -> Vec<(usize, usize)> {
    if hi - lo <= limit {
        return vec![(lo, hi)];
    }
    let cut = best_split(tokens, lo, hi);
    let mut left = split_range(tokens, lo, cut, limit);
    left.extend(split_range(tokens, cut, hi, limit));
    left
}

pub fn synthesis_units(
    analysis: &ScriptAnalysis,
    limit: usize,
    expressive: bool,
    group_words: usize,
) -> Vec<SynthUnit> {
    let limit = limit.max(1);
    let mut base = Vec::new();
    let total_s = analysis.sentences.len();
    for s in &analysis.sentences {
        let mood = if s.mood.is_some() {
            s.mood.clone()
        } else if expressive {
            director::infer_mood(&s.text, s.idx == 0, s.idx + 1 == total_s).map(String::from)
        } else {
            None
        };
        let ranges = split_range(&analysis.tokens, s.token_start, s.token_end, limit);
        let n_ranges = ranges.len();
        for (i, (lo, hi)) in ranges.into_iter().enumerate() {
            let text = analysis.tokens[lo..hi]
                .iter()
                .map(|t| t.text.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            let is_last = i + 1 == n_ranges;
            let emphasis_indices = (lo..hi)
                .filter(|&idx| analysis.tokens[idx].emphasis)
                .collect();
            base.push(SynthUnit {
                sentence_idx: s.idx,
                token_start: lo,
                token_end: hi,
                text,
                mood: mood.clone(),
                tts_text: if n_ranges == 1 { s.tts_text.clone() } else { None },
                pause_after: if is_last { s.pause_after } else { None },
                ends_paragraph: if is_last { s.ends_paragraph } else { false },
                sentence_indices: vec![s.idx],
                emphasis_indices,
            });
        }
    }

    if !expressive || base.len() <= 1 {
        return base;
    }

    let mut grouped: Vec<SynthUnit> = Vec::new();
    for u in base {
        let can_merge = grouped.last().map(|prev| {
            !prev.ends_paragraph
                && prev.pause_after.is_none()
                && prev.mood == u.mood
                && u.sentence_idx != prev.sentence_idx
                && prev.sentence_indices.len() < 3
                && (u.token_end - prev.token_start) <= group_words
                && !prev.text.trim_end().ends_with(['?', '!', '…'])
                && !prev.text.trim_end().ends_with("...")
        }).unwrap_or(false);

        if can_merge {
            let prev = grouped.last_mut().unwrap();
            let prev_tts = prev.tts_text.as_deref().unwrap_or(&prev.text).to_string();
            let cur_tts = u.tts_text.as_deref().unwrap_or(&u.text).to_string();
            let merged_tts = if prev.tts_text.is_some() || u.tts_text.is_some() {
                Some(format!("{prev_tts} {cur_tts}"))
            } else {
                None
            };
            prev.token_end = u.token_end;
            prev.text = format!("{} {}", prev.text, u.text);
            prev.tts_text = merged_tts;
            prev.pause_after = u.pause_after;
            prev.ends_paragraph = u.ends_paragraph;
            prev.sentence_indices.extend(u.sentence_indices);
            prev.emphasis_indices.extend(u.emphasis_indices);
        } else {
            grouped.push(u);
        }
    }
    grouped
}
