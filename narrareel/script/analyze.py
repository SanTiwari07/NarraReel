"""Script analysis: normalise, split into sentences and words, count, warn.

Pure Python, no network, no ML. See WHAT_TO_DO.md section 5.1.
"""

from __future__ import annotations

import re
import unicodedata
from dataclasses import dataclass

from ..models import ScriptAnalysis, ScriptWarning, Sentence, Token
from . import director

TERMINATORS = ".!?…।॥"
_TERM_RUN = re.compile(r"[.!?…।॥]+[\"'”’)\]»]*(?=\s|$)")
_EMPHASIS = re.compile(r"\*(?=\S)([^*\n]*?\S)\*")
_URL = re.compile(r"(https?://|www\.)\S+|\b[\w.+-]+@[\w-]+\.[\w.-]+\b", re.IGNORECASE)

# Never end a sentence after these.
_NEVER_SPLIT = {"mr.", "mrs.", "ms.", "dr.", "prof.", "st.", "vs.", "e.g.", "i.e.", "u.s.", "u.k."}
# End a sentence after these only when the next word is capitalised.
_SPLIT_IF_CAPITAL = {"etc.", "a.m.", "p.m."}

SYMBOLS = set("$%&@#→+=<>^~|\\€£¥₹©®™")

LONG_SENTENCE_WORDS = 35
SPLIT_FOR_SYNTH_WORDS = 60
VERY_LONG_SCRIPT_WORDS = 3000


# ------------------------------------------------------------------ helpers


def normalize_text(text: str) -> str:
    """NFC, LF line endings, collapsed spaces, at most one blank line between paragraphs."""
    text = unicodedata.normalize("NFC", text)
    text = text.replace("\r\n", "\n").replace("\r", "\n")
    text = text.replace(" ", " ").replace("​", "").replace("﻿", "")
    lines = [re.sub(r"[ \t]+", " ", ln).strip() for ln in text.split("\n")]
    text = "\n".join(lines)
    text = re.sub(r"\n{3,}", "\n\n", text)
    return text.strip("\n")


def _is_wordlike(token: str) -> bool:
    return any(ch.isalnum() for ch in token)


def fold(token: str) -> str:
    """Lower-case, strip punctuation, drop accents from Latin letters (keeps Devanagari marks)."""
    out: list[str] = []
    for ch in unicodedata.normalize("NFKD", token):
        if unicodedata.combining(ch):
            if out and out[-1].isascii():
                continue  # accent on a Latin letter
            out.append(ch)
        elif ch.isalnum():
            out.append(ch.lower())
        elif unicodedata.category(ch) in ("Mn", "Mc"):
            out.append(ch)
    return "".join(out)


def _is_emoji(ch: str) -> bool:
    cp = ord(ch)
    return (
        0x1F300 <= cp <= 0x1FAFF
        or 0x2600 <= cp <= 0x27BF
        or 0x1F000 <= cp <= 0x1F2FF
        or cp in (0x2B50, 0x2B55, 0x231A, 0x231B, 0x203C, 0x2049)
    )


def _script_counts(text: str) -> dict[str, int]:
    """Count letters by script, keyed by the corresponding language hint."""
    # Insertion order preserves the existing preference for Latin, then Devanagari, on ties.
    counts = {"en": 0, "hi": 0, "ta": 0, "ru": 0}
    for ch in text:
        if not ch.isalpha():
            continue
        if ch.isascii() or "À" <= ch <= "ɏ":
            counts["en"] += 1
        elif "ऀ" <= ch <= "ॿ":
            counts["hi"] += 1
        elif "஀" <= ch <= "௿":
            counts["ta"] += 1
        elif "\u0400" <= ch <= "\u04ff":  # Cyrillic
            counts["ru"] += 1
    return counts


def detect_language(text: str) -> str:
    """Return the dominant script's hint (``en``, ``hi``, ``ta``, ``ru``) or ``unknown``."""
    counts = _script_counts(text)
    language = max(counts, key=counts.__getitem__)
    return language if counts[language] else "unknown"


