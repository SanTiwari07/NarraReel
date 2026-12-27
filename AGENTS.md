# AGENTS.md — Repository Guide for Coding & Automation Agents

**Installing for a user?** Follow [the two-question setup](docs/assistant-setup.md).
Run the read-only hardware check on the user's computer first. Ask their goal, recommend
one voice option, then ask for a destination. Skip answers already given. Use the setup
helper from main, verify the result and leave existing installations and profiles intact.

NarraReel **2.2.1** uses a **hybrid Rust + Python ML sidecar + React/TypeScript** architecture. Read this guide before modifying code, running commands, or invoking NarraReel tools.

---

## 1. Architecture at a Glance

```text
rust/                                   # Primary native runtime (Cargo workspace, version 2.2.1)
├── Cargo.toml                          # Workspace manifest & shared crate versions
└── crates/
    ├── narrareel-core/                 # Script analysis, conversational director, emotion refs,
    │                                   # duration planner, WAV/DSP/room-tone/emphasis, ASS/SRT/WebVTT
    │                                   # captions, ttf-parser fonts, FFmpeg render, ML worker RPC
    ├── narrareel-server/               # Axum 0.8 + Tokio HTTP/SSE server, Range streaming, SPA
    └── narrareel-cli/                  # Clap 4.5 CLI (`narrareel`) + native stdio MCP server (`mcp.rs`)

narrareel/                              # Python ML sidecar + engines + shared assets/presets + reference fallback
├── engines/
│   ├── ml_worker.py                    # Persistent NDJSON sidecar (OS FD-1 isolated) invoked by Rust
│   ├── edge.py                         # Microsoft Edge online voices (edge-tts)
│   ├── kokoro.py                       # Local offline voices (kokoro-onnx)
│   ├── chatterbox.py                   # Local voice cloning (Original, Multilingual, Turbo + dual-conditioning)
│   ├── qwen.py / qwen_setup.py         # Optional Qwen3-TTS 0.6B Base isolated GPU worker
│   └── ollama.py                       # Local Ollama / OpenAI-compatible speech client
├── align/                              # Optional faster-whisper forced alignment
├── voices/                             # Voice profile storage, recording quality checks, zip import/export
├── presets/                            # Shared JSON caption styles (`styles/`) and video formats (`formats/`)
├── assets/                             # Shared bundled fonts (`fonts/manifest.json`) and static assets
└── server/static/                      # Built React SPA (git-ignored; created by `npm run build:wheel`)

frontend/                               # React 19 + TypeScript + Vite web app
tests/                                  # Python pytest unit/integration/API/CLI test suite
scripts/                                # OpenAPI export, license gate, preset/font generators
```

### How Rust and Python Split the Work

- **Runs natively in Rust (no Python startup):** `--version`, `doctor --fast`, `analyze`, `direct`, `styles`, `formats`, `fonts`, `preview`, `clean`, script/timing/ASS/SRT/WebVTT generation, WAV assembly, floor-matched room tone, `*word*` vocal emphasis, FFmpeg video rendering, HTTP/SSE job server (`serve`), and stdio MCP (`mcp`).
- **Runs in the persistent Python ML sidecar (`narrareel/engines/ml_worker.py`):** TTS synthesis (`edge`, `kokoro`, `chatterbox`, `chatterbox-turbo`, `qwen`, `ollama`), Whisper forced alignment, font preview PNG rendering, recording quality analysis/cloning/import/export, and model downloads (`prepare`).
- **FD-1 stdout isolation:** `ml_worker.py` duplicates OS file descriptor `1` for framed JSON-RPC responses and redirects raw stdout to stderr so native C/CUDA/PyTorch logs can never corrupt the Rust ↔ Python IPC pipe.
- **Python fallback:** `python -m narrareel ...` remains supported for PyPI installs, Google Colab, and environments without a Rust build.

---

## 2. Rust ↔ Python Parity Map

Core domain logic, CLI commands, and HTTP routes exist in Rust (`rust/crates/*`) and are kept in parity with the Python reference modules (`narrareel/`). When modifying shared behaviour, update **both** sides unless the feature is Rust-only (e.g., `mcp.rs`):

