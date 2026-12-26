"""Zero-AI script emotion, reaction and conversational pacing director.

Parses inline bracketed cues such as ``[relief]``, ``[discovery]``, ``[excited]``, ``[suspense]``,
``[chuckle]``, ``[sigh]``, ``[gasp]``, ``[clear throat]``, and ``[pause 0.5s]``. Director tags
guide voice delivery, sampling variance, macro loudness dynamics, spectral warmth, and natural
conversational pauses, and are always stripped from captions, subtitles, and word counts.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from typing import Any

# Classic NarraReel moods + full 10 conversational emotion-reference archetypes + nuances.
MOOD_TAGS: frozenset[str] = frozenset(
    {
        # Core NarraReel moods
        "curious",
        "suspense",
        "whisper",
        "excited",
        "warm",
        "calm",
        "dramatic",
        "sad",
        "neutral",
        # Conversational emotion-reference moods (S01-S10)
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
        # Fine-grained conversational nuances
        "tender",
        "urgent",
        "dry",
    }
)

# All 9 verified active paralinguistic tokens in Chatterbox Turbo (token IDs 50267-50275).
# Untrained/unstable Turbo style tokens ([happy], [whispering], etc.) are deliberately excluded.
REACTION_TAGS: frozenset[str] = frozenset(
    {
        "chuckle",
        "laugh",
        "sigh",
        "gasp",
        "cough",
        "clear throat",
        "groan",
        "sniff",
        "shush",
    }
)

DEFAULT_PAUSE_SECONDS = 0.55
MIN_PAUSE_SECONDS = 0.15
MAX_PAUSE_SECONDS = 3.0
EMOTIONAL_TRANSITION_PAUSE_BONUS = 0.18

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


@dataclass(frozen=True)
class MoodProfile:
    """Acoustically calibrated delivery parameters for a single conversational mood."""

    chatterbox_exag: float
    chatterbox_cfg: float
    chatterbox_temp: float
    chatterbox_top_p: float
    turbo_temp: float
    turbo_top_p: float
    qwen_temp: float
    qwen_top_p: float
    qwen_top_k: int
    tempo: float
    gain_db: float
    eq: str
    pause_after: float
    edge_delta: tuple[int, int, int]  # (rate_pct, pitch_hz, volume_pct)
    emotion_ref_ratio: float = 0.50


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


_APOLOGY_RE = re.compile(r"\b(i'?m sorry|so sorry|apologiz|apologis|my fault|forgive me)\b", re.IGNORECASE)
_RELIEF_RE = re.compile(r"^(oh[,.\s]|phew\b|thank goodness|thank god|okay,?\s+give me a second)", re.IGNORECASE)
_DISCOVERY_RE = re.compile(r"^(wait[,.!]|hold on[,.!]|listen to this|you know what\b)", re.IGNORECASE)
_REASSURANCE_RE = re.compile(r"\b(it'?s okay|take your time|no rush|happy to stay|we can go back|you'?re okay)\b", re.IGNORECASE)


def infer_mood(text: str, *, is_first: bool = False, is_last: bool = False) -> str | None:
    """Zero-AI conversational mood inference from punctuation and discourse markers."""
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
    # Discourse-level conversational cues (checked before generic short-sentence fallback).
    if _APOLOGY_RE.search(s):
        return "apology"
    if _RELIEF_RE.search(s):
        return "relief"
    if _DISCOVERY_RE.search(s):
        return "discovery"
    if _REASSURANCE_RE.search(s):
        return "reassurance"
    if len(words) <= 5 and not is_last:
        return "dramatic"
    if is_first:
        return "curious"
    if is_last:
        return "warm"
    return None


# ------------------------------------------------------------------ engine profiles

# Calibrated against acoustic measurements of Emotion-References (S01-S10) and local auditions:
# - High-arousal/bright moods (joy, excited, discovery, frustration): higher exaggeration, lower CFG,
#   brighter upper-mid presence (3.2-3.8 kHz), slightly brisker tempo, modest positive gain (+1..+2 dB).
# - Intimate/warm/reflective moods (reassurance, nostalgia, relief, apology, whisper, tender, sad):
#   restrained exaggeration, steadier CFG, warmer 220-260 Hz tilt with softened high-mid, gentler tempo,
#   negative relative gain (-1.2..-3.5 dB) so macro loudness contrast survives two-pass loudnorm.
MOOD_PROFILES: dict[str, MoodProfile] = {
    "curious": MoodProfile(
        0.55, 0.45, 0.84, 0.96, 0.84, 0.95, 0.92, 0.95, 50,
        1.00, 0.3, "highpass=f=75,equalizer=f=3200:t=q:w=1.2:g=0.8",
        0.44, (0, 2, 0), 0.45,
    ),
    "suspense": MoodProfile(
        0.26, 0.62, 0.72, 0.92, 0.72, 0.92, 0.80, 0.92, 40,
        0.94, -1.6, "highpass=f=70,equalizer=f=240:t=q:w=1.1:g=1.5,equalizer=f=4500:t=q:w=1.2:g=-1.2",
        0.62, (-7, -4, -5), 0.50,
    ),
    "whisper": MoodProfile(
        0.22, 0.65, 0.68, 0.90, 0.68, 0.90, 0.75, 0.90, 35,
        0.92, -3.4, "highpass=f=70,equalizer=f=220:t=q:w=1.1:g=1.8,equalizer=f=5000:t=q:w=1.2:g=-1.5",
        0.62, (-9, -5, -8), 0.50,
    ),
    "excited": MoodProfile(
        0.82, 0.28, 0.92, 0.98, 0.90, 0.96, 1.02, 0.96, 65,
        1.05, 1.8, "highpass=f=85,equalizer=f=3800:t=q:w=1.2:g=1.6",
        0.40, (6, 5, 5), 0.50,
    ),
    "warm": MoodProfile(
        0.46, 0.48, 0.78, 0.95, 0.78, 0.94, 0.86, 0.94, 45,
        0.98, -0.4, "highpass=f=75,equalizer=f=260:t=q:w=1.1:g=1.0,equalizer=f=3500:t=q:w=1.2:g=0.6",
        0.42, (-2, 0, 0), 0.45,
    ),
    "calm": MoodProfile(
        0.30, 0.55, 0.72, 0.92, 0.74, 0.92, 0.80, 0.92, 40,
        0.96, -1.0, "highpass=f=75,equalizer=f=250:t=q:w=1.1:g=0.8,equalizer=f=4200:t=q:w=1.2:g=-0.6",
        0.48, (-4, -2, -2), 0.45,
    ),
    "dramatic": MoodProfile(
        0.72, 0.34, 0.88, 0.96, 0.86, 0.95, 0.95, 0.95, 55,
        0.97, 1.0, "highpass=f=75,equalizer=f=220:t=q:w=1.1:g=1.2,equalizer=f=3400:t=q:w=1.2:g=1.1",
        0.52, (-2, 2, 3), 0.50,
    ),
    "sad": MoodProfile(
        0.28, 0.58, 0.70, 0.91, 0.70, 0.91, 0.78, 0.91, 38,
        0.93, -2.2, "highpass=f=70,equalizer=f=230:t=q:w=1.1:g=1.2,equalizer=f=4200:t=q:w=1.2:g=-1.0",
        0.58, (-6, -4, -4), 0.50,
    ),
    "neutral": MoodProfile(
        0.45, 0.50, 0.80, 0.95, 0.80, 0.95, 0.88, 0.95, 50,
        1.00, 0.0, "highpass=f=75",
        0.34, (0, 0, 0), 0.0,
    ),
    # ---- S01-S10 Conversational Emotion Reference Profiles ----
    "reassurance": MoodProfile(
        0.38, 0.54, 0.74, 0.93, 0.75, 0.93, 0.82, 0.93, 42,
        0.95, -1.2, "highpass=f=72,equalizer=f=250:t=q:w=1.1:g=1.3,equalizer=f=4400:t=q:w=1.2:g=-0.8",
        0.60, (-5, -1, -2), 0.50,
    ),
    "discovery": MoodProfile(
        0.70, 0.36, 0.90, 0.97, 0.88, 0.96, 0.98, 0.96, 60,
        1.03, 1.2, "highpass=f=80,equalizer=f=3400:t=q:w=1.2:g=1.3",
        0.46, (4, 4, 3), 0.50,
    ),
    "joy": MoodProfile(
        0.84, 0.28, 0.94, 0.98, 0.92, 0.97, 1.04, 0.97, 68,
        1.05, 2.0, "highpass=f=85,equalizer=f=3600:t=q:w=1.2:g=1.5",
        0.44, (6, 6, 5), 0.50,
    ),
    "nostalgia": MoodProfile(
        0.32, 0.56, 0.72, 0.92, 0.72, 0.92, 0.80, 0.92, 40,
        0.94, -2.0, "highpass=f=70,equalizer=f=240:t=q:w=1.1:g=1.4,equalizer=f=4300:t=q:w=1.2:g=-1.1",
        0.64, (-6, -3, -4), 0.50,
    ),
    "amusement": MoodProfile(
        0.62, 0.40, 0.88, 0.96, 0.88, 0.96, 0.95, 0.95, 58,
        1.01, 0.5, "highpass=f=80,equalizer=f=3000:t=q:w=1.2:g=0.9",
        0.48, (2, 2, 1), 0.50,
    ),
    "relief": MoodProfile(
        0.42, 0.52, 0.78, 0.94, 0.76, 0.94, 0.85, 0.94, 45,
        0.96, -1.0, "highpass=f=74,equalizer=f=260:t=q:w=1.1:g=1.1,equalizer=f=4600:t=q:w=1.2:g=-0.5",
        0.56, (-3, -1, -2), 0.50,
    ),
    "frustration": MoodProfile(
        0.74, 0.34, 0.86, 0.95, 0.85, 0.95, 0.94, 0.94, 52,
        1.02, 1.3, "highpass=f=85,equalizer=f=2800:t=q:w=1.2:g=1.5",
        0.66, (3, 2, 4), 0.45,
    ),
    "pride": MoodProfile(
        0.56, 0.44, 0.80, 0.95, 0.80, 0.94, 0.88, 0.94, 48,
        0.95, 0.8, "highpass=f=72,equalizer=f=220:t=q:w=1.1:g=1.3,equalizer=f=3200:t=q:w=1.2:g=0.9",
        0.62, (-4, 0, 2), 0.50,
    ),
    "wonder": MoodProfile(
        0.52, 0.46, 0.84, 0.96, 0.82, 0.95, 0.90, 0.95, 52,
        0.94, -0.8, "highpass=f=74,equalizer=f=280:t=q:w=1.1:g=0.9,equalizer=f=3800:t=q:w=1.2:g=0.8",
        0.54, (-4, 3, -1), 0.50,
    ),
    "apology": MoodProfile(
        0.34, 0.56, 0.72, 0.92, 0.72, 0.92, 0.80, 0.92, 40,
        0.94, -1.6, "highpass=f=72,equalizer=f=250:t=q:w=1.1:g=1.2,equalizer=f=4400:t=q:w=1.2:g=-0.9",
        0.58, (-5, -3, -3), 0.50,
    ),
    # ---- Fine-grained conversational nuances ----
    "tender": MoodProfile(
        0.28, 0.58, 0.70, 0.91, 0.70, 0.91, 0.78, 0.91, 38,
        0.93, -2.6, "highpass=f=70,equalizer=f=230:t=q:w=1.1:g=1.5,equalizer=f=4800:t=q:w=1.2:g=-1.2",
        0.60, (-7, -3, -5), 0.50,
    ),
    "urgent": MoodProfile(
        0.72, 0.34, 0.86, 0.96, 0.86, 0.95, 0.94, 0.95, 54,
        1.05, 1.2, "highpass=f=85,equalizer=f=3200:t=q:w=1.2:g=1.3",
        0.32, (6, 3, 3), 0.45,
    ),
    "dry": MoodProfile(
        0.34, 0.58, 0.70, 0.90, 0.72, 0.90, 0.80, 0.90, 36,
        0.99, -0.4, "highpass=f=80,equalizer=f=2600:t=q:w=1.2:g=0.5",
        0.46, (-1, -2, -1), 0.45,
    ),
}

# Backwards-compatible dictionaries derived from MOOD_PROFILES.
_CHATTERBOX_MOODS: dict[str, tuple[float, float]] = {
    k: (p.chatterbox_exag, p.chatterbox_cfg) for k, p in MOOD_PROFILES.items()
}
_MOOD_TEMPO: dict[str, float] = {k: p.tempo for k, p in MOOD_PROFILES.items()}
_EDGE_MOOD_DELTAS: dict[str, tuple[int, int, int]] = {k: p.edge_delta for k, p in MOOD_PROFILES.items()}
_MOOD_EQ: dict[str, str] = {k: p.eq for k, p in MOOD_PROFILES.items()}


def get_mood_profile(mood: str | None) -> MoodProfile:
    if mood and mood in MOOD_PROFILES:
        return MOOD_PROFILES[mood]
    return MOOD_PROFILES["neutral"]


def chatterbox_params(mood: str | None, base_energy: float) -> tuple[float, float]:
    """Blend mood target with user's base energy slider so both stay responsive."""
    e = min(1.0, max(0.0, base_energy))
    base_exag, base_cfg = 0.3 + 0.6 * e, 0.6 - 0.3 * e
    if not mood or mood not in MOOD_PROFILES:
        return base_exag, base_cfg
    profile = MOOD_PROFILES[mood]
    # 75% mood direction + 25% user slider bias around 0.5 neutral.
    bias = (e - 0.5) * 0.25
    exag = min(0.95, max(0.18, profile.chatterbox_exag + bias))
    cfg = min(0.75, max(0.22, profile.chatterbox_cfg - bias * 0.5))
    return round(exag, 3), round(cfg, 3)


