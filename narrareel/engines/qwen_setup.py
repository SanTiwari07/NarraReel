"""Pinned, isolated Qwen3-TTS 0.6B Base runtime. Never install into the host interpreter."""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

from .. import config
from ..download import download_file, sha256_of
from ..errors import EngineError, EngineUnavailable, ModelDownloadError
from .base import ProgressFn

REVISION = "5d83992436eae1d760afd27aff78a71d676296fc"
REPO = "Qwen/Qwen3-TTS-12Hz-0.6B-Base"
FILES = json.loads(Path(__file__).with_name("qwen06.json").read_bytes())
SIZE = sum(size for size, _ in FILES.values())
SETUP = "python -m narrareel.engines.qwen_setup"


def runtime() -> Path:
    return config.home_dir() / "runtimes" / "qwen06"


def interpreter() -> Path:
    override = os.environ.get("NARRAREEL_QWEN_PYTHON")
    if override:
        return Path(override).expanduser().resolve()
    return runtime() / ("Scripts/python.exe" if os.name == "nt" else "bin/python")


def folder() -> Path:
    return config.data_dir() / "models" / "qwen3-tts-0.6b"


def present() -> bool:
    try:
        return all((folder() / key).stat().st_size == size for key, (size, _) in FILES.items())
    except OSError:
        return False


def verify(root: Path) -> None:
    for name, (size, expected) in FILES.items():
        path = root / name
        if not path.is_file() or path.stat().st_size != size or sha256_of(path) != expected:
            raise EngineError(f"Qwen integrity check failed for {name}. Run narrareel prepare qwen.")


def download(progress: ProgressFn | None = None) -> None:
    root = folder()
    root.mkdir(exist_ok=True, parents=True)
    if not present() and shutil.disk_usage(root).free < SIZE + 512 * 1024**2:
        raise EngineError("Allow 3 GiB on the model drive for Qwen weights and retry.")
    done = 0

    def report(fraction: float, message: str) -> None:
        if progress:
            progress((done + fraction * size) / SIZE, message)

    for name, (size, expected) in FILES.items():
        download_file(
            f"https://huggingface.co/{REPO}/resolve/{REVISION}/{name}",
            root / name, sha256=expected, expected_size=size, progress=report, label=f"Qwen · {name}",
        )
        done += size


def installing() -> bool:
    return not os.environ.get("NARRAREEL_QWEN_PYTHON") and (runtime() / ".installing").exists()


def install() -> None:
    """Explicit CLI setup only. No automatic dependency installation in HTTP requests."""
    import venv

    from .qwen import resources

    if os.environ.get("NARRAREEL_QWEN_PYTHON"):
        raise EngineUnavailable("Custom Qwen Python set. Use narrareel prepare qwen instead.")
    if sys.version_info[:2] != (3, 12) or sys.platform not in ("win32", "linux"):
        raise EngineUnavailable("Use Python 3.12 on Windows or Linux for the CUDA setup.")
    if reason := resources()["blocked"]:
        raise EngineUnavailable(reason)
    root = runtime()
    root.parent.mkdir(parents=True, exist_ok=True)
    if shutil.disk_usage(root.parent).free < 10 * 1024**3:
        raise EngineUnavailable("Allow at least 10 GiB free on the runtime drive.")
    if root.exists() and not installing() and not (root / "pyvenv.cfg").is_file():
        raise EngineUnavailable("The Qwen runtime folder is occupied by a different installation.")
    root.mkdir(exist_ok=True)
    marker = root / ".installing"
    marker.touch()
    venv.EnvBuilder(with_pip=True).create(root)
    pip = [str(interpreter()), "-I", "-m", "pip", "install", "--disable-pip-version-check"]
    subprocess.run([*pip, "torch==2.11.0", "torchaudio==2.11.0",
                    "--index-url", "https://download.pytorch.org/whl/cu128"], check=True)
    # Install only the inference dependencies, omitting the upstream demo web server.
    subprocess.run([*pip, "transformers==4.57.3", "accelerate==1.12.0", "numpy==1.26.4",
                    "librosa", "soundfile", "sox", "onnxruntime", "einops", "protobuf"], check=True)
    subprocess.run([*pip, "--no-deps", "qwen-tts==0.1.1"], check=True)
    subprocess.run([str(interpreter()), "-I", "-c",
                    "import torch, qwen_tts; torch.zeros(1,device='cuda')"], check=True)
    marker.unlink(missing_ok=True)
    download()
    verify(folder())
    print("Qwen3-TTS 0.6B is ready. Refresh NarraReel to select it.")


if __name__ == "__main__":
    try:
        install()
    except (EngineError, ModelDownloadError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(str(error))
