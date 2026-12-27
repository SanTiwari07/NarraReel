"""Exercise the standalone helper without network, a GPU or model downloads."""

import importlib.util
import io
import json
import os
import zipfile
from argparse import Namespace
from pathlib import Path
from types import SimpleNamespace

import pytest

SCRIPT = Path(__file__).resolve().parents[2] / "scripts/setup_narrareel.py"
spec = importlib.util.spec_from_file_location("setup_narrareel", SCRIPT)
setup = importlib.util.module_from_spec(spec)
spec.loader.exec_module(setup)


def machine(**changes):
    return {
        "os": "win32",
        "python": "3.12.1",
        "ram_mib": 16000,
        "compute_cap": 8.6,
        "vram_mib": 8192,
        "missing": [],
        "cargo": "cargo 1.85",
        **changes,
    }


@pytest.mark.parametrize(
    "changes",
    [
        {"compute_cap": None},
        {"os": "darwin"},
        {"ram_mib": 8000},
        {"vram_mib": 4096},
        {"python": "3.13.0"},
        {"compute_cap": 7.5},
    ],
)
def test_recommendations_do_not_require_cuda_or_suggest_online_fallback(changes):
    assert setup.recommendations(machine())["own_english"] == "qwen"
    choices = setup.recommendations(machine(**changes))
    assert choices["offline"] == "kokoro"
    assert choices["own_english"] == "chatterbox"
    assert choices["own_multilingual"] == "multilingual"


def test_probe_is_read_only_and_reports_missing_prerequisites(monkeypatch, tmp_path):
    monkeypatch.chdir(tmp_path)
    monkeypatch.setattr(setup, "probe", lambda *args: "")
    monkeypatch.setattr(setup, "drives", lambda: {"Home": 12.5})
    result = setup.inspect_machine()
    assert not result["cargo"] and len(result["missing"]) == 3
    assert not list(tmp_path.iterdir())


def test_download_rejects_relative_paths_and_occupied_folders(tmp_path):
    with pytest.raises(ValueError):
        setup.destination("../existing")
    occupied = tmp_path / "Voice studio"
    occupied.mkdir()
    keep = occupied / "important.txt"
    keep.write_text("keep")
    with pytest.raises(ValueError, match="not empty"):
        setup.fetch(occupied)
    assert keep.read_text() == "keep"


@pytest.mark.skipif(os.name != "nt", reason="Windows drive syntax")
def test_windows_drive_is_not_a_drive_relative_path(tmp_path):
    assert setup.destination(tmp_path.drive) == Path(tmp_path.anchor) / "NarraReel"


def test_download_into_selected_folder_without_git(tmp_path, monkeypatch):
    data = io.BytesIO()
    with zipfile.ZipFile(data, "w") as bundle:
        bundle.writestr("NarraReel-main/rust/Cargo.lock", "test")
        bundle.writestr("NarraReel-main/README.md", "hello")
    data.seek(0)
    monkeypatch.setattr(setup.urllib.request, "urlopen", lambda *a, **kw: data)
    target = setup.destination(str(tmp_path / "My Videos"))
    setup.fetch(target)
    assert (target / "README.md").read_text() == "hello"


@pytest.mark.parametrize(
    ("info", "error"),
    [
        (machine(missing=["FFmpeg"]), "FFmpeg"),
        (machine(cargo=None), "Rust"),
        (machine(vram_mib=None), "Qwen"),
        (machine(), "GiB"),
    ],
)
def test_preflight_stops_before_installing(tmp_path, monkeypatch, info, error):
    target = tmp_path / "new"
    monkeypatch.setattr(setup, "free_gib", lambda p: 1)
    with pytest.raises(ValueError, match=error):
        setup.install(target, Namespace(folder=target, engine="qwen", runtime="rust"), info)
    assert not target.exists()


def test_generated_mcp_uses_local_paths_without_credentials(tmp_path, monkeypatch):
    monkeypatch.setenv("NARRAREEL_TOKEN", "private")
    root = tmp_path / "My Studio"
    ui = root / "narrareel/server/static/index.html"
    ui.parent.mkdir(parents=True)
    ui.touch()
    monkeypatch.setattr(setup.subprocess, "run", lambda *args, **kw: SimpleNamespace(returncode=0))
    monkeypatch.setattr(setup, "check_mcp", lambda config: None)
    config = setup.verify(root, "kokoro", True)
    assert "private" not in json.dumps(config)
    server = config["mcpServers"]["narrareel"]
    assert server["args"] == ["mcp"]
    assert server["env"]["NARRAREEL_SETUP_ENGINE"] == "kokoro"
    assert Path(server["env"]["NARRAREEL_MODEL_DIR"]).is_relative_to(root)
    assert Path(server["env"]["NARRAREEL_PYTHON"]).is_relative_to(root)
    assert setup.verify(root, "edge", False) == {}
