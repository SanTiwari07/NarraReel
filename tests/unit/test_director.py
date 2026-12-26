"""Tests for caption-clean emotion/reaction director tags, Turbo routing, and expressive assembly."""

from __future__ import annotations

import numpy as np
import pytest

from narrareel.audio import ffmpeg as ff
from narrareel.audio import process as ap
from narrareel.engines import chatterbox as cb
from narrareel.engines import edge
from narrareel.jobs.workspace import Workspace
from narrareel.models import VoiceSelection
from narrareel.pipeline.speak import speak
from narrareel.script import analyze_script, director, synthesis_units
from narrareel.script import duration as dur

from .fake_engine import FakeEngine

needs_ffmpeg = pytest.mark.skipif(not ff.available(), reason="ffmpeg not installed")


def test_director_tags_are_stripped_from_captions_and_word_counts():
    raw = (
        "[curious] Wait... [chuckle] have you noticed this? [pause 0.7s]\n\n"
        "[suspense] Listen closely. It has *zero* feeling.\n\n"
        "[excited] Now imagine it lighting up! [laugh]"
    )
    a = analyze_script(raw)
    assert a.director_tags == 6
    joined = " ".join(t.text for t in a.tokens)
    for tag in ("[curious]", "[chuckle]", "[pause", "[suspense]", "[excited]", "[laugh]"):
        assert tag not in joined
        assert tag not in a.text
    assert a.sentences[0].mood == "curious"
    assert a.sentences[0].pause_after == pytest.approx(0.7)
    assert "[chuckle]" in (a.sentences[0].tts_text or "")
    assert a.sentences[1].mood == "suspense"
    assert a.sentences[2].mood == "suspense"
    assert a.sentences[3].mood == "excited"
    assert "[laugh]" in (a.sentences[3].tts_text or "")
    assert any(t.emphasis and t.norm == "zero" for t in a.tokens)


def test_unrecognized_brackets_are_not_stripped():
    a = analyze_script("See figure [1] for details.")
    assert a.director_tags == 0
    assert "[1]" in a.text


def test_expressive_units_group_same_mood_sentences():
    raw = "[suspense] Listen closely. The problem is flat delivery. Nothing moves."
    a = analyze_script(raw)
    plain = synthesis_units(a, expressive=False)
    grouped = synthesis_units(a, expressive=True)
    assert len(plain) == 3
    assert len(grouped) == 1
    assert grouped[0].mood == "suspense"
    assert grouped[0].all_sentences == (0, 1, 2)


def test_chatterbox_pick_model_honors_turbo_style(monkeypatch):
    monkeypatch.delenv("NARRAREEL_CLONE_MODEL", raising=False)
    assert cb.pick_model("cuda", "en", "default") == "original"
    assert cb.pick_model("cuda", "en", "turbo") == "turbo"
    assert cb.pick_model("cuda", "hi", "turbo") == "multilingual"


def test_edge_multilingual_avoids_websocket_prosody(monkeypatch):
    eng = edge.EdgeEngine()
    calls = []

    async def fake_stream(text, voice_id, rate, pitch, volume):
        calls.append((text, voice_id, rate, pitch, volume))
        return b"mp3", [("Hello", 0.0, 0.5)]

    monkeypatch.setattr(eng, "_stream", fake_stream)
    monkeypatch.setattr(edge, "decode_to_float32", lambda data, sr=48000: np.zeros(sr, dtype=np.float32))
    sel = VoiceSelection(engine="edge", voice_id="en-US-AvaMultilingualNeural", speed=1.2, energy=0.9, expressive=True)
    assert eng.supports_native_speed(sel) is False
    eng.synthesize("Hello", sel)
    assert calls[0][2:] == ("+0%", "+0Hz", "+0%")


def test_room_tone_assembly_replaces_dead_silence():
    clip = np.full(4800, 0.25, dtype=np.float32)
    flat, _ = ap.assemble([clip, clip], [0.5], 0.1, 0.1, 48000, room_tone=False)
    warm, _ = ap.assemble([clip, clip], [0.5], 0.1, 0.1, 48000, room_tone=True)
    gap_slice = slice(int(0.25 * 48000), int(0.55 * 48000))
    assert np.all(flat[gap_slice] == 0.0)
    assert 0.0 < float(np.sqrt(np.mean(warm[gap_slice] ** 2))) < 0.005


@needs_ffmpeg
def test_expressive_speak_preserves_word_timings_and_target(tmp_path):
    script = (
        "[curious] Have you noticed this? [pause 0.6s] "
        "[suspense] Listen closely. Flat voices lose viewers. "
        "[excited] Now watch it come alive! [warm] That changes everything."
    )
    ws = Workspace.create(tmp_path / "jobs")
    voice = VoiceSelection(engine="fake", voice_id="v1", expressive=True)
    res = speak(script, voice, ws, engine=FakeEngine(), cache=False)
    a = analyze_script(script)
    assert len(res.words) == a.word_count
    assert len(res.sentence_spans) == len(a.sentences)
    srt = (ws.path / "captions.srt").read_text(encoding="utf-8")
    assert "[curious]" not in srt and "[excited]" not in srt and "[pause" not in srt
    assert dur.layout_total(a, synthesis_units(a, expressive=True), 1.0, expressive=True) > 1.0
    assert director.chatterbox_params("excited", 0.5)[0] > director.chatterbox_params("suspense", 0.5)[0]


def test_director_mood_inference_and_delivery_profiles():
    assert director.infer_mood("Wait for it...") == "suspense"
    assert director.infer_mood("That actually worked!") == "excited"
    assert director.infer_mood("Have you noticed this?") == "curious"
    assert director.infer_mood("No way.", is_first=False, is_last=False) == "dramatic"
    assert director.infer_mood("Welcome to the full walkthrough today.", is_first=True) == "curious"
    assert director.infer_mood("Thanks for watching until the very end.", is_last=True) == "warm"

    assert director.mood_tempo("excited") > director.mood_tempo("neutral") > director.mood_tempo("whisper")
    assert director.mood_eq_filter("excited") and director.mood_eq_filter("suspense")
    assert director.mood_eq_filter(None) is None

    excited_prosody = director.edge_mood_prosody("excited", 0.5, 1.0)
    whisper_prosody = director.edge_mood_prosody("whisper", 0.5, 1.0)
    assert excited_prosody != whisper_prosody

    assert director.expressive_pause_default("Hello.", None, explicit_pause=0.8) == pytest.approx(0.8)
    assert director.expressive_pause_default("Hello.", None, ends_paragraph=True) == pytest.approx(0.78)
    assert director.expressive_pause_default("Listen.", "suspense") > director.expressive_pause_default("Normal.", None)
    assert director.expressive_pause_default("Why?", None) > director.expressive_pause_default("Done.", None)