| Subsystem | Rust implementation | Python reference |
|---|---|---|
| Config & paths | `rust/crates/narrareel-core/src/config.rs` | `narrareel/config.py` |
| Data models | `rust/crates/narrareel-core/src/models.rs` | `narrareel/models.py` |
| Script analysis & cues | `rust/crates/narrareel-core/src/analyze.rs` | `narrareel/script/analyze.py` |
| Conversational director | `rust/crates/narrareel-core/src/director.rs` | `narrareel/script/director.py` |
| Emotion reference lookup | `rust/crates/narrareel-core/src/emotion_refs.rs` | `narrareel/script/emotion_refs.py` |
| Duration planner | `rust/crates/narrareel-core/src/duration.rs` | `narrareel/timing/duration.py` |
| Audio / WAV / room tone / FFmpeg | `rust/crates/narrareel-core/src/audio.rs` | `narrareel/audio/process.py` |
| Captions, fonts, ASS/SRT/WebVTT | `rust/crates/narrareel-core/src/captions.rs` | `narrareel/captions/` |
| Speak & render pipeline | `rust/crates/narrareel-core/src/pipeline.rs` | `narrareel/pipeline/` |
| HTTP / SSE API server | `rust/crates/narrareel-server/src/lib.rs` | `narrareel/server/app.py` |
| CLI entry point | `rust/crates/narrareel-cli/src/main.rs` | `narrareel/cli.py` |
| Native stdio MCP server | `rust/crates/narrareel-cli/src/mcp.rs` | *(Rust native only)* |
| ML sidecar bridge | `rust/crates/narrareel-core/src/worker.rs` | `narrareel/engines/ml_worker.py` |

When changing HTTP API schemas or endpoints, update both `narrareel-server/src/lib.rs` and `narrareel/server/app.py`, then regenerate OpenAPI and TypeScript types:

```sh
python scripts/export_openapi.py && (cd frontend && npm run api:types)
```

---

## 3. Build, Test & Verification Commands

Run the matching checks before finishing any change:

### Rust (primary runtime)

```sh
cargo test --manifest-path rust/Cargo.toml --workspace
cargo build --release --manifest-path rust/Cargo.toml
```

Release binary output:
- Windows: `rust/target/release/narrareel.exe`
- macOS / Linux: `rust/target/release/narrareel`

Quick CLI sanity checks:

```sh
./rust/target/release/narrareel --version
./rust/target/release/narrareel doctor --fast --json
```

### Python (ML sidecar & reference suite)

On Windows PowerShell use `.\.venv\Scripts\python.exe` or `.\venv\Scripts\python.exe`.

```sh
pytest -m "not network and not models"
ruff check narrareel tests scripts
python scripts/check_licenses.py
```

### Frontend (React 19 + TypeScript + Vite)

```sh
cd frontend
npm run typecheck
npm test
npm run build:wheel
```

---

## 4. Native MCP Server (`narrareel mcp`)

NarraReel ships a built-in stdio JSON-RPC 2.0 MCP server (protocol `2024-11-05`) inside the Rust binary:

```json
{
  "mcpServers": {
    "narrareel": {
      "command": "/absolute/path/to/NarraReel/rust/target/release/narrareel",
      "args": ["mcp"],
      "env": {
        "NARRAREEL_ROOT": "/absolute/path/to/NarraReel",
        "NARRAREEL_PYTHON": "/absolute/path/to/NarraReel/venv/bin/python"
      }
    }
  }
}
```

(On Windows, point `command` at `...\rust\target\release\narrareel.exe` and `NARRAREEL_PYTHON` at `...\venv\Scripts\python.exe`.)

Exposed tools:

| Tool | Purpose |
|---|---|
| `narrareel_doctor` | Version, runtime (`rust`), FFmpeg/libass status, data dir, Python worker path, emotion ref count |
| `narrareel_analyze` | Word/sentence/paragraph counts, language hint, director tags, warnings, and duration plan |
| `narrareel_direct` | Phrase-by-phrase conversational direction plan (moods, pauses, transitions, reactions, emphasis, emotion refs) |
| `narrareel_list_presets` | Available caption styles, video formats, bundled fonts, and emotion references |
| `narrareel_speak` | Synthesize narration (`voice.wav`, `voice.mp3`, `words.json`, `captions.srt`, `captions.vtt`) with expressive/emotion-ref options |
| `narrareel_make` | Full narrated + captioned video export from a `ProjectConfig` object |

