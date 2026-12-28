"""The best design."""

from __future__ import annotations

import math
import signal
import subprocess
import sys
import threading
import time
from collections.abc import Iterator

import pytest

from rustscape import (
    DesignParameter,
    Error,
    Goal,
    Limit,
    Measure,
    Part,
    Project,
    SearchProgress,
    Simulation,
    Stop,
)

# A load that a spring pulls to its place, with a damper.
POSITIONER = """component positioner
  parameters
    damping = {2, 'N*s/m'};
    price = 0;
    rows = 1;
  end
  variables
    x = {value = {0, 'm'}, priority = priority.high};
    v = {value = {0, 'm/s'}, priority = priority.high};
    cost = 0;
  end
  equations
    der(x) == v;
    {1, 'kg'}*der(v) == {100, 'N/m'}*({1, 'm'} - x) - damping*v;
    cost == price + rows;
  end
end
"""
DAMPING = DesignParameter.between("damping", 1, 40)
SOON = Goal(Measure.reaches("x", 0.9))
HIGHEST = Limit(Measure.largest("x"), upper=1.05)


@pytest.fixture(scope="module")
def project() -> Project:
    return Project.from_text("positioner.scape", POSITIONER)


@pytest.fixture
def pattern(project: Project) -> Simulation:
    return project.model().compile(adjustable=["damping"]).simulate(stop=3)


def test_the_best_design_and_what_decides(pattern: Simulation) -> None:
    before = threading.get_ident()
    seen: list[SearchProgress] = []

    def progress(own: SearchProgress) -> None:
        assert threading.get_ident() == before
        seen.append(own)

    found = pattern.optimise([DAMPING], SOON, [HIGHEST], progress=progress)
    best = found.best
    # An overshoot of 5 % belongs to a damping ratio of 0.690.
    ratio = -math.log(0.05) / math.hypot(math.pi, math.log(0.05))
    assert best["damping"] == pytest.approx(20 * ratio, rel=1e-3)
    assert found.kept and best.limits[0].decides and best.limits[0].price is not None
    assert (found.ending, found.coverage, found.combinations) == ("settled", "searched", None)
    assert best.goals[0].case == 0 and best.goals[0].readings[0].value == best.goals[0].value
    assert best.parameters[0].at is None and len(best.parameters[0].slopes) == 1
    assert "decides" in str(found) and str(found) == found.text
    assert seen[-1].runs <= found.runs and seen[-1].kept
    assert seen[-1].design is not None and set(seen[-1].design) == {"damping"}
    # The number of threads changes nothing.
    assert pattern.optimise([DAMPING], SOON, [HIGHEST], threads=1) == found


def test_parts_whole_numbers_and_two_goals(project: Project) -> None:
    dampers = DesignParameter.parts(
        "damper",
        [
            Part("cheap", {"price": 1}, {"damping": "4 N*s/m"}),
            Part("good", {"price": 3}, {"damping": "14 N*s/m"}),
        ],
        guess="good",
    )
    found = project.optimise(
        [dampers, DesignParameter.whole("rows", 1, 3)],
        [Goal(Measure.end("cost")), Goal(Measure.largest("x"))],
        component="positioner",
        stop=3,
        points=5,
    )
    assert (found.coverage, found.combinations) == ("all", 6)
    assert [own.values for own in found.designs] == [
        {"damper": "cheap", "rows": 1.0},
        {"damper": "good", "rows": 1.0},
    ]
    chosen, rows = found.best.parameters
    assert (chosen.value, chosen.part, rows.at) == (0.0, "cheap", "lowest")
    # The other designs of a curve take the place of neighbours.
    assert chosen.neighbours == []
    found = project.optimise([dampers], Goal(Measure.largest("x")), stop=3)
    assert found.best["damper"] == "good"
    assert [own.part for own in found.best.parameters[0].neighbours] == ["cheap"]


def test_limits_that_cannot_be_kept(pattern: Simulation) -> None:
    limits = [HIGHEST, Limit(Measure.end("damping"), upper=5)]
    found = pattern.optimise([DAMPING], SOON, limits)
    assert not found.kept and found.conflict == [0, 1]


def test_cases(project: Project) -> None:
    compiled = project.model().compile(adjustable=["damping", "price"])
    found = compiled.simulate(stop=3).optimise(
        [DAMPING],
        Goal(Measure.end("cost"), large=True, over="mean"),
        [Limit(Measure.end("damping"), lower=9, only_in="dear")],
        cases={"cheap": {"price": 1}, "dear": {"price": 3}},
        starts=1,
    )
    goal = found.best.goals[0]
    assert (goal.value, goal.case) == (3.0, None)
    assert [own.value for own in goal.readings] == [2.0, 4.0]


