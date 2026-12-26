"""Audio helpers: decode, trim, assemble, tempo, energy, loudness, write (section 5.6)."""

from __future__ import annotations

import json
import math
import os
import re
import wave
from pathlib import Path

import numpy as np

from ..errors import FFmpegError
from .ffmpeg import run_ffmpeg

SAMPLE_RATE = 48_000


# ----------------------------------------------------------------- decode


def decode_to_float32(source: bytes | str | os.PathLike[str], sr: int = SAMPLE_RATE) -> np.ndarray:
    """Decode any audio ffmpeg understands to mono float32 at ``sr``."""
    out = ["-v", "error", "-ac", "1", "-ar", str(sr), "-f", "f32le", "pipe:1"]
    if isinstance(source, bytes | bytearray):
        proc = run_ffmpeg(["-i", "pipe:0", *out], input=bytes(source))
    else:
        proc = run_ffmpeg(["-i", str(source), *out])
    return np.frombuffer(proc.stdout, dtype="<f4").copy()


def _pipe_filter(samples: np.ndarray, sr: int, af: str, out_sr: int | None = None) -> np.ndarray:
    """Push float32 mono samples through an ffmpeg audio filter and back."""
    out_sr = out_sr or sr
    data = np.ascontiguousarray(samples, dtype="<f4").tobytes()
    proc = run_ffmpeg(
        [
            "-v", "error",
            "-f", "f32le", "-ar", str(sr), "-ac", "1", "-i", "pipe:0",
            "-af", af,
            "-ar", str(out_sr), "-ac", "1", "-f", "f32le", "pipe:1",
        ],
        input=data,
    )  # fmt: skip
    return np.frombuffer(proc.stdout, dtype="<f4").copy()


def resample(samples: np.ndarray, sr_from: int, sr_to: int = SAMPLE_RATE) -> np.ndarray:
    if sr_from == sr_to or samples.size == 0:
        return np.asarray(samples, dtype=np.float32)
    return _pipe_filter(samples, sr_from, "anull", out_sr=sr_to)


# ------------------------------------------------------------------- silence


def make_silence(seconds: float, sr: int = SAMPLE_RATE) -> np.ndarray:
    return np.zeros(max(0, round(seconds * sr)), dtype=np.float32)


def trim_silence(
    samples: np.ndarray,
    sr: int = SAMPLE_RATE,
    threshold_db: float = -45.0,
    pad_ms: float = 30.0,
) -> tuple[np.ndarray, float]:
    """Trim leading/trailing silence, keeping ``pad_ms``.

    Returns (clip, seconds trimmed from the start).
    """
    if samples.size == 0:
        return samples, 0.0
    frame = max(1, int(sr * 0.010))
    n = samples.size // frame
    if n == 0:
        return samples, 0.0
    frames = samples[: n * frame].reshape(n, frame)
    rms = np.sqrt(np.mean(frames.astype(np.float64) ** 2, axis=1))
    thresh = 10 ** (threshold_db / 20)
    loud = np.nonzero(rms > thresh)[0]
    if loud.size == 0:
        return samples[: int(sr * 0.05)], 0.0  # all silence: keep a sliver
    pad = int(sr * pad_ms / 1000)
    start = max(0, int(loud[0]) * frame - pad)
    end = min(samples.size, (int(loud[-1]) + 1) * frame + pad)
    return samples[start:end], start / sr


# ----------------------------------------------------------------- assemble


def make_room_tone(
    n_samples: int, sr: int = SAMPLE_RATE, level_db: float = -56.0, seed: int = 42
) -> np.ndarray:
    """Subtle low-passed ambient room floor so pauses never sound artificially gated."""
    if n_samples <= 0:
        return np.zeros(0, dtype=np.float32)
    rng = np.random.default_rng(seed)
    white = rng.standard_normal(n_samples).astype(np.float32)
    # Fast moving-average low-pass (~24 samples at 48 kHz -> warm ambient texture).
    k = max(4, round(sr / 2000))
    kernel = np.ones(k, dtype=np.float32) / k
    warm = np.convolve(white, kernel, mode="same")
    rms = float(np.sqrt(np.mean(warm.astype(np.float64) ** 2)) + 1e-9)
    target = 10.0 ** (level_db / 20.0)
    return (warm * (target / rms)).astype(np.float32)


def _estimate_ambient_floor_db(clips: list[np.ndarray], sr: int) -> float:
    """Estimate a natural ambient room-tone level matched to the quietest tail of ``clips``.

    Clamped to ``[-62.0, -52.0] dB`` so pauses never jump abruptly in hiss level and never drop
    into artificial digital silence.
    """
    frame = max(1, int(sr * 0.02))
    quiet_levels: list[float] = []
    for clip in clips:
        n = clip.size // frame
        if n < 3:
            continue
        frames = clip[: n * frame].reshape(n, frame)
        rms = np.sqrt(np.mean(frames.astype(np.float64) ** 2, axis=1))
        nz = rms[rms > 1e-6]
        if nz.size >= 3:
            q = float(np.percentile(nz, 5))
            quiet_levels.append(20.0 * math.log10(q))
    if not quiet_levels:
        return -56.0
    med = float(np.median(quiet_levels)) - 4.0
    return float(min(-52.0, max(-62.0, med)))


