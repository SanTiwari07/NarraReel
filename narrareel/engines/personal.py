"""Only one personal model may hold the GPU at a time."""
from __future__ import annotations

import atexit
import threading
from collections.abc import Callable, Iterator
from contextlib import contextmanager

lock = threading.RLock()
_active: Callable[[], None] | None = None


@contextmanager
def activate(release: Callable[[], None]) -> Iterator[None]:
    global _active
    with lock:
        if _active is not None and _active != release:
            _active()
        _active = release
        yield


def shutdown() -> None:
    global _active
    with lock:
        if _active is not None:
            _active()
            _active = None


atexit.register(shutdown)
