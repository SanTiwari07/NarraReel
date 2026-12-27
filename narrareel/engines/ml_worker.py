"""Persistent framed ML sidecar worker for the Rust NarraReel runtime.

Wire protocol (stdin -> stdout):
- Request: one UTF-8 JSON line terminated by ``\\n``.
  When the request includes ``pcm_bytes`` or ``bin_bytes`` > 0, that exact number of raw
  binary bytes immediately follows the JSON line.
- Progress (optional, for long ops like prepare/install/storage_set):
  one UTF-8 JSON line ``{"progress": true, "fraction": 0.5, "message": "..."}``.
- Final Response: one UTF-8 JSON header line terminated by ``\\n``.
  When ``pcm_bytes`` > 0, the header is immediately followed by that exact number of raw bytes.

OS file descriptor 1 is duplicated to a private protocol handle and redirected to stderr
so neither Python prints nor C/CUDA/ONNX/espeak libraries can corrupt framed stdout.
"""

from __future__ import annotations

import importlib.util
import json
import logging
import os
import sys
import threading
from dataclasses import asdict
from typing import Any


def _read_exact(stream, n: int) -> bytes | None:
    if n <= 0:
        return b""
    chunks: list[bytes] = []
    remaining = n
    while remaining > 0:
        chunk = stream.read(remaining)
        if not chunk:
            return None
        chunks.append(chunk)
        remaining -= len(chunk)
    return b"".join(chunks)


def _check_engine_ready(eng) -> None:
    from narrareel.errors import EngineUnavailable

    status = eng.status()
    if not status.available:
        raise EngineUnavailable(status.reason or f"Voice engine '{eng.id}' is not available.")
    if status.needs_download:
        raise EngineUnavailable(
            f"{status.reason or 'A model download is needed.'} "
            f"Run `narrareel prepare {eng.id}` first (~{status.download_size_mb} MB)."
        )


