<p align="center">
  <img src="docs/assets/narrareel-logo-800.png" alt="NarraReel logo" width="96">
</p>

<h1 align="center">NarraReel 2.1.1</h1>

<h3 align="center">Your script. Your voice. Captions people watch to the end.</h3>

<p align="center">
  Turn a script you wrote into a finished Reel, Short or YouTube video, narrated in a free AI voice or <b>your own
  cloned voice</b>, cut to <b>the exact second</b>, with <b>word-by-word animated captions</b>.<br>
  Local editor, online or offline voices. No account or API key required.
</p>

<p align="center">
  <a href="https://github.com/SanTiwari07/NarraReel/stargazers"><img alt="GitHub stars" src="https://img.shields.io/github/stars/SanTiwari07/NarraReel?style=flat&color=faff69&labelColor=0a0a0a&logo=github"></a>
  <a href="https://github.com/SanTiwari07/NarraReel/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/SanTiwari07/NarraReel/actions/workflows/ci.yml/badge.svg"></a>
  <img alt="Licence: MIT" src="https://img.shields.io/badge/licence-MIT-faff69?labelColor=0a0a0a">
  <img alt="Python 3.10+" src="https://img.shields.io/badge/python-3.10%2B-faff69?labelColor=0a0a0a">
  <a href="CONTRIBUTING.md"><img alt="PRs welcome" src="https://img.shields.io/badge/PRs-welcome-faff69?labelColor=0a0a0a"></a>
  <a href="notebooks/NarraReel_Colab.ipynb"><img alt="Open in Colab" src="https://colab.research.google.com/assets/colab-badge.svg"></a>
</p>

<p align="center">
  <a href="#voice-studio">Voice Studio</a> ·
  <a href="#ai-agents-and-automation">AI agents</a> ·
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

<a id="voice-studio"></a>
## What's new in NarraReel 2.1.1

**Emotional narration without paid APIs.** NarraReel 2.1.1 upgrades both personal cloned voices and ready-made AI voices from flat single-sentence reads to expressive, natural delivery — 100% free and local-first:

- **Caption-clean inline voice cues:** Insert mood tags (`[curious]`, `[suspense]`, `[excited]`, `[warm]`, `[whisper]`), human reaction tags (`[chuckle]`, `[sigh]`, `[gasp]`, `[laugh]`), and exact timing beats (`[pause 0.5s]`) straight from the Script toolbar. Every cue steers voice delivery and is automatically stripped from captions, subtitles, and word counts.
- **Chatterbox Turbo in Voice Studio:** Compare **Qwen3-TTS 0.6B**, **Chatterbox**, and **Chatterbox Turbo** side by side on your own voice. Turbo speaks `[chuckle]`, `[sigh]`, `[gasp]` and `[laugh]` natively at ~2× real-time speed using ~2.6 GB VRAM, while standard Chatterbox routes per-beat emotion intensity across multi-sentence thought groups.
- **Expressive pacing & subtle room tone:** Enable **Expressive pacing & emotion cues** in Voice Studio for natural beat pauses, gentle per-beat mood EQ, and a soft `-56 dB` room-tone floor instead of abrupt digital silence cuts.
- **Expressive Edge `MultilingualNeural` voices:** Promoted `AvaMultilingual`, `AndrewMultilingual`, `EmmaMultilingual`, and `BrianMultilingual` in the AI Voice picker with local FFmpeg speed/mood pacing so WebSocket prosody never drops.
- **Safe cleanup preview & Russian initials:** Preview old jobs and stale cache entries with `narrareel clean --dry-run`, and keep Cyrillic initials (`А. С. Пушкин`, including guillemet quotes `«А. С. Пушкин»`) attached to surnames when splitting sentences.

### Voice Studio workflow

Open **Voice → My own voice** or choose a ready-made voice, then select **Open voice studio**.

1. Play your original recording if you selected a personal profile.
2. Pick **Qwen3-TTS 0.6B**, **Chatterbox**, or **Chatterbox Turbo**, toggle **Expressive pacing & emotion cues**, and generate a preview of your opening lines.
3. Change model, delivery preset, or expressive mode for a second take and play both side by side. Choose **Use settings** on the take you prefer.
4. Review your choices on the export screen. With a fixed target, final timing adjustment happens during export.