def assemble(
    clips: list[np.ndarray],
    pauses: list[float],
    lead: float,
    tail: float,
    sr: int = SAMPLE_RATE,
    *,
    room_tone: bool = False,
) -> tuple[np.ndarray, list[tuple[float, float]]]:
    """Join clips with exact sample positions. ``pauses[i]`` follows clip ``i``.

    When ``room_tone=True``, clips are placed onto a floor-matched warm ambient bed with 18 ms
    raised-cosine boundary fades to eliminate abrupt digital silence cuts and hiss steps.
    """
    if len(pauses) != max(0, len(clips) - 1):
        raise ValueError("pauses must have exactly len(clips) - 1 entries")
    lead_n = round(lead * sr)
    pause_n = [round(p * sr) for p in pauses]
    tail_n = round(tail * sr)
    total = lead_n + sum(c.size for c in clips) + sum(pause_n) + tail_n
    if room_tone:
        floor_db = _estimate_ambient_floor_db(clips, sr)
        out = make_room_tone(total, sr, level_db=floor_db)
    else:
        out = np.zeros(total, dtype=np.float32)
    fade = int(sr * 0.018) if room_tone else 0
    spans: list[tuple[float, float]] = []
    pos = lead_n
    for i, clip in enumerate(clips):
        if room_tone and clip.size:
            seg = clip.copy()
            f = min(fade, seg.size // 4)
            if f > 1:
                # Raised-cosine half-Hann taper for smooth, click-free clip boundaries.
                ramp = (0.5 * (1.0 - np.cos(np.linspace(0.0, math.pi, f)))).astype(np.float32)
                seg[:f] *= ramp
                seg[-f:] *= ramp[::-1]
            out[pos : pos + seg.size] += seg
        else:
            out[pos : pos + clip.size] = clip
        spans.append((pos / sr, (pos + clip.size) / sr))
        pos += clip.size
        if i < len(pause_n):
            pos += pause_n[i]
    return out, spans


# ------------------------------------------------------------------- tempo


def tempo_filter(factor: float) -> str:
    """``atempo`` chain for any factor (each stage must stay within 0.5-2.0)."""
    if factor <= 0:
        raise ValueError("tempo factor must be positive")
    stages: list[float] = []
    f = factor
    while f > 2.0:
        stages.append(2.0)
        f /= 2.0
    while f < 0.5:
        stages.append(0.5)
        f /= 0.5
    stages.append(f)
    return ",".join(f"atempo={s:.6f}" for s in stages)


def change_tempo(samples: np.ndarray, factor: float, sr: int = SAMPLE_RATE) -> np.ndarray:
    """Speed up (>1) or slow down (<1) without changing pitch."""
    if abs(factor - 1.0) < 1e-4 or samples.size == 0:
        return samples
    return _pipe_filter(samples, sr, tempo_filter(factor))


# ------------------------------------------------------------------ energy


def energy_filter(energy: float) -> str:
    """ffmpeg filter chain for the 'energy' post-processing (section 5.4).

    ``energy`` is 0.0 (calm) .. 1.0 (hype); 0.5 is a neutral, gentle chain.
    """
    e = min(1.0, max(0.0, energy))
    ratio = 1.5 + 2.5 * e  # 1.5:1 .. 4:1
    threshold_db = -16 - 6 * e
    eq_gain = -1.0 + 4.0 * e  # -1 dB .. +3 dB around the presence band
    return (
        "highpass=f=80,"
        f"acompressor=threshold={threshold_db:.1f}dB:ratio={ratio:.2f}:attack=5:release=60,"
        f"equalizer=f=4000:t=q:w=1.2:g={eq_gain:.2f}"
    )


def apply_energy(samples: np.ndarray, energy: float, sr: int = SAMPLE_RATE) -> np.ndarray:
    if samples.size == 0:
        return samples
    return _pipe_filter(samples, sr, energy_filter(energy))


def apply_mood_eq(samples: np.ndarray, mood: str | None, sr: int = SAMPLE_RATE) -> np.ndarray:
    """Gentle mood-aware EQ without heavy compression so emotional dynamics stay intact."""
    from ..script.director import mood_eq_filter

    af = mood_eq_filter(mood)
    if samples.size == 0 or not af:
        return samples
    return _pipe_filter(samples, sr, af)


def apply_mood_gain(samples: np.ndarray, gain_db: float) -> np.ndarray:
    """Apply subtle per-beat relative loudness (clamped to [-4.5, +3.0] dB).

    Preserves macro emotional dynamic contrast (intimate whisper/tenderness vs bright bursts)
    through subsequent linear EBU R128 loudness normalization.
    """
    if samples.size == 0 or abs(gain_db) < 0.05:
        return samples
    clamped = min(3.0, max(-4.5, float(gain_db)))
    factor = float(10.0 ** (clamped / 20.0))
    return (samples * factor).astype(np.float32)


def apply_word_emphasis(
    samples: np.ndarray,
    words,
    tokens,
    sr: int = SAMPLE_RATE,
    *,
    boost_db: float = 1.6,
) -> np.ndarray:
    """Apply a smooth cosine-windowed vocal focus boost over ``*emphasized*`` word spans.

    Keeps exact audio length and timing unchanged while making scripted ``*word*`` cues audible.
    """
    if samples.size == 0 or not words or not tokens or boost_db <= 0.0:
        return samples
    emph_spans = [
        (w.start, w.end)
        for w in words
        if 0 <= w.token_idx < len(tokens) and getattr(tokens[w.token_idx], "emphasis", False) and w.end > w.start
    ]
    if not emph_spans:
        return samples

    gain = np.ones(samples.size, dtype=np.float32)
    extra = float(10.0 ** (min(3.0, boost_db) / 20.0)) - 1.0
    pad = int(sr * 0.025)
    for start_s, end_s in emph_spans:
        lo = max(0, int(round(start_s * sr)) - pad)
        hi = min(samples.size, int(round(end_s * sr)) + pad)
        n = hi - lo
        if n < 8:
            continue
        # Smooth Hann envelope peaking across the emphasized word with zero boundary clicks.
        env = np.sin(np.linspace(0.0, math.pi, n, dtype=np.float32)) ** 2
        gain[lo:hi] = np.maximum(gain[lo:hi], 1.0 + extra * env)
    return (samples * gain).astype(np.float32)


# ---------------------------------------------------------------- loudness

_JSON_BLOCK = re.compile(r"\{[^{}]*\"input_i\"[^{}]*\}", re.DOTALL)


def measure_loudness(samples: np.ndarray, sr: int = SAMPLE_RATE, target: float = -14.0) -> dict:
    """First loudnorm pass: returns ffmpeg's measured values (strings)."""
    data = np.ascontiguousarray(samples, dtype="<f4").tobytes()
    proc = run_ffmpeg(
        [
            "-v", "info",
            "-f", "f32le", "-ar", str(sr), "-ac", "1", "-i", "pipe:0",
            "-af", f"loudnorm=I={target}:TP=-1.0:LRA=11:print_format=json",
            "-f", "null", "-",
        ],
        input=data,
    )  # fmt: skip
    m = _JSON_BLOCK.search(proc.stderr.decode("utf-8", "replace"))
    if not m:
        raise FFmpegError("Could not measure loudness (ffmpeg printed no loudnorm result).")
    return json.loads(m.group())


def loudnorm_two_pass(
    samples: np.ndarray, sr: int = SAMPLE_RATE, target: float = -14.0, true_peak: float = -1.0
) -> np.ndarray:
    """Two-pass EBU R128 loudness normalisation to ``target`` LUFS."""
    if samples.size == 0 or not np.any(np.abs(samples) > 1e-5):
        return samples
    stats = measure_loudness(samples, sr, target)
    try:
        measured_i = float(stats["input_i"])
    except (KeyError, ValueError):
        return samples
    if not math.isfinite(measured_i):
        return samples
    af = (
        f"loudnorm=I={target}:TP={true_peak}:LRA=11:"
        f"measured_I={stats['input_i']}:measured_TP={stats['input_tp']}:"
        f"measured_LRA={stats['input_lra']}:measured_thresh={stats['input_thresh']}:"
        f"offset={stats['target_offset']}:linear=true"
    )
    # loudnorm resamples internally to 192 kHz; bring it back to the working rate.
    return _pipe_filter(samples, sr, f"{af},aresample={sr}")


def integrated_loudness(samples: np.ndarray, sr: int = SAMPLE_RATE) -> float:
    """Measured integrated loudness in LUFS (for checks and tests)."""
    return float(measure_loudness(samples, sr)["input_i"])


# -------------------------------------------------------------------- output


def write_wav(path: str | os.PathLike[str], samples: np.ndarray, sr: int = SAMPLE_RATE) -> None:
    """16-bit PCM mono WAV via the standard library."""
    pcm = (np.clip(samples, -1.0, 1.0) * 32767.0).astype("<i2")
    with wave.open(str(path), "wb") as wf:
        wf.setnchannels(1)
        wf.setsampwidth(2)
        wf.setframerate(sr)
        wf.writeframes(pcm.tobytes())


def read_wav(path: str | os.PathLike[str]) -> tuple[np.ndarray, int]:
    with wave.open(str(path), "rb") as wf:
        sr = wf.getframerate()
        ch = wf.getnchannels()
        raw = wf.readframes(wf.getnframes())
    pcm = np.frombuffer(raw, dtype="<i2").astype(np.float32) / 32768.0
    if ch > 1:
        pcm = pcm.reshape(-1, ch).mean(axis=1)
    return pcm, sr


def encode_mp3(
    wav: str | os.PathLike[str], mp3: str | os.PathLike[str], bitrate: str = "192k"
) -> Path:
    run_ffmpeg(["-v", "error", "-i", str(wav), "-c:a", "libmp3lame", "-b:a", bitrate, str(mp3)])
    return Path(mp3)
