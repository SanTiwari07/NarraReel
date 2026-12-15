"""Where NarraReel's files live: downloaded models, voices, cache and the videos it makes.

By default they land on the system drive (``~/.narrareel``, and the voice-cloning weights,
several GB, in the Hugging Face cache ``~/.cache/huggingface/hub``). People with a small or
full C: drive need them elsewhere, so the app asks once for a folder (D31). The folder holds
the data folders (``config.DATA_FOLDERS``) and the hub cache (its ``huggingface``
subfolder). Order: ``NARRAREEL_MODEL_DIR``, then the folder chosen in the app (saved in
``~/.narrareel/storage.json``), then the defaults.
"""

from __future__ import annotations

import contextlib
import json
import logging
import os
import shutil
import sys
from dataclasses import dataclass
from pathlib import Path

from . import config
from .errors import NarraReelError

log = logging.getLogger("narrareel.model_store")

#: hub repos NarraReel downloads (chatterbox and chatterbox-turbo); only these are moved
OUR_REPOS = ("models--ResembleAI--chatterbox",)
#: what the cloning models need on disk (original + turbo, measured 2026-10-11)
CLONE_MODEL_GB = 7.0


class StorageError(NarraReelError):
    """The chosen folder cannot hold the models."""


@dataclass(frozen=True)
class StorageInfo:
    path: str
    default_path: str
    chosen: bool
    from_env: bool
    free_gb: float | None
    models_gb: float
    needed_gb: float


def _save_prefs(data: dict) -> None:
    prefs = config.storage_file()
    prefs.parent.mkdir(parents=True, exist_ok=True)
    prefs.write_text(json.dumps(data, indent=2), "utf-8")


def keep_default() -> StorageInfo:
    """The person looked at the default folder and kept it: remember that, move nothing."""
    if os.environ.get("NARRAREEL_MODEL_DIR"):
        raise StorageError(
            "The model folder is set by NARRAREEL_MODEL_DIR. Change or remove that variable instead."
        )
    _save_prefs({"keep_default": True})
    apply()
    return info()


def default_hub_cache() -> Path:
    """The hub's own default, ignoring anything NarraReel set."""
    if os.environ.get("NARRAREEL_HF_DEFAULT"):
        return Path(os.environ["NARRAREEL_HF_DEFAULT"])
    hf_home = os.environ.get("HF_HOME")
    base = Path(hf_home).expanduser() if hf_home else Path.home() / ".cache" / "huggingface"
    return base / "hub"


def hub_cache() -> Path:
    """The hub cache NarraReel uses right now."""
    chosen = config.chosen_dir()
    return chosen / "huggingface" if chosen else default_hub_cache()


def apply() -> Path:
    """Point the Hugging Face hub at the chosen folder. Safe to call any number of times."""
    path = hub_cache()
    if "NARRAREEL_HF_DEFAULT" not in os.environ:
        # remember the real default before we override HF_HUB_CACHE, so moving back works
        os.environ["NARRAREEL_HF_DEFAULT"] = str(
            Path(os.environ["HF_HUB_CACHE"])
            if os.environ.get("HF_HUB_CACHE")
            else default_hub_cache()
        )
    os.environ["HF_HUB_CACHE"] = str(path)
    constants = sys.modules.get("huggingface_hub.constants")
    if constants is not None:  # already imported: the hub reads this attribute on every download
        constants.HF_HUB_CACHE = str(path)  # type: ignore[attr-defined]
    return path


def _size_gb(folder: Path) -> float:
    total = 0
    for root, _, files in os.walk(folder):
        for name in files:
            p = Path(root) / name
            if not p.is_symlink():
                with contextlib.suppress(OSError):
                    total += p.stat().st_size
    return total / 1024**3


def _our_repos(cache: Path) -> list[Path]:
    if not cache.is_dir():
        return []
    return [p for p in cache.iterdir() if p.is_dir() and p.name.startswith(OUR_REPOS)]


def _free_gb(path: Path) -> float | None:
    probe = path
    while not probe.exists() and probe.parent != probe:
        probe = probe.parent
    try:
        return shutil.disk_usage(probe).free / 1024**3
    except OSError:
        return None


