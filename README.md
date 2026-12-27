<p align="center">
  <img src="docs/assets/narrareel-logo-800.png" width="76" alt="">
</p>

<h1 align="center">NarraReel</h1>

<p align="center">
  <strong>Turn a script into a narrated video with captions that follow every word.</strong><br>
  Free and open source. Runs on your computer. No account required.
</p>

<p align="center">
  <a href="#quick-start"><strong>Get started</strong></a> ·
  <a href="https://youtu.be/9aqRHCLlM5k">Watch with sound</a> ·
  <a href="https://github.com/SanTiwari07/NarraReel/releases/latest">What’s new</a>
</p>

<table align="center">
  <tr>
    <td width="390" valign="middle">
      <h3>Start with your words</h3>
      <p>Paste a story, tutorial or voiceover. Pick a length and hear how it fits before you export.</p>
      <h3>Give it a voice</h3>
      <p>Choose a narrator or record your own voice. Try a pause, a laugh or a little emphasis. Compare two takes side by side.</p>
      <h3>Make it yours</h3>
      <p>Choose a caption style, add your own background and export a Reel, Short or YouTube video. Change the look without recording again.</p>
      <a href="docs/assets/demo-script.txt">Read the script behind this clip →</a>
    </td>
    <td align="center">
      <a href="https://youtu.be/9aqRHCLlM5k"><img src="docs/assets/demo.gif" width="220" alt="A vertical NarraReel video highlighting words as the narrator speaks"></a>
    </td>
  </tr>
</table>

## Quick start

**Ask your assistant to set it up.** Copy this into ChatGPT, Claude or another assistant that can run commands on your computer.

```text
Install https://github.com/SanTiwari07/NarraReel on this computer.
Follow docs/assistant-setup.md on main. Check my hardware first.
Ask what I want to make, recommend a voice that fits, then ask
where to install it. Set it up, test it and open the editor.
Keep my scripts local unless I choose an online voice.
```

The [guided setup](docs/assistant-setup.md) asks two questions. Allow **1–3 minutes** to answer them, plus time for downloads and the first build. If your assistant only has chat access, use the steps below.

<details>
<summary><strong>Prefer to install it yourself?</strong></summary>

[Download the project ZIP](https://github.com/SanTiwari07/NarraReel/archive/refs/heads/main.zip), extract it where you want to keep the app, and open a terminal in the folder containing this README.

You’ll need Python 3.12, Node.js 22.12 or newer with npm, and [FFmpeg](docs/install.md) with libass. Install [Rust](https://rustup.rs/) for the native app and MCP. Without Rust, the editor runs with Python.

```sh
python scripts/setup_narrareel.py install --engine kokoro
python scripts/setup_narrareel.py start
```

Use `python3` on macOS or Linux if needed. Next time, run just the second command. [More setup options](docs/assistant-setup.md) · [Troubleshooting](docs/troubleshooting.md)

</details>

## Try your first video

Choose **Start a new video**, paste these two lines and try the **Paper** caption style.

```text
[curious] What if we missed the last train?
[pause 0.5s] [relief] Then we heard the whistle.
```

The cues guide the voice and stay out of the subtitles. Choose **Kokoro** for offline narration. **Microsoft Edge** sends your text to Microsoft. Only use a personal voice with the speaker’s permission.

<p align="center">
  <img src="docs/assets/captions/paper.png" width="30%" alt="Paper with dark lettering on a warm strip">
  <img src="docs/assets/captions/comic.png" width="30%" alt="Comic with a yellow word highlight">
  <img src="docs/assets/captions/minimal.png" width="30%" alt="Minimal white captions">
  <br><a href="docs/captions.md">Explore all 12 caption styles</a>
</p>

<a id="local-speech-with-ollama"></a>
<a id="ai-agents-and-automation"></a>
<a id="mcp-server"></a>
<a id="command-line"></a>

**Explore** · [Your own voice](docs/voice-cloning.md) · [Ollama](docs/guide.md#local-speech-with-ollama) · [MCP](docs/guide.md#ai-agents-and-automation) · [Command line](docs/guide.md#command-line) · [Google Colab](https://colab.research.google.com/github/SanTiwari07/NarraReel/blob/main/notebooks/NarraReel_Colab.ipynb)

**Project** · [Contribute](CONTRIBUTING.md) · [Report a problem](https://github.com/SanTiwari07/NarraReel/issues/new/choose) · [MIT license](LICENSE) · [Third-party licenses](THIRD_PARTY_LICENSES.md)
