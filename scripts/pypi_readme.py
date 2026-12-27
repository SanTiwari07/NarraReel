"""Write a README for PyPI, where repository-relative links and images do not resolve."""

import argparse
import re
from pathlib import Path

REPO = "SanTiwari07/NarraReel"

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
    """Point relative links and images at `ref` on GitHub."""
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
