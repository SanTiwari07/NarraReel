"""Tests for caption-clean emotion/reaction director tags and expressive grouping."""

from __future__ import annotations

import pytest

from narrareel.script import analyze_script, synthesis_units


def test_director_tags_are_stripped_from_captions_and_word_counts():
    raw = (
        "[curious] Wait... [chuckle] have you noticed this? [pause 0.7s]\n\n"
        "[suspense] Listen closely. It has *zero* feeling.\n\n"
        "[excited] Now imagine it lighting up! [laugh]"
    )
    a = analyze_script(raw)
    assert a.director_tags == 6
    joined = " ".join(t.text for t in a.tokens)
    for tag in ("[curious]", "[chuckle]", "[pause", "[suspense]", "[excited]", "[laugh]"):
        assert tag not in joined
        assert tag not in a.text
    assert a.sentences[0].mood == "curious"
    assert a.sentences[0].pause_after == pytest.approx(0.7)
    assert "[chuckle]" in (a.sentences[0].tts_text or "")
    assert a.sentences[1].mood == "suspense"
    assert a.sentences[2].mood == "suspense"
    assert a.sentences[3].mood == "excited"
    assert "[laugh]" in (a.sentences[3].tts_text or "")
    assert any(t.emphasis and t.norm == "zero" for t in a.tokens)


def test_unrecognized_brackets_are_not_stripped():
    a = analyze_script("See figure [1] for details.")
    assert a.director_tags == 0
    assert "[1]" in a.text


def test_expressive_units_group_same_mood_sentences():
    raw = "[suspense] Listen closely. The problem is flat delivery. Nothing moves."
    a = analyze_script(raw)
    plain = synthesis_units(a, expressive=False)
    grouped = synthesis_units(a, expressive=True)
    assert len(plain) == 3
    assert len(grouped) == 1
    assert grouped[0].mood == "suspense"
    assert grouped[0].all_sentences == (0, 1, 2)
