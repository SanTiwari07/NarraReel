"""Exercise speech discovery, streaming WAV and the complete pipeline on loopback."""

import io
import json
import threading
import wave
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from types import SimpleNamespace

import numpy as np
import pytest
from fastapi.testclient import TestClient
from typer.testing import CliRunner

from narrareel import config
from narrareel.audio import ffmpeg as ff
from narrareel.cli import app
from narrareel.engines import ollama, registry
from narrareel.errors import EngineError, EngineUnavailable
from narrareel.models import VoiceSelection
from narrareel.pipeline.make import make_video
from narrareel.project import ProjectConfig
from narrareel.server import create_app

VOICE = VoiceSelection.parse("ollama:Zoey")
DEFAULT = VoiceSelection.parse("ollama:default")
needs_ffmpeg = pytest.mark.skipif(not ff.available(), reason="ffmpeg needed")


def wav_bytes(*, stream=False, width=2, channels=1, rate=24000):
    output = io.BytesIO()
    with wave.open(output, "wb") as file:
        file.setparams((channels, width, rate, 0, "NONE", ""))
        tone = np.sin(np.arange(rate) * 2 * np.pi * 220 / rate)
        file.writeframes(np.repeat(tone * 16000, channels).astype("<i2").tobytes())
    wav = bytearray(output.getvalue())
    if stream:
        wav[4:8] = wav[40:44] = b"\xff" * 4
    return bytes(wav)


@pytest.fixture
def server(monkeypatch):
    state = SimpleNamespace(
        requests=[],
        metadata={"capabilities": ["speech"], "voices": ["Zoey", "Freya", "Zoey"]},
        show_status=200,
        models_status=404,
        models=[],
        speech_status=200,
        wav=wav_bytes(stream=True),
        interrupt=False,
    )

    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass

        def do_GET(self):
            state.requests.append((self.path, None))
            self.send_response(state.models_status)
            self.end_headers()
            self.wfile.write(json.dumps({"data": state.models}).encode())

        def do_POST(self):
            payload = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            state.requests.append((self.path, payload))
            if self.path.endswith("/api/show"):
                self.send_response(state.show_status)
                self.end_headers()
                self.wfile.write(json.dumps(state.metadata).encode())
                return
            if not self.path.endswith("/v1/audio/speech"):
                self.send_error(404)
                return
            self.send_response(state.speech_status)
            self.send_header("Content-Type", "audio/wav")
            self.send_header("Transfer-Encoding", "chunked")
            self.end_headers()
            for chunk in (state.wav[:44], state.wav[44:]):
                self.wfile.write(f"{len(chunk):x}\r\n".encode() + chunk + b"\r\n")
            if not state.interrupt:
                self.wfile.write(b"0\r\n\r\n")

    registry.reset_instances()
    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as httpd:
        state.host = f"http://127.0.0.1:{httpd.server_port}"
        monkeypatch.setenv("NARRAREEL_OLLAMA_HOST", state.host + "/")
        thread = threading.Thread(target=httpd.serve_forever, args=(0.02,), daemon=True)
        thread.start()
        try:
            yield state
        finally:
            httpd.shutdown()
            thread.join()
            registry.reset_instances()


def test_defaults_and_overrides(monkeypatch):
    monkeypatch.delenv("NARRAREEL_OLLAMA_HOST")
    settings = config.load_settings()
    assert settings.ollama_host == "http://localhost:11434"
    assert settings.ollama_model == "phonon" and settings.ollama_voice == "default"
    monkeypatch.setattr(
        config,
        "_file_config",
        lambda: {
            "ollama_host": "https://speech.example.org/",
            "ollama_model": "local",
            "ollama_voice": "Freya",
        },
    )
    monkeypatch.setenv("NARRAREEL_OLLAMA_MODEL", "another")
    engine = ollama.OllamaEngine()
    assert not engine.capabilities.offline
    assert json.loads(engine.cache_voice_key(DEFAULT)) == [
        "https://speech.example.org",
        "another",
        "Freya",
    ]
    assert engine.cache_voice_key(DEFAULT) != engine.cache_voice_key(VOICE)


def test_in_flight_narration_keeps_its_server_and_voice_when_settings_change(server, monkeypatch):
    current = registry.get_engine("ollama")
    key = current.cache_voice_key(DEFAULT)
    monkeypatch.setenv("NARRAREEL_OLLAMA_HOST", server.host + "/another")
    monkeypatch.setenv("NARRAREEL_OLLAMA_MODEL", "second")
    monkeypatch.setenv("NARRAREEL_OLLAMA_VOICE", "Freya")
    new = registry.get_engine("ollama")
    assert current.cache_voice_key(DEFAULT) == key != new.cache_voice_key(DEFAULT)
    current.synthesize("First.", DEFAULT)
    new.synthesize("Second.", DEFAULT)
    assert [(path, body["model"], body["voice"]) for path, body in server.requests] == [
        ("/v1/audio/speech", "phonon", "default"),
        ("/another/v1/audio/speech", "second", "Freya"),
    ]