def chatterbox_sampling(mood: str | None, base_energy: float) -> dict[str, float]:
    """Full sampling kwargs (exaggeration, cfg_weight, temperature, top_p) for Chatterbox Original."""
    exag, cfg = chatterbox_params(mood, base_energy)
    profile = get_mood_profile(mood)
    return {
        "exaggeration": exag,
        "cfg_weight": cfg,
        "temperature": profile.chatterbox_temp,
        "top_p": profile.chatterbox_top_p,
    }


def turbo_sampling(mood: str | None) -> dict[str, float]:
    """Sampling kwargs (temperature, top_p) for Chatterbox Turbo."""
    profile = get_mood_profile(mood)
    return {
        "temperature": profile.turbo_temp,
        "top_p": profile.turbo_top_p,
    }


def qwen_sampling(mood: str | None) -> dict[str, Any]:
    """Sampling kwargs (temperature, top_p, top_k) for Qwen3-TTS Base."""
    profile = get_mood_profile(mood)
    return {
        "temperature": profile.qwen_temp,
        "top_p": profile.qwen_top_p,
        "top_k": profile.qwen_top_k,
    }


def mood_tempo(mood: str | None) -> float:
    return _MOOD_TEMPO.get(mood or "", 1.0)


def mood_gain_db(mood: str | None) -> float:
    if not mood or mood not in MOOD_PROFILES:
        return 0.0
    return MOOD_PROFILES[mood].gain_db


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