[Version 2.1.1 source](https://github.com/SanTiwari07/NarraReel/tree/release-2.1.1) · [Agent workflow](#ai-agents-and-automation) · [Voice setup](docs/voice-cloning.md)

## Screenshots

These images show the earlier interface. In 2.1.1, use the Script cue toolbar to add inline emotion tags and open Voice Studio to compare models and expressive takes.

<p align="center">
  <img src="docs/assets/screenshot-home.png" alt="NarraReel start screen" width="720">
</p>

<p align="center"><sub>The web app runs in your browser, on your computer.</sub></p>

<p align="center">
  <img src="docs/assets/presets.png" alt="Caption presets: bold-pop, highlighter, karaoke, neon, one-word, keyword-emphasis, boxed, typewriter, minimal, subtitle-classic" width="720">
</p>

<p align="center"><sub>Ten of the twelve caption presets, all rendered from the same word timings.</sub></p>

---

## Why NarraReel

Most faceless videos get skipped in the first two seconds. The voice sounds flat, the captions are a wall of
text, and the clip is 7 seconds too long for the format. NarraReel fixes those three things for **the script you
already wrote**. It does not generate your content for you.

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Expressive voices and delivery</h3>
      Choose your own recording or an expressive AI voice. Add caption-clean <code>[mood]</code>, <code>[chuckle]</code>, and <code>[pause]</code> cues, then compare Qwen, Chatterbox, and Chatterbox Turbo side by side in Voice Studio.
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
      <h3>Open and local</h3>
      NarraReel code is MIT licensed. Model and dependency terms vary. Edge sends text to an online service. For private scripts, prepare a local voice engine and its models first.
    </td>
  </tr>
</table>

---

<a id="quick-start"></a>
## Quick start

Install **Python 3.10+**, **Node.js 22** for building the web app, and **[FFmpeg](https://ffmpeg.org/)** with libass. Use Python 3.12 for the examples below.

```sh
git clone https://github.com/SanTiwari07/NarraReel.git
cd NarraReel
```

**Windows PowerShell** — the launcher creates the local environment and builds the web app on first use.

```powershell
.\start.ps1
```

After updating an existing checkout, stop the app and run `.\start.ps1 -Rebuild` once to refresh the web interface. Reuse your existing voice storage folder.

**macOS or Linux** — from the checkout, build the browser assets before starting the local server.

```sh
python3 -m venv .venv
source .venv/bin/activate
python -m pip install -e ".[server]"
(cd frontend && npm ci && npm run build:wheel)
python -m narrareel doctor
python -m narrareel serve --open
```

Open [the local app](http://127.0.0.1:8765/) if the browser doesn't appear. For CLI-only use, install the Python package in an activated environment with `python -m pip install -e .` and skip the frontend build. Optional voice engines and alignment require their own extras below.

Stuck at any step? The [troubleshooting guide](docs/troubleshooting.md) covers missing ffmpeg filters,
busy ports, offline voices and a missing web app. If you're still stuck,
[open an issue](https://github.com/SanTiwari07/NarraReel/issues/new/choose) and tell us where.

<details>
<summary><b>Installing ffmpeg</b></summary>

| OS | Command |
|---|---|
| Windows | `winget install Gyan.FFmpeg` |
| macOS | `brew install ffmpeg` |
| Debian / Ubuntu | `sudo apt install ffmpeg` |
| Fedora, Arch, openSUSE, Alpine, NixOS | see [docs/install.md](docs/install.md) |

</details>

<details>
<summary><b>Optional extras: offline voices, precise timing, voice cloning</b></summary>

| Extra | What it adds |
|---|---|
| `pip install -e ".[offline]"` | Offline voices (Kokoro), no internet needed |
| `ollama pull phonon` | [Local speech with Ollama](#local-speech-with-ollama) on a supported Mac, or connect another compatible speech server |
| `pip install -e ".[align]"` | Precise word timing for any voice (faster-whisper) |
| `pip install -e ".[clone]"` | Narrate in your own cloned voice (Chatterbox), [details](docs/voice-cloning.md) |
| `python -m narrareel.engines.qwen_setup` | Install Qwen3-TTS 0.6B Base in a separate environment for English narration on NVIDIA GPUs. Requires Python 3.12 on Windows or Linux. |

</details>

<details>
<summary><b>Docker</b></summary>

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
| **2** | **Voice** | Ready-made voices (including Expressive `MultilingualNeural` options) or your own cloned voice. Open Voice Studio to switch between Qwen, Chatterbox, and Chatterbox Turbo, toggle Expressive pacing & emotion cues, and compare two takes side by side. |
| **3** | **Captions** | Choose where you'll post it (Reels, YouTube, square, 4:5) and a caption style. Optionally change the font, colours, position and background (colour, picture, video loop or see-through). |
| **4** | **Make video** | Check your choices and make it. You get MP4, or WebM / ProRes with transparency, plus the voiceover (MP3, WAV), subtitles (SRT, styled ASS), per-word timings (JSON) and a project file. Restyling later reuses the voiceover, so it's instant. |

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

Run these commands in the environment where you installed NarraReel.

```bash
narrareel analyze script.txt --target 6m                # how long is it, and how do I fit 6:00?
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
narrareel make script.txt --voice chatterbox:my-voice --voice-style turbo --expressive -o reel.mp4
narrareel speak script.txt --voice edge:en-US-AvaMultilingualNeural --expressive -o out/
narrareel styles                                        # also: fonts, formats
narrareel clean --dry-run --keep 3 --days 7               # preview cleanup candidates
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

Set these environment variables before starting NarraReel. On Python 3.11+ you can also put the
matching keys in `~/.narrareel/config.toml`. Environment variables take precedence.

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

## AI agents and automation

An agent with permission to run local commands can use the Python CLI from Codex, Claude Code, Antigravity or another terminal. A browser and a running web server are optional. Run commands from the checkout using the same Python environment, OS account and storage folder as the app. On Windows you can replace `python` below with `.\venv\Scripts\python.exe`.

### Give your agent a task

> Use my approved local NarraReel profile to narrate script.txt in about 45 seconds. Keep the delivery conversational. Check the timing plan first. Use a fresh output directory. Return the WAV and word-timing paths, actual duration and any timing warning. If the profile is missing or ambiguous, stop and ask me. Keep the recording, generated audio and script local.

### Discover, plan and generate

First, the speaker should enroll their own voice in **Voice → My own voice** and complete the consent step. Install the [cloning extra](docs/voice-cloning.md) in the environment that will run the command. Prepare the model before unattended use. The first load can download several gigabytes. An agent must never assume consent, enroll another person or fall back to an online voice without permission.

```sh
python -m narrareel doctor --json
python -m narrareel voices --engine chatterbox --json
```

Use the exact approved `ref` from the second command. Replace the example `chatterbox:my-voice` below. Use a UTF-8 script file and choose a new private folder for each run.

```sh
python -m narrareel analyze script.txt --voice chatterbox:my-voice --target 45s --json
python -m narrareel speak script.txt --voice chatterbox:my-voice --energy 0 --target 45s --timing auto --output ./temp/take-01 --json
```

Review the plan before synthesis. For natural pacing without a duration target, replace `--target 45s` with `--speed 1` on the **speak** command. Combining both flags is invalid. The UI's Low preset sends `--energy 0`, Neutral uses roughly `0.333333`, Normal uses `0.5` and Hype uses `0.85`. Engines respond differently to these values.

### Check the result

- Check the process exit code first. On failure, read stderr, address the reported issue and avoid blindly submitting the same job again.
- Read `duration`, `target_met`, `note` and `folder` from the synthesis result. A requested duration can be missed. Report the actual duration and any warning.
- Confirm the expected files exist and are nonempty. The JSON summary's `words` field is a count. The individual entries are in `words.json`.

| Output | How an agent can use it |
|---|---|
| `voice.wav` | Master narration for a video timeline or editor |
| `words.json` | Word text, start and end in seconds, and timing source (`native`, `aligned` or `estimated`) |
| `captions.srt` | Importable subtitles |
| `voice.mp3` | Compact listening copy |

For a captioned vertical video, run `python -m narrareel make script.txt --voice chatterbox:my-voice --energy 0 --target 45s --format reels --style boxed -o ./temp/reel-01.mp4 --json`. To reuse the exact narration in another editor, import the WAV and timing files instead of synthesizing again.

**Privacy.** Keep media, transcripts, consent records and diagnostic output out of commits and remote prompts. The default Edge voice uses an online service. Choose a local engine explicitly for private text. If an agent is cloud-backed, review what its terminal and file tools may send to its provider.

**Integration status.** This release supports CLI automation and the local web app. There is no bundled MCP server, registered Agent Skill or public `npx narrareel` installer. NarraReel 2.1.1 includes Chatterbox, Chatterbox Turbo, optional Qwen3-TTS 0.6B Base, Edge (with `MultilingualNeural` voices), Kokoro and Ollama speech.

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
python -m narrareel doctor --json
python -m narrareel voices --engine qwen --json
python -m narrareel speak script.txt --voice qwen:my-voice --energy 0 --timing auto --output ./temp/qwen-01 --json
```

Keep personal audio and transcripts private. Disclose synthetic narration. Qwen output does not carry Chatterbox's Perth watermark.

---

<a id="how-it-works"></a>
## How it works

```mermaid
flowchart LR
    A["Script + voice cues"] --> B["Analyse<br/>words, cues, length, language"]
    B --> C["Speak by beat or sentence<br/>Edge · Kokoro · Ollama · Qwen · Chatterbox / Turbo"]
    C --> D["Fit to target length<br/>pauses first, then speed"]
    D --> E["Word timings<br/>native, estimated or Whisper-aligned"]
    E --> F["Styled ASS captions"]
    F --> G["ffmpeg + libass"]
    G --> H["MP4 · WebM · ProRes<br/>+ MP3 · SRT · JSON"]
```

Speaking one sentence at a time lets NarraReel measure every gap it can stretch, which is how it lands on the exact
second without making the voice sound sped up.

<details>
<summary><b>Tech stack</b></summary>

| Part | Built with |
|---|---|
| Core, CLI | Python 3.10+, [Typer](https://typer.tiangolo.com/), Pydantic, Pillow |
| Web app | [FastAPI](https://fastapi.tiangolo.com/) + Uvicorn server, React 19 + TypeScript UI built with Vite |
| Voices | [edge-tts](https://github.com/rany2/edge-tts) (online), [kokoro-onnx](https://github.com/thewh1teagle/kokoro-onnx) (offline), [Ollama](#local-speech-with-ollama) (speech server), [Chatterbox](https://github.com/resemble-ai/chatterbox) and [Qwen3-TTS](https://github.com/QwenLM/Qwen3-TTS) (local cloning) |
| Word timing | Voice engine timings, or [faster-whisper](https://github.com/SYSTRAN/faster-whisper) alignment |
| Captions and video | ASS subtitles rendered by [ffmpeg](https://ffmpeg.org/) with libass |
| Quality | pytest, Vitest, ruff, GitHub Actions CI on Linux and Windows |

</details>

---

## How it compares

| | **NarraReel** | AI-video generators<br><sub>e.g. MoneyPrinterTurbo, ShortGPT</sub> | Voice studios<br><sub>e.g. VoiceStudio</sub> |
|---|:-:|:-:|:-:|
| You write the script | Yes, that's the point | No, written from a topic | n/a |
| Exact duration targeting | Yes | No | No |
| Your cloned voice + energy control | Yes | Mostly stock voices | Yes |
| Word-synced animated captions | Yes, presets, fonts, preview | Basic subtitles | No |
| Stock footage / B-roll | Your own background only | Yes | No |
| Licence | MIT | MIT | AGPL-3.0 |

<sub>Based on each project's own description when we compared them (October 2026); corrections are welcome.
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

- [x] Script analysis and exact-length narration
- [x] Edge (online), Kokoro (offline) and Ollama speech voices
- [x] Word timing: native, estimated, or aligned with Whisper
- [x] 12 caption presets, 20 fonts, 4 video formats plus audio-only, transparent export
- [x] Voice Studio with reference playback, model comparison (Qwen, Chatterbox, Chatterbox Turbo), Expressive toggle and delivery settings
- [x] Caption-clean inline emotion, reaction (`[chuckle]`, `[sigh]`, `[gasp]`, `[laugh]`), and `[pause]` cues with room-tone assembly
- [x] Safe `narrareel clean --dry-run` preview and Unicode/Cyrillic initial sentence splitting
- [x] Local web app and CLI with JSON output for automation
- [x] Voice-cloning flow and engine (verified with a stand-in model in tests; [try it with your own recording](docs/voice-cloning.md) and tell us how it sounds)
- [x] Hindi and Tamil fonts, plus script-based language hints for English, Hindi, Tamil and Russian

**Next**

- [ ] PyPI release
- [ ] Hosted demo Space
- [ ] More languages, including first-class Hinglish tooling
- [ ] Background music with automatic ducking

See the [original implementation plan](WHAT_TO_DO.md) for historical design notes.

---

## Contributing

Presets, fonts, formats and engines are plain files and small classes, so a new caption style can be **one JSON
file**. See [CONTRIBUTING.md](CONTRIBUTING.md) to get started, then pick one of the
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

NarraReel is [MIT](LICENSE). It stands on [edge-tts](https://github.com/rany2/edge-tts),
[Kokoro](https://github.com/hexgrad/kokoro) via [kokoro-onnx](https://github.com/thewh1teagle/kokoro-onnx),
[Chatterbox](https://github.com/resemble-ai/chatterbox), [Qwen3-TTS](https://github.com/QwenLM/Qwen3-TTS),
[faster-whisper](https://github.com/SYSTRAN/faster-whisper), [ffmpeg](https://ffmpeg.org/) and libass, and the
[Google Fonts](https://fonts.google.com/) families we bundle. Every dependency, model and font with its licence is
in [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md). NarraReel started life as "Text2Reel Generator".

<p align="center"><sub>Made for creators who'd rather write than edit.</sub></p>
