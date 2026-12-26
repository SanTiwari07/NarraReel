"""Local conversational emotion reference library and prosody window selection.

Discovers local emotion reference packs (such as ``Emotion-References/manifest.json`` or
``<data_dir>/emotion-references/manifest.json``) and maps conversational moods to reference
audio clips for disentangled prosody conditioning while keeping 100% of the authorized target
speaker's voice identity in the acoustic decoder and speaker encoder.
"""

from __future__ import annotations

import json
import os
from dataclasses import dataclass
from pathlib import Path

import numpy as np

from .. import config

# Map broader director moods onto the 10 canonical conversational emotion references.
MOOD_TO_EMOTION_REF: dict[str, str] = {
    # Exact 1-to-1 matches
    "reassurance": "reassurance",
    "discovery": "discovery",
    "joy": "joy",
    "nostalgia": "nostalgia",
    "amusement": "amusement",
    "relief": "relief",
    "frustration": "frustration",
    "pride": "pride",
    "wonder": "wonder",
    "apology": "apology",
    # Natural mappings from classic NarraReel director moods
    "curious": "wonder",
    "suspense": "wonder",
    "whisper": "nostalgia",
    "excited": "joy",
    "warm": "reassurance",
    "calm": "reassurance",
    "dramatic": "pride",
    "sad": "nostalgia",
    "tender": "nostalgia",
    "urgent": "relief",
    "dry": "amusement",
}

AUDIO_SUFFIXES = frozenset({".wav", ".mp3", ".flac", ".ogg", ".m4a"})


@dataclass(frozen=True)
class EmotionReference:
    """One local conversational emotion reference clip."""

    emotion: str
    speaker: str
    wav_path: Path
    mp3_path: Path | None = None
    seconds: float = 0.0
    script: str = ""
    direction: str = ""


def _candidate_dirs() -> list[Path]:
    dirs: list[Path] = []
    if env := os.environ.get("NARRAREEL_EMOTION_REFS_DIR"):
        dirs.append(Path(env).expanduser())
    dirs.append(config.data_dir() / "emotion-references")
    dirs.append(config.data_dir() / "Emotion-References")
    # Repository / package sibling checkout directory (e.g. NarraReel/Emotion-References)
    pkg_parent = config.package_dir().parent
    dirs.append(pkg_parent / "Emotion-References")
    dirs.append(pkg_parent / "emotion-references")
    dirs.append(Path.cwd() / "Emotion-References")
    seen: set[Path] = set()
    unique: list[Path] = []
    for d in dirs:
        try:
            resolved = d.resolve()
        except OSError:
            continue
        if resolved not in seen and resolved.is_dir():
            seen.add(resolved)
            unique.append(resolved)
    return unique


def list_emotion_references() -> list[EmotionReference]:
    """Return all valid local emotion references discovered across configured directories."""
    by_emotion: dict[str, EmotionReference] = {}
    for root in _candidate_dirs():
        manifest = root / "manifest.json"
        if not manifest.is_file():
            continue
        try:
            entries = json.loads(manifest.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        if not isinstance(entries, list):
            continue
        for item in entries:
            if not isinstance(item, dict):
                continue
            emotion = str(item.get("emotion", "")).strip().lower()
            wav_rel = str(item.get("wav", "")).strip()
            if not emotion or not wav_rel or emotion in by_emotion:
                continue
            wav_path = (root / wav_rel).resolve()
            try:
                wav_path.relative_to(root)
            except ValueError:
                continue
            if not wav_path.is_file():
                continue
            mp3_path: Path | None = None
            if mp3_rel := str(item.get("mp3", "")).strip():
                cand = (root / mp3_rel).resolve()
                try:
                    cand.relative_to(root)
                    if cand.is_file():
                        mp3_path = cand
                except ValueError:
                    pass
            by_emotion[emotion] = EmotionReference(
                emotion=emotion,
                speaker=str(item.get("speaker", "")),
                wav_path=wav_path,
                mp3_path=mp3_path,
                seconds=float(item.get("seconds", 0.0) or 0.0),
                script=str(item.get("script", "")),
                direction=str(item.get("direction", "")),
            )
    return list(by_emotion.values())


def resolve_emotion_reference(
    spec: str | None, *, mood: str | None = None, allow_custom_path: bool = True
) -> EmotionReference | None:
    """Resolve an emotion reference specification to a concrete audio clip.

    ``spec`` may be:
      - ``None`` or ``""`` -> disabled (returns ``None``)
      - ``"auto"`` -> looks up ``mood`` (or mapped alias) in the local reference library
      - an emotion name (e.g. ``"relief"``, ``"discovery"``, ``"joy"``)
      - a direct path to a local audio file (when ``allow_custom_path=True``)
    """
    if not spec:
        return None
    cleaned = spec.strip()
    if not cleaned:
        return None

    refs = {r.emotion: r for r in list_emotion_references()}
    low = cleaned.lower()

    if low == "auto":
        if not mood:
            return None
        mapped = MOOD_TO_EMOTION_REF.get(mood.lower(), mood.lower())
        return refs.get(mapped)

    mapped = MOOD_TO_EMOTION_REF.get(low, low)
    if mapped in refs:
        return refs[mapped]

    if allow_custom_path:
        path = Path(cleaned).expanduser()
        if path.is_file() and path.suffix.lower() in AUDIO_SUFFIXES:
            resolved = path.resolve()
            return EmotionReference(
                emotion=resolved.stem.lower(),
                speaker="custom",
                wav_path=resolved,
            )
    return None


def select_prosody_window(samples: np.ndarray, sr: int, max_sec: float) -> np.ndarray:
    """Pick the most dynamically expressive contiguous window of length ``<= max_sec``.

    Avoids leading/trailing silence and selects the segment with strongest natural energy
    modulation (e.g. an emotional transition or expressive phrasing peak) while ensuring
    sufficient active speech ratio.
    """
    samples = np.asarray(samples, dtype=np.float32).reshape(-1)
    max_n = max(1, int(round(max_sec * sr)))
    if samples.size <= max_n:
        return samples

    frame = max(1, int(sr * 0.02))  # 20 ms frames
    n_frames = samples.size // frame
    if n_frames < 4:
        return samples[:max_n]

    frames = samples[: n_frames * frame].reshape(n_frames, frame)
    rms = np.sqrt(np.mean(frames.astype(np.float64) ** 2, axis=1))
    db = 20.0 * np.log10(np.maximum(rms, 1e-6))
    speech_thresh = float(np.percentile(db, 90)) - 26.0

    win_frames = max(1, max_n // frame)
    step = max(1, int(0.5 / 0.02))  # 0.5 s slide
    best_start = max(0, (samples.size - max_n) // 2)
    best_score = -1.0

    for f0 in range(0, max(1, n_frames - win_frames + 1), step):
        seg_db = db[f0 : f0 + win_frames]
        active = seg_db[seg_db > speech_thresh]
        speech_frac = active.size / max(seg_db.size, 1)
        if speech_frac < 0.45 or active.size < 10:
            continue
        # Balance dynamic contrast (expressive variation) with solid speech density.
        score = float(np.std(active)) * (0.6 + 0.4 * speech_frac)
        if score > best_score:
            best_score = score
            best_start = f0 * frame

    end = min(samples.size, best_start + max_n)
    return samples[best_start:end]
