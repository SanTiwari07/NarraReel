import re

from narrareel.captions.srt import build_cues, build_srt
from narrareel.captions.vtt import build_vtt, escape_vtt_text, vtt_time
from narrareel.models import WordTiming
from narrareel.script import analyze_script


def _words(analysis, step=0.4):
    words = []
    t = 0.0
    for i, tok in enumerate(analysis.tokens):
        words.append(WordTiming(token_idx=i, text=tok.text, start=t, end=t + step * 0.8))
        t += step
    return words


def _timings(text, arrow_sep):
    pattern = re.compile(
        rf"(\d{{2}}:\d{{2}}:\d{{2}}{re.escape(arrow_sep)}\d{{3}}) --> "
        rf"(\d{{2}}:\d{{2}}:\d{{2}}{re.escape(arrow_sep)}\d{{3}})"
    )
    return pattern.findall(text)


def test_vtt_header_and_dot_milliseconds():
    analysis = analyze_script("Hello there. This is a caption.")
    vtt = build_vtt(analysis, _words(analysis))
    assert vtt.startswith("WEBVTT\n")
    assert "," not in "".join(line for line in vtt.splitlines() if "-->" in line)
    assert re.search(r"\d{2}:\d{2}:\d{2}\.\d{3} --> \d{2}:\d{2}:\d{2}\.\d{3}", vtt)
    assert vtt_time(1.234) == "00:00:01.234"
    assert vtt_time(3661.5) == "01:01:01.500"


def test_vtt_keeps_line_breaks_and_escapes_markup():
    analysis = analyze_script(
        "Fish & chips cost < 5 and the sign says > go. "
        "This sentence is long enough that the caption wraps onto a second line for sure."
    )
    words = _words(analysis)
    cues = build_cues(analysis, words)
    vtt = build_vtt(analysis, words)
    assert "&amp;" in vtt
    assert "&lt;" in vtt
    assert "&gt;" in vtt
    assert "Fish & chips" not in vtt
    assert "< 5" not in vtt
    assert any("\n" in text for _, _, text in cues)
    # The wrapped cue keeps its line break after escaping.
    wrapped = next(text for _, _, text in cues if "\n" in text)
    assert escape_vtt_text(wrapped) in vtt
    assert "\n" in escape_vtt_text(wrapped)


def test_vtt_keeps_long_unbroken_text_inside_the_cue():
    text = "a" * 50
    analysis = analyze_script(text)
    vtt = build_vtt(analysis, _words(analysis))
    assert vtt.splitlines()[4] == text


def test_vtt_preserves_non_latin_text():
    analysis = analyze_script("नमस्ते दुनिया। Привет мир.")
    vtt = build_vtt(analysis, _words(analysis))
    assert "नमस्ते" in vtt
    assert "Привет" in vtt


def test_vtt_and_srt_cue_boundaries_agree():
    analysis = analyze_script(
        "Wake up early. Grind hard every single day.\n\nNobody is coming to save you."
    )
    words = _words(analysis)
    srt = build_srt(analysis, words)
    vtt = build_vtt(analysis, words)
    srt_times = [(a.replace(",", "."), b.replace(",", ".")) for a, b in _timings(srt, ",")]
    vtt_times = _timings(vtt, ".")
    assert srt_times
    assert srt_times == vtt_times
    srt_texts = []
    for block in srt.strip().split("\n\n"):
        lines = block.splitlines()
        srt_texts.append("\n".join(lines[2:]))
    vtt_texts = []
    for block in vtt.strip().split("\n\n")[1:]:
        lines = block.splitlines()
        vtt_texts.append("\n".join(lines[2:]))
    assert [escape_vtt_text(t) for t in srt_texts] == vtt_texts
