"""Optional local English narration using an isolated Qwen3-TTS Base 0.6B worker."""

from __future__ import annotations

import hashlib
import json
import os
import re
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path
from typing import Any

import numpy as np

from .. import config
from ..download import sha256_of
from ..errors import EngineError, EngineUnavailable
from ..models import EngineCapabilities, EngineStatus, VoiceInfo, VoiceSelection
from ..script import director
from ..voices import get_profile, list_profiles, reference_path
from . import personal
from . import qwen_setup as setup
from .base import ProgressFn, SentenceAudio, TTSEngine

_HIDDEN = getattr(subprocess, "CREATE_NO_WINDOW", 0)
_last_probe: tuple[float, dict] | None = None


def _memory() -> tuple[int, int]:
    """Total and available physical MiB without importing the inference stack."""
    if sys.platform == "win32":
        import ctypes

        # MEMORYSTATUSEX starts with two DWORDs followed by seven DWORDLONGs.
        values = (ctypes.c_uint64 * 8)()
        values[0] = ctypes.sizeof(values)
        if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(values)):
            return values[1] >> 20, values[2] >> 20
    elif sys.platform == "linux":
        try:
            info = Path("/proc/meminfo").read_text()
        except OSError:
            return 0, 0
        fields = dict(re.findall(r"^(MemTotal|MemAvailable):\s+(\d+)", info, re.M))
        return int(fields.get("MemTotal", 0)) >> 10, int(fields.get("MemAvailable", 0)) >> 10
    return 0, 0


def resources() -> dict[str, Any]:
    global _last_probe
    if _last_probe and time.monotonic() - _last_probe[0] < 5:
        return _last_probe[1]
    ram, available = _memory()
    name, total, free, capability = "", 0, 0, 0.0
    try:
        result = subprocess.run(
            ["nvidia-smi", "--query-gpu=name,memory.total,memory.free,compute_cap",
             "--format=csv,noheader,nounits", "--id=0"],
            capture_output=True, text=True, timeout=4, check=True, creationflags=_HIDDEN,
        )
        gpu, mb, left, cc = result.stdout.strip().rsplit(",", 3)
        total, free, capability = int(mb), int(left), float(cc)
        name = gpu.strip()
    except (OSError, subprocess.SubprocessError, ValueError):
        pass
    reason = None
    if config.load_settings().device not in ("auto", "cuda", "cuda:0"):
        reason = "Qwen needs CUDA. This installation is configured for another device."
    elif not name or capability < 8:
        reason = "This Qwen setup needs a detected BF16-capable NVIDIA GPU."
    elif total < 5700 or ram < 11500:
        reason = "For this setup allow about 6 GB VRAM and 12 GB RAM or more."
    data = dict(gpu=name, vram_mib=total, free_vram_mib=free, ram_mib=ram,
                available_ram_mib=available, blocked=reason)
    _last_probe = (time.monotonic(), data)
    return data


def recommendation(language: str, ready: bool, legacy: bool, *, loaded: bool = False) -> tuple[str, str]:
    """Deployment policy for this single-sentence BF16 adapter, not a vendor minimum."""
    hw = resources()
    alternative = "chatterbox" if legacy else "none"
    if language.lower().split("-")[0] != "en":
        return alternative, "Use Chatterbox multilingual for non-English profiles."
    if hw["blocked"]:
        return alternative, hw["blocked"]
    if not loaded and (hw["available_ram_mib"] < 3072 or hw["free_vram_mib"] < 4096):
        return alternative, "Memory is busy. Close other apps and refresh before trying Qwen."
    if not ready:
        return alternative, "This GPU is a candidate for Qwen once its runtime and weights are installed."
    if hw["ram_mib"] >= 15000 and hw["vram_mib"] >= 7500:
        return "qwen", "Good fit for English narration at batch one. Compare with Chatterbox for more expressive delivery."
    if legacy:
        return "chatterbox", "Limited memory headroom. Try a short Qwen preview before a longer render."
    return "qwen", "Limited headroom. Start with a short English preview."