def _ours(cache: Path, data: Path) -> list[Path]:
    """Everything NarraReel keeps: our hub repos and the data folders."""
    return _our_repos(cache) + [data / n for n in config.DATA_FOLDERS if (data / n).is_dir()]


def info() -> StorageInfo:
    path = config.data_dir()
    return StorageInfo(
        path=str(path),
        default_path=str(config.home_dir()),
        chosen=config.chosen_dir() is not None or bool(config.storage_prefs().get("keep_default")),
        from_env=bool(os.environ.get("NARRAREEL_MODEL_DIR")),
        free_gb=None if (free := _free_gb(path)) is None else round(free, 1),
        models_gb=round(sum(_size_gb(p) for p in _ours(hub_cache(), path)), 1),
        needed_gb=CLONE_MODEL_GB,
    )


def _moves(root: Path) -> list[tuple[Path, Path]]:
    """What has to move for ``root`` to hold everything, as (from, to) pairs."""
    pairs: list[tuple[Path, Path]] = []
    old_cache, new_cache = hub_cache(), root / "huggingface"
    if not _same(old_cache, new_cache):
        pairs += [(p, new_cache / p.name) for p in _our_repos(old_cache)
                  if not (new_cache / p.name).exists()]  # fmt: skip
    old_data = config.data_dir()
    if not _same(old_data, root):
        pairs += [(old_data / n, root / n) for n in config.DATA_FOLDERS if (old_data / n).is_dir()]
    return pairs


def check_location(folder: str) -> Path:
    """Validate a folder the person typed or picked. Returns it as a path; raises ``StorageError``."""
    if os.environ.get("NARRAREEL_MODEL_DIR"):
        raise StorageError(
            "The model folder is set by NARRAREEL_MODEL_DIR. Change or remove that variable instead."
        )
    raw = folder.strip().strip('"')
    if not raw:
        raise StorageError("Choose a folder first.")
    root = Path(raw).expanduser()
    if not root.is_absolute():
        raise StorageError("Use a full folder path, for example D:\\NarraReel models.")
    try:
        root.mkdir(parents=True, exist_ok=True)
        probe = root / ".narrareel-write-test"
        probe.write_text("ok", "utf-8")
        probe.unlink()
    except OSError as exc:
        raise StorageError(f"NarraReel cannot write to {root}: {exc.strerror or exc}.") from exc
    need = sum(_size_gb(src) for src, _ in _moves(root) if not _same_drive(src, root))
    free = _free_gb(root)
    if need and free is not None and free < need + 0.5:
        raise StorageError(
            f"{root} has {free:.1f} GB free, but NarraReel's files need {need:.1f} GB."
        )
    return root


def _same(a: Path, b: Path) -> bool:
    try:
        return a.resolve() == b.resolve()
    except OSError:
        return False


def _same_drive(a: Path, b: Path) -> bool:
    return a.resolve().anchor.lower() == b.resolve().anchor.lower()


def _move(src: Path, dest: Path) -> bool:
    """Move a file or folder. Returns False if the old copy could not be fully removed."""
    if src.is_dir() and dest.is_dir():  # already there (chosen before, say): merge into it
        for child in list(src.iterdir()):
            _move(child, dest / child.name)
        with contextlib.suppress(OSError):
            src.rmdir()
        return not src.exists()
    try:
        os.replace(src, dest)  # same drive: instant
        return True
    except OSError:
        pass  # another drive, or files in use (Windows keeps a loaded model's files open)
    partial = dest.with_name(dest.name + ".partial")
    if src.is_dir():
        shutil.rmtree(partial, ignore_errors=True)
        shutil.copytree(src, partial, symlinks=True)
        partial.rename(dest)
        shutil.rmtree(src, ignore_errors=True)
    else:
        shutil.copy2(src, partial)
        os.replace(partial, dest)
        with contextlib.suppress(OSError):
            src.unlink()
    return not src.exists()