### Safety Rules for Automation Agents Using NarraReel

- **Consent first:** Never assume voice-cloning consent or enroll another person's voice. Only use an already approved local profile (`narrareel voices --engine chatterbox --json` or `qwen`).
- **No silent cloud fallback:** The default `edge:*` engine sends text to Microsoft's online service. For private scripts, explicitly choose a local engine (`kokoro`, `chatterbox`, `qwen`, `ollama`) and stop if it is unavailable.
- **Fresh output paths:** Always write generated takes to a fresh, non-committed directory (e.g., `./temp/take-01`).
- **Verify outputs:** Check exit codes / MCP `isError`, inspect `duration`, `target_met`, and `note`, and confirm output files exist and are non-empty.

---

## 5. Key Environment Variables

| Variable | Purpose |
|---|---|
| `NARRAREEL_PYTHON` | Exact Python executable used by Rust to launch `narrareel/engines/ml_worker.py` (auto-discovers `./venv` and `./.venv` if unset) |
| `NARRAREEL_ROOT` | Path to the NarraReel repo/package directory containing `narrareel/presets` and `narrareel/assets` (needed if moving the binary outside the repo) |
| `NARRAREEL_HOME` | Base config/data directory (default `~/.narrareel`) |
| `NARRAREEL_MODEL_DIR` | Override unified data directory for models, voices, jobs, cache, uploads |
| `NARRAREEL_FFMPEG` / `NARRAREEL_FFPROBE` | Explicit FFmpeg/FFprobe paths if not on `PATH` |
| `NARRAREEL_HOST` / `NARRAREEL_PORT` | Server bind address (`127.0.0.1`) and port (`8765`) |
| `NARRAREEL_TOKEN` | Required bearer/query secret whenever binding beyond loopback |
| `NARRAREEL_DEVICE` | Compute device override (`auto`, `cpu`, `cuda`, `mps`) |
| `NARRAREEL_CLONE_MODEL` | Chatterbox variant override (`original`, `turbo`, `multilingual`) |
| `NARRAREEL_TURBO_DIR` | Local folder containing cached Chatterbox Turbo weights |
| `NARRAREEL_OLLAMA_HOST` / `MODEL` / `VOICE` | Local Ollama or `/v1/audio/speech` server configuration |

---

## 6. Hard Invariants & Ground Rules

1. **Keep versions in sync:** `rust/Cargo.toml` (`[workspace.package].version`), `narrareel/__init__.py`, `pyproject.toml`, `frontend/package.json`, `frontend/package-lock.json`, `frontend/index.html`, and `frontend/src/components/Shell.tsx` must match.
2. **Permissive licences only in core:**
   - Rust crates in `rust/Cargo.toml` (direct & transitive): MIT, Apache-2.0, BSD, ISC, Unicode-3.0, Zlib, CC0, BSL-1.0, or Unlicense only. Update `THIRD_PARTY_LICENSES.md` whenever crates change.
   - Python core dependencies: verified by `python scripts/check_licenses.py`. Never import AGPL code.
   - Fonts: OFL-1.1 or Apache-2.0 only.
3. **Security boundaries:**
   - Never disable loopback-only binding without `NARRAREEL_TOKEN` (verified in constant time over SHA-256).
   - Never relax HTTP `emotion_ref` validation (only named references or `"auto"` over HTTP; never arbitrary server file paths).
   - Never launch browsers via a shell command (`cmd /c start`, `sh -c`); keep OS-native shell-free launching (`ShellExecuteW` on Windows, direct `open`/`xdg-open` exec elsewhere).
   - Never disable Resemble AI's Perth watermark in Chatterbox.
   - Never apply cross-speaker `ref_code` swapping to Qwen3-TTS (empirically proven to destroy speaker identity).
4. **Never commit private or local files:** Keep `Emotion-References/`, `experiments/`, `Narrareel Model/`, `temp/`, voice recordings, `profile.json`, model weights, and generated media out of git commits.
5. **Commit hygiene:** Use clear conventional commits (`feat(core): ...`, `fix(server): ...`, `docs: ...`) focused on the technical change.