def transition_pause_bonus(prev_mood: str | None, next_mood: str | None) -> float:
    """Extra natural breathing beat when emotional state shifts between consecutive phrases."""
    if not prev_mood or not next_mood or prev_mood == next_mood:
        return 0.0
    if prev_mood == "neutral" and next_mood == "neutral":
        return 0.0
    return EMOTIONAL_TRANSITION_PAUSE_BONUS


def expressive_pause_default(
    text: str,
    mood: str | None,
    *,
    ends_paragraph: bool = False,
    explicit_pause: float | None = None,
    next_mood: str | None = None,
) -> float:
    """Context-aware natural pause after a spoken unit."""
    if explicit_pause is not None:
        return min(MAX_PAUSE_SECONDS, max(MIN_PAUSE_SECONDS, explicit_pause))
    if ends_paragraph:
        return 0.78
    s = text.strip()
    if mood and mood in MOOD_PROFILES and mood != "neutral":
        base = MOOD_PROFILES[mood].pause_after
    elif "..." in s or "…" in s:
        base = 0.58
    elif s.endswith("?") or s.endswith('?"') or s.endswith("?”"):
        base = 0.48
    elif s.endswith("!") or s.endswith('!"') or s.endswith("!”"):
        base = 0.42
    else:
        base = 0.34

    if "..." in s or "…" in s:
        base = max(base, 0.58)
    elif s.endswith("?") or s.endswith('?"') or s.endswith("?”"):
        base = max(base, 0.48)
    elif s.endswith("!") or s.endswith('!"') or s.endswith("!”"):
        base = max(base, 0.42)

    bonus = transition_pause_bonus(mood, next_mood)
    return round(min(1.10, base + bonus), 3)


