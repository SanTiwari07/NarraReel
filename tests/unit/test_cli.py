import json
import os

import pytest
from typer.testing import CliRunner

from narrareel import __version__
from narrareel.audio import ffmpeg as ff
from narrareel.cli import app

runner = CliRunner()

SCRIPT = "Wake up early. Grind hard every day.\n\nSuccess is waiting for you at the end."


@pytest.fixture(autouse=True)
def _home(tmp_path, monkeypatch):
    monkeypatch.setenv("NARRAREEL_HOME", str(tmp_path / "home"))


@pytest.fixture
def script_file(tmp_path):
    p = tmp_path / "script.txt"
    p.write_text(SCRIPT, encoding="utf-8")
    return p


def test_help_lists_commands():
    res = runner.invoke(app, ["--help"])
    assert res.exit_code == 0
    for cmd in ("doctor", "voices", "analyze", "speak", "prepare", "clean"):
        assert cmd in res.output


@pytest.mark.parametrize("cmd", ["doctor", "voices", "analyze", "speak", "prepare", "clean"])
def test_each_command_has_help(cmd):
    res = runner.invoke(app, [cmd, "--help"])
    assert res.exit_code == 0 and "Usage" in res.output


def test_version():
    res = runner.invoke(app, ["--version"])
    assert res.exit_code == 0 and __version__ in res.output


@pytest.mark.parametrize("json_out", [False, True])
@pytest.mark.parametrize("ffmpeg_missing", [False, True])
def test_doctor_reports_version_first(monkeypatch, json_out, ffmpeg_missing):
    from narrareel.engines import registry
    from narrareel.errors import DependencyMissing

    def find_ffmpeg():
        if ffmpeg_missing:
            raise DependencyMissing("ffmpeg", "Install ffmpeg.")
        return "ffmpeg"

    monkeypatch.setattr(ff, "find_ffmpeg", find_ffmpeg)
    monkeypatch.setattr(ff, "version", lambda: "7.0")
    monkeypatch.setattr(ff, "find_ffprobe", lambda: "ffprobe")
    monkeypatch.setattr(ff, "has_libass", lambda: True)
    monkeypatch.setattr(registry, "available_engines", lambda: [])

    res = runner.invoke(app, ["doctor", "--json"] if json_out else ["doctor"])
    assert res.exit_code == (1 if ffmpeg_missing else 0), res.output
    if json_out:
        checks = json.loads(res.output)
        assert checks[0] == {"name": "NarraReel", "ok": True, "detail": __version__, "core": True}
        assert checks[1]["name"] == "Python"
    else:
        assert res.output.splitlines()[0] == f"[OK  ] NarraReel: {__version__}"
        assert "Python:" in res.output
        assert "ffmpeg:" in res.output


def test_analyze_text(script_file):
    res = runner.invoke(app, ["analyze", str(script_file), "--target", "30s"])
    assert res.exit_code == 0, res.output
    assert "words" in res.output and "adjust delivery" in res.output


def test_analyze_json(script_file):
    res = runner.invoke(app, ["analyze", str(script_file), "--json", "--target", "1m"])
    data = json.loads(res.output)
    assert data["words"] == 15 and data["paragraphs"] == 2
    assert data["plan"]["options"]


def test_analyze_json_keeps_cyrillic_initials_with_surname(tmp_path):
    script = tmp_path / "initials.txt"
    script.write_text("А. С. Пушкин родился в Москве. Он писал стихи.", encoding="utf-8")
    res = runner.invoke(app, ["analyze", str(script), "--json"])
    assert res.exit_code == 0, res.output
    assert json.loads(res.output)["sentences"] == 2


def test_analyze_missing_file_is_friendly():
    res = runner.invoke(app, ["analyze", "nope.txt"])
    assert res.exit_code == 1
    assert "not found" in res.output


def test_analyze_bad_target(script_file):
    res = runner.invoke(app, ["analyze", str(script_file), "--target", "soon"])
    assert res.exit_code == 1 and "not a valid duration" in res.output


