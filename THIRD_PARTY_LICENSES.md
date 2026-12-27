# Third-party licences

NarraReel's own code is MIT (see `LICENSE`). This file lists everything else it depends on or
downloads. Rules are in `WHAT_TO_DO.md` section 6.2. Versions were checked on 2026-12-27.

## Rust native runtime (`rust/Cargo.toml`)

Verified via `cargo metadata` in CI: all 147 resolved crates (direct and transitive) use permissive licences
(MIT, Apache-2.0, BSD, ISC, Unicode-3.0, Zlib, CC0, BSL-1.0, or Unlicense). Direct workspace dependencies:

| Crate | Version | Licence | Use |
|---|---|---|---|
| axum | 0.8.x | MIT | Native HTTP/SSE web server & multipart uploads |
| chrono | 0.4.x | MIT OR Apache-2.0 | ISO-8601 timestamps & job retention |
| clap | 4.6.x | MIT OR Apache-2.0 | Command-line parser |
| hound | 3.5.x | Apache-2.0 | PCM WAV reading and writing |
| once_cell | 1.21.x | MIT OR Apache-2.0 | Lazy compiled regular expressions |
| regex | 1.13.x | MIT OR Apache-2.0 | Script cue & sentence splitting |
| serde / serde_json | 1.0.x | MIT OR Apache-2.0 | JSON & API serialization |
| sha2 | 0.10.x | MIT OR Apache-2.0 | Sentence cache keys and token digests |
| subtle | 2.6.x | BSD-3-Clause | Constant-time comparison of token digests |
| thiserror | 2.0.x | MIT OR Apache-2.0 | Structured error types |
| tokio / tokio-stream | 1.x / 0.1.x | MIT | Async runtime & SSE job streams |
| toml | 0.8.x | MIT OR Apache-2.0 | Reading `~/.narrareel/config.toml` |
| tower / tower-http | 0.5.x / 0.6.x | MIT | CORS middleware & HTTP `Range` static/media serving |
| ttf-parser | 0.25.x | MIT OR Apache-2.0 | Font metadata & glyph coverage inspection |
| unicode-normalization | 0.1.x | (MIT OR Apache-2.0) AND Unicode-3.0 | Combining mark detection for Indic/Unicode captions |
| uuid | 1.x | Apache-2.0 OR MIT | Job and upload identifiers |

Dev-only Rust test crates: `tempfile` (MIT OR Apache-2.0), `http-body-util` (MIT).

## Python ML sidecar & core install (`pip install narrareel`)

Verified by `scripts/check_licenses.py` in CI: every core package must be MIT, BSD, Apache-2.0, ISC,
PSF, MPL-2.0, HPND/MIT-CMU or LGPL. The native Rust binary calls `narrareel/engines/ml_worker.py` in this
environment for TTS synthesis, alignment, and recording checks.

| Component | Version | Licence | Use |
|---|---|---|---|
| edge-tts | 7.2.x | LGPL-3.0 | Online Microsoft Edge voices (unmodified library, installed from PyPI) |
| numpy | 2.x | BSD-3-Clause | Audio assembly & DSP |
| fonttools | 4.x | MIT | Reading font names and glyph coverage (Python fallback) |
| Pillow | 11-12 | MIT-CMU (HPND) | Font preview PNGs, text measuring |
| pydantic | 2.x | MIT | Shared data models (Python fallback & OpenAPI export) |
| Typer (+ Rich, Click) | 0.2x | MIT / BSD | Python fallback command line |
| aiohttp and friends | - | Apache-2.0 / MIT / PSF | Dependencies of edge-tts |

## Optional Python extras

