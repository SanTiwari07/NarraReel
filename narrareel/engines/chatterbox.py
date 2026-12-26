"""Voice cloning with Chatterbox (WHAT_TO_DO.md 5.3.4). Optional: ``pip install "narrareel[clone]"``.

Code and weights are MIT. Every output carries Resemble AI's Perth watermark; we keep it on.
API checked against chatterbox-tts 0.1.7: ``ChatterboxTTS`` (English, ``exaggeration`` and
``cfg_weight``), ``ChatterboxTurboTTS`` (English, faster, no exaggeration control) and
``ChatterboxMultilingualTTS`` (``language_id``). There is no "Nano" model in 0.1.7.

Not exercised against the real weights in CI: the unit tests drive this class with a stand-in
``chatterbox`` module. See docs/voice-cloning.md for how to run the real check.
"""

from __future__ import annotations

import hashlib
import importlib
import importlib.resources
import importlib.util
import logging
import os
import sys
import threading
import types
from pathlib import Path

import numpy as np

from .. import config, model_store
from ..errors import EngineError, EngineUnavailable
from ..models import EngineCapabilities, EngineStatus, VoiceInfo, VoiceSelection
from ..script import director, emotion_refs
from ..voices import get_profile, list_profiles, reference_path
from . import personal
from .base import ProgressFn, SentenceAudio, TTSEngine

log = logging.getLogger("narrareel.engines.chatterbox")

INSTALL_HINT = 'Install with: pip install "narrareel[clone]" (a GPU is recommended)'
MODELS = ("original", "turbo", "multilingual")


def energy_to_params(energy: float) -> tuple[float, float]:
    """(exaggeration, cfg_weight) from the 0..1 energy slider (section 5.4)."""
    e = min(1.0, max(0.0, energy))
    return 0.3 + 0.6 * e, 0.6 - 0.3 * e


def pick_device(requested: str = "auto") -> str:
    if requested != "auto":
        return requested
    try:
        import torch

        if torch.cuda.is_available():
            return "cuda"
        if getattr(torch.backends, "mps", None) and torch.backends.mps.is_available():
            return "mps"
    except Exception:
        pass
    return "cpu"


def pick_model(device: str, language: str = "en", style: str = "default") -> str:
    env = os.environ.get("NARRAREEL_CLONE_MODEL", "").lower()
    if env in MODELS:
        return env
    if not language.lower().startswith("en"):
        return "multilingual"
    if style == "turbo":
        return "turbo"
    return "original" if device in ("cuda", "mps") else "turbo"


_TURBO_REQUIRED = ("t3_turbo_v1.safetensors", "s3gen_meanflow.safetensors", "ve.safetensors")


def find_local_turbo_dir() -> Path | None:
    """Locate a complete local Chatterbox Turbo snapshot, if present on disk."""
    candidates: list[Path] = []
    if env := os.environ.get("NARRAREEL_TURBO_DIR"):
        candidates.append(Path(env).expanduser())
    candidates.append(config.models_dir() / "chatterbox-turbo")
    candidates.append(Path(r"D:\Models\narrareel-exp\chatterbox-turbo"))
    hf_snaps = config.data_dir() / "huggingface" / "models--ResembleAI--chatterbox-turbo" / "snapshots"
    if hf_snaps.is_dir():
        candidates.extend(sorted(hf_snaps.iterdir(), reverse=True))
    for folder in candidates:
        if folder.is_dir() and all((folder / f).is_file() for f in _TURBO_REQUIRED):
            return folder
    return None


def turbo_available() -> bool:
    """True when Chatterbox is installed and English Turbo can run (local weights or downloadable)."""
    return importlib.util.find_spec("chatterbox") is not None


def turbo_cached() -> bool:
    """True when Chatterbox Turbo weights are already present locally on disk."""
    return find_local_turbo_dir() is not None


class WatermarkerMissing(Exception):
    """Chatterbox's watermarker (resemble-perth) failed to import, so no model can be built."""


