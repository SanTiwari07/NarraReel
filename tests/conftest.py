"""Keep test jobs and synthetic profiles out of user-selected storage."""

import pytest


@pytest.fixture(autouse=True)
def _isolate_storage(tmp_path, monkeypatch):
    monkeypatch.setenv("NARRAREEL_HOME", str(tmp_path / "home"))
    monkeypatch.delenv("NARRAREEL_MODEL_DIR", raising=False)
    # Avoid probing a developer's real speech server during general catalog tests.
    monkeypatch.setenv("NARRAREEL_OLLAMA_HOST", "disabled")
    for name in ("NARRAREEL_OLLAMA_MODEL", "NARRAREEL_OLLAMA_VOICE"):
        monkeypatch.delenv(name, raising=False)