def test_discover_cli_and_streaming_audio(server):
    engine = registry.get_engine("ollama")
    assert engine.capabilities.offline and not engine.capabilities.cloning
    assert not engine.capabilities.native_speed and not engine.capabilities.native_word_timing
    assert engine.status().available
    assert [v.ref for v in registry.list_voices("ollama", "EN")] == [
        "ollama:default",
        "ollama:Zoey",
        "ollama:Freya",
    ]
    assert engine.list_voices("hi") == []
    assert server.requests == [("/api/show", {"model": "phonon"})]
    runner = CliRunner()
    assert runner.invoke(app, ["prepare", "ollama"]).exit_code == 0
    result = runner.invoke(app, ["voices", "--engine", "ollama", "--json"])
    assert json.loads(result.output)[1]["ref"] == "ollama:Zoey"
    audio = engine.synthesize("Good morning!", VOICE)
    assert server.requests[-1] == (
        "/v1/audio/speech",
        {"input": "Good morning!", "model": "phonon", "voice": "Zoey", "response_format": "wav"},
    )
    assert audio.words is None
    assert audio.sample_rate == 24000 and audio.samples.shape == (24000,)
    assert audio.samples.dtype == np.float32
    assert audio.samples.max() == pytest.approx(16000 / 32768, abs=1e-4)


@pytest.mark.parametrize("fields", [{}, {"voices": None}, {"voices": []}])
def test_model_without_voice_names_uses_configured_voice(server, monkeypatch, fields):
    server.metadata = {"capabilities": ["speech"], **fields}
    monkeypatch.setenv("NARRAREEL_OLLAMA_VOICE", "Robin")
    assert [v.ref for v in registry.list_voices("ollama")] == ["ollama:Robin"]


def test_compatible_server_and_configured_voice(server, monkeypatch):
    monkeypatch.setenv("NARRAREEL_OLLAMA_HOST", server.host + "/tts/v1/")
    monkeypatch.setenv("NARRAREEL_OLLAMA_MODEL", "local-tts")
    monkeypatch.setenv("NARRAREEL_OLLAMA_VOICE", "Robin")
    server.wav = wav_bytes(channels=2, rate=22050)
    engine = ollama.OllamaEngine()
    assert [v.ref for v in engine.list_voices()] == ["ollama:Robin"]
    assert server.requests == [("/tts/v1/models", None)]
    audio = engine.synthesize("Test.", DEFAULT)
    assert audio.samples.shape == (22050,) and audio.sample_rate == 22050
    assert server.requests[-1][0] == "/tts/v1/audio/speech"
    assert server.requests[-1][1]["voice"] == "Robin"
    engine.synthesize("Test.", VOICE)
    assert server.requests[-1][1]["voice"] == "Zoey"
    server.models_status = 200
    assert not ollama.OllamaEngine().status().available
    server.models = [{"id": "local-tts"}]
    assert ollama.OllamaEngine().status().available


@pytest.mark.parametrize(
    "show_status, metadata, hint",
    [
        (404, {"error": "model 'phonon:latest' not found"}, "ollama pull phonon"),
        (200, {"capabilities": ["completion"]}, "does not advertise speech"),
        (200, {"capabilities": ["speech"], "voices": "bad"}, "voice list"),
        (200, [], "metadata"),
        (503, {}, "HTTP 503"),
    ],
)
def test_unavailable_model_is_diagnosable(server, show_status, metadata, hint):
    server.show_status, server.metadata = show_status, metadata
    engine = registry.get_engine("ollama")
    status = engine.status()
    assert not status.available and hint in status.reason
    with pytest.raises(EngineUnavailable, match=hint):
        registry.list_voices("ollama")
    result = CliRunner().invoke(app, ["prepare", "ollama"])
    assert result.exit_code == 1 and hint in result.output
    assert all(path == "/api/show" for path, _ in server.requests)


def test_unreachable_server_does_not_break_doctor_or_other_engines(monkeypatch):
    monkeypatch.delenv("NARRAREEL_OLLAMA_HOST")

    def offline(self):
        raise ConnectionRefusedError

    monkeypatch.setattr(ollama.http.client.HTTPConnection, "connect", offline)
    result = CliRunner().invoke(app, ["doctor", "--json"])
    checks = {row["name"]: row for row in json.loads(result.output)}
    status = checks["Ollama speech"]
    assert not status["core"] and status["ok"] is None and "ollama serve" in status["detail"]
    assert checks["Online voices (Microsoft Edge)"]["ok"]


