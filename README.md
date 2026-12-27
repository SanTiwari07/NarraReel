<p align="center">
  <img src="docs/assets/narrareel-logo-800.png" alt="NarraReel logo" width="96">
</p>

<h1 align="center">NarraReel 2.2.0</h1>

<h3 align="center">Your script. Your voice. Captions people watch to the end.</h3>

<p align="center">
  Turn a script you wrote into a finished Reel, Short or YouTube video, narrated in a free AI voice or <b>your own
  cloned voice</b>, cut to <b>the exact second</b>, with <b>word-by-word animated captions</b>.<br>
  Native Rust runtime + local web editor + built-in MCP server. Online or offline voices. No account or API key required.
</p>

<p align="center">
  <a href="https://github.com/SanTiwari07/NarraReel/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/SanTiwari07/NarraReel?style=flat&color=faff69&labelColor=0a0a0a&logo=github"></a>
  <a href="https://github.com/SanTiwari07/NarraReel/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/SanTiwari07/NarraReel/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Licence: MIT" src="https://img.shields.io/badge/licence-MIT-faff69?labelColor=0a0a0a">
  <img alt="Rust 2021" src="https://img.shields.io/badge/rust-2021-faff69?labelColor=0a0a0a">
  <img alt="Python 3.10+" src="https://img.shields.io/badge/python-3.10%2B-faff69?labelColor=0a0a0a">
  <a href="CONTRIBUTING.md"><img alt="PRs welcome" src="https://img.shields.io/badge/PRs-welcome-faff69?labelColor=0a0a0a"></a>
  <a href="notebooks/NarraReel_Colab.ipynb"><img alt="Open in Colab" src="https://colab.research.google.com/assets/colab-badge.svg"></a>
</p>

<p align="center">
  <a href="#whats-new">What's new</a> ·
  <a href="#ai-agents-and-automation">MCP &amp; AI agents</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#why-narrareel">Features</a> ·
  <a href="#caption-styles">Caption styles</a> ·
  <a href="#command-line">CLI</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#roadmap">Roadmap</a>
</p>

---

<p align="center">
  <a href="https://youtu.be/9aqRHCLlM5k">
    <img src="https://img.youtube.com/vi/9aqRHCLlM5k/hqdefault.jpg" alt="Watch the NarraReel demo on YouTube" width="560">
  </a>
  <br>
  <sub><a href="https://youtu.be/9aqRHCLlM5k"><b>Watch the demo on YouTube</b></a></sub>
</p>

<table align="center">
  <tr>
    <th>You write this</th>
    <th>NarraReel makes this</th>
  </tr>
  <tr>
    <td width="360" valign="middle">
      <pre>Your script. Your voice.
Viral captions.

NarraReel turns the script you
wrote into a finished Reel.
Pick the length, and it lands
on the exact second.
Pick a voice, free and offline,
or clone your own.

Every word lights up exactly
when it is spoken.
Open source, and it runs on
your computer.</pre>
      <sub>That's the whole input: <a href="docs/assets/demo-script.txt">demo-script.txt</a></sub>
    </td>
    <td align="center" valign="middle">
      <img src="docs/assets/demo.gif" alt="A NarraReel video: each word is highlighted as it is spoken" width="250">
    </td>
  </tr>
</table>

<p align="center"><sub>The clip on the right was made by NarraReel from the text on the left. Nothing was edited by hand.</sub></p>

<p align="center">
  <a href="#quick-start"><b>Get started</b></a>
  &nbsp;·&nbsp;
  <a href="https://github.com/SanTiwari07/NarraReel/stargazers"><b>Star the project</b></a>
</p>

---

<a id="whats-new"></a>
<a id="voice-studio"></a>
## What's new in NarraReel 2.2.0

**Native Rust runtime, built-in MCP server, and conversational emotion control — 100% free and local-first:**

