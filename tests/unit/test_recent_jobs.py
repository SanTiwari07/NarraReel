import json

from narrareel.jobs.runner import JobRunner


def test_recent_limit_includes_newest_rerender_in_same_second(tmp_path):
    for suffix, created in [("ffffff", 100.1), ("000000", 100.9)]:
        folder = tmp_path / f"2026-12-16_164124_{suffix}"
        folder.mkdir()
        (folder / "job.json").write_text(json.dumps({"id": folder.name, "created": created}))

    runner = JobRunner(tmp_path)
    assert [j["created"] for j in runner.recent(1)] == [100.9]
    assert [j["created"] for j in runner.recent()] == [100.9, 100.1]
