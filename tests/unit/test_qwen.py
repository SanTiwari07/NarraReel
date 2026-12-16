"""Hardware, consent, isolation and protocol checks without downloading models."""
import io
import json
from types import SimpleNamespace

import numpy as np
import pytest
from fastapi.testclient import TestClient

from narrareel import voices
from narrareel.engines import personal, qwen, registry
from narrareel.engines import qwen_setup as setup
from narrareel.errors import EngineError
from narrareel.models import EngineStatus, VoiceSelection
from narrareel.server import create_app


@pytest.fixture
def profile(tmp_path, monkeypatch):
    monkeypatch.setenv("NARRAREEL_HOME", str(tmp_path))
    monkeypatch.delenv("NARRAREEL_MODEL_DIR", raising=False)
    monkeypatch.delenv("NARRAREEL_QWEN_PYTHON", raising=False)
    registry.reset_instances()
    folder = voices.profile_dir("test")
    folder.mkdir()
    info = voices.VoiceProfile(id="test", name="Fixture", created_at="today",
                               consent=voices.Consent(accepted=True, at="today"))
    (folder / "profile.json").write_text(info.model_dump_json())
    (folder / "reference.wav").write_bytes(b"sample bytes for hash only")
    yield VoiceSelection(engine="qwen", voice_id="test")
    registry.reset_instances()


@pytest.fixture
def hardware(monkeypatch):
    hw = dict(gpu="test", vram_mib=8151, free_vram_mib=7800, ram_mib=16107,
              available_ram_mib=5000, blocked=None)
    monkeypatch.setattr(qwen, "resources", lambda: hw)
    return hw


def test_hardware_policy(hardware):
    assert qwen.recommendation("en-IN", True, True)[0] == "qwen"
    assert qwen.recommendation("hi", True, True)[0] == "chatterbox"
    assert qwen.recommendation("en", False, True)[0] == "chatterbox"
    hardware["free_vram_mib"] = 1500
    assert qwen.recommendation("en", True, True)[0] == "chatterbox"
    assert qwen.recommendation("en", True, True, loaded=True)[0] == "qwen"
    hardware.update(free_vram_mib=6000, available_ram_mib=1900)
    assert qwen.recommendation("en", True, False)[0] == "none"
    hardware.update(available_ram_mib=6000, vram_mib=6000)
    assert qwen.recommendation("en", True, True)[0] == "chatterbox"
    hardware["blocked"] = "No CUDA"
    assert not qwen.QwenEngine().status().available
    assert qwen.recommendation("en", True, False)[0] == "none"


def test_preflight_and_integrity(profile, hardware, monkeypatch):
    eng = registry.get_engine("qwen")
    assert not eng.status().available
    monkeypatch.setattr(setup, "interpreter", lambda: voices.reference_path("test"))
    assert eng.status().needs_download
    root = setup.folder()
    root.mkdir(parents=True)
    monkeypatch.setattr(setup, "FILES", {"config.json": [2, "bad"]})
    (root / "config.json").write_bytes(b"{}")
    with pytest.raises(EngineError, match="integrity"):
        setup.verify(root)


def test_profile_and_prompt_identity(profile):
    engine = registry.get_engine("qwen")
    assert engine.list_voices()[0].ref == "qwen:test"
    key = engine.cache_voice_key(profile)
    ref = qwen.conditioning("test")
    qwen.save_transcript("test", ref["digest"], "Reference words")
    assert engine.cache_voice_key(profile) != key
    assert "Reference words" not in engine.cache_voice_key(profile)
    voices.reference_path("test").write_bytes(b"new recording")
    assert qwen.conditioning("test")["text"] == ""
    assert engine.cache_voice_key(profile) != key
    with pytest.raises(EngineError):
        qwen.save_transcript("test", ref["digest"], "Stale")
    meta = voices.get_profile("test")
    meta.consent.accepted = False
    (voices.profile_dir("test") / "profile.json").write_text(meta.model_dump_json())
    assert engine.list_voices() == []
    with pytest.raises(EngineError, match="grant"):
        engine.cache_voice_key(profile)


def test_switch_releases_only_the_previous_model():
    released = []
    personal.shutdown()
    with personal.activate(released.clear):
        pass
    released.append("qwen")
    with personal.activate(released.clear):
        assert released == ["qwen"]
    with personal.activate(lambda: released.append("other")):
        assert released == []
    personal.shutdown()
    assert released == ["other"]


def test_worker_frames_and_truncated_output(profile, monkeypatch):
    engine = registry.get_engine("qwen")
    header = json.dumps({"rate": 24000, "count": 3}).encode() + b"\n"
    data = np.array([0.1, 0, -0.1], dtype="<f4")
    proc = SimpleNamespace(stdin=io.BytesIO(), stdout=io.BytesIO(header + data.tobytes() + header),
                           kill=lambda: None)
    monkeypatch.setattr(engine, "_start", lambda: proc)
    np.testing.assert_array_equal(engine.synthesize("hello", profile).samples, data)
    with pytest.raises(EngineError, match="invalid audio"):
        engine.synthesize("again", profile)
    with pytest.raises(EngineError, match="English"):
        engine.synthesize("हिन्दी", profile)


def test_api_settings(profile, hardware, monkeypatch):
    monkeypatch.setattr(qwen.QwenEngine, "status", lambda self: EngineStatus(available=True))
    url = "/api/voices/custom/test"
    with TestClient(create_app()) as client:
        response = client.get(url + "/models")
        assert response.headers["cache-control"] == "no-store"
        assert response.json()["recommended"] == "qwen"
        body = dict(digest=response.json()["transcript"]["digest"], text="Test words")
        assert client.put(url + "/transcript", json=body).is_success
        assert client.get(url + "/models").json()["transcript"]["text"] == body["text"]
        assert client.put(url + "/transcript", json=dict(body, text="x"*2001)).status_code == 422
    with TestClient(create_app(demo=True)) as client:
        assert client.get(url + "/models").status_code == 403
        assert client.get("/api/voices?engine=qwen").status_code == 403
        request = {"text": "hello", "voice": profile.model_dump()}
        assert client.post("/api/preview/voice", json=request).status_code == 403