def main() -> None:
    wire_in = sys.stdin.buffer
    # Duplicate OS FD 1 for our framed protocol, then redirect FD 1 -> FD 2 (stderr)
    # so native C/C++/CUDA/onnxruntime writes never corrupt stdout framing.
    wire_fd = os.dup(1)
    os.dup2(2, 1)
    wire_out = os.fdopen(wire_fd, "wb", buffering=0)
    sys.stdout = sys.stderr

    def send(payload: dict[str, Any], raw: bytes = b"") -> None:
        if raw:
            payload = {**payload, "pcm_bytes": len(raw)}
        wire_out.write((json.dumps(payload, ensure_ascii=False) + "\n").encode("utf-8"))
        if raw:
            wire_out.write(raw)
        wire_out.flush()

    def send_progress(fraction: float, message: str) -> None:
        wire_out.write(
            (
                json.dumps(
                    {"progress": True, "fraction": float(fraction), "message": str(message)},
                    ensure_ascii=False,
                )
                + "\n"
            ).encode("utf-8")
        )
        wire_out.flush()

    def send_error(exc: Exception) -> None:
        send({"ok": False, "error": str(exc), "error_type": type(exc).__name__})

    import numpy as np

    from narrareel import model_store
    from narrareel import voices as voices_mod
    from narrareel.engines import installer, personal, registry
    from narrareel.models import VoiceSelection
    from narrareel.script.analyze import SynthUnit

    model_store.apply()
    lvl = os.environ.get("NARRAREEL_LOG_LEVEL", "").upper()
    if lvl in {"DEBUG", "INFO", "WARNING"}:
        logging.basicConfig(
            level=getattr(logging, lvl),
            stream=sys.stderr,
            format="%(levelname)s %(name)s: %(message)s",
        )
    align_available = importlib.util.find_spec("faster_whisper") is not None

    while True:
        raw_line = wire_in.readline()
        if not raw_line:
            break
        if not raw_line.strip():
            continue
        try:
            req = json.loads(raw_line.decode("utf-8"))
        except Exception as exc:
            send_error(ValueError(f"Invalid JSON frame: {exc}"))
            continue

        # Always drain any attached binary payload FIRST so framing can never desync.
        in_bytes = int(req.get("pcm_bytes") or req.get("bin_bytes") or 0)
        raw_payload = b""
        if in_bytes > 0:
            got = _read_exact(wire_in, in_bytes)
            if got is None:
                send(
                    {
                        "ok": False,
                        "error": "Truncated binary payload.",
                        "error_type": "EngineError",
                    }
                )
                return
            raw_payload = got

        op = req.get("op")
        if op == "shutdown":
            try:
                personal.shutdown()
            finally:
                send({"ok": True, "shutdown": True})
            return

        if op == "ping":
            send({"ok": True, "protocol": 1, "align_available": align_available})
            continue

        if op == "engines":
            try:
                exclude = frozenset(req.get("exclude") or ())
                infos = [e.model_dump() for e in registry.available_engines(exclude=exclude)]
                send({"ok": True, "engines": infos})
            except Exception as exc:
                send_error(exc)
            continue

        if op == "doctor_recommendation":
            try:
                from narrareel.engines.qwen import recommendation

                ready = {
                    e.id
                    for e in registry.available_engines()
                    if e.status.available and not e.status.needs_download
                }
                choice, reason = recommendation("en", "qwen" in ready, "chatterbox" in ready)
                send({"ok": True, "data": {"choice": choice, "reason": reason}})
            except Exception as exc:
                send_error(exc)
            continue

        if op == "voices":
            try:
                engine = req.get("engine")
                language = req.get("language")
                exclude = frozenset(req.get("exclude") or ())
                found = [
                    v.model_dump() | {"ref": v.ref}
                    for v in registry.list_voices(engine, language, exclude=exclude)
                ]
                send({"ok": True, "voices": found})
            except Exception as exc:
                send_error(exc)
            continue

        if op == "voice_meta":
            try:
                voice = VoiceSelection.model_validate(req["voice"])
                eng = registry.get_engine(voice.engine)
                _check_engine_ready(eng)
                info = eng.get_voice(voice.voice_id)
                lang = info.language if info else "en"
                send(
                    {
                        "ok": True,
                        "native_speed": bool(eng.supports_native_speed(voice)),
                        "engine_version": eng.version,
                        "voice_key": eng.cache_voice_key(voice),
                        "energy_control": eng.capabilities.energy_control,
                        "language": lang,
                    }
                )
            except Exception as exc:
                send_error(exc)
            continue

        if op == "synthesize":
            try:
                voice = VoiceSelection.model_validate(req["voice"])
                eng = registry.get_engine(voice.engine)
                _check_engine_ready(eng)
                native_speed = bool(eng.supports_native_speed(voice))
                engine_voice = voice.model_copy(
                    update={"speed": voice.speed if native_speed else 1.0}
                )
                unit = SynthUnit(
                    sentence_idx=int(req.get("sentence_idx", 0)),
                    token_start=0,
                    token_end=0,
                    text=str(req["text"]),
                    mood=req.get("mood"),
                    tts_text=req.get("tts_text"),
                )
                beat_idx = int(req.get("beat_idx", 0))
                audio = eng.synthesize_unit(unit, engine_voice, beat_idx=beat_idx)
                samples = np.ascontiguousarray(audio.samples, dtype="<f4").reshape(-1)
                words = (
                    [[w, float(s), float(e)] for (w, s, e) in audio.words]
                    if audio.words
                    else None
                )
                send(
                    {
                        "ok": True,
                        "sample_rate": int(audio.sample_rate),
                        "samples": int(samples.size),
                        "words": words,
                        "native_speed": native_speed,
                        "engine_version": eng.version,
                        "voice_key": eng.cache_voice_key(voice),
                    },
                    samples.tobytes(),
                )
            except Exception as exc:
                send_error(exc)
            continue

        if op == "align":
            try:
                sr = int(req.get("sample_rate", 48000))
                lang = req.get("language")
                if not align_available:
                    send({"ok": True, "words": []})
                    continue
                from narrareel.timing import align as aligner

                if not aligner.is_available():
                    align_available = False
                    send({"ok": True, "words": []})
                    continue
                samples = np.frombuffer(raw_payload, dtype="<f4").copy()
                found = aligner.align_clip(samples, sr, lang)
                send({"ok": True, "words": [[w, float(s), float(e)] for (w, s, e) in found]})
            except Exception as exc:
                send_error(exc)
            continue

        if op == "font_preview":
            try:
                from narrareel.captions import fonts as fonts_mod

                font_id = str(req["font_id"])
                text = str(req.get("text", "THIS IS YOUR CAPTION"))
                png = fonts_mod.preview_png(fonts_mod.get_font(font_id), text)
                send({"ok": True}, png)
            except Exception as exc:
                send_error(exc)
            continue

        if op == "clone_check":
            try:
                report = voices_mod.check_recording(raw_payload)
                send({"ok": True, "data": report.model_dump()})
            except Exception as exc:
                send_error(exc)
            continue

        if op == "clone_create":
            try:
                name = str(req["name"])
                consent = bool(req.get("consent", False))
                language = str(req.get("language", "en"))
                profile, report = voices_mod.create_profile(raw_payload, name, consent, language)
                send(
                    {
                        "ok": True,
                        "data": {"profile": profile.model_dump(), "quality": report.model_dump()},
                    }
                )
            except Exception as exc:
                send_error(exc)
            continue

        if op == "personal_models":
            try:
                from narrareel.engines import chatterbox, qwen

                voice_id = str(req["voice_id"])
                profile = voices_mod.get_profile(voice_id)
                if not profile.consent.accepted:
                    send(
                        {
                            "ok": False,
                            "error": "This profile is missing consent.",
                            "error_type": "Forbidden",
                        }
                    )
                    continue
                legacy = registry.get_engine("chatterbox").status().available
                engine = registry.get_engine("qwen")
                status = engine.status()
                english = profile.language.lower().split("-")[0] == "en"
                ready = english and status.available and not status.needs_download
                pick, reason = qwen.recommendation(
                    profile.language,
                    ready,
                    legacy,
                    loaded=isinstance(engine, qwen.QwenEngine) and engine.loaded,
                )
                send(
                    {
                        "ok": True,
                        "data": {
                            "hardware": qwen.resources(),
                            "recommended": pick,
                            "reason": reason,
                            "chatterbox": legacy,
                            "chatterbox_turbo": legacy and english,
                            "chatterbox_turbo_cached": chatterbox.turbo_cached(),
                            "qwen": ready,
                            "setup": status.reason if english else None,
                            "transcript": qwen.conditioning(voice_id) if english else None,
                        },
                    }
                )
            except Exception as exc:
                send_error(exc)
            continue

        if op == "save_transcript":
            try:
                from narrareel.engines.qwen import save_transcript

                voice_id = str(req["voice_id"])
                digest = str(req["digest"])
                text = str(req["text"])
                with personal.lock:
                    save_transcript(voice_id, digest, text)
                send({"ok": True, "data": {"saved": True}})
            except Exception as exc:
                send_error(exc)
            continue

        if op == "export_voice":
            try:
                voice_id = str(req["voice_id"])
                data = voices_mod.export_profile(voice_id)
                send({"ok": True}, data)
            except Exception as exc:
                send_error(exc)
            continue

        if op == "import_voice":
            try:
                profile = voices_mod.import_profile(raw_payload)
                send({"ok": True, "data": profile.model_dump()})
            except Exception as exc:
                send_error(exc)
            continue

        if op == "storage_info":
            try:
                send({"ok": True, "data": asdict(model_store.info())})
            except Exception as exc:
                send_error(exc)
            continue

        if op == "storage_folders":
            try:
                send({"ok": True, "data": asdict(model_store.list_folders(req.get("path")))})
            except Exception as exc:
                send_error(exc)
            continue

        if op == "storage_keep":
            try:
                send({"ok": True, "data": asdict(model_store.keep_default())})
            except Exception as exc:
                send_error(exc)
            continue

        if op == "storage_check":
            try:
                root = model_store.check_location(str(req["path"]))
                send({"ok": True, "data": {"path": str(root)}})
            except Exception as exc:
                send_error(exc)
            continue

        if op == "storage_set":
            try:
                root = model_store.check_location(str(req["path"]))
                leftovers = model_store.set_location(root, send_progress)
                send({"ok": True, "data": {"path": str(root), "leftovers": leftovers}})
            except Exception as exc:
                send_error(exc)
            continue

        if op == "engine_prepare":
            try:
                from narrareel.errors import EngineUnavailable

                engine_id = str(req["engine_id"])
                eng = registry.get_engine(engine_id)
                status = eng.status()
                if not status.available:
                    raise EngineUnavailable(status.reason or f"{engine_id} is not available.")
                eng.prepare(send_progress)
                send({"ok": True, "data": {"engine": engine_id}})
            except Exception as exc:
                send_error(exc)
            continue

        if op == "engine_install":
            try:
                from narrareel.errors import EngineError

                engine_id = str(req["engine_id"])
                extra = installer.EXTRAS.get(engine_id)
                if extra is None:
                    raise EngineError(f"'{engine_id}' has nothing to install.")
                if registry.get_engine(engine_id).status().available:
                    raise EngineError(f"'{engine_id}' is already installed.")
                installer.install_extra(extra, send_progress, threading.Event())
                send({"ok": True, "data": {"engine": engine_id}})
            except Exception as exc:
                send_error(exc)
            continue

        send({"ok": False, "error": f"Unknown op: {op!r}", "error_type": "ScriptError"})


if __name__ == "__main__":
    main()