def _ensure_pkg_resources() -> None:
    """Give resemble-perth the one ``pkg_resources`` function it uses, if setuptools no longer has it.

    perth does ``from pkg_resources import resource_filename``. setuptools 81 dropped
    ``pkg_resources``, and when that import fails perth quietly sets its watermarker to ``None``, so
    every model then dies with "'NoneType' object is not callable". The ``setuptools<81`` pin in the
    ``clone`` extra is not enough on its own: any later ``pip install`` (torch, for one) can upgrade
    setuptools again (D26, D31).
    """
    try:
        importlib.import_module("pkg_resources")
        return
    except ImportError:
        pass
    shim = types.ModuleType("pkg_resources")

    def resource_filename(package: str, resource: str) -> str:
        return str(importlib.resources.files(package).joinpath(resource))

    shim.resource_filename = resource_filename  # type: ignore[attr-defined]
    sys.modules["pkg_resources"] = shim
    log.info("pkg_resources is missing (setuptools 81+); using a small stand-in for resemble-perth")
    # an earlier attempt in this process may have imported perth without its watermarker
    perth = sys.modules.get("perth")
    if perth is not None and getattr(perth, "PerthImplicitWatermarker", None) is None:
        importlib.reload(perth)


def _check_watermarker() -> None:
    """Fail with the real reason, not a NoneType error, when perth's watermarker did not import."""
    perth = sys.modules.get("perth")
    if perth is None or getattr(perth, "PerthImplicitWatermarker", True) is not None:
        return
    try:
        importlib.import_module("perth.perth_net.perth_net_implicit.perth_watermarker")
        reason = "unknown reason"
    except Exception as exc:  # the import error perth swallowed
        reason = f"{type(exc).__name__}: {exc}"
    raise WatermarkerMissing(
        f"Chatterbox's audio watermarker (resemble-perth) could not load ({reason}). "
        'Reinstall it with: pip install --force-reinstall resemble-perth "setuptools<81"'
    )


