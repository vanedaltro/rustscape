"""Runs in a notebook while they go on, and the progress of searches.

Three threads take part. One computes the run, as without a view. One looks at
it and tells the page. The kernel hears the wishes of the page and passes them
to the `Watch`. Nobody waits for the page.
"""

from __future__ import annotations

import atexit
import contextlib
import math
import threading
import time
import uuid
from collections import deque
from html import escape
from importlib import import_module
from pathlib import Path
from typing import TYPE_CHECKING, Any

import numpy as np

from . import _notebook
from ._error import Error

if TYPE_CHECKING:
    from collections.abc import Mapping, Sequence

    from numpy.typing import NDArray

    from ._data import Channel, FitProgress, Picture, SearchProgress
    from ._native import CompiledModel, Simulation, Watch

    _Floats = NDArray[np.float64]

# The most messages in a second, and the most bytes: Jupyter drops what is above
# a million.
OFTEN, BYTES = 30.0, 400_000.0
# The same for the state that a page needs which is loaded again.
WHOLE_EVERY, WHOLE_BYTES = 2.0, 50_000.0
# The most points of a curve while the run goes on.
POINTS = 2048
# How many ended runs a page can still ask for that was loaded again.
KEPT = 8


def _wrong(code: str, text: str, help: str) -> Error:
    return Error(f"{text}\nhelp: {help}", code=code, message=text, help=help)


# --- Notebooks


def _shell() -> Any:
    """The shell of IPython, or None in other programs."""
    try:
        return import_module("IPython").get_ipython()
    except ImportError:
        return None


def _cell() -> tuple[str, str] | None:
    """The cell that is being computed, and this computation of it."""
    try:
        parent = _shell().get_parent()
        return parent["metadata"]["cellId"], parent["header"]["msg_id"]
    except (AttributeError, KeyError, TypeError):
        return None


def _display(data: dict[str, Any], name: str | None = None, *, update: bool = False) -> None:
    if _shell() is not None:
        own = {"display_id": name, "update": update} if name else {}
        import_module("IPython.display").display(data, raw=True, **own)


_WIDGET: list[Any] = []


def _widget() -> Any:
    """The class of the view, which needs a package that others do not."""
    if not _WIDGET:
        try:
            base = import_module("anywidget").AnyWidget
        except ImportError as error:
            text = "the live view needs `anywidget`: pip install 'rustscape[notebook]'"
            raise ModuleNotFoundError(text, name="anywidget") from error
        traits = import_module("traitlets")
        script = Path(__file__).with_name("live.js").read_text(encoding="utf-8")
        parts = {
            "__module__": __name__,
            "_esm": script,
            "about": traits.Dict().tag(sync=True),
            "stage": traits.Unicode().tag(sync=True),
            "whole": traits.Dict().tag(sync=True),
        }
        _WIDGET.append(type("View", (base,), parts))
    return _WIDGET[0]


# --- Curves


