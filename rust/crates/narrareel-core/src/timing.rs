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

fn fill_gaps(times: &[Option<(f64, f64)>], tokens: &[Token], span: (f64, f64)) -> Vec<(f64, f64)> {
    let weights = token_weights(tokens);
    let mut out = vec![(0.0, 0.0); times.len()];
    let mut i = 0usize;
    let mut prev_end = span.0;
    while i < times.len() {
        if let Some((s, e)) = times[i] {
            out[i] = (s, e);
            prev_end = e;
            i += 1;
            continue;
        }
        let mut j = i;
        while j < times.len() && times[j].is_none() {
            j += 1;
        }
        let mut next_start = if j < times.len() {
            times[j].unwrap().0
        } else {
            span.1
        };
        if next_start < prev_end {
            next_start = prev_end;
        }
        let total: f64 = weights[i..j].iter().sum::<f64>().max(1.0);
        let mut cursor = prev_end;
        for k in i..j {
            let share = (next_start - prev_end) * weights[k] / total;
            out[k] = (cursor, cursor + share);
            cursor += share;
        }
        prev_end = next_start;
        i = j;
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OpTag {
    Equal,
    Replace,
    Delete,
    Insert,
}

/// Compute global LCS-based diff opcodes matching Python's `difflib.SequenceMatcher.get_opcodes`.
fn sequence_opcodes(a: &[&str], b: &[&str]) -> Vec<(OpTag, usize, usize, usize, usize)> {
    let m = a.len();
    let n = b.len();
    let cols = n + 1;
    let mut dp = vec![0u32; (m + 1) * cols];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            dp[i * cols + j] = if a[i] == b[j] {
                dp[(i + 1) * cols + (j + 1)] + 1
            } else {
                dp[(i + 1) * cols + j].max(dp[i * cols + (j + 1)])
            };
        }
    }

    // Extract contiguous matching blocks (ai, bj, len).
    let mut blocks: Vec<(usize, usize, usize)> = Vec::new();
    let (mut i, mut j) = (0usize, 0usize);
    while i < m && j < n {
        if a[i] == b[j] {
            let (ai, bj) = (i, j);
            while i < m && j < n && a[i] == b[j] {
                i += 1;
                j += 1;
            }
            blocks.push((ai, bj, i - ai));
        } else if dp[(i + 1) * cols + j] >= dp[i * cols + (j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    blocks.push((m, n, 0));

    let mut ops = Vec::new();
    let (mut cur_i, mut cur_j) = (0usize, 0usize);
    for (ai, bj, size) in blocks {
        if cur_i < ai && cur_j < bj {
            ops.push((OpTag::Replace, cur_i, ai, cur_j, bj));
        } else if cur_i < ai {
            ops.push((OpTag::Delete, cur_i, ai, cur_j, bj));
        } else if cur_j < bj {
            ops.push((OpTag::Insert, cur_i, ai, cur_j, bj));
        }
        cur_i = ai + size;
        cur_j = bj + size;
        if size > 0 {
            ops.push((OpTag::Equal, ai, cur_i, bj, cur_j));
        }
    }
    ops
}

pub fn map_words_to_tokens(
    tokens: &[Token],
    engine_words: &[(String, f64, f64)],
    span: (f64, f64),
) -> Vec<(f64, f64)> {
    if tokens.is_empty() {
        return Vec::new();
    }
    let ew: Vec<(String, f64, f64)> = engine_words
        .iter()
        .filter_map(|(w, s, e)| {
            let folded = fold(w);
            if folded.is_empty() {
                None
            } else {
                Some((folded, *s, *e))
            }
        })
        .collect();
    if ew.is_empty() {
        return fill_gaps(&vec![None; tokens.len()], tokens, span);
    }

    let a: Vec<&str> = tokens.iter().map(|t| t.norm.as_str()).collect();
    let b: Vec<&str> = ew.iter().map(|(w, _, _)| w.as_str()).collect();
    let mut times: Vec<Option<(f64, f64)>> = vec![None; tokens.len()];
    let mut extra_after: HashMap<usize, f64> = HashMap::new();

    for (tag, i1, i2, j1, j2) in sequence_opcodes(&a, &b) {
        match tag {
            OpTag::Equal => {
                for k in 0..(i2 - i1) {
                    times[i1 + k] = Some((ew[j1 + k].1, ew[j1 + k].2));
                }
            }
            OpTag::Replace => {
                if i2 - i1 == j2 - j1 {
                    for k in 0..(i2 - i1) {
                        times[i1 + k] = Some((ew[j1 + k].1, ew[j1 + k].2));
                    }
                } else {
                    let start = ew[j1].1;
                    let end = ew[j2 - 1].2;
                    let w = token_weights(&tokens[i1..i2]);
                    let total: f64 = w.iter().sum::<f64>().max(1.0);
                    let mut cursor = start;
                    for k in 0..(i2 - i1) {
                        let share = (end - start) * w[k] / total;
                        times[i1 + k] = Some((cursor, cursor + share));
                        cursor += share;
                    }
                }
            }
            OpTag::Insert if i1 > 0 => {
                let end = ew[j2 - 1].2;
                extra_after
                    .entry(i1 - 1)
                    .and_modify(|cur| *cur = cur.max(end))
                    .or_insert(end);
            }
            _ => {}
        }
    }

    for (idx, end) in extra_after {
        if let Some((s, e)) = times[idx] {
            times[idx] = Some((s, e.max(end)));
        }
    }

    fill_gaps(&times, tokens, span)
}

/// Map native/aligned word timestamps back onto exact script tokens using global sequence alignment.
#[allow(clippy::too_many_arguments)]
pub fn native_timings(
    tokens: &[Token],
    first_token_idx: usize,
    raw_words: &[(String, f64, f64)],
    clip_start: f64,
    trim_offset: f64,
    tempo: f64,
    clip_duration: f64,
    source: &str,
) -> Vec<WordTiming> {
    if tokens.is_empty() {
        return Vec::new();
    }
    let clip_end = clip_start + clip_duration;
    let safe_tempo = if tempo.is_finite() && tempo > 1e-6 {
        tempo
    } else {
        1.0
    };
    let to_final = |t: f64| -> f64 {
        (clip_start + (t - trim_offset) / safe_tempo).clamp(clip_start, clip_end)
    };
    let moved: Vec<(String, f64, f64)> = raw_words
        .iter()
        .map(|(w, s, e)| (w.clone(), to_final(*s), to_final(*e)))
        .collect();
    let spans = map_words_to_tokens(tokens, &moved, (clip_start, clip_end));
    tokens
        .iter()
        .zip(spans)
        .enumerate()
        .map(|(k, (tok, (s, e)))| WordTiming {
            token_idx: first_token_idx + k,
            text: tok.text.clone(),
            start: s,
            end: e,
            source: source.to_string(),
        })
        .collect()
}

pub fn enforce_quality(
    words: &[WordTiming],
    limits: Option<&[(f64, f64)]>,
    min_duration: f64,
) -> Vec<WordTiming> {
    let n = words.len();
    if n == 0 {
        return Vec::new();
    }
    let effective_limits = limits.filter(|l| !l.is_empty());
    let mut starts: Vec<f64> = words.iter().map(|w| w.start).collect();
    let mut ends: Vec<f64> = words.iter().map(|w| w.end).collect();
    let lo: Vec<f64> = (0..n)
        .map(|i| {
            effective_limits
                .and_then(|l| l.get(i))
                .map(|x| x.0)
                .unwrap_or(f64::NEG_INFINITY)
        })
        .collect();
    let hi: Vec<f64> = (0..n)
        .map(|i| {
            effective_limits
                .and_then(|l| l.get(i))
                .map(|x| x.1)
                .unwrap_or(f64::INFINITY)
        })
        .collect();

    let mut prev_end = f64::NEG_INFINITY;
    for i in 0..n {
        starts[i] = starts[i].max(prev_end).max(lo[i]);
        ends[i] = ends[i].max(starts[i] + min_duration);
        prev_end = ends[i];
    }

    let mut next_start = f64::INFINITY;
    for i in (0..n).rev() {
        ends[i] = ends[i].min(next_start).min(hi[i]);
        starts[i] = starts[i].min(ends[i] - min_duration);
        if lo[i].is_finite() {
            starts[i] = starts[i].max(lo[i]);
        }
        starts[i] = starts[i].max(0.0);
        next_start = starts[i];
    }

    for i in 1..n {
        if starts[i] < ends[i - 1] {
            ends[i - 1] = starts[i];
        }
    }

    words
        .iter()
        .enumerate()
        .map(|(i, w)| WordTiming {
            token_idx: w.token_idx,
            text: w.text.clone(),
            start: starts[i],
            end: ends[i].max(starts[i]),
            source: w.source.clone(),
        })
        .collect()
}
