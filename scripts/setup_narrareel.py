"""Standalone, standard-library setup for NarraReel. Run 'inspect' before installing."""

from __future__ import annotations

import argparse
import ctypes
import json
import os
import platform
import re
import shutil
import subprocess
import sys
import tempfile
import urllib.request
import venv
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ARCHIVE = "https://github.com/SanTiwari07/NarraReel/archive/refs/heads/main.zip"
# Planning estimates for a fresh environment including build space, not model sizes.
SPACE_GIB = {"kokoro": 4, "edge": 3, "chatterbox": 16, "multilingual": 16, "qwen": 18}
TOOLS = {
    "narrareel_" + key for key in ("doctor", "analyze", "direct", "list_presets", "speak", "make")
}
WINDOWS = os.name == "nt"


def probe(*args: str) -> str:
    try:
        return subprocess.run(
            args, capture_output=True, text=True, errors="replace", timeout=6, check=True
        ).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return ""


def ram_mib() -> int | None:
    if WINDOWS:
        values = (ctypes.c_uint64 * 8)()
        values[0] = ctypes.sizeof(values)
        if ctypes.windll.kernel32.GlobalMemoryStatusEx(ctypes.byref(values)):
            return values[1] >> 20
    elif sys.platform == "darwin":
        size = probe("sysctl", "-n", "hw.memsize")
        if size.isdigit():
            return int(size) >> 20
    elif sys.platform == "linux":
        try:
            match = re.search(r"MemTotal:\s+(\d+)", Path("/proc/meminfo").read_text())
            if match:
                return int(match[1]) >> 10
        except OSError:
            pass
    return None


def free_gib(folder: Path) -> float:
    existing = next((p for p in (folder, *folder.parents) if p.exists()), None)
    if not existing or not existing.is_dir():
        raise ValueError(f"Choose an available drive or folder instead of {folder}.")
    return round(shutil.disk_usage(existing).free / 1024**3, 1)


def drives() -> dict[str, float]:
    if not WINDOWS:
        return {"Home": free_gib(Path.home())}
    result = {}
    for letter in "ABCDEFGHIJKLMNOPQRSTUVWXYZ":
        drive = f"{letter}:\\"
        if ctypes.windll.kernel32.GetDriveTypeW(drive) == 3:  # fixed local drives
            try:
                result[drive] = free_gib(Path(drive))
            except OSError:
                continue
    return result


def inspect_machine() -> dict:
    info = dict(
        os=sys.platform,
        arch=platform.machine(),
        cpu_threads=os.cpu_count(),
        ram_mib=ram_mib(),
        gpu=None,
        vram_mib=None,
        compute_cap=None,
        python=platform.python_version(),
        free_gib=drives(),
    )
    gpu = probe(
        "nvidia-smi",
        "--query-gpu=name,memory.total,compute_cap",
        "--format=csv,noheader,nounits",
        "--id=0",
    )
    if gpu:
        try:
            name, memory, cap = gpu.rsplit(",", 2)
            info.update(gpu=name.strip(), vram_mib=int(memory), compute_cap=float(cap))
        except ValueError:
            pass
    elif sys.platform == "darwin" and info["arch"] == "arm64":
        info["gpu"] = "Apple silicon (shared memory)"

    node = probe("node", "--version")
    npm = shutil.which("npm.cmd" if WINDOWS else "npm")
    ffmpeg = os.getenv("NARRAREEL_FFMPEG") or "ffmpeg"
    ffprobe = os.getenv("NARRAREEL_FFPROBE") or "ffprobe"
    filters = probe(ffmpeg, "-hide_banner", "-filters")
    checks = {
        "Python 3.10+ (3.12 recommended)": sys.version_info >= (3, 10),
        "Node.js 22.12+ and npm": bool(
            npm and node and tuple(map(int, node.lstrip("v").split(".")[:2])) >= (22, 12)
        ),
        "FFmpeg with libass and libx264": bool(
            re.search(r"\bass\s+V->V", filters)
            and "libx264" in probe(ffmpeg, "-hide_banner", "-encoders")
        ),
        "ffprobe": bool(probe(ffprobe, "-version")),
    }
    info.update(
        node=node or None,
        cargo=probe("cargo", "--version") or None,
        missing=[k for k, ok in checks.items() if not ok],
    )
    return info


