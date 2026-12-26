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


# ------------------------------------------------------------------ engine profiles

# (exaggeration, cfg_weight) pairs verified in local listening auditions.
_CHATTERBOX_MOODS: dict[str, tuple[float, float]] = {
    "curious": (0.55, 0.45),
    "suspense": (0.26, 0.62),
    "whisper": (0.22, 0.65),
    "excited": (0.82, 0.28),
    "warm": (0.46, 0.48),
    "calm": (0.30, 0.55),
    "dramatic": (0.72, 0.34),
    "sad": (0.28, 0.58),
    "neutral": (0.45, 0.50),
}

# Subtle tempo multipliers for expressive pacing (safe range for FFmpeg atempo).
_MOOD_TEMPO: dict[str, float] = {
    "curious": 1.00,
    "suspense": 0.94,
    "whisper": 0.92,
    "excited": 1.05,
    "warm": 0.98,
    "calm": 0.96,
    "dramatic": 0.97,
    "sad": 0.93,
    "neutral": 1.00,
}

# Edge standard Neural prosody deltas: (rate_pct, pitch_hz, volume_pct)
_EDGE_MOOD_DELTAS: dict[str, tuple[int, int, int]] = {
    "curious": (0, 2, 0),
    "suspense": (-7, -4, -5),
    "whisper": (-9, -5, -8),
    "excited": (6, 5, 5),
    "warm": (-2, 0, 0),
    "calm": (-4, -2, -2),
    "dramatic": (-2, 2, 3),
    "sad": (-6, -4, -4),
    "neutral": (0, 0, 0),
}

# Gentle mood-aware EQ filters (no aggressive compression so dynamics stay alive).
_MOOD_EQ: dict[str, str] = {
    "curious": "highpass=f=75,equalizer=f=3200:t=q:w=1.2:g=0.8",
    "suspense": "highpass=f=70,equalizer=f=240:t=q:w=1.1:g=1.5,equalizer=f=4500:t=q:w=1.2:g=-1.2",
    "whisper": "highpass=f=70,equalizer=f=220:t=q:w=1.1:g=1.8,equalizer=f=5000:t=q:w=1.2:g=-1.5",
    "excited": "highpass=f=85,equalizer=f=3800:t=q:w=1.2:g=1.6",
    "warm": "highpass=f=75,equalizer=f=260:t=q:w=1.1:g=1.0,equalizer=f=3500:t=q:w=1.2:g=0.6",
    "calm": "highpass=f=75,equalizer=f=250:t=q:w=1.1:g=0.8,equalizer=f=4200:t=q:w=1.2:g=-0.6",
    "dramatic": "highpass=f=75,equalizer=f=220:t=q:w=1.1:g=1.2,equalizer=f=3400:t=q:w=1.2:g=1.1",
    "sad": "highpass=f=70,equalizer=f=230:t=q:w=1.1:g=1.2,equalizer=f=4200:t=q:w=1.2:g=-1.0",
    "neutral": "highpass=f=75",
}


def chatterbox_params(mood: str | None, base_energy: float) -> tuple[float, float]:
    """Blend mood target with user's base energy slider so both stay responsive."""
    e = min(1.0, max(0.0, base_energy))
    base_exag, base_cfg = 0.3 + 0.6 * e, 0.6 - 0.3 * e
    if not mood or mood not in _CHATTERBOX_MOODS:
        return base_exag, base_cfg
    m_exag, m_cfg = _CHATTERBOX_MOODS[mood]
    # 75% mood direction + 25% user slider bias around 0.5 neutral.
    bias = (e - 0.5) * 0.25
    exag = min(0.95, max(0.18, m_exag + bias))
    cfg = min(0.75, max(0.22, m_cfg - bias * 0.5))
    return round(exag, 3), round(cfg, 3)


def mood_tempo(mood: str | None) -> float:
    return _MOOD_TEMPO.get(mood or "", 1.0)


def edge_mood_prosody(mood: str | None, base_energy: float, speed: float) -> tuple[str, str, str]:
    e = min(1.0, max(0.0, base_energy))
    rate_pct = round((speed - 1.0) * 100 + (-3 + 7 * e))
    pitch_hz = round(-4 + 10 * e)
    volume_pct = round(-5 + 10 * e)
    if mood and mood in _EDGE_MOOD_DELTAS:
        dr, dp, dv = _EDGE_MOOD_DELTAS[mood]
        rate_pct = max(-40, min(80, rate_pct + dr))
        pitch_hz = max(-15, min(15, pitch_hz + dp))
        volume_pct = max(-20, min(20, volume_pct + dv))
    return f"{rate_pct:+d}%", f"{pitch_hz:+d}Hz", f"{volume_pct:+d}%"


def mood_eq_filter(mood: str | None) -> str | None:
    if not mood:
        return None
    return _MOOD_EQ.get(mood)


def expressive_pause_default(
    text: str,
    mood: str | None,
    *,
    ends_paragraph: bool = False,
    explicit_pause: float | None = None,
) -> float:
    """Context-aware natural pause after a spoken unit."""
    if explicit_pause is not None:
        return min(MAX_PAUSE_SECONDS, max(MIN_PAUSE_SECONDS, explicit_pause))
    if ends_paragraph:
        return 0.78
    s = text.strip()
    if mood in ("suspense", "whisper"):
        return 0.62
    if "..." in s or "…" in s:
        return 0.58
    if s.endswith("?") or s.endswith('?"') or s.endswith("?”"):
        return 0.48
    if s.endswith("!") or s.endswith('!"') or s.endswith("!”"):
        return 0.42
    if mood == "dramatic":
        return 0.50
    return 0.34
