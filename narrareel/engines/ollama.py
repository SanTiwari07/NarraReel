"""Text-to-speech from a user-managed Ollama or compatible speech server."""

from __future__ import annotations

import http.client
import io
import json
import shutil
import struct
import threading
import time
import wave
from dataclasses import dataclass
from urllib.parse import urlsplit

import numpy as np

from .. import config
from ..errors import EngineError, EngineUnavailable
from ..models import EngineCapabilities, EngineStatus, VoiceInfo, VoiceSelection
from .base import ProgressFn, SentenceAudio, TTSEngine

MAX_INPUT = 4096
MAX_WAV_BYTES = 64 * 1024 * 1024
MAX_METADATA_BYTES = 4 * 1024 * 1024


def _request(host: str, path: str, body: dict | None, *, speech: bool = False) -> tuple[int, bytes]:
    """Connect directly. Never forward scripts through environment proxies or redirects."""
    try:
        url = urlsplit(host)
        if (
            url.scheme not in {"http", "https"}
            or not url.hostname
            or url.username is not None
            or url.query
            or url.fragment
        ):
            raise ValueError
        connection = (
            http.client.HTTPSConnection if url.scheme == "https" else http.client.HTTPConnection
        )
        # An idle localhost port can take seconds to refuse a connection on Windows.
        conn = connection(url.hostname, url.port, timeout=0.25 if _local(host) else 3)
    except ValueError as exc:
        raise EngineUnavailable(
            "Set NARRAREEL_OLLAMA_HOST to an HTTP or HTTPS base URL without credentials, "
            "for example http://localhost:11434."
        ) from exc

    limit = MAX_WAV_BYTES if speech else MAX_METADATA_BYTES
    try:
        data = json.dumps(body).encode() if body is not None else None
        conn.connect()
        conn.sock.settimeout(120 if speech else 3)
        conn.request(
            "POST" if data else "GET", url.path + path, data, {"Content-Type": "application/json"}
        )
        with conn.getresponse() as response:
            length = response.length
            content = response.read(limit + 1)
            if len(content) > limit:
                raise EngineError(
                    "The speech server response is too large. Check the model and input."
                )
            if length is not None and len(content) != length:
                raise EngineError("The speech server closed the connection early. Try again.")
            return response.status, content
    except http.client.IncompleteRead as exc:
        raise EngineError("The speech server closed the connection early. Try again.") from exc
    except (OSError, http.client.HTTPException, ValueError) as exc:
        if _local(host) and not host.endswith("/v1"):
            hint = (
                "Run `ollama serve`."
                if shutil.which("ollama")
                else "Install Ollama and run `ollama serve`."
            )
        else:
            hint = "Check that the server is running."
        raise EngineUnavailable(
            f"Could not reach the speech server at {host}. {hint} Check NARRAREEL_OLLAMA_HOST."
        ) from exc
    finally:
        conn.close()


def _metadata(data: bytes) -> dict:
    try:
        obj = json.loads(data)
        if isinstance(obj, dict):
            return obj
    except (ValueError, RecursionError):
        pass
    raise EngineUnavailable(
        "Invalid model metadata. Check NARRAREEL_OLLAMA_HOST and update Ollama."
    )


