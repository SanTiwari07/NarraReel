<p align="center">
  <img src="docs/assets/logo.png" width="72" alt="">
</p>

<h1 align="center">NarraReel</h1>

<p align="center">
  <strong>Write a script. Get a narrated video with captions that follow every word.</strong><br>
  Free and open source. Runs on your own computer, with no account or subscription.
</p>

<p align="center">
  <a href="https://github.com/SanTiwari07/NarraReel/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/SanTiwari07/NarraReel?display_name=release&label=release&color=faff69&labelColor=0a0a0a"></a>
  <a href="https://pypi.org/project/narrareel/"><img alt="PyPI version" src="https://img.shields.io/pypi/v/narrareel?label=pypi&color=faff69&labelColor=0a0a0a"></a>
  <a href="LICENSE"><img alt="MIT license" src="https://img.shields.io/badge/license-MIT-faff69?labelColor=0a0a0a"></a>
</p>

<p align="center">
  <img src="docs/assets/demo.webp" width="100%" alt="Three vertical videos made with NarraReel: a train at sunset, a mountain sunrise and a rainy city. Each caption lights up word by word.">
</p>

<p align="center">
  <sub>Three six-second videos made with NarraReel 2.2.1, each with its own voice and caption style.</sub>
</p>

<p align="center">
  <a href="https://youtu.be/5HMjcHrFimQ"><img src="docs/assets/video-22-moods.webp" width="600" alt="Play the YouTube video: I gave my AI voice clone 22 moods"></a><br>
  <a href="https://youtu.be/5HMjcHrFimQ"><strong>Hear it: I gave my AI voice clone 22 moods</strong></a> (1:29)<br>
  New to NarraReel? <a href="https://youtu.be/9aqRHCLlM5k">See the intro video</a>
</p>

## Quick start

Paste this into Claude Code, Codex or any assistant that can run commands on your computer:

```text
Install https://github.com/SanTiwari07/NarraReel on this computer.
Follow docs/assistant-setup.md on main. Check my hardware first.
Ask what I want to make, recommend a voice that fits, then ask
where to install it. Set it up, test it and open the editor.
Keep my scripts local unless I choose an online voice.
```

It checks your computer, asks two questions and [does the rest](docs/assistant-setup.md). Your part takes 1–3 minutes. Downloads take longer.

<details>
<summary><strong>Install with pip, Docker or from source</strong></summary>

<br>

**pip** needs Python 3.10 or newer and [FFmpeg](docs/install.md).

```sh
pip install "narrareel[server,offline]"
narrareel serve --open
```

**Docker** runs on 64-bit Intel and AMD computers. Open the link it prints.

```sh
docker run -p 127.0.0.1:8765:8765 -v narrareel-data:/data ghcr.io/santiwari07/narrareel:latest
```

**From source** gives you the faster native app and the MCP server. You need Python 3.12, Node.js 22.12 or newer, [FFmpeg](docs/install.md) and [Rust](https://rustup.rs/). [Download the ZIP](https://github.com/SanTiwari07/NarraReel/archive/refs/heads/main.zip), extract it and run these in that folder:

```sh
python scripts/setup_narrareel.py install --engine kokoro
python scripts/setup_narrareel.py start
```

Stuck? See [troubleshooting](docs/troubleshooting.md).

</details>

## Script in, video out

<p align="center">
  <img src="docs/assets/editor.webp" width="100%" alt="The NarraReel editor on the captions step, with video shapes, caption styles and a live preview of the finished frame">
</p>

1. **Write what to say.** Add a mood like `[curious]` or `[relief]`, or a `[pause 0.5s]`. The voice follows it and the captions leave it out.
2. **Set the length.** Ask for exactly 30 seconds and the narration is timed to fit.
3. **Pick a voice.** Use an offline narrator, an online one, or [your own voice](docs/voice-cloning.md).
4. **Style it and export.** Make a Reel, Short, TikTok, YouTube video or square post. Change the look later and keep the same narration.

Try it with this:

```text
[curious] What if we missed the last train?
[pause 0.5s] [relief] Then we heard the whistle.
```

## Twelve caption styles

<p align="center">
  <a href="docs/captions.md"><img src="docs/assets/caption-styles.webp" width="100%" alt="All twelve caption styles: bold-pop, karaoke, neon, comic, paper, highlighter, one-word, boxed, keyword-emphasis, typewriter, minimal and subtitle-classic"></a>
</p>

Change the font, colors, size and position of any of them. See the [captions guide](docs/captions.md).

<h2 id="ai-agents-and-automation">Let your assistant make the videos</h2>

NarraReel has a built-in MCP server. Once it's connected, you can ask Claude or another assistant for a finished video:

> Turn these notes into a 30-second Reel with an offline voice and neon captions.

[Connect your assistant](docs/guide.md#ai-agents-and-automation) or use the [command line](docs/guide.md#command-line).

## Your words stay yours

Offline voices, your own voice and video export all run on your computer. Microsoft Edge voices are the exception: they send your script to Microsoft, so choose **Kokoro** if you want to stay offline. Only clone a voice with the speaker's permission.

## Learn more

[Full guide](docs/guide.md) · [Your own voice](docs/voice-cloning.md) · [Ollama voices](docs/guide.md#local-speech-with-ollama) · [Google Colab](https://colab.research.google.com/github/SanTiwari07/NarraReel/blob/main/notebooks/NarraReel_Colab.ipynb) · [Report a problem](https://github.com/SanTiwari07/NarraReel/issues/new/choose)

Want to help? Start with the [contributing guide](CONTRIBUTING.md). If NarraReel saves you an evening of editing, [give it a star](https://github.com/SanTiwari07/NarraReel) so other creators can find it.

[MIT license](LICENSE) · [Third-party licenses](THIRD_PARTY_LICENSES.md)
