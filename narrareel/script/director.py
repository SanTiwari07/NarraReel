"""Zero-AI script emotion, reaction and pacing director.

Parses inline bracketed cues such as ``[excited]``, ``[suspense]``, ``[chuckle]``, ``[sigh]``,
and ``[pause 0.5s]``. Director tags guide voice delivery and pacing and are always stripped from
captions, subtitles, and word counts.
"""

from __future__ import annotations

import re
from dataclasses import dataclass

MOOD_TAGS: frozenset[str] = frozenset(
    {
        "curious",
        "suspense",
        "whisper",
        "excited",
        "warm",
        "calm",
        "dramatic",
        "sad",
        "neutral",
    }
)

REACTION_TAGS: frozenset[str] = frozenset(
    {
        "chuckle",
        "laugh",
        "sigh",
        "gasp",
        "cough",
        "clear throat",
    }
)

DEFAULT_PAUSE_SECONDS = 0.55
MIN_PAUSE_SECONDS = 0.15
MAX_PAUSE_SECONDS = 3.0

_MOOD_ALT = "|".join(sorted(MOOD_TAGS, key=len, reverse=True))
_REACTION_ALT = "|".join(sorted(REACTION_TAGS, key=len, reverse=True))
# Exact full-bracket matcher so only complete [tag] tokens are matched.
DIRECTOR_TAG_RE = re.compile(
    rf"\[(?:(?P<mood>{_MOOD_ALT})|(?P<reaction>{_REACTION_ALT})|pause(?:\s+(?P<sec>\d+(?:\.\d+)?)s?)?)\]",
    re.IGNORECASE,
)


@dataclass(frozen=True)
class DirectorCue:
    """One parsed cue anchored to a character offset in the clean (tag-free) script."""

    pos: int
    kind: str  # "mood" | "reaction" | "pause"
    value: str  # mood name, "[chuckle]", or seconds string


def strip_director_tags(text: str) -> tuple[str, list[DirectorCue]]:
    """Remove recognized ``[mood]``, ``[reaction]``, and ``[pause]`` tags.

    Returns ``(clean_text, cues)`` where each cue's ``pos`` is its character offset inside
    ``clean_text``. Whitespace left behind by removed tags is collapsed cleanly without altering
    newlines or paragraph breaks.
    """
    if "[" not in text:
        return text, []

    out: list[str] = []
    cues: list[DirectorCue] = []
    last = 0
    clean_len = 0

    for m in DIRECTOR_TAG_RE.finditer(text):
        chunk = text[last : m.start()]
        # Avoid double spaces when a tag sat between two spaces.
        if out and out[-1].endswith(" ") and chunk.startswith(" "):
            chunk = chunk[1:]
        out.append(chunk)
        clean_len += len(chunk)

        if m.group("mood"):
            cues.append(DirectorCue(clean_len, "mood", m.group("mood").lower()))
        elif m.group("reaction"):
            tag = m.group("reaction").lower()
            cues.append(DirectorCue(clean_len, "reaction", f"[{tag}]"))
        else:
            sec_raw = m.group("sec")
            sec = float(sec_raw) if sec_raw else DEFAULT_PAUSE_SECONDS
            sec = min(MAX_PAUSE_SECONDS, max(MIN_PAUSE_SECONDS, sec))
            cues.append(DirectorCue(clean_len, "pause", f"{sec:.3f}"))

        last = m.end()
        # Trim one space immediately following a standalone tag at the start of a line or after space.
        if last < len(text) and text[last] == " ":
            prev_ch = "".join(out)[-1:] if out else ""
            if not prev_ch or prev_ch in ("\n", " "):
                last += 1

    tail = text[last:]
    if out and out[-1].endswith(" ") and tail.startswith(" "):
        tail = tail[1:]
    out.append(tail)

    cleaned = "".join(out)
    # Tidy trailing spaces before newlines without shifting cue offsets meaningfully.
    if not cues:
        return cleaned, []
    return cleaned, cues


def inject_reactions(segment_text: str, seg_start: int, seg_end: int, cues: list[DirectorCue]) -> str | None:
    """Re-insert reaction tags (e.g. ``[chuckle]``) into ``segment_text`` for Turbo synthesis.

    Returns ``None`` if this segment contains no reaction cues.
    """
    relevant = [c for c in cues if c.kind == "reaction" and seg_start <= c.pos <= seg_end]
    if not relevant:
        return None
    pieces: list[str] = []
    cursor = 0
    for cue in relevant:
        rel = max(0, min(len(segment_text), cue.pos - seg_start))
        if rel > cursor:
            pieces.append(segment_text[cursor:rel])
        prefix = "" if (not pieces or pieces[-1].endswith((" ", "\n"))) else " "
        pieces.append(f"{prefix}{cue.value}")
        if rel < len(segment_text) and not segment_text[rel].startswith((" ", "\n", ",", ".", "!", "?")):
            pieces.append(" ")
        cursor = rel
    if cursor < len(segment_text):
        pieces.append(segment_text[cursor:])
    return re.sub(r"[ \t]{2,}", " ", "".join(pieces)).strip()


def infer_mood(text: str, *, is_first: bool = False, is_last: bool = False) -> str | None:
    """Lightweight zero-AI mood inference from punctuation & phrasing when no explicit tag is set."""
    s = text.strip()
    if not s:
        return None
    words = s.split()
    if "..." in s or "…" in s:
        return "suspense"
    if s.endswith("!") or s.endswith('!"') or s.endswith("!”"):
        return "excited"
    if s.endswith("?") or s.endswith('?"') or s.endswith("?”"):
        return "curious"
    if len(words) <= 5 and not is_last:
        return "dramatic"
    if is_first:
        return "curious"
    if is_last:
        return "warm"
    return None