@pytest.mark.parametrize(
    "host", ["file:///tmp/test", "http://user:secret@localhost", "http://[", "http://localhost:bad"]
)
def test_invalid_host_does_not_leak_credentials(host, monkeypatch):
    monkeypatch.setenv("NARRAREEL_OLLAMA_HOST", host)
    status = ollama.OllamaEngine().status()
    assert not status.available and "NARRAREEL_OLLAMA_HOST" in status.reason
    assert "secret" not in status.reason


@pytest.mark.parametrize(
    "audio",
    [
        b"",
        b"invalid",
        wav_bytes()[:-4],
        wav_bytes(stream=True)[:-1],
        wav_bytes()[:44],
        wav_bytes(width=1),
    ],
)
def test_bad_or_truncated_wav_is_rejected(audio):
    with pytest.raises(EngineError, match="16-bit PCM WAV"):
        ollama._decode_wav(audio)


def test_failed_speech_never_returns_partial_audio_or_echoes_script(server):
    engine = ollama.OllamaEngine()
    secret = "A private sentence."
    with pytest.raises(EngineError, match="4,096"):
        engine.synthesize("a" * 4097, VOICE)
    assert server.requests == []
    server.speech_status = 400
    with pytest.raises(EngineError, match="HTTP 400") as failure:
        engine.synthesize(secret, VOICE)
    assert secret not in str(failure.value)
    server.speech_status = 200
    server.interrupt = True
    with pytest.raises(EngineError, match="closed"):
        engine.synthesize(secret, VOICE)


def test_public_demo_cannot_use_the_private_server(server, monkeypatch):
    monkeypatch.setattr("narrareel.engines.edge.EdgeEngine._fetch_all", lambda self: [])
    with TestClient(create_app(demo=True)) as client:
        assert "ollama" not in {e["id"] for e in client.get("/api/engines").json()}
        assert "ollama" not in {v["engine"] for v in client.get("/api/voices").json()}
        assert client.get("/api/voices?engine=ollama").status_code == 403
        assert client.get("/api/voices/ollama/Zoey/sample").status_code == 403
        voice = VOICE.model_dump()
        assert (
            client.post("/api/preview/voice", json={"text": "Test.", "voice": voice}).status_code
            == 403
        )
        for path in ("/api/jobs", "/api/jobs/job-id/rerender"):
            assert (
                client.post(path, json={"project": {"script": "Hi", "voice": voice}}).status_code
                == 403
            )
    assert server.requests == []


@pytest.mark.ffmpeg
@needs_ffmpeg
def test_api_sample_and_rerender_cache_follow_configuration(server, monkeypatch, tmp_path):
    monkeypatch.setattr("narrareel.timing.align.is_available", lambda: False)

    def calls():
        return [body for path, body in server.requests if path.endswith("/audio/speech")]

    with TestClient(create_app()) as client:
        refs = client.get("/api/voices?engine=ollama").json()
        assert any(v["ref"] == VOICE.ref for v in refs)
        for _ in range(2):
            sample = client.get("/api/voices/ollama/Zoey/sample")
            assert sample.status_code == 200 and sample.headers["content-type"] == "audio/mpeg"
        assert len(calls()) == 1
        monkeypatch.setenv("NARRAREEL_OLLAMA_MODEL", "other")
        assert client.get("/api/voices/ollama/Zoey/sample").is_success
        assert len(calls()) == 2 and calls()[-1]["model"] == "other"

    project = ProjectConfig(script="Hello there. Try again!", voice=DEFAULT, format="audio")
    folder = tmp_path / "render"
    result = make_video(project, folder)
    words = json.loads(result.words_json.read_text())
    assert [w["source"] for w in words] == ["estimated"] * 4
    assert [p["input"] for p in calls()[2:]] == ["Hello there.", "Try again!"]
    project.captions.preset = "comic"
    make_video(project, folder, reuse_audio=True)
    assert len(calls()) == 4
    monkeypatch.setenv("NARRAREEL_OLLAMA_VOICE", "Freya")
    make_video(project, folder, reuse_audio=True)
    assert len(calls()) == 6 and calls()[-1]["voice"] == "Freya"
    monkeypatch.setenv("NARRAREEL_OLLAMA_HOST", server.host + "/other")
    make_video(project, folder, reuse_audio=True)
    assert len(calls()) == 8 and server.requests[-1][0] == "/other/v1/audio/speech"
    monkeypatch.setenv("NARRAREEL_OLLAMA_MODEL", "third")
    make_video(project, folder, reuse_audio=True)
    assert len(calls()) == 10 and calls()[-1]["model"] == "third"
