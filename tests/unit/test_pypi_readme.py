import re
import runpy
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
pypi_readme = runpy.run_path(str(ROOT / "scripts" / "pypi_readme.py"))["pypi_readme"]
GITHUB = "https://github.com/SanTiwari07/NarraReel/blob/abc"
RAW = "https://raw.githubusercontent.com/SanTiwari07/NarraReel/abc"


def test_relative_links_and_images_point_to_the_given_ref():
    text = '[a](docs/a.md#b) ![i](x.png) <a href="LICENSE"><img src="./y.gif"></a>'
    assert pypi_readme(text, "abc") == (
        f'[a]({GITHUB}/docs/a.md#b) ![i]({RAW}/x.png) <a href="{GITHUB}/LICENSE">'
        f'<img src="{RAW}/y.gif"></a>'
    )


def test_absolute_links_and_page_anchors_are_unchanged():
    text = '[a](https://example.com/x) [b](#quick-start) <a href="mailto:a@example.com">m</a>'
    assert pypi_readme(text, "abc") == text


def test_project_readme_has_pip_steps_and_no_relative_links():
    text = pypi_readme((ROOT / "README.md").read_text(encoding="utf-8"), "abc")
    assert text.index("## Install with pip") < text.index("## Quick start")
    urls = re.findall(r'\]\(([^)\s]+)\)|(?:src|href)="([^"]+)"', text)
    assert urls and all(re.match(r"https?://|#", a or b) for a, b in urls)
