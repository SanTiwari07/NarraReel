"""Write a README for PyPI, where repository-relative links and images do not resolve."""

import argparse
import re
from pathlib import Path

REPO = "SanTiwari07/NarraReel"
PIP_SECTION = """## Install with pip

You need Python 3.10 or newer and [FFmpeg](docs/install.md) with libass.

```sh
pip install "narrareel[server,offline]"
narrareel serve --open
```

This installs the Python version of the editor and command line. The native app and MCP server
come with the guided setup below.

"""

_MARKDOWN = re.compile(r"(?P<image>!?)(?P<label>\[[^\]\n]*\])\((?P<url>[^)\s]+)\)")
_HTML = re.compile(r'(?P<attr>\b(?:src|href))="(?P<url>[^"]+)"')


def _absolute(url: str, ref: str, image: bool) -> str:
    if re.match(r"[a-z][a-z0-9+.-]*:|#|//", url, re.IGNORECASE):
        return url
    base = (
        f"https://raw.githubusercontent.com/{REPO}/{ref}"
        if image
        else f"https://github.com/{REPO}/blob/{ref}"
    )
    return f"{base}/{url.removeprefix('./')}"


def pypi_readme(text: str, ref: str) -> str:
    """Point relative links at `ref` on GitHub and add pip instructions above the quick start."""
    text = text.replace("## Quick start\n", PIP_SECTION + "## Quick start\n", 1)
    text = _MARKDOWN.sub(
        lambda m: f"{m['image']}{m['label']}({_absolute(m['url'], ref, bool(m['image']))})", text
    )
    return _HTML.sub(lambda m: f'{m["attr"]}="{_absolute(m["url"], ref, m["attr"] == "src")}"', text)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--ref", required=True, help="Commit or tag the links should point to")
    args = parser.parse_args()
    text = args.source.read_text(encoding="utf-8")
    args.output.write_text(pypi_readme(text, args.ref), encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
