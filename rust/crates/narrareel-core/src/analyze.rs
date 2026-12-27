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
