"""Runs that a notebook shows while they go on, and the progress of searches.

No notebook is needed for this: the tests take the place of the page.
"""

from __future__ import annotations

import math
import signal
import subprocess
import sys
import threading
import time
from importlib import util
from pathlib import Path
from types import SimpleNamespace
from typing import TYPE_CHECKING, Any

import numpy as np
import pytest

import rustscape
from rustscape import (
    CompiledModel,
    DesignParameter,
    Error,
    FitProgress,
    Goal,
    Limit,
    LiveRun,
    Measure,
    Measurement,
    Part,
    ProgressView,
    Project,
    SearchProgress,
    Unknown,
    _live,
)

if TYPE_CHECKING:
    from collections.abc import Callable

SCENARIO = Path(__file__).parents[3] / "bindings/scenario"
HOSTILE = "<script>alert(1)</script>\"' onload=alert(1) </style><img src=x onerror=alert(1)>"

needs_widget = pytest.mark.skipif(
    util.find_spec("anywidget") is None, reason="anywidget is not installed"
)


def until(ask: Callable[[], object]) -> None:
    """Waits for something, but not forever."""
    end = time.monotonic() + 60
    while not ask():
        assert time.monotonic() < end, "it never happened"
        time.sleep(0.005)


@pytest.fixture
def cells(monkeypatch: pytest.MonkeyPatch) -> dict[str, str]:
    """What the cells of a notebook show, by the name of the display."""
    shown: dict[str, str] = {}

    def display(data: dict[str, Any], name: str | None = None, *, update: bool = False) -> None:
        assert update == (name in shown)
        shown[str(name)] = data["text/html"]

    monkeypatch.setattr(_live, "_display", display)
    return shown


def test_without_the_extra_an_error_says_what_to_install() -> None:
    program = """
import sys
sys.modules["anywidget"] = None
import rustscape
text = "component c\\n variables\\n x = {0, '1'};\\n end\\n equations\\n x == {1, '1'};\\n end\\nend"
run = rustscape.Project.from_text("c.scape", text).model().compile().simulate(stop=1)
try:
    run.live()
except ImportError as error:
    print(error)
print(run.run(), "ipywidgets" in sys.modules)
"""
    done = subprocess.run([sys.executable, "-c", program], capture_output=True, text=True)
    assert done.returncode == 0, done.stderr
    assert "pip install 'rustscape[notebook]'" in done.stdout
    assert done.stdout.endswith("reached False\n")


def test_the_script_reaches_nothing_and_writes_no_markup() -> None:
    script = (Path(rustscape.__file__).parent / "live.js").read_text(encoding="utf-8")
    assert "export default" in script
    assert script.count("://") == 1 and "http://www.w3.org/2000/svg" in script
    for bad in ("innerHTML", "outerHTML", "insertAdjacent", "fetch(", "import ", "eval(", "cdn"):
        assert bad not in script, bad


@needs_widget
def test_a_view_changes_nothing(cells: dict[str, str]) -> None:
    compiled = Project(SCENARIO / "reach").model("reach").compile()
    alone, run = compiled.simulate(stop=2), compiled.simulate(stop=2)
    alone.run()
    view = run.live(["arm.tip.x", "arm.shoulder.q"])
    assert view.wait() == "reached" and view.is_over and view.simulation is run
    assert list(run.results) == list(alone.results)
    for name in ("time", *run.results):
        assert np.array_equal(run.results.values(name), alone.results.values(name))
    # One picture with the motion and the curves has replaced the view.
    ((_, html),) = cells.items()
    assert "<iframe sandbox=" in html and "data:image/svg+xml" in html


@needs_widget
def test_wishes_of_the_page(lag: CompiledModel, cells: dict[str, str]) -> None:
    run = lag.simulate(stop=3)
    view: Any = run.live(
        ["x"], inputs={"u": (0, 5000, "mV"), "tau": (1, 4)}, pace=1e-3, paused=True
    )
    head = view._view.whole["head"]
    assert head["inputs"] == [1000, 2] and head["paused"] and not view.is_over

    def say(**wish: object) -> None:
        view._hear(None, {"key": "page", "count": 1, **wish}, [])

    say(kind="resume")
    say(kind="set", index=0, value=2500)
    until(lambda: view._time > 0)
    # A value beyond the limits, and what no view would say.
    say(kind="set", index=1, value=99)
    for bad in ({"index": 9, "value": 1}, {"value": 1}, {"index": 0, "value": math.nan}):
        say(kind="set", **bad)
    say(kind="pace", value=-1)
    say(kind="nonsense")
    say(kind="pace", value=None)
    assert view.wait() == "reached"
    assert [(own.name, own.value) for own in run.changes] == [("u", 2.5), ("tau", 4)]
    assert "2 times" in "".join(cells.values())
    # The same again without anybody.
    again = lag.simulate(stop=3)
    again.repeat(run.changes)
    again.run()
    assert np.array_equal(again.results["x"], run.results["x"])


