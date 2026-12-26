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


def test_conversational_emotion_tags_and_transition_pauses():
    raw = (
        "[reassurance] Hey, take your time. "
        "[discovery] Wait, listen to this! [chuckle] "
        "[relief] [sigh] Oh, there's *another* copy. "
        "[apology] [clear throat] I'm sorry about earlier."
    )
    a = analyze_script(raw)
    assert a.director_tags == 7
    for tag in ("[reassurance]", "[discovery]", "[relief]", "[apology]", "[chuckle]", "[sigh]", "[clear throat]"):
        assert tag not in a.text
    assert [s.mood for s in a.sentences] == ["reassurance", "discovery", "relief", "apology"]
    assert "[clear throat]" in (a.sentences[3].tts_text or "")

    # Emotional transitions get a breathing bonus over same-mood continuation pauses.
    same_pause = director.expressive_pause_default("Done.", "reassurance", next_mood="reassurance")
    turn_pause = director.expressive_pause_default("Done.", "reassurance", next_mood="discovery")
    assert turn_pause > same_pause

    # Macro dynamic contrast: intimate moods soften while high-arousal moods lift.
    assert director.mood_gain_db("joy") > director.mood_gain_db("neutral") > director.mood_gain_db("whisper")
    assert director.mood_gain_db("nostalgia") < 0.0

    # Performance plan exposes phrase-by-phrase conversational structure.
    plan = director.build_performance_plan(a, emotion_ref=None)
    assert len(plan) == 4
    assert plan[0]["mood"] == "reassurance"
    assert plan[0]["transition_after"] is True
    assert "another" in [w.strip(".,!?") for w in plan[2]["emphasis"]]

    # A reaction cue placed between two sentences must attach once (to the sentence it opens), never duplicate.
    between = analyze_script("[nostalgia] First sentence. [sigh] Second sentence.")
    assert between.sentences[0].tts_text is None
    assert between.sentences[1].tts_text == "[sigh] Second sentence."
    grouped = synthesis_units(between, expressive=True)
    assert len(grouped) == 1 and (grouped[0].tts_text or "").count("[sigh]") == 1


def test_emotion_reference_discovery_and_window_selection(tmp_path, monkeypatch):
    from narrareel.script import emotion_refs

    wav_dir = tmp_path / "wav"
    wav_dir.mkdir()
    sr = 16000
    t = np.arange(sr * 10, dtype=np.float32) / sr
    # First 4s quiet steady tone, middle 4s dynamically modulated, last 2s quiet.
    env = np.where((t >= 4.0) & (t <= 8.0), 0.15 + 0.35 * np.abs(np.sin(2 * np.pi * 2.5 * t)), 0.02)
    sig = (env * np.sin(2 * np.pi * 220 * t)).astype(np.float32)
    ap.write_wav(wav_dir / "06_relief.wav", sig, sr)
    manifest = [
        {
            "speaker": "S06",
            "emotion": "relief",
            "wav": "wav/06_relief.wav",
            "seconds": 10.0,
            "script": "Oh, it's in the other tab.",
            "direction": "Ease into relief.",
        }
    ]
    (tmp_path / "manifest.json").write_text(__import__("json").dumps(manifest), encoding="utf-8")
    monkeypatch.setenv("NARRAREEL_EMOTION_REFS_DIR", str(tmp_path))

    refs = emotion_refs.list_emotion_references()
    assert any(r.emotion == "relief" for r in refs)
    resolved = emotion_refs.resolve_emotion_reference("auto", mood="relief")
    assert resolved is not None and resolved.emotion == "relief"
    assert emotion_refs.resolve_emotion_reference("relief") is not None

    win = emotion_refs.select_prosody_window(sig, sr, max_sec=4.0)
    assert win.size == 4 * sr
    # Should pick the high-energy dynamic middle window over the quiet opening.
    assert float(np.sqrt(np.mean(win**2))) > float(np.sqrt(np.mean(sig[: 4 * sr] ** 2))) * 2.0


def test_word_emphasis_lifts_target_span_without_changing_length():
    from narrareel.models import Token, WordTiming

    sr = 48000
    tone = (0.2 * np.sin(2 * np.pi * 220 * np.arange(sr * 2, dtype=np.float32) / sr)).astype(np.float32)
    tokens = [
        Token(text="hello", norm="hello", start_char=0, end_char=5, sentence_idx=0, emphasis=False),
        Token(text="world", norm="world", start_char=6, end_char=11, sentence_idx=0, emphasis=True),
    ]
    words = [
        WordTiming(token_idx=0, text="hello", start=0.1, end=0.6),
        WordTiming(token_idx=1, text="world", start=1.0, end=1.5),
    ]
    boosted = ap.apply_word_emphasis(tone, words, tokens, sr, boost_db=2.0)
    assert boosted.size == tone.size
    rms_plain = float(np.sqrt(np.mean(boosted[int(0.2 * sr) : int(0.5 * sr)] ** 2)))
    rms_emph = float(np.sqrt(np.mean(boosted[int(1.1 * sr) : int(1.4 * sr)] ** 2)))
    assert rms_emph > rms_plain * 1.15


def test_direct_cli_and_emotion_ref_security(tmp_path):
    from fastapi.testclient import TestClient
    from typer.testing import CliRunner

    from narrareel.cli import app as cli_app
    from narrareel.jobs.runner import JobRunner
    from narrareel.server import create_app

    script = tmp_path / "scene.txt"
    script.write_text("[relief] [sigh] Wait, there's *another* copy. [discovery] Play it again!", encoding="utf-8")
    res = CliRunner().invoke(cli_app, ["direct", str(script), "--json"])
    assert res.exit_code == 0, res.output
    data = __import__("json").loads(res.output)
    assert data["director_tags"] == 3
    assert [b["mood"] for b in data["beats"]] == ["relief", "discovery"]

    with TestClient(create_app(runner=JobRunner(tmp_path / "jobs"), static_dir=tmp_path / "no-ui")) as client:
        assert client.get("/api/voices/emotion-references").status_code == 200
        # HTTP API must reject arbitrary file paths passed as emotion_ref.
        bad = client.post(
            "/api/preview/voice",
            json={
                "text": "Hello world.",
                "voice": {
                    "engine": "edge",
                    "voice_id": "en-US-AvaNeural",
                    "emotion_ref": str(tmp_path / "secret.wav"),
                },
            },
        )
        assert bad.status_code == 422 and "Unknown emotion reference" in bad.json()["error"]