def _strip_emphasis(text: str) -> tuple[str, list[tuple[int, int]], list[int]]:
    """Remove ``*word*`` markers; return clean text, emphasis spans and removed char indices."""
    spans: list[tuple[int, int]] = []
    removed: list[int] = []
    out: list[str] = []
    last = 0
    length = 0
    for m in _EMPHASIS.finditer(text):
        out.append(text[last : m.start()])
        length += m.start() - last
        removed.append(m.start())
        inner = m.group(1)
        spans.append((length, length + len(inner)))
        out.append(inner)
        length += len(inner)
        removed.append(m.end() - 1)
        last = m.end()
    out.append(text[last:])
    return "".join(out), spans, removed


def _shift_cues(cues: list[director.DirectorCue], removed: list[int]) -> list[director.DirectorCue]:
    if not cues or not removed:
        return cues
    shifted: list[director.DirectorCue] = []
    for c in cues:
        delta = sum(1 for r in removed if r < c.pos)
        shifted.append(director.DirectorCue(max(0, c.pos - delta), c.kind, c.value))
    return shifted


# --------------------------------------------------------- sentence splitting


def _split_line(line: str) -> list[tuple[int, int]]:
    """Return (start, end) spans of sentences inside one line."""
    spans: list[tuple[int, int]] = []
    start = 0
    for m in _TERM_RUN.finditer(line):
        end = m.end()
        run = m.group()
        core = run.rstrip("\"'”’)]»")
        rest = line[end:].lstrip()
        # Quotes do not determine capitalization: look at the text inside them,
        # including nested quotes, without changing the original sentence spans.
        nxt = rest.lstrip("\"'“‘«")[:1]
        ws = max(line.rfind(" ", 0, m.start()), -1)
        word = line[ws + 1 : end].lstrip("\"'“‘([«")
        word_l = word.lower().rstrip("\"'”’)]»")

        if "…" in core or core.endswith("..") or len(core) >= 2 and set(core) == {"."}:
            if nxt and nxt.islower():
                continue
        elif core == ".":
            if word_l in _NEVER_SPLIT:
                continue
            if word_l in _SPLIT_IF_CAPITAL and not (nxt and nxt.isupper()):
                continue
            initial = word.rstrip("\"'”’)]»")
            if (
                len(initial) == 2
                and initial[0].isalpha()
                and initial[0].isupper()
                and initial[1] == "."
                and nxt and nxt.isupper()
            ):
                continue  # initials: "J. K. Rowling", "А. С. Пушкин"
            if re.fullmatch(r"\d+\.", word_l) and line[start:ws + 1].strip() == "" and nxt:
                continue  # list marker: "1. First"
        spans.append((start, end))
        start = end
        while start < len(line) and line[start] == " ":
            start += 1
    if start < len(line) and line[start:].strip():
        spans.append((start, len(line)))
    return spans


def _ends_with_terminator(text: str) -> bool:
    return text.rstrip("\"'”’)]»").endswith(tuple(TERMINATORS))


@dataclass
class _Seg:
    start: int
    end: int
    para: int


def _segments(text: str) -> list[_Seg]:
    segs: list[_Seg] = []
    offset = 0
    para = -1
    new_para = True
    for line in text.split("\n"):
        base = offset
        offset += len(line) + 1
        if not line.strip():
            new_para = True
            continue
        if new_para:
            para += 1
            new_para = False
        for s, e in _split_line(line):
            segs.append(_Seg(base + s, base + e, para))
    return segs


def _merge_fragments(text: str, segs: list[_Seg]) -> list[_Seg]:
    merged: list[_Seg] = []
    for seg in segs:
        body = text[seg.start : seg.end]
        words = [w for w in body.split() if _is_wordlike(w)]
        if (
            merged
            and merged[-1].para == seg.para
            and len(words) < 2
            and not _ends_with_terminator(body)
        ):
            merged[-1].end = seg.end
        else:
            merged.append(_Seg(seg.start, seg.end, seg.para))
    return merged