def supports_qwen(info: dict) -> bool:
    return (
        info["os"] in ("win32", "linux")
        and info["python"].startswith("3.12.")
        and (info["compute_cap"] or 0) >= 8
        and (info["vram_mib"] or 0) >= 5700
        and (info["ram_mib"] or 0) >= 11500
    )


def recommendations(info: dict) -> dict:
    english = (
        "qwen"
        if supports_qwen(info) and info["ram_mib"] >= 15000 and info["vram_mib"] >= 7500
        else "chatterbox"
    )
    return {
        "offline": "kokoro",
        "online": "edge",
        "own_english": english,
        "own_multilingual": "multilingual",
    }


def destination(value: str) -> Path:
    value = value.strip().strip('"')
    if not value:
        raise ValueError("Choose an install folder.")
    if WINDOWS and re.fullmatch(r"[A-Za-z]:[\\/]?", value):
        value = value[0] + ":\\NarraReel"
    path = Path(value).expanduser()
    if not path.is_absolute() or path == path.parent:
        raise ValueError("Choose an absolute folder path, not a filesystem root.")
    return path.resolve()


def fetch(folder: Path) -> None:
    if folder.exists() and any(folder.iterdir()):
        raise ValueError(
            f"{folder} is not empty. Choose a new folder or run install in the existing checkout."
        )
    folder.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=folder.parent) as tmp:
        archive = Path(tmp) / "source.zip"
        with urllib.request.urlopen(ARCHIVE, timeout=90) as response, archive.open("wb") as out:
            shutil.copyfileobj(response, out)
        with zipfile.ZipFile(archive) as bundle:
            bundle.extractall(tmp)
        source = Path(tmp) / "NarraReel-main"
        if not (source / "rust/Cargo.lock").is_file():
            raise ValueError("The download did not contain a NarraReel source tree.")
        if folder.exists():
            # Keep existing directory permissions. Never replace a user's folder.
            for child in source.iterdir():
                if (folder / child.name).exists():
                    raise ValueError(
                        "The destination changed during download. Choose an empty folder."
                    )
                child.rename(folder / child.name)
        else:
            source.rename(folder)


def worker(root: Path) -> Path:
    return root / ".narrareel/venv" / ("Scripts/python.exe" if WINDOWS else "bin/python")


def binary(root: Path) -> Path:
    return root / "rust/target/release" / ("narrareel.exe" if WINDOWS else "narrareel")


def settings(root: Path, engine: str) -> dict:
    env = {
        "NARRAREEL_ROOT": str(root),
        "NARRAREEL_HOME": str(root / ".narrareel"),
        "NARRAREEL_MODEL_DIR": str(root / ".narrareel/data"),
        "NARRAREEL_PYTHON": str(worker(root)),
        "NARRAREEL_SETUP_ENGINE": engine,
    }
    for name in ("FFMPEG", "FFPROBE"):
        key = "NARRAREEL_" + name
        exe = shutil.which(os.getenv(key) or name.lower())
        if exe:
            env[key] = str(Path(exe).absolute())
    return env


def command(root: Path, native: bool) -> list[str]:
    return [str(binary(root))] if native else [str(worker(root)), "-m", "narrareel"]