- **Native Rust CLI, Core & Axum Web Server (`rust/`):** Script analysis, conversational direction, duration planning, pure-Rust WAV/DSP assembly, `ttf-parser` font scanning, ASS/SRT/WebVTT caption generation, FFmpeg orchestration, and the HTTP/SSE web server now compile into a single **6.4 MB** native binary (`narrareel`). Heavy TTS/alignment models stay warm inside a persistent, FD-1-isolated Python ML sidecar (`narrareel/engines/ml_worker.py`), while pure-Python `python -m narrareel` remains supported as a fallback.
- **Built-in MCP server (`narrareel mcp`):** Connect Claude Code, Codex, Antigravity, Cursor, or any MCP `2024-11-05` host directly over stdio JSON-RPC 2.0 with six native tools (`narrareel_doctor`, `narrareel_analyze`, `narrareel_direct`, `narrareel_list_presets`, `narrareel_speak`, `narrareel_make`).
- **Conversational Director & 22 expressive moods:** Expanded from 9 basic tags to **22 calibrated mood profiles** (`[reassurance]`, `[discovery]`, `[joy]`, `[nostalgia]`, `[amusement]`, `[relief]`, `[frustration]`, `[pride]`, `[wonder]`, `[apology]`, `[tender]`, `[urgent]`, `[dry]`, plus `[curious]`, `[suspense]`, `[excited]`, `[warm]`, `[whisper]`, `[calm]`, `[dramatic]`, `[sad]`, `[neutral]`), **9 verified Chatterbox Turbo reactions** (`[chuckle]`, `[laugh]`, `[sigh]`, `[gasp]`, `[cough]`, `[clear throat]`, `[groan]`, `[sniff]`, `[shush]`), `*word*` vocal focus lift, floor-matched ambient room tone (`-62` to `-52 dB` with 18 ms raised-cosine boundary fades), and the new `narrareel direct` phrase-by-phrase planner.
- **Identity-preserving emotion transfer (`--emotion-ref`, `--emotion-strength`):** For Chatterbox and Chatterbox Turbo, disentangled dual-conditioning locks 100% of the speaker timbre (`S3Gen` + `VoiceEncoder`) to your authorized voice while blending expressive prosody from an emotion reference (see [research notes](docs/research/conversational-emotion-analysis.md)).
- **Chatterbox Turbo, Qwen3-TTS 0.6B & Edge `MultilingualNeural` in Voice Studio:** Compare Qwen, Chatterbox, and Chatterbox Turbo side by side on your own voice, or use promoted Expressive Edge `MultilingualNeural` voices (`Ava`, `Andrew`, `Emma`, `Brian`).

### Rust vs. Python CLI speed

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

### Voice Studio workflow

Open **Voice → My own voice** or choose a ready-made voice, then select **Open voice studio**.

1. Play your original recording if you selected a personal profile.
2. Pick **Qwen3-TTS 0.6B**, **Chatterbox**, or **Chatterbox Turbo**, toggle **Expressive pacing & emotion cues** (plus optional **Expression reference** and **Expression blend**), and generate a preview of your opening lines.
3. Change model, delivery preset, or expressive mode for a second take and play both side by side. Choose **Use settings** on the take you prefer.
4. Review your choices on the export screen. With a fixed target, final timing adjustment happens during export.