# ------------------------------------------------------------------- main API


def spoken_char_count(tokens: list[Token]) -> int:
    """Count letters, digits and combining marks consistently for duration estimates."""
    return sum(
        1
        for t in tokens
        for ch in t.text
        if ch.isalnum() or unicodedata.category(ch) in ("Mn", "Mc")
    )


def analyze_script(raw: str) -> ScriptAnalysis:
    """Analyse a script. An empty script yields an empty analysis (callers decide how to react)."""
    text = normalize_text(raw)
    text, cues = director.strip_director_tags(text)
    text, emphasis_spans, removed_stars = _strip_emphasis(text)
    cues = _shift_cues(cues, removed_stars)

    segs = _merge_fragments(text, _segments(text))
    tokens: list[Token] = []
    sentences: list[Sentence] = []
    warnings: list[ScriptWarning] = []

    active_mood: str | None = None
    last_para: int | None = None
    cue_idx = 0

    for seg_i, seg in enumerate(segs):
        if last_para is not None and seg.para != last_para:
            active_mood = None  # reset mood cleanly at paragraph boundaries
        last_para = seg.para
        # Advance mood cues up to the start of this segment (or right inside its opening).
        while cue_idx < len(cues) and cues[cue_idx].pos <= seg.start:
            if cues[cue_idx].kind == "mood":
                active_mood = None if cues[cue_idx].value == "neutral" else cues[cue_idx].value
            cue_idx += 1
        # Check if a mood cue sits inside this segment (prefer the first mood cue in the segment).
        seg_mood = active_mood
        pause_after: float | None = None
        for c in cues:
            if seg.start < c.pos <= seg.end:
                if c.kind == "mood":
                    active_mood = None if c.value == "neutral" else c.value
                    seg_mood = active_mood
                elif c.kind == "pause":
                    pause_after = float(c.value)
        # Also attach a pause cue placed right after this segment's end before the next segment.
        for c in cues:
            if c.kind == "pause" and seg.end <= c.pos <= seg.end + 2:
                pause_after = float(c.value)

        sidx = len(sentences)
        t_start = len(tokens)
        pending_prefix = ""
        for m in re.finditer(r"\S+", text[seg.start : seg.end]):
            s = seg.start + m.start()
            e = seg.start + m.end()
            raw_tok = m.group()
            if not _is_wordlike(raw_tok):
                # Pure punctuation / emoji: attach to the previous word for display.
                if len(tokens) > t_start:
                    prev = tokens[-1]
                    tokens[-1] = prev.model_copy(update={"text": f"{prev.text} {raw_tok}", "end_char": e})
                else:
                    pending_prefix = f"{pending_prefix}{raw_tok} "
                continue
            tok_text = pending_prefix + raw_tok
            pending_prefix = ""
            emphasis = any(a <= s < b for a, b in emphasis_spans)
            tokens.append(
                Token(
                    text=tok_text,
                    norm=fold(raw_tok),
                    start_char=s,
                    end_char=e,
                    sentence_idx=sidx,
                    emphasis=emphasis,
                )
            )
        if len(tokens) == t_start:
            continue  # nothing speakable in this segment (e.g. only "...")
        raw_seg = text[seg.start : seg.end]
        clean_seg = raw_seg.replace("\n", " ").strip()
        # Include a trailing reaction at line/script end without stealing a cue that opens the next sentence.
        next_start = segs[seg_i + 1].start if seg_i + 1 < len(segs) else None
        is_trailing_gap = seg.end < len(text) and text[seg.end] == " " and next_start != seg.end + 1
        react_end = seg.end + 1 if is_trailing_gap else seg.end
        tts_text = director.inject_reactions(raw_seg, seg.start, react_end, cues)
        if tts_text:
            tts_text = tts_text.replace("\n", " ").strip()
        sentences.append(
            Sentence(
                idx=sidx,
                text=clean_seg,
                paragraph_idx=seg.para,
                token_start=t_start,
                token_end=len(tokens),
                mood=seg_mood,
                pause_after=pause_after,
                tts_text=tts_text,
            )
        )
        # keep paragraph indices dense and mark paragraph ends
    # Re-number paragraphs densely (a paragraph of only punctuation could have been skipped)
    para_ids = sorted({s.paragraph_idx for s in sentences})
    remap = {old: new for new, old in enumerate(para_ids)}
    for i, s in enumerate(sentences):
        s.paragraph_idx = remap[s.paragraph_idx]
        nxt = sentences[i + 1] if i + 1 < len(sentences) else None
        s.ends_paragraph = nxt is None or remap[nxt.paragraph_idx] != s.paragraph_idx

    word_count = len(tokens)
    char_count = spoken_char_count(tokens)
    analysis = ScriptAnalysis(
        text=text,
        language_hint=detect_language(text),
        tokens=tokens,
        sentences=sentences,
        word_count=word_count,
        char_count=char_count,
        paragraph_count=len(para_ids),
        warnings=warnings,
        director_tags=len(cues),
    )
    analysis.warnings.extend(_collect_warnings(analysis))
    return analysis