def test_speak_rejects_speed_and_target(script_file):
    res = runner.invoke(app, ["speak", str(script_file), "--speed", "1.2", "--target", "30s"])
    assert res.exit_code == 1 and "either --speed or --target" in res.output


def test_speak_bad_voice_reference(script_file):
    res = runner.invoke(app, ["speak", str(script_file), "--voice", "justaname"])
    assert res.exit_code == 1 and "<engine>:<voice>" in res.output


@pytest.mark.parametrize("command", ["speak", "make"])
@pytest.mark.parametrize("speed", ["0", "2.5"])
def test_reject_invalid_speed_at_the_command_line(script_file, command, speed):
    result = runner.invoke(app, [command, str(script_file), "--speed", speed])
    assert result.exit_code == 2 and "speed" in result.output


@pytest.mark.parametrize("extra", [[], ["--demo"]])
def test_network_serve_requires_token_even_in_demo(monkeypatch, extra):
    import uvicorn

    monkeypatch.setenv("NARRAREEL_TOKEN", "   ")
    monkeypatch.setattr(uvicorn.Server, "run", lambda self: pytest.fail("unexpected bind"))
    result = runner.invoke(app, ["serve", "--host", "0.0.0.0", *extra])
    assert result.exit_code == 1 and "NARRAREEL_TOKEN" in result.output


@pytest.mark.parametrize("started", [False, True])
def test_serve_announces_and_opens_only_after_binding(monkeypatch, started):
    import asyncio
    import threading
    import webbrowser

    import uvicorn

    opened = threading.Event()
    targets = []

    async def startup(self, sockets=None):
        self.started = started

    def open_browser(url):
        targets.append(url)
        opened.set()

    monkeypatch.setattr(uvicorn.Server, "startup", startup)
    monkeypatch.setattr(uvicorn.Server, "run", lambda self: asyncio.run(self.startup()))
    monkeypatch.setattr(webbrowser, "open", open_browser)
    monkeypatch.setenv("NARRAREEL_TOKEN", "token+with&symbols")
    result = runner.invoke(app, ["serve", "--host", "::1", "--port", "8766", "--open"])
    assert result.exit_code == 0, result.output
    assert ("running at http://[::1]:8766" in result.output) == started
    assert "token" not in result.output
    if started:
        assert opened.wait(2) and targets == ["http://[::1]:8766/?token=token%2Bwith%26symbols"]
    else:
        assert not targets


def test_voices_json_edge():
    res = runner.invoke(app, ["voices", "--engine", "edge", "--lang", "en-US", "--json"])
    assert res.exit_code == 0
    data = json.loads(res.output)
    assert data and data[0]["ref"].startswith("edge:en-US")


def test_voices_table_unavailable_engine(monkeypatch):
    import sys

    monkeypatch.setitem(sys.modules, "kokoro_onnx", None)
    res = runner.invoke(app, ["voices", "--engine", "kokoro"])
    assert res.exit_code == 1 and "narrareel[offline]" in res.output


@pytest.mark.skipif(not ff.available(), reason="ffmpeg not installed")
def test_doctor_json():
    res = runner.invoke(app, ["doctor", "--json"])
    assert res.exit_code == 0, res.output
    names = {c["name"] for c in json.loads(res.output)}
    assert {"Python", "ffmpeg", "ffprobe"} <= names


def test_clean_runs():
    res = runner.invoke(app, ["clean"])
    assert res.exit_code == 0 and "Removed 0 old job folders" in res.output


