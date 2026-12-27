"""WebVTT subtitles for browser video players.

Cues come from the same ``build_cues`` used for SRT, so both files share timings
and line breaks. Cue text is escaped because ``&``, ``<`` and ``>`` are markup in WebVTT.
"""

from __future__ import annotations

from collections.abc import Sequence

from ..models import ScriptAnalysis, WordTiming
from .srt import build_cues, srt_time


def vtt_time(seconds: float) -> str:
    return srt_time(seconds).replace(",", ".")


def escape_vtt_text(text: str) -> str:
    return text.replace("&", "&amp;").replace("<", "&lt;").replace(">", "&gt;")


def build_vtt(analysis: ScriptAnalysis, words: Sequence[WordTiming]) -> str:
    blocks = ["WEBVTT\n"]
    for n, (start, end, text) in enumerate(build_cues(analysis, words), start=1):
        blocks.append(f"{n}\n{vtt_time(start)} --> {vtt_time(end)}\n{escape_vtt_text(text)}\n")
    return "\n".join(blocks)