def check_mcp(config: dict) -> None:
    server = config["mcpServers"]["narrareel"]
    messages = [
        {
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2024-11-05",
                "capabilities": {},
                "clientInfo": {"name": "setup", "version": "1"},
            },
        },
        {"method": "notifications/initialized"},
        {"id": 2, "method": "tools/list"},
        {"id": 3, "method": "tools/call", "params": {"name": "narrareel_doctor", "arguments": {}}},
    ]
    wire = "".join(json.dumps({"jsonrpc": "2.0", **msg}) + "\n" for msg in messages)
    result = subprocess.run(
        [server["command"], *server["args"]],
        input=wire,
        timeout=30,
        text=True,
        encoding="utf8",
        stdout=subprocess.PIPE,
        check=True,
        env={**os.environ, **server["env"]},
    )
    replies = [json.loads(line) for line in result.stdout.splitlines()]
    if [r.get("id") for r in replies] != [1, 2, 3] or any("error" in r for r in replies):
        raise ValueError("MCP initialization failed.")
    tools = {tool["name"] for tool in replies[1]["result"]["tools"]}
    if tools != TOOLS or replies[2]["result"]["isError"]:
        raise ValueError("MCP discovery or doctor failed.")


def verify(root: Path, engine: str, native: bool) -> dict:
    env = settings(root, engine)
    cli = command(root, native)
    if not (root / "narrareel/server/static/index.html").is_file():
        raise ValueError("The web interface is missing. Run install again.")
    checks = ["doctor", "--fast", "--json"] if native else ["doctor", "--json"]
    subprocess.run(cli + checks, cwd=root, env={**os.environ, **env}, check=True, timeout=60)
    # Fast doctor intentionally avoids Python. Check the actual worker environment too.
    check = (
        "import sys; from narrareel.engines.registry import get_engine; "
        "s = get_engine(sys.argv[1]).status(); "
        "sys.exit(0 if s.available and not s.needs_download else (s.reason or 'Voice unavailable'))"
    )
    subprocess.run(
        [str(worker(root)), "-c", check, engine],
        cwd=root,
        env={**os.environ, **env},
        check=True,
        timeout=90,
    )
    if native:
        config = {"mcpServers": {"narrareel": {"command": cli[0], "args": ["mcp"], "env": env}}}
        check_mcp(config)
        return config
    return {}