def _decode_wav(data: bytes) -> SentenceAudio:
    """Read ordinary PCM WAV and Ollama's streaming WAV (size fields set to UINT32_MAX)."""
    try:
        with wave.open(io.BytesIO(data), "rb") as wav:
            channels, width, rate, frames = wav.getparams()[:4]
            if width != 2 or channels not in (1, 2) or not 8000 <= rate <= 192000:
                raise ValueError
            # Bound the read by the actual response size, even for an unknown-length stream.
            raw = wav.readframes(len(data) // (channels * width))
            frame_size = channels * width
            if (
                not raw
                or len(raw) % frame_size
                or frames not in (len(raw) // frame_size, 0xFFFFFFFF // frame_size)
            ):
                raise ValueError
    except (EOFError, OSError, ValueError, wave.Error, struct.error) as exc:
        raise EngineError(
            "The speech server returned invalid or incomplete audio. "
            "Use a model that returns 16-bit PCM WAV and try again."
        ) from exc
    samples = np.frombuffer(raw, dtype="<i2").astype(np.float32) / 32768.0
    if channels == 2:
        samples = samples.reshape(-1, 2).mean(axis=1)
    return SentenceAudio(samples, rate)


def _language(model: str) -> str:
    tag = model.rsplit(":", 1)[-1].removeprefix("40m-")
    if tag == "multilingual":
        return "multi"
    return tag if tag in {"de", "es", "fr", "pt"} else "en"


def _local(host: str) -> bool:
    try:
        return urlsplit(host).hostname in {"localhost", "127.0.0.1", "::1"}
    except ValueError:
        return False


def _voice(settings: config.Settings, voice: VoiceSelection) -> str:
    return settings.ollama_voice if voice.voice_id == "default" else voice.voice_id


@dataclass(frozen=True)
class _Catalog:
    host: str
    model: str
    checked: float
    names: tuple[str, ...]
    detail: str


def _discover(host: str, model: str) -> _Catalog:
    if not model:
        raise EngineUnavailable("Set NARRAREEL_OLLAMA_MODEL to a speech model such as phonon.")
    if host.endswith("/v1"):
        # A compatible server may implement only speech. Never send sample text for discovery.
        status, data = _request(host, "/models", None)
        if status == 200:
            models = _metadata(data).get("data")
            if not isinstance(models, list) or not any(
                isinstance(m, dict) and m.get("id") == model for m in models
            ):
                raise EngineUnavailable(
                    f"Model '{model}' was not listed. Check NARRAREEL_OLLAMA_MODEL."
                )
        elif status not in (404, 405, 501):
            raise EngineUnavailable(
                f"Speech server returned HTTP {status}. Check NARRAREEL_OLLAMA_HOST."
            )
        return _Catalog(
            host,
            model,
            time.monotonic(),
            (),
            f"Server reachable, '{model}' speech checked on first use.",
        )

    status, data = _request(host, "/api/show", {"model": model})
    if status == 404:
        raise EngineUnavailable(
            f"Ollama could not find '{model}'. Run `ollama pull {model}` on the server. "
            "Phonon needs Apple silicon. For a compatible speech API, use a host ending in /v1."
        )
    if status != 200:
        raise EngineUnavailable(
            f"Ollama returned HTTP {status}. Check the server and speech model."
        )
    info = _metadata(data)
    capabilities = info.get("capabilities")
    if not isinstance(capabilities, list) or "speech" not in capabilities:
        raise EngineUnavailable(
            f"'{model}' does not advertise speech. Choose a speech model or update Ollama."
        )
    voices = info.get("voices")
    if voices is None:
        voices = []
    if not isinstance(voices, list):
        raise EngineUnavailable("Invalid Ollama voice list. Update Ollama and check the model.")
    names = tuple(v.strip() for v in voices if isinstance(v, str) and v.strip())
    return _Catalog(
        host, model, time.monotonic(), names, f"'{model}' is installed and supports speech."
    )


class OllamaEngine(TTSEngine):
    id = "ollama"
    display_name = "Ollama speech"

    def __init__(self) -> None:
        # A job must use the same endpoint and model for every sentence and cache key.
        self._settings = config.load_settings()
        self._catalog: _Catalog | None = None
        self._lock = threading.Lock()

    def configuration_current(self) -> bool:
        return self._settings == config.load_settings()

    @property
    def capabilities(self) -> EngineCapabilities:
        settings = self._settings
        return EngineCapabilities(
            offline=_local(settings.ollama_host), languages=[_language(settings.ollama_model)]
        )

    def _get_catalog(self) -> _Catalog:
        # The registry, CLI and pipeline can query status several times per request.
        with self._lock:
            last = self._catalog
            if last and time.monotonic() - last.checked < 2:
                return last
            self._catalog = _discover(self._settings.ollama_host, self._settings.ollama_model)
            return self._catalog

    def status(self) -> EngineStatus:
        try:
            catalog = self._get_catalog()
        except EngineError as exc:
            return EngineStatus(available=False, reason=str(exc))
        return EngineStatus(available=True, reason=catalog.detail)

    def prepare(self, progress: ProgressFn | None = None) -> None:
        catalog = self._get_catalog()
        if progress:
            progress(1.0, catalog.detail)

    def list_voices(self, language: str | None = None) -> list[VoiceInfo]:
        settings = self._settings
        catalog = self._get_catalog()
        lang = _language(catalog.model)
        if language and not lang.startswith(language.lower()):
            return []
        names = dict.fromkeys([settings.ollama_voice, *catalog.names])
        return [
            VoiceInfo(
                engine=self.id, id=name, name=name, language=lang, offline=_local(catalog.host)
            )
            for name in names
            if name and (name != "default" or settings.ollama_voice == "default")
        ]

    def cache_voice_key(self, voice: VoiceSelection) -> str:
        settings = self._settings
        return json.dumps([settings.ollama_host, settings.ollama_model, _voice(settings, voice)])

    def synthesize(self, text: str, voice: VoiceSelection) -> SentenceAudio:
        if not text.strip() or len(text) > MAX_INPUT:
            raise EngineError(
                "Ollama needs 1 to 4,096 characters per request. Split long sentences."
            )
        settings = self._settings
        host = settings.ollama_host
        path = "/audio/speech" if host.endswith("/v1") else "/v1/audio/speech"
        status, data = _request(
            host,
            path,
            {
                "model": settings.ollama_model,
                "voice": _voice(settings, voice),
                "input": text,
                "response_format": "wav",
            },
            speech=True,
        )
        if status != 200:
            if status == 404 and not host.endswith("/v1"):
                raise EngineUnavailable(
                    f"Ollama speech was not found. Update Ollama and run `ollama pull {settings.ollama_model}`."
                )
            raise EngineError(
                f"Speech failed (HTTP {status}). Check the model, platform support and voice "
                "with `narrareel voices --engine ollama`."
            )
        return _decode_wav(data)