def _collect_warnings(a: ScriptAnalysis) -> list[ScriptWarning]:
    out: list[ScriptWarning] = []
    for s in a.sentences:
        n = s.token_end - s.token_start
        if n > LONG_SENTENCE_WORDS:
            out.append(
                ScriptWarning(
                    code="long_sentence",
                    sentence_idx=s.idx,
                    message=(
                        f"Sentence {s.idx + 1} has {n} words. Long sentences sound rushed and make "
                        "captions harder to read. Consider splitting it."
                    ),
                )
            )
    text = a.text
    if any(ch.isdigit() for ch in text):
        out.append(
            ScriptWarning(
                code="contains_numbers",
                message="Numbers may be read differently than you expect. Preview the voice to check.",
            )
        )
    if _URL.search(text):
        out.append(
            ScriptWarning(
                code="contains_url_or_email",
                message="URLs and email addresses are read out letter by letter. Consider spelling them out.",
            )
        )
    if any(ch in SYMBOLS for ch in text):
        out.append(
            ScriptWarning(
                code="contains_symbols",
                message="Symbols like $ % & @ may be read oddly. Preview the voice to check.",
            )
        )
    if any(_is_emoji(ch) for ch in text):
        out.append(
            ScriptWarning(
                code="contains_emoji",
                message="Emoji are usually skipped by voices and may not render in captions.",
            )
        )
    if a.word_count > VERY_LONG_SCRIPT_WORDS:
        out.append(
            ScriptWarning(
                code="very_long_script",
                message=f"{a.word_count} words is a long script. Generation may take a while.",
            )
        )
    counts = _script_counts(text)
    names = {"hi": "Hindi (Devanagari)", "ta": "Tamil", "ru": "Cyrillic", "en": "Latin"}
    scripts = [name for language, name in names.items() if counts[language]]
    if len(scripts) > 1:
        mixed = f"{', '.join(scripts[:-1])} and {scripts[-1]}"
        coverage = "both" if len(scripts) == 2 else "all of them"
        out.append(
            ScriptWarning(
                code="mixed_scripts",
                message=f"Your script mixes {mixed} text. Pick a voice and font that cover {coverage}.",
            )
        )
    return out


# ----------------------------------------------------------- synthesis units


@dataclass(frozen=True)
class SynthUnit:
    """A piece of text sent to a TTS engine in one call (a sentence, part of a long one, or a beat)."""

    sentence_idx: int
    token_start: int
    token_end: int  # exclusive
    text: str
    mood: str | None = None
    tts_text: str | None = None
    pause_after: float | None = None
    ends_paragraph: bool = False
    sentence_indices: tuple[int, ...] = ()
    emphasis_indices: tuple[int, ...] = ()

    @property
    def all_sentences(self) -> tuple[int, ...]:
        return self.sentence_indices or (self.sentence_idx,)


