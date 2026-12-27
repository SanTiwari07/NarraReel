# NarraReel reference

[Back to NarraReel](../README.md) · [Guided setup](assistant-setup.md) · [Manual setup](#quick-start) · [CLI](#command-line) · [MCP](#ai-agents-and-automation)

<a id="quick-start"></a>
## Quick start

These are the manual steps. For a guided install, use [the setup helper](assistant-setup.md).

Install **[Rust](https://rustup.rs/)** (for the fast native binary), **Python 3.10+** (for the ML voice sidecar — Python 3.12 recommended), **Node.js 22** (to build the web app), and **[FFmpeg](https://ffmpeg.org/)** with libass.

```sh
git clone https://github.com/SanTiwari07/NarraReel.git
cd NarraReel
```

**Windows PowerShell** — the launcher sets up the Python ML environment, builds the web app on first use, and runs the native Rust server automatically when built.

```powershell
.\start.ps1 -BuildRust        # first run: build native Rust binary, venv & UI, then launch
.\start.ps1                   # later runs: starts instantly with the Rust binary
```

Useful launcher switches: `.\start.ps1 -Rebuild` refreshes the web interface after pulling UI updates, `.\start.ps1 -Update` refreshes Python packages, and `.\start.ps1 -Python` starts the fallback Python server without requiring Rust. Reuse your existing voice storage folder.

**macOS or Linux** — build the native Rust binary, set up the Python ML sidecar, and build the browser assets:

```sh
cargo build --release --manifest-path rust/Cargo.toml
python3 -m venv .venv
source .venv/bin/activate
python -m pip install -e .
(cd frontend && npm ci && npm run build:wheel)
./rust/target/release/narrareel doctor
./rust/target/release/narrareel serve --open
```

Open [the local app](http://127.0.0.1:8765/) if the browser doesn't appear. Put `rust/target/release` on your `PATH` (or set `NARRAREEL_ROOT` if you move the binary elsewhere) to run `narrareel` from anywhere.

Prefer Python-only without installing Rust? Install `python -m pip install -e ".[server]"` and run `python -m narrareel serve --open` (or `python -m pip install -e .` for CLI-only).

Stuck at any step? The [troubleshooting guide](troubleshooting.md) covers Rust/Python sidecar setup, missing ffmpeg filters, busy ports, offline voices and a missing web app. If you're still stuck, [open an issue](https://github.com/SanTiwari07/NarraReel/issues/new/choose) and tell us where.

<details>
<summary><b>Installing ffmpeg &amp; Rust</b></summary>

| Tool / OS | Command |
|---|---|
| Rust (all OS) | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh` (Windows: [rustup.rs](https://rustup.rs/) or `winget install Rustlang.Rustup`) |
| FFmpeg — Windows | `winget install Gyan.FFmpeg` |
| FFmpeg — macOS | `brew install ffmpeg` |
| FFmpeg — Debian / Ubuntu | `sudo apt install ffmpeg` |
| FFmpeg — Fedora, Arch, openSUSE, Alpine, NixOS | see [docs/install.md](install.md) |

</details>

<details>
<summary><b>Optional extras: offline voices, precise timing, voice cloning</b></summary>

Install extras into the same virtual environment used by the ML sidecar (`NARRAREEL_PYTHON`):

| Extra | What it adds |
|---|---|
| `pip install -e ".[offline]"` | Offline voices (Kokoro), no internet needed |
| `ollama pull phonon` | [Local speech with Ollama](#local-speech-with-ollama) on a supported Mac, or connect another compatible speech server |
| `pip install -e ".[align]"` | Precise word timing for any voice (faster-whisper) |
| `pip install -e ".[clone]"` | Narrate in your own cloned voice (Chatterbox &amp; Chatterbox Turbo), [details](voice-cloning.md) |
| `python -m narrareel.engines.qwen_setup` | Install Qwen3-TTS 0.6B Base in a separate environment for English narration on NVIDIA GPUs. Requires Python 3.12 on Windows or Linux. |

</details>

<details>
<summary><b>pip</b></summary>

With Python 3.10 or newer and [FFmpeg](install.md) installed:

```bash
pip install "narrareel[server,offline]"
narrareel serve --open
```

This installs the Python version of the editor and command line. Use the guided setup for the native app and MCP server.

</details>

<details>
<summary><b>Docker</b></summary>

Run the published image, then open the link it prints. Use `:2.2.1` instead of `:latest` to stay on one version.

```bash
docker run -p 127.0.0.1:8765:8765 -v narrareel-data:/data ghcr.io/santiwari07/narrareel:latest
```

The image is for 64-bit Intel and AMD computers. It includes the native app, the editor, offline voices and word alignment. To build it from source:

```bash
docker build -f docker/Dockerfile -t narrareel .
docker run -p 127.0.0.1:8765:8765 -v narrareel-data:/data narrareel
```

</details>

<details>
<summary><b>Building the web app from source</b></summary>

The repository ships the web app's source. To build it, run this once in `frontend/` (Node 22):

```bash
npm ci && npm run build:wheel
```

The GitHub source ZIP needs this build. The guided installer runs it for you.

</details>

## Four steps from script to Reel

| | Step | What you do |
|:-:|---|---|
| **1** | **Script** | Write, paste or drop a `.txt`/`.md`, or click **Try expressive demo**. Insert caption-clean `[mood]`, `[reaction]`, and `[pause]` cues straight from the toolbar while tracking live spoken word count, cue count, and estimated length. Pick a target length (15 s to 10 min, or type `6m`) with natural pause-first fitting. |
| **2** | **Voice** | Ready-made voices (including Expressive `MultilingualNeural` options) or your own cloned voice. Open Voice Studio to switch between Qwen, Chatterbox, and Chatterbox Turbo, toggle Expressive pacing &amp; emotion cues, pick an emotion reference blend, and compare two takes side by side. |
| **3** | **Captions** | Choose where you'll post it (Reels, YouTube, square, 4:5) and a caption style. Optionally change the font, colours, position and background (colour, picture, video loop or see-through). |
| **4** | **Make video** | Check your choices and make it. You get MP4, or WebM / ProRes with transparency, plus the voiceover (MP3, WAV), subtitles (SRT, WebVTT, styled ASS), per-word timings (JSON) and a project file. Restyling later reuses the voiceover, so it's instant. |

> **What you see is what you export.** The caption preview uses the same renderer as the final video.

<a id="command-line"></a>
## Command line

Run these with the compiled Rust binary (`./rust/target/release/narrareel` or `narrareel` on your `PATH`) — or via `python -m narrareel` in your Python environment.

```bash
narrareel doctor --fast                                 # instant Rust + FFmpeg/libass health check
narrareel analyze script.txt --target 6m                # how long is it, and how do I fit 6:00?
narrareel direct script.txt                             # phrase-by-phrase conversational emotion & pause plan
narrareel make script.txt --target 60s --style boxed -o reel.mp4
narrareel make script.txt --background transparent --style neon -o captions.webm   # overlay for your editor
narrareel preview script.txt --style karaoke -o frame.png
```

<details>
<summary><b>More commands</b></summary>

```bash
narrareel voices --lang en                              # list <engine>:<voice> references
narrareel speak script.txt --target 60s                 # narration, word timings and subtitles only
python -m narrareel clone me.wav --name "My voice" --i-have-consent
narrareel make script.txt --voice chatterbox:my-voice --voice-style turbo --expressive --emotion-ref auto --emotion-strength 0.50 -o reel.mp4
narrareel speak script.txt --voice edge:en-US-AvaMultilingualNeural --expressive -o out/
narrareel styles                                        # also: fonts, formats
narrareel clean --dry-run --keep 3 --days 7             # preview cleanup candidates
narrareel mcp                                           # start native stdio JSON-RPC MCP server
```

`clean --dry-run` lists eligible job folder names and counts stale cached sentences. It keeps
every file and creates no storage folders. Jobs must be outside the newest `--keep` jobs and
at least `--days` old. Cached sentences use a separate 30-day cutoff. Omit `--dry-run` to perform
the cleanup with the same selection rules.

Every command has `--help`, and most take `--json` for automation.

</details>

### Local speech with Ollama

Start [Ollama](https://ollama.com/download) on an Apple silicon Mac with speech support.
The [Phonon model page](https://ollama.com/library/phonon) lists supported platforms and checkpoints.
NarraReel connects to your server without an API key. You manage the model separately.

```sh
ollama pull phonon
narrareel doctor
narrareel prepare ollama
narrareel voices --engine ollama
narrareel speak docs/assets/demo-script.txt --voice ollama:default --timing estimated
narrareel make docs/assets/demo-script.txt --voice ollama:default --style comic -o demo.mp4
```

In **Voice**, choose a ready-made voice and filter by **Ollama**. Click a voice to select it.
The list uses the server's speech capabilities and voice names. If it lists Zoey, for example,
you can use `--voice ollama:Zoey`. If the server starts later, expand **Connect an Ollama speech server**
and select **Check again**.

Set these environment variables before starting NarraReel, or put the matching keys in
`~/.narrareel/config.toml` (supported natively by Rust and Python 3.11+). Environment variables take precedence.

| Environment variable | TOML key | Default |
|---|---|---|
| `NARRAREEL_OLLAMA_HOST` | `ollama_host` | `http://localhost:11434` |
| `NARRAREEL_OLLAMA_MODEL` | `ollama_model` | `phonon` |
| `NARRAREEL_OLLAMA_VOICE` | `ollama_voice` | `default` |

For another local server that supports `/v1/audio/speech`, set the host to its base URL **including `/v1`**,
for example `http://127.0.0.1:8880/v1`. Set the model and voice to names the server accepts.
NarraReel checks `/v1/models` if offered and requests 16-bit PCM WAV from `/v1/audio/speech`.
The voice setting controls `ollama:default`. A named voice overrides it. The server receives
the text you narrate, so keep the host on loopback for private scripts.

[Ollama speech](https://github.com/ollama/ollama/blob/main/docs/capabilities/speech.mdx) takes
up to 4,096 characters per request. NarraReel sends each sentence separately and adjusts pauses,
speed and energy after synthesis. Phonon provides no word timestamps. NarraReel estimates them
or uses Whisper when installed. Use `narrareel speak --timing aligned` with the alignment extra
to request alignment explicitly.

The default English 31M checkpoint is Apache-2.0. All 40M checkpoints, including English, are
noncommercial under CC BY-NC 4.0. See [model licences](../THIRD_PARTY_LICENSES.md#external-programs).

<a id="ai-agents-and-automation"></a>
<a id="mcp-server"></a>
## AI agents and automation

Agents can drive NarraReel in two ways — **no running web server or browser required**:

1. **Built-in MCP server (`narrareel mcp`)** — native stdio JSON-RPC 2.0 (protocol `2024-11-05`) inside the Rust binary.
2. **Fast native CLI (`narrareel ... --json`)** — sub-25 ms startup for inspection/planning commands, plus the Python CLI fallback (`python -m narrareel`).

Coding agents working on this repository should also read [AGENTS.md](../AGENTS.md).

A guided Rust install creates a ready-to-use server entry in `.narrareel/mcp.json`. Merge only the `narrareel` entry into your client. Keep other servers and credentials intact. The example below is for manual installs.

### Connect via MCP (`narrareel mcp`)

Register the compiled Rust binary in Claude Code, Codex, Antigravity, Cursor, or any MCP client:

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

On Windows, set `command` to `...\\rust\\target\\release\\narrareel.exe` and `NARRAREEL_PYTHON` to `...\\venv\\Scripts\\python.exe`.

| MCP tool | What it does |
|---|---|
| `narrareel_doctor` | Checks NarraReel version, Rust runtime, FFmpeg/libass, data directory, Python ML worker, and emotion references |
| `narrareel_analyze` | Counts words/sentences/paragraphs, detects language &amp; cues, and computes the duration plan |
| `narrareel_direct` | Builds the phrase-by-phrase conversational plan (moods, pauses, transitions, reactions, emphasis, emotion refs) |
| `narrareel_list_presets` | Lists caption styles, video formats, bundled fonts, and emotion references |
| `narrareel_speak` | Synthesizes narration (`voice.wav`, `voice.mp3`, `words.json`, `captions.srt`, `captions.vtt`) with expressive &amp; emotion-ref options |
| `narrareel_make` | Renders a complete narrated &amp; captioned video from a `ProjectConfig` object |

### Give your agent a task

> Use my approved local NarraReel profile to narrate script.txt in about 45 seconds. Keep the delivery conversational. Check the timing plan first. Use a fresh output directory. Return the WAV and word-timing paths, actual duration and any timing warning. If the profile is missing or ambiguous, stop and ask me. Keep the recording, generated audio and script local.

### Discover, plan and generate (CLI)

First, the speaker should enroll their own voice in **Voice → My own voice** and complete the consent step. Install the [cloning extra](voice-cloning.md) in the Python environment pointed to by `NARRAREEL_PYTHON`. Prepare the model before unattended use. The first load can download several gigabytes. An agent must never assume consent, enroll another person or fall back to an online voice without permission.

```sh
narrareel doctor --json
narrareel voices --engine chatterbox --json
```

Use the exact approved `ref` from the second command. Replace the example `chatterbox:my-voice` below. Use a UTF-8 script file and choose a new private folder for each run.

```sh
narrareel analyze script.txt --voice chatterbox:my-voice --target 45s --json
narrareel direct script.txt --json
narrareel speak script.txt --voice chatterbox:my-voice --voice-style turbo --expressive --emotion-ref auto --energy 0 --target 45s --timing auto --output ./temp/take-01 --json
```

Review the plan before synthesis. For natural pacing without a duration target, replace `--target 45s` with `--speed 1` on the **speak** command. Combining both flags is invalid. The UI's Low preset sends `--energy 0`, Neutral uses roughly `0.333333`, Normal uses `0.5` and Hype uses `0.85`. Engines respond differently to these values.

### Check the result

- Check the process exit code (or MCP `isError`) first. On failure, read stderr, address the reported issue and avoid blindly submitting the same job again.
- Read `duration`, `target_met`, `note` and `folder` from the synthesis result. A requested duration can be missed. Report the actual duration and any warning.
- Confirm the expected files exist and are nonempty. The JSON summary's `words` field is a count. The individual entries are in `words.json`.

| Output | How an agent can use it |
|---|---|
| `voice.wav` | Master narration for a video timeline or editor |
| `words.json` | Word text, start and end in seconds, and timing source (`native`, `aligned` or `estimated`) |
| `captions.srt` | Importable subtitles |
| `captions.vtt` | WebVTT captions for HTML video players |
| `voice.mp3` | Compact listening copy |

For a captioned vertical video, run `narrareel make script.txt --voice chatterbox:my-voice --energy 0 --target 45s --format reels --style boxed -o ./temp/reel-01.mp4 --json`. To reuse the exact narration in another editor, import the WAV and timing files instead of synthesizing again.

**Privacy.** Keep media, transcripts, consent records and diagnostic output out of commits and remote prompts. The standalone CLI defaults to Edge, an online service. The guided editor and MCP configuration use your setup choice for new projects. Choose a local engine explicitly for private text. If an agent is cloud-backed, review what its terminal and file tools may send to its provider.

**Integration status.** NarraReel 2.2.1 bundles the native Rust CLI, built-in stdio MCP server (`narrareel mcp`), and local Axum web app (with Python CLI/FastAPI fallback). There is no public `npx narrareel` installer or external skill registry package yet. Supported voice engines are Chatterbox, Chatterbox Turbo, optional Qwen3-TTS 0.6B Base, Edge (with `MultilingualNeural` voices), Kokoro and Ollama speech.

### Local English narration with Qwen

After the Windows quick start, run this once in PowerShell from the project folder. Allow 10 GiB free for the isolated runtime and another 3 GiB for model files.

```powershell
.\venv\Scripts\python.exe -m narrareel.engines.qwen_setup
```

Reload **Voice → My own voice → Open voice studio**. The recommendation considers profile language, installed engines, VRAM and system memory. Existing projects keep their selected engine.

| Your setup | What to try first |
|---|---|
| English profile, BF16-capable NVIDIA GPU with about 8 GB VRAM and 16 GB system RAM | Qwen3-TTS 0.6B Base. Tested on an RTX 5060 Laptop. |
| Limited free memory | Close GPU-heavy apps and select **Refresh hardware**. Before loading Qwen, aim for 4 GiB free VRAM and 3 GiB available system RAM. |
| Non-English profile or no compatible NVIDIA GPU | Chatterbox. Qwen currently supports English profiles only in NarraReel. |

These are [app recommendations](voice-cloning.md#qwen3-tts-06b-base). Listen to both takes to judge voice similarity. Qwen applies energy changes during audio processing only.

Agents can check the machine and select an approved English profile explicitly. Substitute the exact returned voice reference and use a fresh output directory. If Qwen is unavailable, report the setup issue before changing voices.

```sh
narrareel doctor --json
narrareel voices --engine qwen --json
narrareel speak script.txt --voice qwen:my-voice --energy 0 --timing auto --output ./temp/qwen-01 --json
```

Keep personal audio and transcripts private. Disclose synthetic narration. Qwen output does not carry Chatterbox's Perth watermark.

<a id="how-it-works"></a>
## How it works

```mermaid
flowchart LR
    A["Script + voice cues"] --> B["Rust Core: Analyse &amp; Direct<br/>22 moods, pauses, cues, language"]
    B --> C["Warm Python ML Sidecar<br/>Edge · Kokoro · Ollama · Qwen · Chatterbox / Turbo"]
    C --> D["Rust DSP: Fit &amp; Polish<br/>pauses first, room tone, *word* lift"]
    D --> E["Word timings<br/>native, estimated or Whisper-aligned"]
    E --> F["Rust ASS/SRT/WebVTT + ttf-parser"]
    F --> G["ffmpeg + libass"]
    G --> H["MP4 · WebM · ProRes<br/>+ MP3 · SRT · WebVTT · JSON"]
```

When NarraReel speaks one beat or sentence at a time, it can adjust individual pauses and delivery to get closer to your target. Check the reported duration before exporting.

<details>
<summary><b>Tech stack</b></summary>

| Part | Built with |
|---|---|
| Native core, CLI &amp; MCP | Rust 2021 (`narrareel-core`, `narrareel-cli`), [Clap](https://docs.rs/clap), `hound` (WAV), `ttf-parser`, built-in stdio MCP `2024-11-05` |
| Web server &amp; UI | Rust [Axum 0.8](https://docs.rs/axum) + Tokio + `tower-http` (`Range` streaming &amp; SSE), React 19 + TypeScript UI built with Vite (FastAPI + Uvicorn fallback kept in parity) |
| ML voice sidecar | Persistent Python 3.10+ worker (`narrareel/engines/ml_worker.py`) hosting [edge-tts](https://github.com/rany2/edge-tts), [kokoro-onnx](https://github.com/thewh1teagle/kokoro-onnx), [Ollama](#local-speech-with-ollama), [Chatterbox / Turbo](https://github.com/resemble-ai/chatterbox), and [Qwen3-TTS](https://github.com/QwenLM/Qwen3-TTS) |
| Word timing | Voice engine timings, or [faster-whisper](https://github.com/SYSTRAN/faster-whisper) alignment |
| Captions and video | ASS subtitles generated in Rust and rendered by [ffmpeg](https://ffmpeg.org/) with libass |
| Quality | `cargo test`, `pytest`, Vitest, `ruff`, licence checks, GitHub Actions CI on Linux and Windows |

</details>

### Rust vs. Python CLI speed

These measurements cover command startup and planning. They do not measure speech synthesis or end-to-end video export.

Measured on Windows 11 (median of 3 runs, release binary `narrareel.exe` vs. `venv\Scripts\python.exe -m narrareel`, identical deep-equal JSON outputs):

| Command | Rust (`narrareel`) | Python (`python -m narrareel`) | Speedup |
|---|---:|---:|---:|
| `--version` | `7.2 ms` | `364.6 ms` | **50.9×** |
| `fonts --json` | `8.7 ms` | `385.5 ms` | **44.4×** |
| `formats --json` | `10.4 ms` | `346.4 ms` | **33.3×** |
| `styles --json` | `12.5 ms` | `404.4 ms` | **32.3×** |
| `clean --dry-run` | `15.1 ms` | `490.4 ms` | **32.4×** |
| `analyze --target 15s --json` | `21.3 ms` | `351.7 ms` | **16.5×** |
| `direct --json` (short script) | `16.8 ms` | `445.7 ms` | **26.6×** |
| `analyze --target 18m --json` (3,000 words) | `14.9 ms` | `400.2 ms` | **26.9×** |
| `direct --json` (3,000 words) | `22.3 ms` | `1,178.0 ms` | **52.8×** |