def install(root: Path, args, info: dict) -> None:
    engine = "chatterbox" if args.engine == "multilingual" else args.engine
    if info["missing"]:
        raise ValueError("Install these prerequisites first: " + ", ".join(info["missing"]))
    native = args.runtime == "rust" or (args.runtime == "auto" and bool(info["cargo"]))
    if native and not info["cargo"]:
        raise ValueError(
            "Rust and Cargo are required for MCP. Install Rust or choose --runtime python for the editor."
        )
    if engine == "qwen" and not supports_qwen(info):
        raise ValueError(
            "Qwen needs Python 3.12 on Windows or Linux, a compatible NVIDIA GPU and enough RAM."
        )
    if free_gib(root) < SPACE_GIB[engine] and not (root / ".narrareel/setup.json").is_file():
        raise ValueError(
            f"Allow about {SPACE_GIB[engine]} GiB free for this setup or choose another drive."
        )
    if args.folder:
        fetch(root)
    if not (root / "narrareel/engines/ml_worker.py").is_file():
        raise ValueError(
            "Run this from a NarraReel checkout or specify --folder for a new install."
        )
    if not (root / "scripts/setup_narrareel.py").is_file():
        raise ValueError(
            "The source archive predates guided setup. Download the current main branch."
        )

    state = root / ".narrareel"
    state.mkdir(exist_ok=True)
    env = {
        **os.environ,
        **settings(root, engine),
        "VITE_NARRAREEL_ENGINE": engine,
        "PYTHONUTF8": "1",
        "PIP_DISABLE_PIP_VERSION_CHECK": "1",
    }
    print(f"Installing {engine} in {root}", flush=True)
    npm = "npm.cmd" if WINDOWS else "npm"
    for cmd in ([npm, "ci"], [npm, "run", "build:wheel"]):
        subprocess.run(cmd, cwd=root / "frontend", env=env, check=True)
    if native:
        subprocess.run(
            [
                "cargo",
                "build",
                "--release",
                "--locked",
                "--manifest-path",
                "rust/Cargo.toml",
                "--target-dir",
                "rust/target",
            ],
            cwd=root,
            env=env,
            check=True,
        )

    python = worker(root)
    if not python.is_file():
        venv.EnvBuilder(with_pip=True).create(state / "venv")
    extras = ["server"]  # keep the one-run Windows -Python fallback available
    if engine == "kokoro":
        extras.append("offline")
    if engine == "chatterbox":
        extras.append("clone")
    target = ".[" + ",".join(extras) + "]"
    subprocess.run(
        [str(python), "-m", "pip", "install", "-e", target], cwd=root, env=env, check=True
    )
    if engine == "qwen":
        subprocess.run(
            [str(python), "-m", "narrareel.engines.qwen_setup"], cwd=root, env=env, check=True
        )
    if engine != "edge":
        if args.engine == "multilingual":
            env["NARRAREEL_CLONE_MODEL"] = "multilingual"
        subprocess.run(
            command(root, native) + ["prepare", engine, "--yes"], cwd=root, env=env, check=True
        )

    mcp = verify(root, engine, native)
    if mcp:
        path = state / "mcp.json"
        path.write_text(json.dumps(mcp, indent=2) + "\n", encoding="utf8")
        print(f"Verified all six MCP tool names and doctor. Local client configuration: {path}")
    else:
        print("Python editor ready. Native MCP requires Rust.")
    (state / "setup.json").write_text(
        json.dumps({"engine": engine, "native": native, "choice": args.engine}), encoding="utf8"
    )
    print(f"Open the editor from {root} with: python scripts/setup_narrareel.py start")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    sub.add_parser("inspect", help="Show hardware and recommendations without installing anything")
    setup = sub.add_parser("install", help="Install in this checkout or download a fresh copy")
    setup.add_argument("--folder", type=destination, help="New empty destination or Windows drive")
    setup.add_argument("--engine", choices=SPACE_GIB, required=True)
    setup.add_argument("--runtime", choices=["auto", "rust", "python"], default="auto")
    sub.add_parser("verify", help="Check this installation")
    start = sub.add_parser("start", help="Open this installation on loopback")
    start.add_argument("--port", type=int, default=8765)
    start.add_argument("--no-browser", action="store_true")
    start.add_argument("--python", action="store_true", help="Use the Python editor for this run")
    args = parser.parse_args()
    if args.action == "inspect":
        info = inspect_machine()
        print(
            json.dumps(
                {**info, "recommended": recommendations(info), "suggested_free_gib": SPACE_GIB},
                indent=2,
            )
        )
        return
    if args.action == "install":
        install(args.folder or ROOT, args, inspect_machine())
        return

    path = ROOT / ".narrareel/setup.json"
    if not path.is_file():
        raise ValueError("Run install in this checkout first.")
    saved = json.loads(path.read_text(encoding="utf8"))
    native, engine = saved["native"], saved["engine"]
    if args.action == "verify":
        config = verify(ROOT, engine, native)
        if native:
            path = ROOT / ".narrareel/mcp.json"
            if not path.is_file() or json.loads(path.read_text(encoding="utf8")) != config:
                raise ValueError(
                    "The local MCP configuration is missing or outdated. Run install again."
                )
        print("Installation verified.")
        return
    if not 1 <= args.port <= 65535:
        raise ValueError("Port must be between 1 and 65535.")
    cli = command(ROOT, native and not args.python) + [
        "serve",
        "--host",
        "127.0.0.1",
        "--port",
        str(args.port),
    ]
    if not args.no_browser:
        cli.append("--open")
    env = {**os.environ, **settings(ROOT, engine)}
    if WINDOWS:
        sys.exit(subprocess.call(cli, cwd=ROOT, env=env))
    os.chdir(ROOT)
    os.execve(cli[0], cli, env)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, subprocess.SubprocessError, zipfile.BadZipFile) as exc:
        sys.exit(f"Setup stopped. {exc}")