| Extra | Component | Licence | Plain-English note |
|---|---|---|---|
| `[offline]` | kokoro-onnx 0.6.x | MIT | Runs the Kokoro model with ONNX Runtime |
| `[offline]` | onnxruntime | MIT | Model runtime |
| `[offline]` | **phonemizer / phonemizer-fork** | **GPL-3.0+** | Text to phonemes. Installed from PyPI by the user, never copied into this repo |
| `[offline]` | **espeak-ng** (via espeakng-loader) | **GPL-3.0** | Phoneme engine used by phonemizer |
| `[align]` | faster-whisper | MIT | Precise word timing (forced alignment) |
| `[align]` | CTranslate2, tokenizers, PyAV | MIT / Apache-2.0 / BSD | Dependencies of faster-whisper |
| `[clone]` | chatterbox-tts | MIT | Voice cloning with energy & emotion-reference control (Original, Multilingual, Turbo) |
| `[clone]` | PyTorch, torchaudio | BSD-3-Clause | ML runtime |
| `[server]` | FastAPI, Starlette | MIT / BSD-3-Clause | Python fallback web API (`start.ps1 -Python` & OpenAPI export) |
| `[server]` | uvicorn, sse-starlette, python-multipart | BSD-3-Clause / BSD-3-Clause / Apache-2.0 | Python fallback web server pieces |
| `[dev]` | HTTPX / [HTTPX2](https://pypi.org/project/httpx2/) | BSD-3-Clause | HTTP client for API tests, selected by Python version |

**Why GPL inside an optional extra is fine:** GPL is an open-source licence. The concern is
distributing a *combined* work. NarraReel never copies GPL code into its repository; users who
choose `pip install "narrareel[offline]"` install those packages themselves. The core install
stays free of GPL components. If you ship a Docker image that includes `[offline]`, include the
GPL licence texts and a pointer to the espeak-ng and phonemizer sources.

## Models (downloaded on first use, never committed)

| Model | Licence | Source |
|---|---|---|
| Kokoro-82M weights (ONNX export) | Apache-2.0 | https://huggingface.co/hexgrad/Kokoro-82M , ONNX files from https://github.com/thewh1teagle/kokoro-onnx/releases |
| Whisper `base` (via faster-whisper, CTranslate2 conversion) | MIT | https://huggingface.co/Systran/faster-whisper-base |
| Qwen3-TTS optional runtime | Apache-2.0 | https://github.com/QwenLM/Qwen3-TTS |
| Qwen3-TTS 12Hz 0.6B Base weights (separate download) | Apache-2.0 | https://huggingface.co/Qwen/Qwen3-TTS-12Hz-0.6B-Base/tree/5d83992436eae1d760afd27aff78a71d676296fc |
| Chatterbox weights (Original & Multilingual) | MIT | https://huggingface.co/ResembleAI/chatterbox |
| Chatterbox Turbo weights | MIT | https://huggingface.co/ResembleAI/chatterbox-turbo |

Chatterbox and Chatterbox Turbo output carries Resemble AI's Perth watermark. NarraReel keeps it enabled.

## External programs

| Program | Licence | Use |
|---|---|---|
| ffmpeg (with libass) | LGPL-2.1+ or GPL-2+ depending on the build | Called as a separate program: decoding, effects, rendering |
| [Ollama](https://github.com/ollama/ollama/blob/main/LICENSE) | MIT | Optional speech server managed by the user |

The speech engine calls a user-configured server. NarraReel does not distribute or download
[Phonon weights](https://ollama.com/library/phonon). The default English 31M checkpoint uses
[Apache-2.0](https://ollama.com/library/phonon%3Alatest/blobs/58d1e17ffe51).
The 40M checkpoints, including [40M English](https://ollama.com/library/phonon%3A40m-en/blobs/3d9ebb953cb1),
use CC BY-NC 4.0 and are restricted to noncommercial use. Check the licence of any other model you serve.

## Fonts (Phase 2)

Only OFL-1.1 or Apache-2.0 fonts are bundled, each next to its licence file under
`narrareel/assets/fonts/`. See `narrareel/assets/fonts/manifest.json` for the full list.

| Family | Licence | Source |
|---|---|---|
| Montserrat | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Montserrat) |
| Anton | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Anton) |
| Bebas Neue | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Bebas+Neue) |
| Poppins | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Poppins) |
| Oswald | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Oswald) |
| Archivo Black | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Archivo+Black) |
| Bangers | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Bangers) |
| Luckiest Guy | Apache-2.0 | [Google Fonts](https://fonts.google.com/specimen/Luckiest+Guy) |
| Lilita One | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Lilita+One) |
| Permanent Marker | Apache-2.0 | [Google Fonts](https://fonts.google.com/specimen/Permanent+Marker) |
| Caveat Brush | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Caveat+Brush) |
| Inter | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Inter) |
| Rubik | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Rubik) |
| Kanit | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Kanit) |
| Roboto Condensed | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Roboto+Condensed) |
| Noto Sans Devanagari | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Noto+Sans+Devanagari) |
| Noto Sans Tamil | OFL-1.1 | [Google Fonts](https://fonts.google.com/specimen/Noto+Sans+Tamil) |

## Not used (and why)

F5-TTS weights (CC-BY-NC), XTTS-v2 (Coqui Public Model License), Fish Speech and Spark-TTS
weights (CC-BY-NC-SA) are non-commercial and excluded. VoiceStudio (AGPL-3.0) is never imported;
it may only be reached as a separate service.