_BREAK_ENDINGS = (";", ":", "—", ",", "–")


def _best_split(tokens: list[Token], lo: int, hi: int) -> int:
    """Index in (lo, hi) at which to split so both halves stay balanced; prefers punctuation."""
    mid = (lo + hi) // 2
    best = None
    best_dist = None
    for i in range(lo + 1, hi):
        prev = tokens[i - 1].text.rstrip()
        if prev.endswith(_BREAK_ENDINGS):
            dist = abs(i - mid)
            if best_dist is None or dist < best_dist:
                best, best_dist = i, dist
    return best if best is not None else mid


def _split_range(tokens: list[Token], lo: int, hi: int, limit: int) -> list[tuple[int, int]]:
    if hi - lo <= limit:
        return [(lo, hi)]
    cut = _best_split(tokens, lo, hi)
    return _split_range(tokens, lo, cut, limit) + _split_range(tokens, cut, hi, limit)


def synthesis_units(
    analysis: ScriptAnalysis,
    limit: int = SPLIT_FOR_SYNTH_WORDS,
    *,
    expressive: bool = False,
    group_words: int = 34,
) -> list[SynthUnit]:
    """Sentences (split if over ``limit`` words), or natural thought groups when ``expressive``."""
    base: list[SynthUnit] = []
    total_s = len(analysis.sentences)
    for s in analysis.sentences:
        mood = s.mood
        if expressive and mood is None:
            mood = director.infer_mood(s.text, is_first=s.idx == 0, is_last=s.idx == total_s - 1)
        ranges = _split_range(analysis.tokens, s.token_start, s.token_end, limit)
        for i, (lo, hi) in enumerate(ranges):
            text = " ".join(t.text for t in analysis.tokens[lo:hi])
            is_last_part = i == len(ranges) - 1
            emph = tuple(idx for idx in range(lo, hi) if analysis.tokens[idx].emphasis)
            base.append(
                SynthUnit(
                    s.idx,
                    lo,
                    hi,
                    text,
                    mood=mood,
                    tts_text=s.tts_text if len(ranges) == 1 else None,
                    pause_after=s.pause_after if is_last_part else None,
                    ends_paragraph=s.ends_paragraph if is_last_part else False,
                    sentence_indices=(s.idx,),
                    emphasis_indices=emph,
                )
            )

    if not expressive or len(base) <= 1:
        return base

    # Group consecutive short sentences that share the same mood and paragraph (no explicit pause).
    grouped: list[SynthUnit] = []
    for u in base:
        if (
            grouped
            and not grouped[-1].ends_paragraph
            and grouped[-1].pause_after is None
            and grouped[-1].mood == u.mood
            and u.sentence_idx != grouped[-1].sentence_idx
            and len(grouped[-1].all_sentences) < 3
            and (u.token_end - grouped[-1].token_start) <= group_words
            and not grouped[-1].text.rstrip().endswith(("?", "!", "...", "…"))
        ):
            prev = grouped[-1]
            prev_tts = prev.tts_text or prev.text
            cur_tts = u.tts_text or u.text
            merged_tts = f"{prev_tts} {cur_tts}" if (prev.tts_text or u.tts_text) else None
            grouped[-1] = SynthUnit(
                prev.sentence_idx,
                prev.token_start,
                u.token_end,
                f"{prev.text} {u.text}",
                mood=prev.mood,
                tts_text=merged_tts,
                pause_after=u.pause_after,
                ends_paragraph=u.ends_paragraph,
                sentence_indices=prev.all_sentences + u.all_sentences,
                emphasis_indices=prev.emphasis_indices + u.emphasis_indices,
            )
        else:
            grouped.append(u)
    return grouped