def _reference(voice_id: str):
    profile = get_profile(voice_id)
    if not profile.consent.accepted or profile.id != voice_id:
        raise EngineError("This voice does not have a valid grant.")
    if profile.language.lower().split("-")[0] != "en":
        raise EngineError("Qwen is enabled for English profiles only. Choose Chatterbox for this voice.")
    path = reference_path(voice_id)
    if not path.is_file():
        raise EngineError("The reference is missing. Select a saved voice again.")
    return profile, path, sha256_of(path)


def conditioning(voice_id: str) -> dict[str, Any]:
    _, ref, digest = _reference(voice_id)
    return _read_transcript(ref, digest)


def _read_transcript(ref: Path, digest: str) -> dict[str, Any]:
    data = {"digest": digest, "text": "", "draft": False}
    path = ref.with_name("qwen-reference.json")
    if path.is_file():
        try:
            saved = json.loads(path.read_bytes())
            if saved["digest"] == digest and isinstance(saved["text"], str) and len(saved["text"]) <= 2000:
                data.update(text=saved["text"], draft=bool(saved.get("draft")))
        except (OSError, ValueError, TypeError, KeyError) as exc:
            raise EngineError("Cannot read the saved Qwen transcript. Save a corrected copy.") from exc
    return data


def save_transcript(voice_id: str, digest: str, text: str, *, draft: bool = False) -> None:
    _, ref, current = _reference(voice_id)
    if current != digest or len(text) > 2000:
        raise EngineError("Check the reference and transcript length, then reload the profile.")
    dest = ref.with_name("qwen-reference.json")
    payload = dict(digest=current, text=text.strip(), draft=draft)
    with tempfile.NamedTemporaryFile(dir=dest.parent, delete=False) as temp:
        temp.write(json.dumps(payload).encode())
    try:
        os.replace(temp.name, dest)
    finally:
        Path(temp.name).unlink(missing_ok=True)


def _request(voice_id: str) -> dict[str, Any]:
    profile, ref, digest = _reference(voice_id)
    data = _read_transcript(ref, digest)
    key = hashlib.sha256(json.dumps([profile.id, digest, profile.seed, data["text"]]).encode()).hexdigest()
    return dict(reference=str(ref.resolve()), digest=digest, transcript=data["text"], seed=profile.seed, key=key)


