# Troubleshooting NarraReel

For a guided install, first run `python scripts/setup_narrareel.py verify` in the install folder.
Its Python environment is in `.narrareel/venv` and its data is in `.narrareel/data`.
Retry the [guided setup](assistant-setup.md) in that folder without `--folder` if interrupted.

Run these commands from the [NarraReel checkout](guide.md#quick-start). If you built the native Rust
binary, use `./rust/target/release/narrareel` (Windows: `.\rust\target\release\narrareel.exe`). Otherwise,
with your Python virtual environment active, use `python -m narrareel` (Windows launcher: `.\venv\Scripts\python.exe -m narrareel`).

```sh
narrareel doctor --fast        # instant Rust + FFmpeg/libass check
narrareel doctor               # full check including Python ML voice engines
```

Check the runtime, Python worker, and ffmpeg paths first. A `[FAIL]` row needs attention. An `[info]` row
for an optional voice engine only matters if you plan to use it.

## Rust binary or Python ML sidecar issues

> `Python ML worker failed` or `Could not locate a Python interpreter`

The native Rust binary runs analysis, direction, captions, DSP, and FFmpeg directly, and launches
`narrareel/engines/ml_worker.py` in your Python environment for TTS engines and Whisper alignment.

1. **Point Rust at your virtual environment** if it is not named `venv` or `.venv` in the checkout root:

   **PowerShell**

   ```powershell
   $env:NARRAREEL_PYTHON = "C:\path\to\NarraReel\venv\Scripts\python.exe"
   ```

   The native Windows launcher also uses this setting. When both `venv` and `.venv` exist,
   choose the interpreter with the voice engine you need. Without an override, `venv` takes priority.

   **macOS or Linux**

   ```sh
   export NARRAREEL_PYTHON=/path/to/NarraReel/.venv/bin/python
   ```

2. **Moved the `narrareel` binary outside the repository?** Set `NARRAREEL_ROOT` to the checkout folder containing `narrareel/presets` and `narrareel/assets`:

   ```sh
   export NARRAREEL_ROOT=/path/to/NarraReel
   ```

3. **Need to build or rebuild the Rust binary?** Run `.\start.ps1 -BuildRust` on Windows, or:

   ```sh
   cargo build --release --manifest-path rust/Cargo.toml
   ```

   To bypass Rust temporarily and use the Python server instead, run `.\start.ps1 -Python` or `python -m narrareel serve`.

## Captions fail or ffmpeg is missing

> `ffmpeg is not installed.`
>
> `[FAIL] libass (captions): missing - captions need an ffmpeg build with libass`

NarraReel either cannot find ffmpeg or found a build without the subtitle filters. Install a
[full build for your platform](../README.md#quick-start) or follow the [Linux instructions](install.md).
If you already have one, point NarraReel at the executable in the terminal where you start it.
Replace the example path with yours.

**PowerShell**

```powershell
$env:NARRAREEL_FFMPEG = "C:\ffmpeg\bin\ffmpeg.exe"
```

**macOS or Linux**

```sh
export NARRAREEL_FFMPEG=/opt/ffmpeg/bin/ffmpeg
```

Check that `libass (captions)` says `available` and render a frame without using a voice.

```sh
python -m narrareel doctor
python -m narrareel preview docs/assets/demo-script.txt -o check.png
```

Restart any running server from that same terminal to apply the change.

## The server won't start

> `The web server is not installed.`

You started the Python fallback server (`python -m narrareel serve` or `.\start.ps1 -Python`), and the active
Python environment lacks the server packages. Either build and use the native Rust server (`.\start.ps1 -BuildRust`
or `cargo build --release --manifest-path rust/Cargo.toml`), or install the Python server extra:

```sh
python -m pip install -e ".[server]"
python -m narrareel serve
```

## The port is busy

> `Port 8765 is already in use.`
>
> `error while attempting to bind on address` with `address already in use` or Windows error `10048`

Another process is listening on the same port. Check whether [NarraReel is already running](http://127.0.0.1:8765/).
If another app needs that port, choose a free one.

```sh
python -m narrareel serve --port 8766
```

With the Windows launcher, use `.\start.ps1 -Port 8766`. Open [the new address](http://127.0.0.1:8766/).

## The browser shows a JSON message

> `NarraReel API is running, but the web app is not built.`

The server couldn't find `narrareel/server/static/index.html` at startup. Stop it with **Ctrl+C**.
With Node.js 22 installed, run `.\start.ps1 -Rebuild` on Windows or use these commands on any platform.

```sh
cd frontend
npm ci
npm run build:wheel
cd ..
python -m narrareel serve
```

`npm run build` writes to `frontend/dist`. The `build:wheel` command also copies those files into the
Python package. Reload [the app](http://127.0.0.1:8765/) after the server restarts.

## Edge voices fail offline

> `Couldn't get speech from Microsoft's voice service`

Edge sends text to an online service. The `ready` line in `doctor` confirms the Python package is installed.
It doesn't check the service connection. Reconnect and retry, or set up Kokoro **while online** for offline
narration. The default model and voices need about 142 MB.

```sh
python -m pip install -e ".[offline]"
python -m narrareel prepare kokoro --yes
```

After setup, try the bundled sample offline. Estimated timing avoids a separate alignment model download.

```sh
python -m narrareel speak docs/assets/demo-script.txt --voice kokoro:af_heart --timing estimated
```

The command prints the folder containing `voice.wav`, `voice.mp3`, `words.json` and `captions.srt`.

## Ollama voices are missing

> `Could not reach the speech server at http://localhost:11434.`
>
> `Ollama could not find 'phonon'.`

The first message means NarraReel could not reach the server. Start Ollama or run `ollama serve`
in another terminal. The second means the server answered but lacks the selected model.
On an Apple silicon Mac with speech support, install the model on the server and check it.

```sh
ollama pull phonon
python -m narrareel prepare ollama
python -m narrareel voices --engine ollama
```

If Ollama reports that the MLX runtime is unavailable, use [Kokoro](#edge-voices-fail-offline)
or [configure another speech server](guide.md#local-speech-with-ollama). In the voice picker,
expand **Connect an Ollama speech server** and select **Check again** after starting the server
or installing a model. Restart NarraReel if you changed its environment variables.