@needs_widget
def test_a_run_that_is_stopped_can_go_on(lag: CompiledModel, cells: dict[str, str]) -> None:
    alone, run = lag.simulate(stop=1000), lag.simulate(stop=1000)
    alone.run()
    view = run.live(pace=1)
    until(lambda: view._time > 0.05)
    with pytest.raises(Error, match="shows this simulation already"):
        run.live()
    view.stop()
    assert view.wait() == "cancelled" and "cancelled" in repr(view)
    assert 0 < run.time < 1000 and len(run.results) > 1
    # It was over before anybody saw it, and waiting shows it in any case.
    (html,) = cells.values()
    assert "The run was stopped" in html
    # Neither the pace nor the wish to stop is left.
    assert run.run() == "reached" and run.time == 1000
    assert np.array_equal(alone.results["x"], run.results["x"])
    # A pause does not keep it from ending, and each cell shows it once.
    cells.clear()
    paused = lag.simulate(stop=1).live(paused=True)
    paused.stop()
    assert paused.wait() == "cancelled"


@needs_widget
def test_an_error_in_the_run(lag: CompiledModel, cells: dict[str, str]) -> None:
    def broken(t: float) -> float:
        if t > 1:
            raise ValueError(HOSTILE)
        return 1

    run = lag.simulate(stop=5)
    run.set_input_function("u", broken, every=0.5)
    with pytest.raises(Error, match="alert") as found:
        run.live(["x"], title=HOSTILE).wait()
    assert isinstance(found.value.original, ValueError)
    (html,) = cells.values()
    assert "ended with an error" in html and "&lt;script&gt;" in html
    assert "<script" not in html and "<img src=x" not in html
    assert len(run.results) > 1


@needs_widget
def test_mistakes(lag: CompiledModel) -> None:
    run = lag.simulate()
    limits: list[tuple[Any, type[Exception], str]] = [
        ({"v": (0, 1)}, Error, "neither an input"),
        ({"u": (1, 0)}, Error, "no choice"),
        ({"u": (0, math.inf)}, Error, "no choice"),
        ({"u": 3}, TypeError, "limits of `u`"),
        ({"u": (0, 1, "kg")}, Error, "kg"),
    ]
    for inputs, kind, text in limits:
        with pytest.raises(kind, match=text):
            run.live(inputs=inputs)
    with pytest.raises(Error, match="pace"):
        run.live(pace=0)
    with pytest.raises(Error, match="nothing"):
        run.live(["nothing"])
    # None of them has left anything behind.
    assert run.run() == "reached" and _live._RUNS == []


@needs_widget
def test_a_refused_view_does_not_hold_the_run() -> None:
    names = [f"x{k}" for k in range(41)]
    text = f"""component many
 variables
 {" ".join(f"{own} = 0;" for own in names)}
 end
 equations
 {" ".join(f"{own} == {{1, '1'}};" for own in names)}
 end
end"""
    run = Project.from_text("many.scape", text).model().compile().simulate(stop=1)
    # The exception keeps all that was there, as IPython does with the last one.
    with pytest.raises(Error, match="at most 40") as _kept:
        run.live(["*"], paused=True, pace=1e-3)
    outcomes: list[str] = []
    thread = threading.Thread(target=lambda: outcomes.append(run.run()), daemon=True)
    thread.start()
    until(lambda: outcomes)
    assert outcomes == ["reached"] and _live._RUNS == []


@needs_widget
def test_a_page_that_cannot_be_reached_does_not_disturb_the_run(
    lag: CompiledModel, cells: dict[str, str], monkeypatch: pytest.MonkeyPatch
) -> None:
    def gone(*_: object) -> None:
        raise OSError("the connection is gone")

    monkeypatch.setattr(_live._widget(), "send", gone)
    run = lag.simulate(stop=3)
    assert run.live(["x"], pace=10).wait() == "reached"
    assert run.time == 3 and "<img" in "".join(cells.values())


@needs_widget
def test_a_function_cannot_wait_for_its_own_run(lag: CompiledModel, cells: dict[str, str]) -> None:
    views: list[LiveRun] = []

    def waits(t: float) -> float:
        if t > 0.5:
            views[0].wait()
        return 1

    run = lag.simulate(stop=1)
    run.set_input_function("u", waits, every=0.1)
    view: Any = run.live(paused=True)
    views.append(view)
    view._watch.resume()
    with pytest.raises(Error, match="cannot wait for its end"):
        view.wait()