class QwenEngine(TTSEngine):
    id = "qwen"
    display_name = "Qwen3-TTS 0.6B Base"
    version = setup.REVISION + "-bf16-1"
    capabilities = EngineCapabilities(offline=True, cloning=True, languages=["en"], needs_gpu="yes")

    def __init__(self):
        self._process: subprocess.Popen | None = None
        self._idle: threading.Timer | None = None
        self._root: Path | None = None

    @property
    def loaded(self) -> bool:
        return self._process is not None and self._process.poll() is None

    def status(self) -> EngineStatus:
        reason = resources()["blocked"]
        if not reason and (not setup.interpreter().is_file() or setup.installing()):
            reason = f"Set up Qwen separately with {setup.SETUP}"
        if reason:
            return EngineStatus(available=False, reason=reason)
        if not setup.present():
            return EngineStatus(available=True, needs_download=True, download_size_mb=2516,
                                reason="Download weights with python -m narrareel prepare qwen")
        return EngineStatus(available=True)

    def list_voices(self, language: str | None = None) -> list[VoiceInfo]:
        return [VoiceInfo(engine=self.id, id=p.id, name=p.name, language=p.language,
                          gender="unknown", offline=True, custom=True)
                for p in list_profiles() if p.consent.accepted
                and p.language.lower().split("-")[0] == "en"
                and (not language or p.language.lower().startswith(language.lower()))]

    def cache_voice_key(self, voice: VoiceSelection) -> str:
        return _request(voice.voice_id)["key"]

    def prepare(self, progress: ProgressFn | None = None) -> None:
        status = self.status()
        if not status.available:
            raise EngineUnavailable(status.reason or "Qwen is unavailable.")
        with personal.activate(self.release):
            self.release()
            setup.download(progress)
            self._call({"prepare": True})

    def release(self) -> None:
        with personal.lock:
            if self._idle:
                self._idle.cancel()
                self._idle = None
            proc, self._process = self._process, None
            if proc is not None:
                if proc.poll() is None:
                    proc.terminate()
                proc.wait(timeout=15)
                proc.stdin.close()
                proc.stdout.close()

    def _expire(self) -> None:
        with personal.lock:
            if self._idle is threading.current_thread():
                self.release()

    def _start(self) -> subprocess.Popen:
        root = setup.folder().resolve()
        if self._process and self._process.poll() is None and self._root == root:
            return self._process
        self.release()
        status = self.status()
        if not status.available or status.needs_download:
            raise EngineUnavailable(status.reason or "Qwen is unavailable.")
        if _memory()[1] < 3072:
            raise EngineUnavailable("Qwen needs more free system memory. Close other apps and retry.")
        setup.verify(root)
        self._root = root
        self._process = subprocess.Popen(
            [str(setup.interpreter()), "-I", "-B", "-u", str(Path(__file__).with_name("qwen_worker.py")), str(root)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
            creationflags=_HIDDEN,
        )
        return self._process

    def _call(self, request: dict[str, Any]) -> SentenceAudio | None:
        try:
            proc = self._start()
            timeout = threading.Timer(300, proc.kill)
            timeout.daemon = True
            timeout.start()
            try:
                proc.stdin.write(json.dumps(request).encode() + b"\n")
                proc.stdin.flush()
                result = json.loads(proc.stdout.readline(4096))
                if "error" in result:
                    raise EngineError(result["error"])
                audio = None
                if not request.get("prepare"):
                    rate, count = result["rate"], result["count"]
                    if rate != 24000 or not 0 < count <= 130 * rate:
                        raise EngineError("Invalid Qwen audio header.")
                    samples = np.frombuffer(proc.stdout.read(count * 4), dtype="<f4")
                    if len(samples) != count or not np.isfinite(samples).all() or not samples.any():
                        raise EngineError("Qwen returned incomplete or invalid audio.")
                    audio = SentenceAudio(samples.copy(), rate)
                elif result.get("ready") is not True:
                    raise EngineError("Qwen did not initialize.")
            finally:
                timeout.cancel()
        except EngineError:
            self.release()
            raise
        except (OSError, ValueError, KeyError, TypeError, subprocess.SubprocessError) as exc:
            self.release()
            raise EngineError("Qwen worker stopped or timed out. Check free memory and retry.") from exc
        if self._idle:
            self._idle.cancel()
        self._idle = threading.Timer(180, self._expire)
        self._idle.daemon = True
        self._idle.start()
        return audio

    def synthesize(self, text: str, voice: VoiceSelection) -> SentenceAudio:
        return self._speak(text, voice)

    def synthesize_unit(self, unit, voice: VoiceSelection, *, beat_idx: int = 0) -> SentenceAudio:
        return self._speak(unit.text, voice, mood=unit.mood, beat_idx=beat_idx)

    def _speak(
        self, text: str, voice: VoiceSelection, *, mood: str | None = None, beat_idx: int = 0
    ) -> SentenceAudio:
        if re.search(r"[\u0900-\u097f]", text):
            raise EngineError("Qwen is configured for English. Choose a Hindi-capable voice for this text.")
        with personal.activate(self.release):
            data = _request(voice.voice_id)
            payload: dict[str, Any] = dict(text=text, **data)
            if mood or voice.expressive:
                payload["seed"] = data["seed"] + beat_idx * 17
                payload.update(director.qwen_sampling(mood))
            audio = self._call(payload)
            if audio is None or self.cache_voice_key(voice) != data["key"]:
                raise EngineError("Voice settings changed while generating. Please retry.")
            return audio