def test_clean_dry_run_matches_real_cleanup_and_preserves_files(tmp_path, monkeypatch):
    now = 1_800_000_000.0
    monkeypatch.setattr("time.time", lambda: now)
    home = tmp_path / "home"
    jobs = home / "jobs"
    ages = {6: 60, 5: 20, 4: 8, 3: 1, 2: 7, 1: 30}
    names = {number: f"2026-01-{number:02d}_120000_000000" for number in ages}
    for number, age in ages.items():
        job = jobs / names[number]
        job.mkdir(parents=True)
        (job / "project.json").write_text("synthetic project", encoding="utf-8")
        stamp = now - age * 86400
        os.utime(job, (stamp, stamp))
    cache = home / "cache" / "sentences" / "ab"
    cache.mkdir(parents=True)
    for name, age in (("fresh.npz", 29), ("boundary.npz", 30), ("stale.npz", 31), ("keep.txt", 60)):
        path = cache / name
        path.write_bytes(b"synthetic clip")
        stamp = now - age * 86400
        os.utime(path, (stamp, stamp))

    def snapshot():
        return {
            str(path.relative_to(home)): (path.read_bytes() if path.is_file() else None, path.stat().st_mtime_ns)
            for path in home.rglob("*")
        }

    before = snapshot()
    preview = runner.invoke(app, ["clean", "--dry-run", "--keep", "3", "--days", "7"])
    assert preview.exit_code == 0, preview.output
    assert "2 old job folders" in preview.output and "1 cached sentence" in preview.output
    assert "Nothing was removed" in preview.output
    for number, name in names.items():
        assert (name in preview.output) == (number in (1, 2))
    assert snapshot() == before

    removed = runner.invoke(app, ["clean", "--keep", "3", "--days", "7"])
    assert removed.exit_code == 0, removed.output
    assert "Removed 2 old job folders and 1 cached sentences." in removed.output
    assert {path.name for path in jobs.iterdir()} == {names[i] for i in (3, 4, 5, 6)}
    assert {path.name for path in cache.iterdir()} == {"fresh.npz", "boundary.npz", "keep.txt"}


@pytest.mark.parametrize("chosen_storage", [False, True])
def test_clean_dry_run_does_not_create_missing_storage(tmp_path, monkeypatch, chosen_storage):
    home = tmp_path / "home"
    chosen = tmp_path / "chosen"
    if chosen_storage:
        monkeypatch.setenv("NARRAREEL_MODEL_DIR", str(chosen))
    assert not home.exists() and not chosen.exists()
    res = runner.invoke(app, ["clean", "--dry-run"])
    assert res.exit_code == 0, res.output
    assert "0 old job folders" in res.output and "0 cached sentences" in res.output
    assert "Nothing was removed" in res.output
    assert not home.exists() and not chosen.exists()


@pytest.mark.skipif(not ff.available(), reason="ffmpeg not installed")
def test_speak_end_to_end_with_fake_engine(script_file, tmp_path):
    """Full CLI path using a fake engine registered under the id 'fake'."""
    from narrareel.engines import registry

    registry.register_engine("fake", "tests.unit.fake_engine:FakeEngine")
    out = tmp_path / "out"
    res = runner.invoke(
        app, ["speak", str(script_file), "--voice", "fake:v1", "--target", "7s", "-o", str(out), "--json"]
    )
    assert res.exit_code == 0, res.output
    data = json.loads(res.output)
    assert data["target_met"] is True
    for name in ("voice.mp3", "voice.wav", "words.json", "captions.srt", "captions.vtt"):
        assert (out / name).is_file()
    registry.reset_instances()
    registry.ENGINES.pop("fake", None)


@pytest.mark.skipif(not ff.available(), reason="ffmpeg not installed")
def test_speak_expressive_and_voice_style_flags(tmp_path):
    from narrareel.engines import registry

    script = tmp_path / "expressive.txt"
    script.write_text("[curious] Wait... [chuckle] can you hear the difference? [pause 0.5s]\n[excited] Yes!", encoding="utf-8")
    registry.register_engine("fake", "tests.unit.fake_engine:FakeEngine")
    try:
        out = tmp_path / "out_exp"
        res = runner.invoke(
            app,
            [
                "speak", str(script),
                "--voice", "fake:v1",
                "--voice-style", "turbo",
                "--expressive",
                "-o", str(out),
                "--json",
            ],
        )
        assert res.exit_code == 0, res.output
        srt = (out / "captions.srt").read_text(encoding="utf-8")
        assert "[curious]" not in srt and "[chuckle]" not in srt and "[excited]" not in srt and "[pause" not in srt
        bad = runner.invoke(app, ["speak", str(script), "--voice", "fake:v1", "--voice-style", "invalid"])
        assert bad.exit_code != 0
    finally:
        registry.reset_instances()
        registry.ENGINES.pop("fake", None)