class ChatterboxEngine(TTSEngine):
    id = "chatterbox"
    display_name = "Your voice (Chatterbox)"
    version = "1"
    capabilities = EngineCapabilities(
        offline=True,
        native_word_timing=False,
        native_speed=False,  # synthesize at 1.0 and let the pipeline apply atempo
        energy_control="expressive",
        cloning=True,
        languages=["en", "multi"],
        needs_gpu="recommended",
    )

    def __init__(self) -> None:
        self._models: dict[str, object] = {}
        self._cond_cache: dict[tuple[str, str, str, float], object] = {}
        self._lock = threading.Lock()
        self._device: str | None = None

    # -------------------------------------------------------------- status

    def status(self) -> EngineStatus:
        if importlib.util.find_spec("chatterbox") is None:
            return EngineStatus(available=False, reason=INSTALL_HINT)
        return EngineStatus(available=True)

    # -------------------------------------------------------------- voices

    def list_voices(self, language: str | None = None) -> list[VoiceInfo]:
        voices = [
            VoiceInfo(
                engine="chatterbox", id=p.id, name=p.name, language=p.language, gender="unknown",
                accent=None, offline=True, custom=True,
            )
            for p in list_profiles()
        ]  # fmt: skip
        if language:
            voices = [v for v in voices if v.language.lower().startswith(language.lower())]
        return voices

    # -------------------------------------------------------------- models

    def _device_name(self) -> str:
        if self._device is None:
            self._device = pick_device(config.load_settings().device)
        return self._device

    def _load(self, kind: str):
        with self._lock:
            if kind in self._models:
                return self._models[kind]
            device = self._device_name()
            _ensure_pkg_resources()
            folder = model_store.apply()  # the folder the person chose for the big download
            module_name, class_name = {
                "turbo": ("chatterbox.tts_turbo", "ChatterboxTurboTTS"),
                "multilingual": ("chatterbox.mtl_tts", "ChatterboxMultilingualTTS"),
            }.get(kind, ("chatterbox.tts", "ChatterboxTTS"))
            try:
                module = importlib.import_module(module_name)
                _check_watermarker()
                cls = getattr(module, class_name)
                local_turbo = find_local_turbo_dir() if kind == "turbo" else None
                if local_turbo is not None and hasattr(cls, "from_local"):
                    model = cls.from_local(local_turbo, device)
                else:
                    model = cls.from_pretrained(device=device)
            except ImportError as exc:
                raise EngineUnavailable(INSTALL_HINT) from exc
            except WatermarkerMissing as exc:
                raise EngineError(str(exc)) from exc
            except Exception as exc:
                raise EngineError(
                    f"The cloning model could not be loaded on {device} ({exc}). The first run downloads "
                    f"about 4 GB into {folder}, so check your connection and the free space there."
                ) from exc
            self._models[kind] = model
            return model

    def prepare(self, progress: ProgressFn | None = None) -> None:
        if progress:
            progress(0.05, "Loading the voice model (the first run downloads about 4 GB)")
        with personal.activate(self.release):
            self._load(pick_model(self._device_name()))
        if progress:
            progress(1.0, "Ready")

    def release(self) -> None:
        if self._models or self._cond_cache:
            import gc

            self._cond_cache.clear()
            self._models.clear()
            gc.collect()
            torch = sys.modules.get("torch")
            if self._device == "cuda" and torch is not None:
                torch.cuda.empty_cache()

    # ----------------------------------------------------------- synthesis

    def cache_voice_key(self, voice: VoiceSelection) -> str:
        # The same name can be re-recorded, and the model variant changes the sound: both must miss the cache.
        ref = reference_path(voice.voice_id)
        digest = hashlib.sha256(ref.read_bytes()).hexdigest()[:16] if ref.is_file() else "missing"
        kind = pick_model(self._device_name(), get_profile(voice.voice_id).language, voice.style)
        base = f"{voice.voice_id}:{kind}:{digest}"
        if voice.emotion_ref:
            base = f"{base}:emo={voice.emotion_ref}@{voice.emotion_strength:.2f}"
        return base

    def _prepare_dual_conditionals(
        self,
        model: object,
        kind: str,
        speaker_wav: Path,
        emotion_wav: Path,
        *,
        strength: float,
        exaggeration: float,
    ) -> object | None:
        """Build disentangled Conditionals: 100% target speaker timbre + blended T3 prosody tokens.

        The authorized target speaker recording supplies 100% of ``s3gen`` acoustic timbre and
        100% of ``ve`` speaker identity embedding. Only the tail fraction (``strength``) of the T3
        conditioning prompt tokens is drawn from the emotion reference's most dynamic speech window.
        Returns ``None`` if the loaded model object is a test stand-in without real internals.
        """
        if not all(hasattr(model, attr) for attr in ("s3gen", "ve", "t3", "device")):
            return None
        strength = min(1.0, max(0.0, float(strength)))
        if strength <= 0.0:
            return None

        cache_key = (kind, str(speaker_wav), str(emotion_wav), round(strength, 3))
        cached = self._cond_cache.get(cache_key)
        if cached is not None:
            return cached

        import librosa
        import torch
        from chatterbox.models.t3.modules.cond_enc import T3Cond

        if kind == "turbo":
            from chatterbox.tts_turbo import S3_SR, S3GEN_SR, Conditionals
        elif kind == "multilingual":
            from chatterbox.mtl_tts import S3_SR, S3GEN_SR, Conditionals
        else:
            from chatterbox.tts import S3_SR, S3GEN_SR, Conditionals

        spk_24k, _ = librosa.load(str(speaker_wav), sr=S3GEN_SR)
        spk_16k = librosa.resample(spk_24k, orig_sr=S3GEN_SR, target_sr=S3_SR)

        dec_len = getattr(model, "DEC_COND_LEN", int(10 * S3GEN_SR))
        enc_len = getattr(model, "ENC_COND_LEN", int(6 * S3_SR))
        s3gen_ref_dict = model.s3gen.embed_ref(spk_24k[:dec_len], S3GEN_SR, device=model.device)  # type: ignore[attr-defined]
        ve_embed = (
            torch.from_numpy(model.ve.embeds_from_wavs([spk_16k], sample_rate=S3_SR))  # type: ignore[attr-defined]
            .mean(axis=0, keepdim=True)
            .to(model.device)  # type: ignore[attr-defined]
        )

        plen = model.t3.hp.speech_cond_prompt_len  # type: ignore[attr-defined]
        s3_tokzr = model.s3gen.tokenizer  # type: ignore[attr-defined]
        spk_toks, _ = s3_tokzr.forward([spk_16k[:enc_len]], max_len=plen)
        spk_toks = torch.atleast_2d(spk_toks).to(model.device)  # type: ignore[attr-defined]

        emo_16k, _ = librosa.load(str(emotion_wav), sr=S3_SR)
        emo_win = emotion_refs.select_prosody_window(emo_16k, S3_SR, enc_len / S3_SR)
        emo_toks, _ = s3_tokzr.forward([emo_win], max_len=plen)
        emo_toks = torch.atleast_2d(emo_toks).to(model.device)  # type: ignore[attr-defined]

        if strength >= 0.99:
            t3_tokens = emo_toks
        else:
            n_emo = max(1, min(emo_toks.shape[1], int(round(plen * strength))))
            n_spk = max(0, min(spk_toks.shape[1], plen - n_emo))
            t3_tokens = torch.cat([spk_toks[:, :n_spk], emo_toks[:, :n_emo]], dim=1)

        t3_cond = T3Cond(
            speaker_emb=ve_embed,
            cond_prompt_speech_tokens=t3_tokens,
            emotion_adv=exaggeration * torch.ones(1, 1, 1),
        ).to(device=model.device)  # type: ignore[attr-defined]
        conds = Conditionals(t3_cond, s3gen_ref_dict)
        if len(self._cond_cache) > 24:
            self._cond_cache.clear()
        self._cond_cache[cache_key] = conds
        return conds

    def synthesize(self, text: str, voice: VoiceSelection) -> SentenceAudio:
        with personal.activate(self.release):
            return self._speak(text, voice)

    def synthesize_unit(self, unit, voice: VoiceSelection, *, beat_idx: int = 0) -> SentenceAudio:
        with personal.activate(self.release):
            profile = get_profile(voice.voice_id)
            kind = pick_model(self._device_name(), profile.language, voice.style)
            spoken = (unit.tts_text or unit.text) if kind == "turbo" else unit.text
            return self._speak(spoken, voice, mood=unit.mood, beat_idx=beat_idx)

    def _speak(
        self, text: str, voice: VoiceSelection, *, mood: str | None = None, beat_idx: int = 0
    ) -> SentenceAudio:
        profile = get_profile(voice.voice_id)
        ref = reference_path(voice.voice_id)
        if not ref.is_file():
            raise EngineError(f"The recording for '{profile.name}' is missing. Clone the voice again.")
        kind = pick_model(self._device_name(), profile.language, voice.style)
        model = self._load(kind)
        if mood:
            exaggeration, cfg = director.chatterbox_params(mood, voice.energy)
        else:
            exaggeration, cfg = energy_to_params(voice.energy)

        emo_ref = emotion_refs.resolve_emotion_reference(voice.emotion_ref, mood=mood)
        try:
            try:
                import torch

                seed = profile.seed + (beat_idx * 17 if (mood or voice.expressive or emo_ref) else 0)
                torch.manual_seed(seed)
            except ImportError:  # the real chatterbox always brings torch; stand-ins may not
                pass
            kwargs: dict[str, object] = {}
            dual_conds = None
            if emo_ref is not None and voice.emotion_strength > 0.0:
                dual_conds = self._prepare_dual_conditionals(
                    model,
                    kind,
                    ref,
                    emo_ref.wav_path,
                    strength=voice.emotion_strength,
                    exaggeration=exaggeration,
                )
            if dual_conds is None:
                kwargs["audio_prompt_path"] = str(ref)

            if kind == "multilingual":
                kwargs.update(language_id=profile.language.split("-")[0].lower(),
                              exaggeration=exaggeration, cfg_weight=cfg)  # fmt: skip
                if mood or voice.expressive:
                    samp = director.chatterbox_sampling(mood, voice.energy)
                    kwargs.update(temperature=samp["temperature"], top_p=samp["top_p"])
            elif kind == "original":
                kwargs.update(exaggeration=exaggeration, cfg_weight=cfg)
                if mood or voice.expressive:
                    samp = director.chatterbox_sampling(mood, voice.energy)
                    kwargs.update(temperature=samp["temperature"], top_p=samp["top_p"])
            else:
                # Turbo's own loudness step turns the reference into float64 under NumPy 2 and then
                # crashes; the reference is already loudness-normalised when the voice is saved.
                kwargs.update(norm_loudness=False)
                if mood or voice.expressive:
                    samp = director.turbo_sampling(mood)
                    kwargs.update(temperature=samp["temperature"], top_p=samp["top_p"])
            with self._lock:
                if dual_conds is not None:
                    model.conds = dual_conds  # type: ignore[attr-defined]
                wav = model.generate(text, **kwargs)  # type: ignore[attr-defined]
            samples = wav.squeeze().detach().cpu().numpy().astype("float32")
        except (EngineError, EngineUnavailable):
            raise
        except Exception as exc:
            raise EngineError(f"Your voice could not speak '{text[:40]}...': {exc}") from exc
        if samples.ndim != 1 or samples.size == 0:
            raise EngineError("The cloning model returned no audio.")
        return SentenceAudio(np.ascontiguousarray(samples), int(model.sr), None)  # type: ignore[attr-defined]
