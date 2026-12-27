# Cloning your voice

NarraReel can narrate in **your own voice** with an energy control (calm to hype), using
[Chatterbox](https://github.com/resemble-ai/chatterbox) (MIT code, MIT weights). It is *zero-shot*: there is
no training. A voice is a cleaned 10-30 second recording plus a few settings, so it takes seconds to create
and is a tiny file you can export and share between your own computers.

> **Native Rust runtime note:** When running the compiled Rust `narrareel` binary, GPU inference (`Chatterbox`, `Chatterbox Turbo`, `Qwen3-TTS`) runs inside a persistent Python ML sidecar (`narrareel/engines/ml_worker.py`) pointed to by `NARRAREEL_PYTHON` (or `./venv` / `./.venv`), keeping weights warm across takes while script direction, room-tone DSP, word emphasis, captions, and HTTP streaming run natively in Rust. Resemble AI's Perth watermark stays enabled identically in both runtimes.

## Qwen3-TTS 0.6B Base

The current source checkout also supports English personal voices with [Qwen Base](https://huggingface.co/Qwen/Qwen3-TTS-12Hz-0.6B-Base). On Windows or Linux with Python 3.12 and a compatible NVIDIA driver, run this once from the NarraReel environment.

```sh
python -m narrareel.engines.qwen_setup
```

Setup uses a separate Python environment under the NarraReel home directory. Allow 10 GiB free for the runtime and another 3 GiB on the model drive. Setup downloads dependencies and about 2.52 GB of model files. To restore weights alone, run `python -m narrareel prepare qwen`. The worker verifies the pinned SHA-256 hashes before loading and runs inference offline.

Reload the app, choose **My own voice**, then select **Qwen3-TTS 0.6B** in the studio. Check the reference transcript against your actual recording and save corrections. A blank transcript uses speaker embedding only. Compare the same line with both engines before export. Qwen uses the energy setting for audio processing only. For non-English profiles use Chatterbox. Disclose AI narration even when using Qwen, which has no Perth watermark here.

The recommendation favors an English profile on a BF16 NVIDIA GPU with roughly 8 GB VRAM and 16 GB RAM. Before loading, it looks for 4 GiB free GPU memory and 3 GiB available RAM. A smaller machine around 6 GB VRAM and 12 GB RAM can try a short preview if eligible. These are app heuristics. The tested machine was an RTX 5060 Laptop with 8 GB VRAM and 16 GB RAM. Refresh hardware after closing memory-heavy apps. Switching engines releases the previous personal model, so the first preview can take longer.

## Quick start with Chatterbox

```bash
pip install "narrareel[clone]"      # the cloning engine (large: PyTorch + the model)
narrareel serve --open              # Voice step -> "My voice" tab: record, check, save
```

Or from the terminal:

```bash
narrareel clone my-recording.wav --name "My voice" --i-have-consent
narrareel make script.txt --voice chatterbox:my-voice --energy 0.8 --target 60s -o reel.mp4
```

You can record and save voices **without** the cloning engine installed. Only speaking with them needs it.

## How to record a good reference

- Read the guided paragraph on screen **the way you want your videos to sound**. The clone copies how you speak
  (pace, energy, warmth), not just how you sound. For an energetic channel, record energetically.
- 15-30 seconds in a quiet room. Speak continuously and keep the microphone at a steady distance.
- NarraReel checks the recording instantly: length, clipping, loudness, background noise and how much of it is
  speech. Items marked *Fix* must be fixed; *Check* items are warnings.
- Longer recordings are trimmed to the cleanest 30 seconds. Browser recordings are captured raw (no noise
  suppression or auto-gain), because the clone would copy those effects.

## Chatterbox models and hardware

| Your computer | What happens |
|---|---|
| NVIDIA GPU (CUDA) | Original Chatterbox (500M): best quality, fast. |
| Apple Silicon | Original model on MPS (not verified by the maintainers; please report results). |
| CPU only | Chatterbox Turbo (350M): works, but has **no energy control** (see below). Or use the free Colab notebook. |
| Non-English reference | Multilingual model, chosen automatically from the voice's language. |

Override with `NARRAREEL_CLONE_MODEL=original|turbo|multilingual` and `NARRAREEL_DEVICE=cpu|cuda|mps`.

The first run downloads the weights from Hugging Face: about 3 GB for the original model and 4 GB for Turbo.
On first launch the app asks where NarraReel should keep its files (models, voices, cache and the videos it makes), so
none of it has to go on a full system drive; changing the folder later moves what is already there. Outside the app,
set `NARRAREEL_MODEL_DIR` to a folder such as `D:\NarraReel` (the Chatterbox weights go in its `huggingface`
subfolder).

**Upgrading from a development build with a separate model folder?** The selected folder now
also holds voices, jobs, uploads, fonts, presets and cache. Before moving data, back up both
folders and choose a dedicated, empty destination outside the existing data directories.
If a saved voice is missing, check `~/.narrareel/voices` (or `NARRAREEL_HOME/voices`).
With the app closed, copy any missing profile folders into `voices` under the data folder
shown by `narrareel doctor`. Keep the backups until you have verified the profiles in the app.

Speed is applied by time-stretching
(the model has no speed control). Energy maps to the model's `exaggeration` and `cfg_weight` on the original and
multilingual models; the Turbo model has no such control, so there energy only changes the audio processing.

Measured on 2026-10-10 on a CPU-only Windows laptop (Python 3.13, `chatterbox-tts` 0.1.7), same sentence and voice,
energy 0.0 versus 1.0:

| Model | Average pitch | Pitch range | Length |
|---|---|---|---|
| Original (`NARRAREEL_CLONE_MODEL=original`) | 148 Hz to 168 Hz | 145 Hz to 158 Hz | 6.1 s to 5.4 s |
| Turbo (the CPU default) | 147 Hz to 148 Hz | 137 Hz to 136 Hz | no change |

So on a CPU, set `NARRAREEL_CLONE_MODEL=original` if you want the Energy slider to change the delivery. It takes about
a minute for a short sentence on CPU; a GPU or the Colab notebook is much faster.

Install notes (checked on 2026-10-10): `chatterbox-tts` 0.1.7 resolves on Python 3.13 and pins `torch==2.6.0`.
Its pins can clash with other packages, so install the `clone` extra in its own virtual environment if you hit
conflicts. The `clone` extra pins `setuptools<81`: Chatterbox's watermarking package imports `pkg_resources`, which
newer setuptools no longer ships, and without it the model fails to load. Another install can still upgrade setuptools
later, so NarraReel also supplies the one function the watermarker needs when `pkg_resources` is missing; the
watermark stays on either way. On Windows the PyPI `torch` wheel is CPU-only; for a GPU follow the PyTorch install selector first.

## Free GPU: Google Colab

Open [`notebooks/NarraReel_Colab.ipynb`](../notebooks/NarraReel_Colab.ipynb) in Colab, choose a GPU runtime,
upload your recording and script, and download the finished video. The notebook uses plain cells, not a
tunnelled web UI.

## Responsible use

- **Only clone a voice you own or have explicit permission to use.** NarraReel asks you to confirm this every
  time, and stores the confirmation (text and time) in the voice's `profile.json`.
- Imported voices must carry that recorded confirmation.
- Chatterbox embeds Resemble AI's **Perth watermark**, an inaudible marker that lets tools detect AI-generated
  speech. NarraReel never disables it.
- There is deliberately no way to clone from a link to someone else's video.
- Many platforms ask you to label AI-generated or synthetic content. Rules change, so check the current policy
  of each platform you publish on before you post.

## Verifying the real model on your machine

The unit tests drive the engine with a stand-in model, so the real weights are not part of CI. To check yours:

```bash
pip install "narrareel[clone]"
narrareel clone my-recording.wav --name "My voice" --i-have-consent
narrareel speak script.txt --voice chatterbox:my-voice --energy 0.9 -o out/
```

Listen to `out/voice.mp3`, then repeat with `--energy 0.2` and compare.

## Expressive delivery, emotion tags and Chatterbox Turbo

NarraReel supports caption-clean inline voice cues that guide pacing and emotion without ever appearing in subtitles or word counts:

| Cue type | Supported tags | How NarraReel uses them |
|---|---|---|
| **Mood** | `[curious]`, `[suspense]`, `[excited]`, `[warm]`, `[whisper]`, `[calm]`, `[dramatic]`, `[sad]`, `[neutral]`, plus conversational archetypes `[reassurance]`, `[discovery]`, `[joy]`, `[nostalgia]`, `[amusement]`, `[relief]`, `[frustration]`, `[pride]`, `[wonder]`, `[apology]`, `[tender]`, `[urgent]`, `[dry]` | Steers per-beat model sampling (`exaggeration`, `cfg_weight`, `temperature`, `top_p`), macro dynamic loudness contrast, spectral warmth EQ, subtle tempo shifts, and emotional turn pauses |
| **Reaction** | `[chuckle]`, `[laugh]`, `[sigh]`, `[gasp]`, `[cough]`, `[clear throat]`, `[groan]`, `[sniff]`, `[shush]` | Spoken natively by **Chatterbox Turbo** in your cloned voice; stripped cleanly from captions and non-Turbo engines |
| **Emphasis** | `*word*` | Highlighted in captions AND lifted gently in vocal focus when Expressive mode is active |
| **Timing** | `[pause]` or `[pause 0.5s]` (0.15s–3.0s) | Inserts an exact dramatic beat filled with floor-matched ambient room tone when Expressive mode is active |

In the Script step, click any tag in the cue bar to insert it at the cursor. In **Voice Studio**, toggle **Expressive pacing & emotion cues** (for thought-group phrasing, per-beat emotion routing, emotional turn pauses, `*word*` vocal focus, and floor-matched room tone instead of dead digital silence) and switch between **Chatterbox** (per-beat intensity) and **Chatterbox Turbo** (fast generation at ~2× real-time speed with native reaction tags).

### Disentangled expression references (voice identity preserved)

When an emotion reference library (such as `Emotion-References/manifest.json`) is present, Chatterbox and Chatterbox Turbo support **disentangled dual-conditioning** (`--emotion-ref` and `--emotion-strength`):

- Your authorized recording supplies **100%** of the `S3Gen` acoustic decoder timbre and **100%** of the `VoiceEncoder` speaker embedding.
- Only the tail fraction (`--emotion-strength`, default `0.50`, recommended `0.45–0.55`) of the `T3` prosody conditioning tokens comes from the emotion reference's most dynamic window.

```bash
narrareel direct script.txt
narrareel speak script.txt --voice chatterbox:my-voice --voice-style turbo --expressive --emotion-ref relief --emotion-strength 0.50 -o out/
narrareel speak script.txt --voice chatterbox:my-voice --voice-style turbo --expressive --emotion-ref auto -o out/
```

### Local Chatterbox Turbo weight lookup

Chatterbox Turbo automatically reuses cached weights if present before attempting a download, checking in order:

1. `NARRAREEL_TURBO_DIR` (if set)
2. `<models_dir>/chatterbox-turbo`
3. Your local Hugging Face cache (`ResembleAI/chatterbox-turbo`)