def build_performance_plan(analysis, *, emotion_ref: str | None = "auto") -> list[dict[str, Any]]:
    """Build a structured phrase-by-phrase conversational delivery plan for CLI/agents/UI."""
    from .analyze import synthesis_units
    from .emotion_refs import resolve_emotion_reference

    units = synthesis_units(analysis, expressive=True)
    plan: list[dict[str, Any]] = []
    for i, u in enumerate(units):
        nxt = units[i + 1] if i + 1 < len(units) else None
        profile = get_mood_profile(u.mood)
        ref = resolve_emotion_reference(emotion_ref, mood=u.mood) if emotion_ref else None
        pause_s = (
            expressive_pause_default(
                u.text,
                u.mood,
                ends_paragraph=u.ends_paragraph,
                explicit_pause=u.pause_after,
                next_mood=nxt.mood if nxt else None,
            )
            if nxt is not None
            else 0.0
        )
        reactions = re.findall(r"\[[^\]]+\]", u.tts_text or "")
        emphasis_words = [
            analysis.tokens[idx].text for idx in getattr(u, "emphasis_indices", ())
        ]
        plan.append(
            {
                "beat": i + 1,
                "text": u.text,
                "mood": u.mood or "neutral",
                "transition_after": bool(nxt and u.mood != nxt.mood),
                "pause_after_s": round(pause_s, 3),
                "tempo": profile.tempo,
                "gain_db": profile.gain_db,
                "reactions": reactions,
                "emphasis": emphasis_words,
                "emotion_reference": ref.emotion if ref else None,
            }
        )
    return plan
