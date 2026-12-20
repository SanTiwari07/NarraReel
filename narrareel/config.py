"""Paths and settings. Environment variables always win."""

from __future__ import annotations

import json
import os
from dataclasses import dataclass
from pathlib import Path

try:  # Python 3.11+
    import tomllib
except ModuleNotFoundError:  # pragma: no cover - Python 3.10
    tomllib = None  # type: ignore[assignment]

DEFAULT_PORT = 8765
DEFAULT_HOST = "127.0.0.1"


#: what NarraReel downloads or makes; these live in the folder the person chose (D31)
DATA_FOLDERS = ("models", "voices", "cache", "jobs", "uploads", "fonts", "presets")


def home_dir() -> Path:
    """Settings directory (``NARRAREEL_HOME`` or ``~/.narrareel``): config.toml and storage.json."""
    env = os.environ.get("NARRAREEL_HOME")
    return Path(env).expanduser() if env else Path.home() / ".narrareel"


def storage_file() -> Path:
    return home_dir() / "storage.json"


def storage_prefs() -> dict:
    try:
        data = json.loads(storage_file().read_text("utf-8"))
        return data if isinstance(data, dict) else {}
    except (OSError, ValueError):
        return {}


def chosen_dir() -> Path | None:
    """The folder for NarraReel's files: ``NARRAREEL_MODEL_DIR``, else the one chosen in the app."""
    chosen = os.environ.get("NARRAREEL_MODEL_DIR") or storage_prefs().get("model_dir")
    return Path(chosen).expanduser() if chosen else None


def data_dir() -> Path:
    """Where models, voices, cache and videos go: the chosen folder, else :func:`home_dir`."""
    return chosen_dir() or home_dir()


def _sub(name: str) -> Path:
    path = data_dir() / name
    path.mkdir(parents=True, exist_ok=True)
    return path


def models_dir() -> Path:
    return _sub("models")


def voices_dir() -> Path:
    return _sub("voices")


def cache_dir() -> Path:
    return _sub("cache")


def jobs_dir() -> Path:
    return _sub("jobs")


def uploads_dir() -> Path:
    return _sub("uploads")


def user_fonts_dir() -> Path:
    path = data_dir() / "fonts" / "user"
    path.mkdir(parents=True, exist_ok=True)
    return path


def user_presets_dir() -> Path:
    path = data_dir() / "presets" / "user"
    path.mkdir(parents=True, exist_ok=True)
    return path


def package_dir() -> Path:
    return Path(__file__).resolve().parent


def assets_dir() -> Path:
    return package_dir() / "assets"


def presets_dir() -> Path:
    return package_dir() / "presets"


@dataclass(frozen=True)
class Settings:
    ffmpeg: str | None
    ffprobe: str | None
    device: str
    host: str
    port: int
    token: str | None
    keep_jobs: int
    loudness_lufs: float
    ollama_host: str = "http://localhost:11434"
    ollama_model: str = "phonon"
    ollama_voice: str = "default"


def _file_config() -> dict:
    path = home_dir() / "config.toml"
    if tomllib is None or not path.is_file():
        return {}
    try:
        with path.open("rb") as fh:
            return tomllib.load(fh)
    except Exception:  # a broken config file must never stop the app
        return {}


def load_settings() -> Settings:
    cfg = _file_config()

    def pick(env: str, key: str, default):
        value = os.environ.get(env)
        if value not in (None, ""):
            return value
        return cfg.get(key, default)

    return Settings(
        ffmpeg=pick("NARRAREEL_FFMPEG", "ffmpeg", None),
        ffprobe=pick("NARRAREEL_FFPROBE", "ffprobe", None),
        device=str(pick("NARRAREEL_DEVICE", "device", "auto")),
        host=str(pick("NARRAREEL_HOST", "host", DEFAULT_HOST)),
        port=int(pick("NARRAREEL_PORT", "port", DEFAULT_PORT)),
        token=pick("NARRAREEL_TOKEN", "token", None),
        keep_jobs=int(pick("NARRAREEL_KEEP_JOBS", "keep_jobs", 20)),
        loudness_lufs=float(pick("NARRAREEL_LUFS", "loudness_lufs", -14.0)),
        ollama_host=str(pick("NARRAREEL_OLLAMA_HOST", "ollama_host", Settings.ollama_host)).strip().rstrip("/"),
        ollama_model=str(pick("NARRAREEL_OLLAMA_MODEL", "ollama_model", Settings.ollama_model)).strip(),
        ollama_voice=str(pick("NARRAREEL_OLLAMA_VOICE", "ollama_voice", Settings.ollama_voice)).strip() or "default",
    )
