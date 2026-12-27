# Set up NarraReel for someone

Use this guide when a person shares the [NarraReel link](https://github.com/SanTiwari07/NarraReel) and asks for a download or installation. Aim for two short questions. The conversation can take 1–3 minutes. Download and compilation time depend on the computer and connection.

## 1. Check the computer first

Run commands **on the person’s computer**. A hosted notebook or chat sandbox reports the wrong hardware. If you only have chat access, explain that limitation and give the person the [manual steps](guide.md#quick-start).

Use Python 3.12 if available. If Python is missing, check system information and free space with local OS tools first. Include Python in the prerequisites below. In an existing source folder run `python scripts/setup_narrareel.py inspect`. Otherwise save [the standalone helper](https://raw.githubusercontent.com/SanTiwari07/NarraReel/main/scripts/setup_narrareel.py) to a fresh temporary folder, inspect it and run it there. Use the current **main** branch. The earlier 2.2.0 release archive predates this helper.

**Windows PowerShell**

```powershell
$setup = Join-Path ([IO.Path]::GetTempPath()) ("narrareel-" + [guid]::NewGuid() + ".py")
Invoke-WebRequest -UseBasicParsing https://raw.githubusercontent.com/SanTiwari07/NarraReel/main/scripts/setup_narrareel.py -OutFile $setup
python $setup inspect
```

**macOS or Linux**

```sh
setup="$(mktemp -d)/setup_narrareel.py"
curl -fsSL https://raw.githubusercontent.com/SanTiwari07/NarraReel/main/scripts/setup_narrareel.py -o "$setup"
python3 "$setup" inspect
```

The check reads the OS, architecture, CPU threads, RAM, detected NVIDIA GPU or Apple silicon, free space and installed tools. It installs nothing. Keep hardware details local. Unknown GPU information means detection was inconclusive.

## 2. Ask what they want

> What would you like to make? I can set up a video or voiceover with an offline narrator, your own voice, or an online voice.

Skip anything they already told you. For their own voice, include language in this question. Explain one recommendation from `recommended` in plain language. If they are unsure, start with an offline narrator. Include download size and mention slow CPU cloning before committing to a large download.

| Goal | Install choice | What to tell them |
| --- | --- | --- |
| Video or voiceover, including private scripts | `kokoro` | Runs on the CPU, about 142 MB of voice files plus dependencies. |
| Online voices, explicitly chosen | `edge` | No voice model download. Microsoft receives the text when generating audio. |
| Their own English voice | `qwen` when recommended, otherwise `chatterbox` | Qwen uses an isolated runtime on supported NVIDIA systems with Python 3.12. About 2.5 GB of weights plus runtime packages. |
| Their own voice in other supported languages | `multilingual` | Chatterbox multilingual. Several GB of downloads. CPU rendering can be slow. |

For English Chatterbox use `chatterbox`. The installer prepares the model without enrolling anyone. Have the speaker complete **My own voice** and the consent step in the app. Never send a recording or script to an online service without permission.

## 3. Ask where it should go

> I recommend Kokoro because it runs offline on your laptop. Where should I put NarraReel and its files? You can pick C:, D: or a folder.

Adapt that example to the recommendation and drives actually available. Show one suggested location with enough space. A drive letter means a new `NarraReel` folder on that drive. A full path is the exact destination. Prefer a short, writable path. Never replace a nonempty folder. If the person already has an installation, preserve its settings, projects and voice library.

Resolve any `missing` tools using the operating system’s normal installer. Follow its approval requirements. Use Python 3.12, Node.js 22.12+ with npm and [FFmpeg with libass, libx264 and ffprobe](install.md). Windows examples include `winget install Python.Python.3.12`, `winget install OpenJS.NodeJS.LTS` and `winget install Gyan.FFmpeg`. Recheck after refreshing PATH. Rust needs a working linker. Use `--runtime rust` if MCP was requested. If Cargo is absent, automatic mode uses the Python editor and reports that MCP is unavailable.

## 4. Install and check

Substitute the agreed folder and engine. Use **one** command for the relevant operating system.

```powershell
python $setup install --folder "D:\NarraReel" --engine kokoro
```

```sh
python3 "$setup" install --folder "$HOME/NarraReel" --engine kokoro
```

For an existing source checkout, run `python scripts/setup_narrareel.py install --engine kokoro` inside it instead. It creates a separate environment and data folder. To preserve an existing manual installation and its paths, use [the manual update instructions](guide.md#quick-start). If a new setup was interrupted after extracting the ZIP, retry inside the extracted folder without `--folder`.

The helper installs the locked frontend dependencies, builds the editor and native runtime when available, prepares the selected engine and runs diagnostics. It keeps the worker, models, projects and voice library in `.narrareel/` under the install folder. Package managers can also use system caches. Keep the whole folder when moving or backing up your work.

From the chosen folder:

```sh
python scripts/setup_narrareel.py verify
python scripts/setup_narrareel.py start
```

Use `python3` where appropriate. Leave the local server running for the person. Verify the editor and `http://127.0.0.1:8765/api/health`. If busy, choose another port with `start --port 8766`. For Kokoro, preview an original short line with **Heart**. For personal voices, wait for the owner to enroll their own profile. Report any failed check honestly. Never switch a failed local model to Edge.

**MCP** · Native setup checks the handshake, six tool names and doctor. It writes `.narrareel/mcp.json` with absolute paths. For a requested MCP connection, merge the single server entry into the supported client configuration, preserving existing entries. Verify discovery in the client before saying it is connected. The editor works without connecting a client. [MCP reference](guide.md#ai-agents-and-automation)

Finish with the local link, the chosen voice and folder, and the one command to open it again. On Windows, `.\start.ps1` also recognizes a guided install.
