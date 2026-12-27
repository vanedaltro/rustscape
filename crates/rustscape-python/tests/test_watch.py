"""Looking at a run while it goes on."""

from __future__ import annotations

import signal
import sys
import threading
import time
from pathlib import Path

import numpy as np
import pytest

from rustscape import (
    CompiledModel,
    Error,
    InputChange,
    Picture,
    Project,
    read_changes,
    write_changes,
)

SCENARIO = Path(__file__).parents[3] / "bindings/scenario"


def test_a_thread_sees_bodies_move_and_changes_nothing() -> None:
    compiled = Project(SCENARIO / "reach").model("reach").compile()
    alone, run = compiled.simulate(stop=2), compiled.simulate(stop=2)
    alone.run()
    watch = run.watch(["arm.tip.x"], rate=1000)
    assert watch.bodies == [f"arm.{own}" for own in ("ground", "slide", "nut", "upper", "lower")]
    assert [own.name for own in watch.variables] == ["arm.tip.x"]
    seen: list[Picture] = []

    def look() -> None:
        while not watch.is_over:
            picture = watch.wait(1)
            if picture is not None:
                seen.append(picture)
                if picture.state == "resting":
                    break

    thread = threading.Thread(target=look)
    thread.start()
    assert run.run() == "reached"
    thread.join()
    assert len(seen) > 1 and seen[-1].time == 2
    assert all(before.time <= after.time for before, after in zip(seen, seen[1:], strict=False))
    assert len(seen[-1].places) == 5 and np.linalg.norm(seen[-1].places[2].turn) == pytest.approx(1)
    assert seen[-1].values[0] == run.value("arm.tip.x")
    for name in ("time", "arm.shoulder.q"):
        assert np.array_equal(run.results.values(name), alone.results.values(name))
    del run
    assert watch.is_over and watch.wait(10) is None


def test_the_last_picture_can_be_taken_after_the_end(lag: CompiledModel) -> None:
    run = lag.simulate(stop=1)
    watch = run.watch(["x"])
    run.run()
    del run
    assert not watch.is_over
    last = watch.wait(10)
    assert last is not None and last.time == 1
    assert watch.is_over and watch.wait(10) is None


def test_pause_pace_and_changes_from_another_thread(lag: CompiledModel) -> None:
    run = lag.simulate(stop=1)
    watch = run.watch(["x"], pace=0.001, paused=True)
    thread = threading.Thread(target=run.run)
    thread.start()
    picture = watch.wait(10)
    assert picture is not None and (picture.time, picture.state) == (0, "paused")
    assert watch.is_paused and watch.pace == 0.001
    watch.resume()
    time.sleep(0.05)
    watch.set("u", 500, "mV")
    watch.pace = None
    assert watch.pace is None
    thread.join()
    (change,) = run.changes
    assert change.name == "u" and change.value == 0.5 and 0 <= change.time < 0.1
    again = lag.simulate(stop=1)
    assert read_changes(write_changes(run.changes)) == run.changes
    again.repeat(run.changes)
    again.run()
    assert np.array_equal(again.results["x"], run.results["x"])


def test_parts_of_an_advance(lag: CompiledModel) -> None:
    run, alone = lag.simulate(stop=3), lag.simulate(stop=3)
    parts = 1
    while run.advance_for(3, 0) is None:
        parts += 1
    alone.run()
    assert parts > 5 and np.array_equal(run.results.times, alone.results.times)


def test_mistakes(lag: CompiledModel) -> None:
    run = lag.simulate()
    with pytest.raises(Error, match="rate"):
        run.watch(rate=0)
    with pytest.raises(Error, match="pace"):
        run.watch(pace=-1)
    with pytest.raises(Error, match="nothing"):
        run.watch(["nothing"])
    watch = run.watch()
    with pytest.raises(Error, match="unknown-name|`v`"):
        watch.set("v", 1)
    with pytest.raises(Error, match="line 1"):
        read_changes("t")
    with pytest.raises(Error, match="`v`"):
        run.repeat([InputChange(1, "v", 2)])


@pytest.mark.skipif(sys.platform == "win32", reason="needs a timer")
def test_ctrl_c_ends_waiting_for_a_picture(lag: CompiledModel) -> None:
    # The types of Windows have no timer.
    assert sys.platform != "win32"
    run = lag.simulate()
    watch = run.watch()

    def handler(*_: object) -> None:
        raise KeyboardInterrupt

    before = signal.signal(signal.SIGALRM, handler)
    signal.setitimer(signal.ITIMER_REAL, 0.1)
    try:
        with pytest.raises(KeyboardInterrupt):
            watch.wait(60)
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, before)
    assert run.run() == "reached"