@needs_widget
def test_long_fast_runs_send_little(
    chain: CompiledModel, cells: dict[str, str], monkeypatch: pytest.MonkeyPatch
) -> None:
    sent: list[int] = []
    monkeypatch.setattr(
        _live._widget(), "send", lambda _, own, buffers: sent.append(sum(map(len, buffers)))
    )
    begin = time.monotonic()
    view: Any = chain.simulate(stop=3000, record=["x1"]).live(["x*"])
    while time.monotonic() < begin + 1.5 and not view.is_over:
        time.sleep(0.05)
    view.stop()
    long = time.monotonic() - begin
    assert 2 < len(sent) <= long * _live.OFTEN + 2
    assert sum(sent) <= long * _live.BYTES + 1e5
    whole = view._view.whole
    assert sum(len(part) for curve in whole["curves"] for part in curve) <= 20 * 16 * _live.POINTS
    (html,) = {**cells, "last": view._final}.values()
    assert len(html) < 2_000_000 and "was not recorded" in html


def test_growing_curves_keep_their_peaks() -> None:
    curves = _live._Growing(2)
    for k in range(100_000):
        high = {1234: 5.0, 77_777: -3.0}.get(k, 0.0)
        curves.add(float(k), np.array([high, math.nan if k % 2 else k]))
    (times, values), (_, others) = curves.curves()
    assert len(times) <= _live.POINTS and np.all(np.diff(times) >= 0)
    assert values.max() == 5 and values.min() == -3
    assert times[values.argmax()] == 1234 and times[-1] == 99_999
    assert np.nanmin(others) == 0 and np.nanmax(others) == 99_998
    # A step that was made again takes the place of what it showed.
    curves.add(99_998.5, np.array([1.0, 1.0]))
    assert curves.curves()[0][0][-1] == 99_998.5
    empty = _live._Growing(0)
    for k in range(3000):
        empty.add(k, np.empty(0))


def alarm(act: Callable[[], object]) -> None:
    """Does something that Ctrl-C ends after a moment."""

    def handler(*_: object) -> None:
        raise KeyboardInterrupt

    if sys.platform == "win32":
        pytest.skip("Windows has no timer that sends a signal")
    before = signal.signal(signal.SIGALRM, handler)
    signal.setitimer(signal.ITIMER_REAL, 0.3)
    try:
        with pytest.raises(KeyboardInterrupt):
            act()
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, before)


@needs_widget
def test_stopping_a_cell_ends_its_run(lag: CompiledModel, cells: dict[str, str]) -> None:
    run = lag.simulate(stop=1000)
    view: LiveRun = run.live(pace=1)
    alarm(view.wait)
    assert view.is_over and 0 < run.time < 1000 and len(run.results) > 1
    assert "its cell was stopped" in "".join(cells.values())


# --- Fits


def trial(lag: CompiledModel, **options: Any) -> tuple[rustscape.Simulation, list[Measurement]]:
    times = np.linspace(0.5, 4, 8)
    run = lag.simulate(stop=4, **options)
    return run, [Measurement("x", times, 1 - np.exp(-times / 3))]


def test_a_fit_tells_how_far_it_is(lag: CompiledModel) -> None:
    run, measured = trial(lag)
    unknowns = [Unknown("tau", guess=0.5, bounds=(0.1, 100))]
    seen: list[FitProgress] = []
    fit = run.fit(measured, unknowns, progress=seen.append)
    assert [own.evaluations for own in seen] == list(range(1, fit.evaluations + 1))
    assert seen[0].values == {"tau": 0.5} and seen[-1].values == {"tau": fit["tau"]}
    assert seen[-1].sum_of_squares == fit.sum_of_squares
    alone = run.fit(measured, unknowns)
    assert (alone["tau"], alone.evaluations) == (fit["tau"], fit.evaluations)

    # An exception ends the fit and comes back as it is.
    class Enough(Exception):
        pass

    seen.clear()

    def stop(own: FitProgress) -> None:
        seen.append(own)
        if own.evaluations == 2:
            raise Enough

    with pytest.raises(Enough):
        rustscape.fit([(run, measured)], unknowns, progress=stop)
    assert len(seen) == 2
    with pytest.raises(TypeError, match="progress"):
        run.fit(measured, unknowns, progress=3)  # type: ignore[arg-type]
    assert run.run() == "reached"