[Agent guide](AGENTS.md) · [MCP &amp; AI agents](#ai-agents-and-automation) · [Voice setup](docs/voice-cloning.md) · [Emotion research](docs/research/conversational-emotion-analysis.md)

## Screenshots

These images show the earlier interface. In 2.2.0, use the Script cue toolbar to add inline emotion and reaction tags and open Voice Studio to compare models, expressive takes, and emotion references.

<p align="center">
  <img src="docs/assets/screenshot-home.png" alt="NarraReel start screen" width="720">
</p>

<p align="center"><sub>The web app runs in your browser, on your computer.</sub></p>

<p align="center">
  <img src="docs/assets/presets.png" alt="Caption presets: bold-pop, highlighter, karaoke, neon, one-word, keyword-emphasis, boxed, typewriter, minimal, subtitle-classic" width="720">
</p>

<p align="center"><sub>Ten of the twelve caption presets, all rendered from the same word timings.</sub></p>

---

<a id="why-narrareel"></a>
## Why NarraReel

Most faceless videos get skipped in the first two seconds. The voice sounds flat, the captions are a wall of
text, and the clip is 7 seconds too long for the format. NarraReel fixes those three things for **the script you
already wrote**. It does not generate your content for you.

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Expressive voices and delivery</h3>
      Choose your own recording or an expressive AI voice. Add caption-clean <code>[mood]</code>, <code>[chuckle]</code>, <code>[pause]</code>, and <code>*emphasis*</code> cues, then compare Qwen, Chatterbox, and Chatterbox Turbo side by side in Voice Studio.
    </td>
    <td width="50%" valign="top">
      <h3>Exact length, to the second</h3>
      Ask for <code>60s</code> and you get 60 seconds. NarraReel stretches the pauses between sentences first,
      because that sounds natural, and changes speed only for what is left. If the gap is too big, it tells you
      exactly how many words to add or cut.
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <h3>Captions that keep people watching</h3>
      Highlight words with native, aligned or estimated timing.
      12 presets, 20 bundled fonts, a live preview, and a transparent overlay export for your editor.
    </td>
    <td width="50%" valign="top">
      <h3>Fast, local, and agent-ready</h3>
      Native Rust core, CLI, Axum server, and built-in MCP server. NarraReel code is MIT licensed. Edge sends text to an online service; for private scripts, prepare a local voice engine first.
    </td>
  </tr>
</table>

---

<a id="quick-start"></a>
## Quick start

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

Stuck at any step? The [troubleshooting guide](docs/troubleshooting.md) covers Rust/Python sidecar setup, missing ffmpeg filters, busy ports, offline voices and a missing web app. If you're still stuck, [open an issue](https://github.com/SanTiwari07/NarraReel/issues/new/choose) and tell us where.

<details>
<summary><b>Installing ffmpeg &amp; Rust</b></summary>

| Tool / OS | Command |
|---|---|
| Rust (all OS) | `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \| sh` (Windows: [rustup.rs](https://rustup.rs/) or `winget install Rustlang.Rustup`) |
| FFmpeg — Windows | `winget install Gyan.FFmpeg` |
| FFmpeg — macOS | `brew install ffmpeg` |
| FFmpeg — Debian / Ubuntu | `sudo apt install ffmpeg` |
| FFmpeg — Fedora, Arch, openSUSE, Alpine, NixOS | see [docs/install.md](docs/install.md) |

</details>

<details>
<summary><b>Optional extras: offline voices, precise timing, voice cloning</b></summary>

Install extras into the same virtual environment used by the ML sidecar (`NARRAREEL_PYTHON`):

| Extra | What it adds |
|---|---|
| `pip install -e ".[offline]"` | Offline voices (Kokoro), no internet needed |
| `ollama pull phonon` | [Local speech with Ollama](#local-speech-with-ollama) on a supported Mac, or connect another compatible speech server |
| `pip install -e ".[align]"` | Precise word timing for any voice (faster-whisper) |
| `pip install -e ".[clone]"` | Narrate in your own cloned voice (Chatterbox &amp; Chatterbox Turbo), [details](docs/voice-cloning.md) |
| `python -m narrareel.engines.qwen_setup` | Install Qwen3-TTS 0.6B Base in a separate environment for English narration on NVIDIA GPUs. Requires Python 3.12 on Windows or Linux. |

</details>

<details>
<summary><b>Docker</b></summary>

The multi-stage image builds the native Rust binary, the React web app, and the Python ML sidecar (`offline` + `align`) together:

```bash
docker build -f docker/Dockerfile -t narrareel .
docker run -p 127.0.0.1:8765:8765 -v narrareel-data:/data narrareel     # open the link it prints
```

</details>

<details>
<summary><b>Building the web app from source</b></summary>

The repository ships the web app's source. To build it, run this once in `frontend/` (Node 22):

```bash
npm ci && npm run build:wheel
```

Released packages will include the built app already.

</details>

---

## Four steps from script to Reel

| | Step | What you do |
|:-:|---|---|
| **1** | **Script** | Write, paste or drop a `.txt`/`.md`, or click **Try expressive demo**. Insert caption-clean `[mood]`, `[reaction]`, and `[pause]` cues straight from the toolbar while tracking live spoken word count, cue count, and estimated length. Pick a target length (15 s to 10 min, or type `6m`) with natural pause-first fitting. |
| **2** | **Voice** | Ready-made voices (including Expressive `MultilingualNeural` options) or your own cloned voice. Open Voice Studio to switch between Qwen, Chatterbox, and Chatterbox Turbo, toggle Expressive pacing &amp; emotion cues, pick an emotion reference blend, and compare two takes side by side. |
| **3** | **Captions** | Choose where you'll post it (Reels, YouTube, square, 4:5) and a caption style. Optionally change the font, colours, position and background (colour, picture, video loop or see-through). |
| **4** | **Make video** | Check your choices and make it. You get MP4, or WebM / ProRes with transparency, plus the voiceover (MP3, WAV), subtitles (SRT, WebVTT, styled ASS), per-word timings (JSON) and a project file. Restyling later reuses the voiceover, so it's instant. |

> **What you see is what you export.** The caption preview uses the same renderer as the final video.

---

<a id="caption-styles"></a>
## Caption styles

Twelve presets designed for short video. Pick one with `--style <id>`, or list them with `narrareel styles`.

<table>
  <tr>
    <td align="center"><img src="docs/assets/captions/bold-pop.png" alt="bold-pop caption style" width="360"><br><code>bold-pop</code><br><sub>Large black type, yellow highlight</sub></td>
    <td align="center"><img src="docs/assets/captions/highlighter.png" alt="highlighter caption style" width="360"><br><code>highlighter</code><br><sub>Marker-pen box sweeping behind the active word</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/assets/captions/karaoke.png" alt="karaoke caption style" width="360"><br><code>karaoke</code><br><sub>Green karaoke word highlight</sub></td>
    <td align="center"><img src="docs/assets/captions/neon.png" alt="neon caption style" width="360"><br><code>neon</code><br><sub>Pale text, yellow word highlight</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/assets/captions/one-word.png" alt="one-word caption style" width="360"><br><code>one-word</code><br><sub>One huge word at a time</sub></td>
    <td align="center"><img src="docs/assets/captions/keyword-emphasis.png" alt="keyword-emphasis caption style" width="360"><br><code>keyword-emphasis</code><br><sub>Key words emphasised in yellow</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/assets/captions/boxed.png" alt="boxed caption style" width="360"><br><code>boxed</code><br><sub>White text, word highlight</sub></td>
    <td align="center"><img src="docs/assets/captions/typewriter.png" alt="typewriter caption style" width="360"><br><code>typewriter</code><br><sub>Ink on paper, red ribbon highlight</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/assets/captions/minimal.png" alt="minimal caption style" width="360"><br><code>minimal</code><br><sub>Small white text, no highlight</sub></td>
    <td align="center"><img src="docs/assets/captions/subtitle-classic.png" alt="subtitle-classic caption style" width="360"><br><code>subtitle-classic</code><br><sub>Classic centred subtitles</sub></td>
  </tr>
  <tr>
    <td align="center"><img src="docs/assets/captions/comic.png" alt="Comic captions with a yellow active word and thick black outline" width="360"><br><code>comic</code><br><sub>Bangers lettering, a yellow highlight and a quick bounce</sub></td>
    <td align="center"><img src="docs/assets/captions/paper.png" alt="Paper captions with dark ink on a warm off-white strip" width="360"><br><code>paper</code><br><sub>Dark ink on a warm paper strip, no highlight or motion</sub></td>
  </tr>
</table>

Every preset is a plain JSON file you can tweak or copy. The [captions style guide](docs/captions.md) covers the
settings that work well for each one.

For Tamil use `--font noto-sans-tamil-bold`, for Hindi use `--font noto-sans-devanagari-bold`,
and for Russian try `--font montserrat-black`. The caption editor can suggest a matching font
when the selected preset lacks the letters you need.

---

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
narrareel clone me.wav --name "My voice" --i-have-consent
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
noncommercial under CC BY-NC 4.0. See [model licences](THIRD_PARTY_LICENSES.md#external-programs).

---

<a id="ai-agents-and-automation"></a>
<a id="mcp-server"></a>
## AI agents and automation

Agents can drive NarraReel in two ways — **no running web server or browser required**:

1. **Built-in MCP server (`narrareel mcp`)** — native stdio JSON-RPC 2.0 (protocol `2024-11-05`) inside the Rust binary.
2. **Fast native CLI (`narrareel ... --json`)** — sub-25 ms startup for inspection/planning commands, plus the Python CLI fallback (`python -m narrareel`).

Coding agents working on this repository should also read [AGENTS.md](AGENTS.md).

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

First, the speaker should enroll their own voice in **Voice → My own voice** and complete the consent step. Install the [cloning extra](docs/voice-cloning.md) in the Python environment pointed to by `NARRAREEL_PYTHON`. Prepare the model before unattended use. The first load can download several gigabytes. An agent must never assume consent, enroll another person or fall back to an online voice without permission.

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

**Privacy.** Keep media, transcripts, consent records and diagnostic output out of commits and remote prompts. The default Edge voice uses an online service. Choose a local engine explicitly for private text. If an agent is cloud-backed, review what its terminal and file tools may send to its provider.

**Integration status.** NarraReel 2.2.0 bundles the native Rust CLI, built-in stdio MCP server (`narrareel mcp`), and local Axum web app (with Python CLI/FastAPI fallback). There is no public `npx narrareel` installer or external skill registry package yet. Supported voice engines are Chatterbox, Chatterbox Turbo, optional Qwen3-TTS 0.6B Base, Edge (with `MultilingualNeural` voices), Kokoro and Ollama speech.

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

These are [app recommendations](docs/voice-cloning.md#qwen3-tts-06b-base). Listen to both takes to judge voice similarity. Qwen applies energy changes during audio processing only.

Agents can check the machine and select an approved English profile explicitly. Substitute the exact returned voice reference and use a fresh output directory. If Qwen is unavailable, report the setup issue before changing voices.

```sh
narrareel doctor --json
narrareel voices --engine qwen --json
narrareel speak script.txt --voice qwen:my-voice --energy 0 --timing auto --output ./temp/qwen-01 --json
```

Keep personal audio and transcripts private. Disclose synthetic narration. Qwen output does not carry Chatterbox's Perth watermark.

---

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

Speaking by beat or sentence lets NarraReel measure every gap it can stretch, apply per-beat expressive direction, and land on the exact second without making the voice sound rushed.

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

---

## How it compares

| | **NarraReel** | AI-video generators<br><sub>e.g. MoneyPrinterTurbo, ShortGPT</sub> | Voice studios<br><sub>e.g. VoiceStudio</sub> |
|---|:-:|:-:|:-:|
| You write the script | Yes, that's the point | No, written from a topic | n/a |
| Exact duration targeting | Yes | No | No |
| Your cloned voice + energy &amp; emotion control | Yes | Mostly stock voices | Yes |
| Word-synced animated captions | Yes, presets, fonts, preview | Basic subtitles | No |
| Built-in MCP server &amp; native Rust CLI | Yes | No | No |
| Stock footage / B-roll | Your own background only | Yes | No |
| Licence | MIT | MIT | AGPL-3.0 |

<sub>Based on each project's own description when we compared them; corrections are welcome.
Different tools for different jobs: if you want a video generated from a topic, those projects are further along
than we are.</sub>

---

## Responsible use

Clone only your own voice, or a voice you have explicit permission to use. NarraReel asks at enrollment and records
the confirmation. Chatterbox keeps its Perth watermark enabled. The Qwen integration does not add that watermark. Read
[docs/voice-cloning.md](docs/voice-cloning.md). Many platforms require labelling AI-generated content, so check
the current rules of the platform you post on.

---

<a id="roadmap"></a>
## Roadmap

**Working today**

- [x] Native Rust core, Clap CLI, and Axum/Tokio HTTP+SSE web server with persistent Python ML sidecar
- [x] Built-in stdio JSON-RPC MCP server (`narrareel mcp`, 6 tools) for AI agents
- [x] Script analysis, `narrareel direct` conversational planner, and exact-length narration
- [x] 22 conversational mood profiles, 9 verified Chatterbox Turbo reactions, `*word*` vocal focus, floor-matched room tone, and disentangled `--emotion-ref` dual-conditioning
- [x] Edge (online, including `MultilingualNeural`), Kokoro (offline) and Ollama speech voices
- [x] Word timing: native, estimated, or aligned with Whisper
- [x] 12 caption presets, 20 fonts, 4 video formats plus audio-only, transparent export
- [x] Voice Studio with reference playback, model comparison (Qwen, Chatterbox, Chatterbox Turbo), Expressive toggle and delivery settings
- [x] Safe `narrareel clean --dry-run` preview and Unicode/Cyrillic initial sentence splitting
- [x] Hindi and Tamil fonts, plus script-based language hints for English, Hindi, Tamil and Russian

**Next**

- [ ] Prebuilt Rust release binaries &amp; PyPI release
- [ ] Hosted demo Space
- [ ] More languages, including first-class Hinglish tooling
- [ ] Background music with automatic ducking

See the [original implementation plan](WHAT_TO_DO.md) for historical design notes.

---

## Contributing

Presets, fonts, formats and engines are plain files and small modules, so a new caption style can be **one JSON
file**. See [CONTRIBUTING.md](CONTRIBUTING.md) and [AGENTS.md](AGENTS.md) to get started, then pick one of the
[good first issues](https://github.com/SanTiwari07/NarraReel/labels/good%20first%20issue); each one lists the files
to change and how to test it.

<p align="center">
  <b>If NarraReel saved you an afternoon of editing, <a href="https://github.com/SanTiwari07/NarraReel/stargazers">star the repo</a> so other creators can find it.</b>
</p>

<p align="center">
  <a href="https://star-history.com/#SanTiwari07/NarraReel&Date">
    <img src="https://api.star-history.com/svg?repos=SanTiwari07/NarraReel&type=Date" alt="Star history chart" width="600">
  </a>
</p>

---

## Credits and licence

NarraReel is [MIT](LICENSE). It stands on Rust ([Axum](https://github.com/tokio-rs/axum), [Tokio](https://tokio.rs/), [Clap](https://github.com/clap-rs/clap)), [edge-tts](https://github.com/rany2/edge-tts),
[Kokoro](https://github.com/hexgrad/kokoro) via [kokoro-onnx](https://github.com/thewh1teagle/kokoro-onnx),
[Chatterbox](https://github.com/resemble-ai/chatterbox), [Qwen3-TTS](https://github.com/QwenLM/Qwen3-TTS),
[faster-whisper](https://github.com/SYSTRAN/faster-whisper), [ffmpeg](https://ffmpeg.org/) and libass, and the
[Google Fonts](https://fonts.google.com/) families we bundle. Every dependency, model and font with its licence is
in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md). NarraReel started life as "Text2Reel Generator".

<p align="center"><sub>Made for creators who'd rather write than edit.</sub></p>