class _Growing:
    """Curves over the same times that use little memory, however long they get.

    If there is no room left, each four points become their smallest and largest.
    """

    def __init__(self, count: int) -> None:
        self.times = np.empty((count, POINTS))
        self.values = np.empty((count, POINTS))
        self.size = 0

    def add(self, time: float, values: _Floats) -> None:
        # A step that was made again replaces what it showed.
        while self.size and self.times[:, self.size - 1].max(initial=-math.inf) >= time:
            self.size -= 1
        if self.size == POINTS:
            self._thin()
        self.times[:, self.size], self.values[:, self.size] = time, values
        self.size += 1

    def _thin(self) -> None:
        fours = self.values.reshape(len(self.values), POINTS // 4, 4)
        gaps = np.isnan(fours)
        low = np.where(gaps, np.inf, fours).argmin(axis=2)
        high = np.where(gaps, -np.inf, fours).argmax(axis=2)
        chosen = np.sort(np.stack((low, high), axis=2), axis=2)
        self.size = POINTS // 2
        for own in (self.times, self.values):
            kept = np.take_along_axis(own.reshape(fours.shape), chosen, axis=2)
            own[:, : self.size] = kept.reshape(len(own), self.size)

    def curves(self) -> list[tuple[_Floats, _Floats]]:
        rows = zip(self.times, self.values, strict=True)
        return [(t[: self.size].copy(), v[: self.size].copy()) for t, v in rows]


def _usual(variables: Sequence[Channel]) -> tuple[list[str], list[str]]:
    """The variables of the outermost parts, and what is missing."""

    names = [own.name for own in variables]
    plain = [k for k, name in enumerate(names) if not ("#" in name or name.startswith("der("))]
    ranked = sorted(plain or range(len(names)), key=lambda k: (names[k].count("."), k))
    chosen = [names[k] for k in sorted(ranked[: _notebook.USUAL])]
    if len(chosen) == len(names):
        return chosen, []
    text = f"{len(chosen)} of {len(names)} variables are shown."
    return chosen, [f'{text} Choose with `simulation.live(["name.*"])`.']


class _Slider:
    """An input with its limits. Values are in `unit`."""

    def __init__(self, simulation: Simulation, own: Channel, limits: Any) -> None:
        self.name = own.name
        try:
            low, high, *others = limits
            (unit,) = others or [None]
            self.low, self.high = float(low), float(high)
            if not (unit is None or isinstance(unit, str)):
                raise TypeError
        except (TypeError, ValueError):
            text = f"the limits of `{own.name}` must be as (0, 10) or (0, 10, 'kW')"
            raise TypeError(text) from None
        if not (self.low < self.high and math.isfinite(self.high - self.low)):
            text = f"the limits of `{own.name}` leave no choice: {self.low} and {self.high}"
            raise _wrong("invalid-argument", text, "give the lower one first")
        self.unit: str = unit or own.si_unit
        self.value = simulation.value(own.name, self.unit)


def _sliders(simulation: Simulation, inputs: Mapping[str, Any]) -> list[_Slider]:
    model = simulation.model
    known = {own.name: own for own in [*model.inputs, *model.parameters]}
    for name in inputs:
        if name not in known:
            names = ", ".join(f"`{own}`" for own in list(known)[:10]) or "none"
            text = f"`{name}` is neither an input nor an adjustable parameter"
            raise _wrong("unknown-name", text, f"there are: {names}")
    return [_Slider(simulation, known[name], limits) for name, limits in inputs.items()]


# --- Runs

# Those that go on, and the views of those that have ended.
_RUNS: list[LiveRun] = []
_ENDED: deque[Any] = deque()


@atexit.register
def _end_all() -> None:
    """Lets no thread compute while Python ends."""
    runs = list(_RUNS)
    for own in runs:
        own._asked = True
    for own in runs:
        own._done.wait(1)


class LiveRun:
    """A run that a notebook shows while it goes on, from `Simulation.live`.

    The run goes on in a thread of its own, also if nobody looks. As the last line
    of a cell, this object shows it. When the run has ended, a picture that needs
    no Python takes the place of the view.
    """

    # Why somebody other than the page has stopped it.
    _reason: str

    def __init__(
        self,
        simulation: Simulation,
        variables: Sequence[str] | None,
        inputs: Mapping[str, Any] | None,
        pace: float | None,
        paused: bool,
        title: str | None,
    ) -> None:
        view = _widget()
        self._cell = _cell()
        for other in list(_RUNS):
            if other._is_replaced_by(self._cell):
                other._reason = "its cell was run again"
                other.stop()
            elif other.simulation is simulation:
                text = "a live view shows this simulation already"
                raise _wrong("invalid-request", text, "wait for its end, or stop it")
        model = simulation.model
        self._asked = False
        self._simulation, self._title = simulation, model.name if title is None else title
        self._notes: list[str] = []
        if variables is None:
            variables, self._notes = _usual(model.variables)
        self._sliders = _sliders(simulation, inputs or {})
        self._stop: float = simulation.options["stop"]
        self._begin = simulation.time
        self._before = len(simulation.changes)
        watch = simulation.watch(variables, pace=pace, paused=paused)
        self._watch: Watch | None = watch
        try:
            self._begin_with(watch, view)
        except BaseException:
            # An exception can keep the watch, which would hold every later run.
            self._asked = True
            if self in _RUNS:
                _RUNS.remove(self)
            watch.pace = None
            watch.resume()
            raise

    def _begin_with(self, watch: Watch, view: Any) -> None:
        simulation, model, stage = self._simulation, self._simulation.model, ""
        self._curves = watch.variables
        self._pace, self._has_bodies = watch.pace, bool(watch.bodies)
        if len(self._curves) > _notebook.MOST:
            raise _notebook._too_many(len(self._curves))
        if self._has_bodies:
            stage, simpler = simulation._stage(_notebook.LIMIT)
            self._notes += simpler
        self._scales = np.array([_scale(model, own) for own in self._curves]).reshape(-1, 2)
        self._clock = _notebook._clock(np.array([min(self._begin, self._stop), self._stop]))

        # What the page knows.
        self._growing = _Growing(len(self._curves))
        self._number, self._places = 0, b""
        self._time, self._behind = self._begin, 0.0
        self._heard: list[Any] = ["", 0]
        self._is_new = self._is_wanted = False
        self._end: dict[str, str | None] | None = None

        # How the run ends.
        self._reason = ""
        self._outcome = ""
        self._error: BaseException | None = None
        # The lock protects what cells show.
        self._lock = threading.Lock()
        self._displays: list[str] = []
        self._is_shown = False
        self._final: str | None = None
        self._ran, self._done = threading.Event(), threading.Event()

        self._view = view(about=self._about(), stage=stage, whole=self._whole())
        self._view.on_msg(self._hear)
        self._threads = [
            threading.Thread(target=own, name=f"rustscape {own.__name__}", daemon=True)
            for own in (self._run, self._look)
        ]
        _RUNS.append(self)
        for thread in self._threads:
            thread.start()

    def _is_replaced_by(self, cell: tuple[str, str] | None) -> bool:
        """Whether a cell is the one of this run, computed once more."""
        own = self._cell
        return own is not None and cell is not None and own[0] == cell[0] and own != cell

    # --- For the user

    @property
    def simulation(self) -> Simulation:
        """The simulation. Another thread can use it when the run has ended."""
        return self._simulation

    @property
    def is_over(self) -> bool:
        """Whether the run has ended."""
        return self._done.is_set()

    def wait(self) -> str:
        """Waits for the end of the run and returns what `Simulation.run` does:
        `reached`, or `cancelled` if somebody has stopped it. An error in the run is
        raised here.

        It shows the view if no cell did. Stopping the cell ends the run, which
        keeps its results until then.
        """
        try:
            if not self._is_shown:
                self._ipython_display_()
            self._wait()
        except KeyboardInterrupt:
            self._reason = self._reason or "its cell was stopped"
            self.stop()
            raise KeyboardInterrupt("the run was stopped and keeps its results") from None
        if self._error is not None:
            raise self._error
        return self._outcome

    def stop(self) -> None:
        """Ends the run after its present step and waits for this. It keeps its
        results, and can go on with `Simulation.run`."""
        self._asked = True
        if threading.current_thread() not in self._threads:
            self._wait()

    def __repr__(self) -> str:
        state = self._outcome or ("failed" if self._error else "running")
        return f"<rustscape.LiveRun of {self._title}, {state}>"

    def _ipython_display_(self) -> None:
        # The end waits for this, so that it replaces every view.
        with self._lock:
            self._is_shown = True
            if self._final is not None:
                _display({"text/html": self._final, "text/plain": repr(self)})
                return
            made = self._view._repr_mimebundle_()
            data = dict(made[0] if isinstance(made, tuple) else made)
            # For programs that do not know the view.
            text = f"{self._title}: a run that is shown while it goes on. Run the cell to see it."
            data |= {"text/html": _notebook._paragraphs([text]), "text/plain": repr(self)}
            self._displays.append(uuid.uuid4().hex)
            _display(data, self._displays[-1])

    # --- The thread of the run

    def _wait(self) -> None:
        if threading.current_thread() in self._threads:
            text = "a function of this run cannot wait for its end"
            raise _wrong("invalid-request", text, "wait in another function")
        # On Windows, only a wait that ends lets Python see that a cell is stopped.
        while not self._done.wait(0.1):
            pass

    def _run(self) -> None:
        try:
            # These parts give the same results as `run`. A `Canceller` could come
            # too late and end the next run of the simulation.
            while not self._asked:
                outcome = self._simulation.advance_for(self._stop, 0.05)
                if outcome is not None:
                    self._outcome = outcome
                    return
            self._outcome = "cancelled"
        except BaseException as error:  # noqa: BLE001
            self._error = error
        finally:
            self._ran.set()

    # --- The thread that looks

    def _look(self) -> None:
        try:
            self._follow()
        finally:
            # Nobody can use the simulation before.
            self._ran.wait()
            try:
                self._finish()
            finally:
                if self in _RUNS:
                    _RUNS.remove(self)
                self._done.set()

    def _follow(self) -> None:
        rows: list[Picture] = []
        now = time.monotonic()
        due, whole_due, is_known = now, now + 0.3, True
        asked_due = now
        while (watch := self._watch) is not None:
            has_ended = self._ran.is_set()
            left = max(due - time.monotonic(), 0.001) if rows else 0.05
            picture = watch.wait(0 if has_ended else left)
            if picture is not None:
                rows.append(picture)
            elif has_ended:
                return
            now = time.monotonic()
            if now >= due and (rows or self._is_new):
                due = now + max(1 / OFTEN, self._more(rows) / BYTES)
                rows, is_known = [], False
            is_asked = self._is_wanted and now >= asked_due
            # It has no rows that a message would bring again.
            if not rows and (is_asked or now >= whole_due and not is_known):
                self._is_wanted, is_known = False, True
                whole = self._whole()
                with contextlib.suppress(Exception):
                    self._view.whole = whole
                size = 16 * len(self._curves) * self._growing.size + len(whole["places"])
                whole_due = now + max(WHOLE_EVERY, size / WHOLE_BYTES)
                asked_due = now + max(0.3, size / BYTES)

    def _more(self, rows: list[Picture]) -> int:
        """Tells the page what is new, and returns about how many bytes that is."""
        self._is_new = False
        times = np.array([own.time for own in rows])
        values = np.array([own.values for own in rows]).reshape(len(rows), len(self._curves))
        values = self._scales[:, 0] + self._scales[:, 1] * values
        for at, row in zip(times.tolist(), values, strict=True):
            self._growing.add(at, row)
        if rows:
            last = rows[-1]
            self._time, self._behind = last.time, last.behind
            places = [(*own.position, *own.turn[1:], own.turn[0]) for own in last.places]
            self._places = np.array(places, dtype="<f4").tobytes()
        after, self._number = self._number, self._number + 1
        message = {"kind": "more", "after": after, "number": self._number, "head": self._head()}
        buffers = [times.tobytes(), values.tobytes(), self._places if rows else b""]
        # The run does not depend on whether the page can be reached.
        with contextlib.suppress(Exception):
            self._view.send(message, buffers)
        return 600 + sum(map(len, buffers))

    def _about(self) -> dict[str, Any]:
        """What does not change during the run."""
        plain = _notebook._plain
        return {
            "title": plain(self._title),
            "clock": {"unit": self._clock[0], "seconds": self._clock[1]},
            "stop": self._stop,
            "pace": self._pace,
            "curves": [{"name": plain(own.name), "unit": plain(own.unit)} for own in self._curves],
            "inputs": [
                {"name": plain(own.name), "unit": own.unit, "low": own.low, "high": own.high}
                for own in self._sliders
            ],
        }

    def _head(self) -> dict[str, Any]:
        """How the run goes."""
        watch = self._watch
        return {
            "time": self._time,
            "behind": self._behind,
            "paused": watch is not None and watch.is_paused,
            "pace": watch and watch.pace,
            "inputs": [own.value for own in self._sliders],
            "heard": self._heard,
            "end": self._end,
        }

    def _whole(self, curves: list[tuple[_Floats, _Floats]] | None = None) -> dict[str, Any]:
        """All that a page needs."""
        curves = self._growing.curves() if curves is None else curves
        return {
            "number": self._number,
            "head": self._head(),
            "curves": [[t.tobytes(), v.tobytes()] for t, v in curves],
            "places": self._places,
        }

    # --- Wishes, in a thread of the kernel

    def _hear(self, _: object, wish: Any, buffers: object) -> None:
        kind, value = wish.get("kind"), wish.get("value")
        is_number = isinstance(value, (int, float)) and math.isfinite(value)
        watch = self._watch
        if watch is None:
            return
        try:
            if kind == "pause":
                watch.pause()
            elif kind == "resume":
                watch.resume()
            elif kind == "stop":
                self._asked = True
            elif kind == "pace" and (value is None or is_number):
                watch.pace = value
            elif kind == "set" and is_number:
                own = self._sliders[int(wish["index"])]
                value = min(max(float(value), own.low), own.high)
                watch.set(own.name, value, own.unit)
                own.value = value
            elif kind == "whole":
                self._is_wanted = True
        except (Error, LookupError, TypeError, ValueError):
            # The run has ended meanwhile, or this did not come from the view.
            pass
        self._heard = [str(wish.get("key"))[:40], int(wish.get("count", 0))]
        self._is_new = True

    # --- The end

    def _finish(self) -> None:
        """Puts a picture that needs no Python in the place of the view."""
        # Without a watch, the simulation can go on without a pace or a pause.
        self._watch = None
        # Somebody can use it already.
        with contextlib.suppress(Error):
            self._time = self._simulation.time
        at = _notebook._number(self._time, 6)
        reason = self._reason and f", since {self._reason}"
        end = f"The run was stopped at {at} s of {_notebook._number(self._stop, 6)} s{reason}."
        problem = None
        if self._error is not None:
            end = f"The run ended with an error at {at} s."
            problem = str(self._error) or type(self._error).__name__
        elif self._outcome != "cancelled":
            end = f"The run has ended at {at} s."
        self._end = {"text": end[0].lower() + end[1:-1], "problem": problem and problem[:4000]}
        notes = [] if self._outcome == "reached" else [end]
        curves = self._growing.curves()
        try:
            curves, others = self._recorded(curves)
            notes += self._notes + others
            html = self._picture(curves, notes)
        except Exception as error:  # noqa: BLE001
            # The end of the run must be told in any case.
            html = _notebook._paragraphs([*notes, f"There is no picture: {error}"])
        if problem:
            style = "white-space: pre-wrap; margin: 4px 0"
            html += f'<pre style="{style}">{escape(_multiline(problem[:4000]))}</pre>'
        self._number += 1
        with contextlib.suppress(Exception):
            self._view.whole = self._whole(curves)
        self._view.on_msg(self._hear, remove=True)
        _ENDED.append(self._view)
        with self._lock:
            self._final = html
            for own in self._displays:
                _display({"text/html": html, "text/plain": repr(self)}, own, update=True)
        while len(_ENDED) > KEPT:
            _ENDED.popleft().close()

    def _recorded(
        self, seen: list[tuple[_Floats, _Floats]]
    ) -> tuple[list[tuple[_Floats, _Floats]], list[str]]:
        """The curves with all that the results have, which is more than was seen."""
        results = self._simulation.results
        curves, missing = [], []
        times = results.values("time") if len(results) else np.empty(0)
        for own, known in zip(self._curves, seen, strict=True):
            if own.name not in results or len(times) == 0:
                missing.append(own.name)
                curves.append(known)
                continue
            values = results.values(own.name, own.unit)
            span = float(times[-1] - times[0]) or 1.0
            places, values = _notebook._outline((times - times[0]) / span, values, 640)
            curves.append((times[0] + places * span, values))
        if not missing:
            return curves, []
        names = ", ".join(_notebook._cut(name, 60) for name in missing[:5])
        more = f" and {len(missing) - 5} more" if len(missing) > 5 else ""
        text = f"{names}{more} was not recorded, so its curve has only what the view has seen."
        return curves, [text]

    def _picture(self, curves: list[tuple[_Floats, _Floats]], notes: list[str]) -> str:
        changes = self._simulation.changes[self._before :]
        if changes:
            names = ", ".join(dict.fromkeys(_notebook._cut(own.name, 60) for own in changes))
            often = "once" if len(changes) == 1 else f"{len(changes)} times"
            text = f"Somebody changed {_notebook._cut(names, 200)} during the run, {often}"
            notes = [*notes, f"{text}. `simulation.changes` says when."]
        unit, seconds = self._clock
        results, drawn = self._simulation.results, []
        for own, (times, values) in zip(self._curves, curves, strict=True):
            modes = results.modes(own.name) if own.name in results else None
            drawn.append((_curve(own.name, own.unit, values, modes), times / seconds))
        figure = _notebook.trace(self._title, f"time in {unit}", drawn, tuple(notes))
        html = figure._repr_html_()
        if not self._has_bodies:
            return html
        try:
            motion = self._simulation.view(title=self._title, limit=_notebook.LIMIT - len(html))
        except Error as error:
            return html + _notebook._paragraphs([f"The motion is not shown: {error.message}."])
        return motion._repr_html_() + html


def _curve(
    name: str, unit: str, values: _Floats, modes: Sequence[str] | None = None
) -> _notebook._Curve:
    return _notebook._Curve(name, unit, lambda: values, modes)


def _multiline(text: str) -> str:
    return "\n".join(_notebook._plain(line) for line in text.split("\n"))


def _scale(model: CompiledModel, own: Channel) -> tuple[float, float]:
    """How a value in SI units becomes one in the unit of a variable."""
    offset = model.from_si(own.name, 0.0, own.unit)
    return offset, model.from_si(own.name, 1.0, own.unit) - offset


def start(*arguments: Any) -> LiveRun:
    """What `Simulation.live` does."""
    return LiveRun(*arguments)


# --- Progress


class ProgressView:
    """Shows in a cell how far a search has come, as its argument `progress`:

        simulation.fit(measurements, ["G"], progress=rustscape.ProgressView())

    `optimise` takes it too. It needs no other package than IPython, which every
    notebook has. Stopping the cell ends the search, and `state` keeps the best so
    far. Outside of notebooks nothing is shown.

    Attributes:
        state: What the search has told last, or None.
    """

    def __init__(self, title: str = "Search") -> None:
        self.state: FitProgress | SearchProgress | None = None
        self._title = title
        self._forget()

    def _forget(self) -> None:
        self._counts: list[int] = []
        self._bests: list[float] = []
        self._last = 0.0
        self._display: str | None = None
        self._shell: Any = None

    def __call__(self, state: FitProgress | SearchProgress) -> None:
        """Takes the state of the search."""
        own = _Search(state)
        if self._counts and self.state is not None and not own.follows(_Search(self.state)):
            self._close("")
        if own.kept and self.state is not None and not _Search(self.state).kept:
            # Goals of designs that break a limit can be better, and the curve would rise.
            self._bests = [math.nan] * len(self._bests)
        self.state = state
        self._counts.append(own.count)
        self._bests.append(math.nan if own.best is None else own.best)
        if len(self._counts) > POINTS:
            self._counts, self._bests = self._counts[::2], self._bests[::2]
        now = time.monotonic()
        if self._display is None:
            shell = _shell()
            if shell is None:
                return
            self._display = uuid.uuid4().hex
            self._shell = shell
            shell.events.register("post_run_cell", self._cell_ended)
            self._show("The search goes on.", update=False)
        elif now - self._last > 0.25:
            self._show("The search goes on.")
        else:
            return
        self._last = time.monotonic()

    def _cell_ended(self, result: Any = None) -> None:
        error = getattr(result, "error_in_exec", None) or getattr(result, "error_before_exec", None)
        if isinstance(error, KeyboardInterrupt):
            self._close("The search ended early, since its cell was stopped.")
        elif error is not None:
            self._close(f"The cell ended with {type(error).__name__}.")
        else:
            self._close("The search has ended.")

    def _close(self, text: str) -> None:
        """Shows the last state, and nothing more in this place."""
        if self._display is not None:
            self._show(text)
            self._shell.events.unregister("post_run_cell", self._cell_ended)
        self._forget()

    def _show(self, text: str, *, update: bool = True) -> None:
        data = {"text/html": self._html(text), "text/plain": repr(self)}
        _display(data, self._display, update=update)

    def _html(self, text: str) -> str:
        if self.state is None:
            return ""
        own = _Search(self.state)
        words = [own.told]
        if own.failed:
            words.append(f"{own.failed} failed")
        if own.best is not None:
            words.append(f"best {own.name} {_notebook._number(own.best, 6)}")
        elif own.values:
            words.append("the goal of the best is a time that never came")
        if own.kept is not None:
            words.append("all limits hold" if own.kept else "not all limits hold yet")
        counts, bests = np.array(self._counts, dtype=np.float64), np.array(self._bests)
        curve = _curve(f"best {own.name} so far", "", bests)
        figure = _notebook.trace(self._title, own.what, [(curve, counts)], decades=True)
        rows = [
            (name, value if isinstance(value, str) else _notebook._number(value, 6))
            for name, value in own.values.items()
        ]
        table = _notebook._table(("best so far", "in SI units"), rows) if rows else ""
        state = _notebook._paragraphs([f"{', '.join(words)}. {text}"])
        return figure._repr_html_() + state + table

    def __repr__(self) -> str:
        if self.state is None:
            return "<rustscape.ProgressView of nothing yet>"
        own = _Search(self.state)
        return f"<rustscape.ProgressView after {own.told}, best {own.name} {own.best}>"


class _Search:
    """What fits and searches for a design say about themselves."""

    def __init__(self, state: Any) -> None:
        is_fit = hasattr(state, "evaluations")
        self.count: int = state.evaluations if is_fit else state.runs
        self.what = "evaluations" if is_fit else "runs"
        self.told = f"{self.count} {self.what[:-1] if self.count == 1 else self.what}"
        self.name = "sum of squares" if is_fit else "goal"
        best = state.sum_of_squares if is_fit else state.goal
        self.best: float | None = None if best is None else float(best)
        self.failed: int = getattr(state, "failed", 0)
        # Without any design there are no limits that could hold.
        self.kept: bool | None = None if best is None else getattr(state, "kept", None)
        # The parameters of the best, with the names of parts.
        self.values: Mapping[str, float | str] = (state.values if is_fit else state.design) or {}

    def follows(self, before: _Search) -> bool:
        """Whether this can be the same search somewhat later. Several runs of a
        search for a design can end before it tells of the first of them."""
        is_later = self.count > before.count or self.count == before.count and self.what == "runs"
        is_same = not (self.values and before.values) or self.values.keys() == before.values.keys()
        return self.what == before.what and is_later and is_same