def test_functions_of_a_run(project: Project) -> None:
    compiled = project.model().compile(adjustable=["damping"])
    pattern = compiled.simulate(stop=3, record=["x"])

    def overshoot(run: Simulation) -> float:
        assert run.time == 3
        return float(max(run.results["x"]))

    found = pattern.optimise(
        [DesignParameter.list("damping", [2, 10, 14, 30])],
        Goal(lambda run: abs(run.value("damping") - 11)),
        [Limit(overshoot, upper=1.05)],
    )
    assert found.best["damping"] == 14.0 and found.coverage == "all"
    assert "overshoot" in found.best.limits[0].text


def test_exceptions_of_functions_end_the_search(pattern: Simulation) -> None:
    def progress(own: SearchProgress) -> None:
        raise KeyError(own.runs)

    with pytest.raises(KeyError):
        pattern.optimise([DAMPING], SOON, progress=progress)

    calls = []

    def wrong(run: Simulation) -> float:
        calls.append(run)
        raise ZeroDivisionError("no such number")

    with pytest.raises(ZeroDivisionError, match="no such number"):
        pattern.optimise([DAMPING], Goal(wrong), threads=1)
    assert len(calls) == 1
    with pytest.raises(TypeError):
        pattern.optimise([DAMPING], Goal(lambda run: "much"))  # type: ignore[arg-type,return-value]
    # The simulation can still be used.
    pattern.run()


SEVERAL = """
import threading, time
from rustscape import DesignParameter, Goal, Project

class Slow(Exception):
    def __del__(self):
        # Other threads go on while an exception ends.
        time.sleep(0.05)

def wrong(run):
    together.wait(60)
    raise Slow

together = threading.Barrier(4)
compiled = Project.from_text("positioner.scape", MODEL).model().compile(adjustable=["damping"])
pattern = compiled.simulate(stop=1)
try:
    pattern.optimise([DesignParameter.between("damping", 1, 40)], Goal(wrong), threads=4)
except Slow:
    print("raised")
"""


def test_exceptions_of_several_threads_do_not_block_each_other() -> None:
    # If they do, the interpreter stands still, so this needs one of its own.
    program = f"MODEL = {POSITIONER!r}\n{SEVERAL}"
    done = subprocess.run(
        [sys.executable, "-c", program], capture_output=True, text=True, timeout=120, check=False
    )
    assert done.stdout.strip() == "raised", done.stderr


def test_a_time_that_never_comes_is_no_number(pattern: Simulation) -> None:
    seen: list[SearchProgress] = []
    found = pattern.optimise([DAMPING], Goal(Measure.reaches("x", 5)), progress=seen.append)
    assert not found.kept and found.best.goals[0].value is None
    assert found.best.parameters[0].slopes == []
    assert seen[-1].goal is None and not seen[-1].kept
    assert seen[-1].design is not None and set(seen[-1].design) == {"damping"}


def test_a_search_can_be_stopped(pattern: Simulation) -> None:
    stop = Stop()

    def progress(own: SearchProgress) -> None:
        if own.goal is not None:
            stop.stop()

    # Without an end of its own, it would take very long.
    found = pattern.optimise(
        [DAMPING], SOON, stop=stop, progress=progress, runs=10**9, starts=10**6
    )
    assert found.ending == "stopped" and len(found.designs) == 1
    with pytest.raises(Error, match="stopped"):
        pattern.optimise([DAMPING], SOON, stop=stop)


@pytest.fixture
def ctrl_c() -> Iterator[None]:
    """Lets Ctrl-C raise an exception, also where a shell in the background
    turned it off."""
    before = signal.signal(signal.SIGINT, signal.default_int_handler)
    yield
    signal.signal(signal.SIGINT, before)


def test_interrupts_end_a_search(pattern: Simulation, ctrl_c: None) -> None:
    started = time.monotonic()
    begun = threading.Event()

    def interrupt() -> None:
        begun.wait()
        signal.raise_signal(signal.SIGINT)

    helper = threading.Thread(target=interrupt)
    helper.start()
    with pytest.raises(KeyboardInterrupt):
        # Without the signal, it would take very long.
        pattern.optimise(
            [DAMPING], SOON, runs=10**9, starts=10**6, progress=lambda own: begun.set()
        )
    helper.join()
    assert time.monotonic() - started < 60


def test_mistakes_have_reasons(project: Project, pattern: Simulation) -> None:
    with pytest.raises(Error, match="`y`"):
        pattern.optimise([DAMPING], Goal(Measure.end("y")))
    with pytest.raises(TypeError, match="`DesignParameter`"):
        pattern.optimise(["damping"], SOON)  # type: ignore[list-item]
    with pytest.raises(TypeError, match="`Goal`"):
        pattern.optimise([DAMPING], [Measure.end("x")])  # type: ignore[list-item]
    with pytest.raises(TypeError, match="progress"):
        pattern.optimise([DAMPING], SOON, progress=1)  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="`dear`"):
        parts = DesignParameter.parts("damper", [Part("cheap")], guess="dear")
        project.optimise([parts], SOON)
    with pytest.raises(ValueError, match="in_case"):
        pattern.optimise([DAMPING], Goal(Measure.end("x"), over="mean", in_case="a"))