def set_location(root: Path, progress=None) -> list[str]:
    """Use ``root`` (already checked) from now on and move NarraReel's files there.

    Returns the old folders that could not be removed, so the person can delete them later.
    """
    moves = _moves(root)
    leftovers: list[str] = []
    for i, (src, dest) in enumerate(moves):
        if progress:
            name = src.name.split("--")[-1]
            progress(0.05 + 0.9 * i / len(moves), f"Moving {name} ({_size_gb(src):.1f} GB)")
        log.info("moving %s to %s", src, dest)
        dest.parent.mkdir(parents=True, exist_ok=True)
        if not _move(src, dest):
            leftovers.append(str(src))
    _save_prefs({"model_dir": str(root)})
    apply()
    if progress:
        progress(1.0, "Done")
    return leftovers


# The folder chooser is drawn in the app from these listings. A system folder window would open
# from the server process, and Windows keeps that behind the browser where nobody sees it.

#: folders a person never wants NarraReel's files in, so they are not listed
_SKIP = {
    "$recycle.bin", "system volume information", "windows", "recovery", "perflogs", "config.msi"
}
_HIDDEN = 0x2 | 0x4  # FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM
_MAX_FOLDERS = 500


@dataclass(frozen=True)
class Place:
    path: str
    label: str
    free_gb: float | None


@dataclass(frozen=True)
class FolderListing:
    path: str
    parent: str | None
    folders: list[str]
    places: list[Place]
    suggested: str
    truncated: bool


def _drives() -> list[Path]:
    if hasattr(os, "listdrives"):  # Python 3.12+
        with contextlib.suppress(OSError):
            return [Path(d) for d in os.listdrives()]
    return [Path(f"{c}:\\") for c in "CDEFGHIJKLMNOPQRSTUVWXYZ" if os.path.isdir(f"{c}:\\")]


def places() -> list[Place]:
    """Where a person would start looking: every drive on Windows, home and mounted disks elsewhere."""
    if os.name == "nt":
        roots = _drives()
    else:
        roots = [Path.home(), Path("/")]
        for mounts in (Path("/Volumes"), Path("/media") / Path.home().name, Path("/mnt")):
            with contextlib.suppress(OSError):
                roots += sorted(p for p in mounts.iterdir() if p.is_dir())
    out: list[Place] = []
    for root in roots:
        free = _free_gb(root)
        if free is None:  # an empty card reader or a disconnected network drive
            continue
        if root == Path.home():
            label = "Home"
        else:
            # "D:" reads better than "D:\\"
            label = str(root).rstrip("\\") if os.name == "nt" else str(root)
        out.append(Place(path=str(root), label=label, free_gb=round(free, 1)))
    return out


def suggested_folder(where: list[Place] | None = None) -> Path:
    """A good first answer: a ``NarraReel`` folder on the drive with the most room."""
    where = places() if where is None else where
    if os.name != "nt" or not where:
        return Path.home() / "NarraReel"
    roomiest = max(where, key=lambda p: p.free_gb or 0)
    return Path(roomiest.path) / "NarraReel"


def _listable(entry: os.DirEntry) -> bool:
    if entry.name.startswith((".", "$")) or entry.name.lower() in _SKIP:
        return False
    try:
        if not entry.is_dir():
            return False
        return not getattr(entry.stat(), "st_file_attributes", 0) & _HIDDEN
    except OSError:
        return False


def list_folders(folder: str | None = None) -> FolderListing:
    """The folders inside ``folder`` for the in-app chooser.

    With no folder, or one that does not exist yet, it lists the nearest folder that does, so a
    suggestion like ``D:\\NarraReel`` opens on ``D:\\``.
    """
    where = places()
    suggested = suggested_folder(where)
    start = Path(folder.strip().strip('"')).expanduser() if folder and folder.strip() else suggested
    if not start.is_absolute():
        raise StorageError("Use a full folder path, for example D:\\NarraReel.")
    while not start.is_dir() and start.parent != start:
        start = start.parent
    try:
        with os.scandir(start) as entries:
            names = sorted((e.name for e in entries if _listable(e)), key=str.lower)
    except OSError as exc:
        raise StorageError(f"NarraReel cannot open {start}: {exc.strerror or exc}.") from exc
    return FolderListing(
        path=str(start),
        parent=None if start.parent == start else str(start.parent),
        folders=[str(start / n) for n in names[:_MAX_FOLDERS]],
        places=where,
        suggested=str(suggested),
        truncated=len(names) > _MAX_FOLDERS,
    )