def test_the_view_of_a_search(
    lag: CompiledModel, cells: dict[str, str], monkeypatch: pytest.MonkeyPatch
) -> None:
    hooks: list[Any] = []
    events = SimpleNamespace(
        register=lambda _, own: hooks.append(own), unregister=lambda _, own: hooks.remove(own)
    )
    run, measured = trial(lag)
    view = ProgressView(HOSTILE)
    assert "nothing" in repr(view)
    # Outside of notebooks it only takes notes.
    monkeypatch.setattr(_live, "_shell", lambda: None)
    run.fit(measured, ["tau"], progress=view)
    assert not cells and view.state is not None and "sum of squares" in repr(view)

    monkeypatch.setattr(_live, "_shell", lambda: SimpleNamespace(events=events))
    fit = run.fit(measured, ["tau"], progress=view)
    # A second search has a place of its own.
    run.fit(measured, ["tau"], progress=view)
    assert len(cells) == 2 and len(hooks) == 1
    hooks[0](SimpleNamespace(error_in_exec=KeyboardInterrupt(), error_before_exec=None))
    first, second = cells.values()
    assert hooks == [] and f"{fit.evaluations} evaluations" in first
    assert "tau" in second and "its cell was stopped" in second
    assert "<script" not in first + second


def test_the_view_of_a_search_for_a_design(
    cells: dict[str, str], monkeypatch: pytest.MonkeyPatch
) -> None:
    hooks: list[Any] = []
    events = SimpleNamespace(
        register=lambda _, own: hooks.append(own), unregister=lambda _, own: hooks.remove(own)
    )
    monkeypatch.setattr(_live, "_shell", lambda: SimpleNamespace(events=events))
    text = """component shop
 parameters
  price = 1;
  rows = 1;
 end
 variables
  cost = 0;
  x = {value = 0, priority = priority.high};
 end
 equations
  cost == price*rows;
  der(x) == {1, '1/s'}*rows;
 end
end"""
    shop = Project.from_text("shop.scape", text)
    # The names of parts are texts, and can be markup.
    kinds = [Part("<b>cheap", {"price": 2}), Part("good", {"price": 5})]
    parameters = [DesignParameter.parts("kind", kinds), DesignParameter.whole("rows", 1, 3)]
    view = ProgressView()

    def search(goal: Goal, limits: list[Limit]) -> rustscape.Optimum:
        return shop.optimise(parameters, goal, limits, stop=1, progress=view)

    found = search(Goal(Measure.end("cost")), [Limit(Measure.end("x"), lower=1.5)])
    assert found.best.values == {"kind": "<b>cheap", "rows": 2}
    hooks[0](None)
    (html,) = cells.values()
    assert "6 runs, best goal 4, all limits hold. The search has ended." in html
    assert "<td>&lt;b&gt;cheap</td>" in html and "<td>2</td>" in html and "<b>" not in html
    # A time that never comes is no number.
    search(Goal(Measure.reaches("x", 99)), [])
    hooks[0](None)
    assert "a time that never came. The search has ended." in list(cells.values())[-1]
    assert hooks == [] and len(cells) == 2

    # Before the first design, and with runs that end at once.
    view(SearchProgress(1, 1, None, False, None))
    view(SearchProgress(3, 1, 7.0, False, {"rows": 2.0}))
    view(SearchProgress(3, 1, 5.0, True, {"rows": 1.0}))
    assert len(cells) == 3
    hooks[0](SimpleNamespace(error_in_exec=KeyboardInterrupt(), error_before_exec=None))
    html = list(cells.values())[-1]
    assert "3 runs, 1 failed, best goal 5, all limits hold. The search ended early" in html
    # The goal of a design that broke a limit is no longer in the curve.
    view(SearchProgress(1, 0, 0.5, False, {"rows": 1.0}))
    view(SearchProgress(2, 0, 7.0, True, {"rows": 3.0}))
    view(SearchProgress(3, 0, 6.0, True, {"rows": 2.0}))
    assert np.isnan(view._bests[0]) and view._bests[1:] == [7, 6]
    view(SearchProgress(7, 0, 1.0, True, {"rows": 1.0}))
    # Fewer runs, or other parameters, belong to another search.
    for state in (
        SearchProgress(5, 0, 1.0, True, {"rows": 1.0}),
        SearchProgress(2, 0, 1.0, True, {"rows": 1.0}),
        SearchProgress(9, 0, 1.0, True, {"price": 1.0}),
    ):
        view(state)
    assert len(cells) == 7 and len(hooks) == 1


def test_stopping_a_cell_ends_its_fit(lag: CompiledModel) -> None:
    run, measured = trial(lag, max_step=1e-5)
    alarm(lambda: run.fit(measured, ["tau"], progress=lambda _: None))
    assert run.time == 0


def test_stopping_a_cell_ends_its_search_for_a_design(lag: CompiledModel) -> None:
    view = ProgressView()
    choice = DesignParameter.between("tau", 0.1, 100)
    goal = Goal(Measure.reaches("x", 0.5))
    run = lag.simulate(stop=4)
    # Without the signal, it would take very long.
    alarm(lambda: run.optimise([choice], goal, runs=10**9, starts=10**6, progress=view))
    # The view knows the best design so far.
    assert isinstance(view.state, SearchProgress) and view.state.design is not None
    assert view.state.goal is not None and set(view.state.design) == {"tau"}
    assert run.time == 0
