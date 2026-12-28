"""What objects look like in the output of a notebook cell.

Pictures are images that contain everything, and motions pages in a frame of
their own. So nothing in them can disturb the notebook, and texts of a model
never become a part of it.
"""

from __future__ import annotations

import csv
import io
import math
import re
import unicodedata
from base64 import b64encode
from dataclasses import dataclass
from html import escape
from itertools import pairwise
from pathlib import Path
from typing import TYPE_CHECKING

import numpy as np

from ._error import Error

if TYPE_CHECKING:
    from collections.abc import Callable, Iterable, Sequence
    from os import PathLike

    from numpy.typing import NDArray

    from ._data import Channel
    from ._native import FaultTable, NetlistTable, Results, Simulation

    _Floats = NDArray[np.float64]
    # A curve with its axis, what stands beside it, and its pieces.
    _Panel = tuple["_Curve", "_Axis | None", str, list[tuple[_Floats, _Floats]]]

# The most bytes that an object puts into a notebook without being asked.
LIMIT = 2_000_000
# How many curves a picture has if nobody chose them, and at most.
USUAL, MOST = 6, 40
# The most rows and columns of a table.
ROWS, COLUMNS = 40, 12

# --- Texts

# Marks that change the direction of the text around them.
_DIRECTIONS = {*range(0x202A, 0x202F), *range(0x2066, 0x206A), 0x200E, 0x200F, 0x061C}


def _plain(text: str) -> str:
    """A text on one line, without what XML does not allow or what is not seen."""
    bad = ("Cc", "Cs", "Zl", "Zp")
    return "".join(
        " "
        if unicodedata.category(own) in bad
        or ord(own) in _DIRECTIONS
        or ord(own) & 0xFFFE == 0xFFFE
        else own
        for own in text
    )


def _wide(text: str) -> float:
    """About how wide a text is, in letters of usual width."""
    return sum(
        1.7 if own in "mwMW@%…" or unicodedata.east_asian_width(own) in "WF" else 1.0
        for own in text
    )


def _cut(text: str, most: float) -> str:
    """A text that is not wider than so many letters. It keeps its two ends."""
    text = _plain(text)
    if _wide(text[:1000]) <= most and len(text) <= 1000:
        return text
    head = tail = 0
    while _wide(text[: head + 1]) + _wide(text[len(text) - tail :]) + 1.7 <= most:
        head += 1
        if _wide(text[:head]) + _wide(text[len(text) - tail - 1 :]) + 1.7 <= most:
            tail += 1
    return f"{text[:head]}…{text[len(text) - tail :]}"


def _words(text: str) -> str:
    """A text as HTML, with what is between two signs ` as a program. Notebooks
    read formulas between signs such as `$`, but not across elements."""
    text = re.sub("`([^`]*)`", r"<code>\1</code>", escape(_plain(text)))
    return re.sub(r"[$\\]", lambda found: f"<span>{found[0]}</span>", text)


def _number(value: float, digits: int) -> str:
    """A number for people."""
    # Adding zero takes the sign from a zero.
    text = re.sub(
        r"e([+-])0*", lambda found: "e-" if found[1] == "-" else "e", f"{value + 0.0:.{digits}g}"
    )
    return text.replace("-", "−")


def _paragraphs(notes: Iterable[str]) -> str:
    """Sentences below a picture."""
    kind = 'class="tex2jax_ignore mathjax_ignore" style="margin: 4px 0"'
    return "".join(f"<p {kind}>{_words(note)}</p>" for note in notes)


def _named(name: str, unit: str) -> str:
    return name if unit in ("", "1") else f"{name} in {unit}"


# --- What cells show


@dataclass(frozen=True, repr=False)
class Figure:
    """A picture of a model or of curves, which a notebook shows.

    Attributes:
        name: What it shows.
        svg: The picture. It has colours for light and for dark pages.
        notes: What was left out, in a sentence for each.
    """

    name: str
    svg: str
    notes: tuple[str, ...] = ()

    def save(self, path: str | PathLike[str]) -> None:
        """Writes the picture to a file, whose name should end in `.svg`."""
        Path(path).write_text(self.svg, encoding="utf-8")

    def __repr__(self) -> str:
        return f"<rustscape.Figure of {self.name}>"

    def _repr_html_(self) -> str:
        # An image runs no scripts, and its styles do not reach the notebook.
        picture = b64encode(self.svg.encode()).decode()
        size = re.match(r'<svg [^>]*?width="(\d+)" height="(\d+)"', self.svg)
        width = f' width="{size[1]}"' if size else ""
        # A long picture can be scrolled, because nobody could read it in a cell.
        least = f"; min-width: {min(int(size[1]) * 7 // 10, 8000)}px" if size else ""
        words = escape(_cut(self.name, 200))
        html = (
            '<div style="overflow: auto">'
            f'<img src="data:image/svg+xml;base64,{picture}" alt="{words}"{width} '
            f'style="max-width: 100%{least}; height: auto"></div>{_paragraphs(self.notes)}'
        )
        if len(html) <= LIMIT:
            return html
        text = f"The picture has {len(html) / 1e6:.1f} MB, which is too much for a notebook."
        help = "`diagram` and `plot` return it as a `Figure`, whose `save` writes it to a file."
        return _paragraphs([text, help])


@dataclass(frozen=True, repr=False)
class Motion:
    """A page that shows a mechanism in motion, which a notebook shows in a frame.

    Attributes:
        name: What it shows.
        page: The page in HTML, which needs nothing else.
        notes: What was left out, in a sentence for each.
        height: The height of the frame in pixels.
    """

    name: str
    page: str
    notes: tuple[str, ...] = ()
    height: int = 480

    def save(self, path: str | PathLike[str]) -> None:
        """Writes the page to a file, whose name should end in `.html`."""
        Path(path).write_text(self.page, encoding="utf-8")

    def __repr__(self) -> str:
        return f"<rustscape.Motion of {self.name}>"

    def _repr_html_(self) -> str:
        # The page may run its script, but it is a stranger to the notebook: it
        # has no origin, no network, and can open nothing. A notebook that is not
        # trusted removes the frame and shows the text inside, which browsers
        # never show otherwise.
        return (
            f'<iframe sandbox="allow-scripts" width="100%" height="{int(self.height)}" '
            f'title="{escape(_cut(self.name, 200))}" style="border: 0" '
            f'srcdoc="{escape(self.page)}">The motion can be played once this notebook is '
            f"trusted.</iframe>{_paragraphs(self.notes)}"
        )


# --- Axes


class _Axis:
    """Numbers along a line, from 0 to 1.

    It works with numbers between -10 and 10, because the distance between the
    largest numbers there are would be infinite.
    """

    def __init__(self, low: float, high: float, *, room: float = 0.0, count: int = 3) -> None:
        size = max(abs(low), abs(high))
        self.power = math.floor(math.log10(size)) if size > 0 else 0
        start, end = float(self._small(low)), float(self._small(high))
        # What differs less is the same for the solver.
        self.is_flat = end - start <= 1e-9
        if self.is_flat:
            middle = (start + end) / 2
            self.start, self.end = middle - 1, middle + 1
            self.ticks = [(0.5, _number(low, 6))]
            return
        self.start, self.end = start - room * (end - start), end + room * (end - start)
        rough = (self.end - self.start) / count
        digits = math.floor(math.log10(rough))
        # The largest step with two marks at least.
        for own in (10, 5, 2, 1, 0.5, 0.2, 0.1):
            step = own * 10.0**digits
            first = math.ceil(self.start / step - 1e-9)
            last = math.floor(self.end / step + 1e-9)
            if last > first and step <= 2.5 * rough:
                break
        decimals = -math.floor(math.log10(step) + 1e-9)
        self.ticks = [
            ((k * step - self.start) / (self.end - self.start), self._label(k * step, k, decimals))
            for k in range(first, last + 1)
        ]

    def _small(self, value: float | _Floats) -> float | _Floats:
        # The power itself can be too large or too small for a number.
        half = self.power // 2
        return value / 10.0**half / 10.0 ** (self.power - half)

    def _label(self, value: float, count: int, decimals: int) -> str:
        if count == 0:
            text = "0"
        elif -4 <= self.power <= 5:
            text = f"{value * 10.0**self.power:.{max(decimals - self.power, 0)}f}"
        else:
            text = f"{value:.{max(decimals, 0)}f}e{self.power}"
        return text.replace("-", "−")

    def places(self, values: _Floats) -> _Floats:
        """Where some numbers are."""
        small = np.asarray(self._small(values), dtype=np.float64)
        return (small - self.start) / (self.end - self.start)


class _Decades(_Axis):
    """Positive numbers along a line on which each decade is equally long."""

    def __init__(self, low: float, high: float, *, count: int = 8) -> None:
        first, last = math.log10(low), math.log10(high)
        super().__init__(first, last)
        steps = range(math.ceil(first - 1e-9), math.floor(last + 1e-9) + 1)
        every = max(1, math.ceil(len(steps) / count))
        self.ticks = [
            (float(super(_Decades, self).places(np.array([float(k)]))[0]), _number(10.0**k, 1))
            for k in steps[::every]
        ]

    def places(self, values: _Floats) -> _Floats:
        return super().places(np.log10(values))


class _Modes(_Axis):
    """The modes of a chart, with their names."""

    def __init__(self, names: Sequence[str]) -> None:
        self.power, self.is_flat = 0, False
        self.start, self.end = -0.4, len(names) - 0.6
        every = math.ceil(len(names) / 5)
        self.ticks = [
            ((k - self.start) / (self.end - self.start), _cut(names[k], 14))
            for k in range(0, len(names), every)
        ]


# --- Curves

WIDTH, RIGHT = 720, 706
# The heights of the title, of a curve with its name, and of the names alone.
HEAD, PANEL, NAME = 26, 100, 24
# Below these many values, all are drawn.
FEW = 1300
# The most times that a sweep which begins again and again is drawn.
RUNS = 50

# The colours are those of the page with the motion.
STYLE = (
    "text{font:11px system-ui,sans-serif;fill:#5c5b57}"
    ".name{font-size:12px;fill:#1a1a19}.title{font-size:13px;font-weight:600;fill:#1a1a19}"
    ".end{text-anchor:end}.middle{text-anchor:middle}"
    ".page{fill:#fcfcfb}.grid{stroke:#dcdbd6}.dot{fill:#257de0}"
    ".curve{fill:none;stroke:#257de0;stroke-width:1.6;stroke-linejoin:round;stroke-linecap:round}"
    "@media (prefers-color-scheme:dark){text{fill:#a9a8a2}.name,.title{fill:#f2f1ed}"
    ".page{fill:#1a1a19}.grid{stroke:#3a3936}.dot{fill:#338ced}.curve{stroke:#338ced}}"
)


@dataclass(frozen=True)
class _Curve:
    """Something to draw. The numbers are only read when it is its turn."""

    name: str
    unit: str
    values: Callable[[], _Floats]
    modes: Sequence[str] | None = None


def _finite(values: _Floats) -> tuple[_Floats, int]:
    """Numbers with gaps for what is not finite, and how many gaps there are."""
    good = np.isfinite(values)
    gaps = int(len(values) - np.count_nonzero(good))
    return (np.where(good, values, np.nan), gaps) if gaps else (values, 0)


def _ends(values: _Floats) -> tuple[float, float] | None:
    """The smallest and the largest number that is finite."""
    if len(values) == 0:
        return None
    low, high = float(np.fmin.reduce(values)), float(np.fmax.reduce(values))
    if math.isinf(low) or math.isinf(high):
        return _ends(_finite(values)[0])
    return None if math.isnan(low) else (low, high)


def _runs(along: _Floats) -> list[slice]:
    """The parts of a list in which its numbers do not turn back. A sweep of two
    sources begins again for each value of the second one."""
    steps = np.diff(along)
    falling = np.count_nonzero(steps < 0) > np.count_nonzero(steps > 0)
    turns = np.flatnonzero(steps > 0 if falling else steps < 0) + 1
    bounds = [0, *turns.tolist(), len(along)]
    return [slice(start, end) for start, end in pairwise(bounds)]


def _some(runs: list[slice], values: _Floats) -> list[slice]:
    """At most so many runs as a picture can show: spread over all of them, and
    those with the smallest and the largest value."""
    if len(runs) <= RUNS:
        return runs
    kept = set(np.linspace(0, len(runs) - 1, RUNS - 2).round().astype(int).tolist())
    if not np.isnan(values).all():
        starts = [own.start for own in runs]
        ends = [np.nanargmin(values), np.nanargmax(values)]
        kept.update((np.searchsorted(starts, ends, side="right") - 1).tolist())
    return [runs[k] for k in sorted(kept)]


def _outline(
    places: _Floats, values: _Floats, columns: int, few: int = FEW
) -> tuple[_Floats, _Floats]:
    """What of a curve can be seen: the smallest and the largest value in each
    column of the picture. Places are from 0 to 1 and do not turn back."""
    if len(places) <= few:
        return places, values
    if places[0] > places[-1]:
        places, values = places[::-1], values[::-1]
    inner = np.linspace(places[0], places[-1], columns + 1)[1:-1]
    starts = np.unique(np.concatenate(([0], np.searchsorted(places, inner))))
    starts = starts[starts < len(places)]
    ends = np.append(starts[1:], len(places)) - 1
    low, high = np.fmin.reduceat(values, starts), np.fmax.reduceat(values, starts)
    rising = values[starts] <= values[ends]
    along = np.column_stack((places[starts], places[ends])).ravel()
    across = np.column_stack((np.where(rising, low, high), np.where(rising, high, low))).ravel()
    return along, across


def _path(across: _Floats, down: _Floats) -> str:
    """A line through points, with gaps where one is missing, and dots for points
    without a neighbour."""
    line, dots, before = [], [], ""
    pen, size = "M", 0
    # The last one ends the last piece.
    points = [*zip(across.tolist(), down.tolist(), strict=True), (0.0, math.nan)]
    for x, y in points:
        if math.isnan(y):
            if size == 1:
                dots.append(before)
            pen, size = "M", 0
            continue
        point = f"{x:.1f} {y:.1f}"
        if size and point == before:
            continue
        line.append(pen + point)
        pen, size, before = "L", size + 1, point
    marks = "".join(
        '<circle class="dot" cx="{}" cy="{}" r="3"/>'.format(*own.split()) for own in dots
    )
    return f'<path class="curve" d="{"".join(line)}"/>{marks}'


def _between(ends: tuple[float, float]) -> str:
    """The smallest and the largest value, with as many digits as tell them apart."""
    # What is this much smaller than the other end is a rounding error.
    least = 1e-12 * max(map(abs, ends))
    for digits in (5, 8, 11):
        few = [_number(own if abs(own) > least else 0, digits) for own in ends]
        if few[0] != few[1]:
            break
    return " … ".join(dict.fromkeys(few))


def _drawn(
    title: str, base: tuple[str, _Floats, _Axis], curves: Sequence[_Curve], notes: list[str]
) -> Figure:
    """Curves below each other over the same axis."""
    label, along, axis = base
    runs = _runs(along)
    count = min(len(runs), RUNS)
    # All pieces together have about as many points as a single one.
    columns = max(640 // count, 24)
    all_drawn = max(FEW // count, 2 * columns)
    places = axis.places(along)
    panels: list[_Panel] = []
    odd: list[str] = []
    thinned = False
    for curve in curves:
        values, gaps = _finite(curve.values())
        if gaps:
            odd.append(curve.name)
        ends = _ends(values)
        if ends is None:
            panels.append((curve, None, "no number is finite", []))
            continue
        scale = _Modes(curve.modes) if curve.modes else _Axis(*ends, room=0.06)
        pieces = []
        for run in _some(runs, values):
            x, y = _outline(places[run], values[run], columns, all_drawn)
            pieces.append((x, scale.places(y)))
            thinned |= len(y) != run.stop - run.start
        panels.append((curve, scale, "" if curve.modes else _between(ends), pieces))
    if len(runs) > RUNS:
        text = f"At most {RUNS} of {len(runs)} sweeps are drawn for each curve"
        notes.append(f"{text}, among them those with its smallest and its largest value.")
    if thinned:
        whose = "The values of each sweep" if len(runs) > RUNS else f"{len(along)} values of each curve"
        text = f"{whose} are drawn as the smallest and the largest"
        notes.append(f"{text} in each column of the picture.")
    if odd:
        names = ", ".join(_cut(name, 60) for name in odd[:5])
        more = f" and {len(odd) - 5} more" if len(odd) > 5 else ""
        notes.append(f"Gaps are where {names}{more} is infinite or not a number.")
    return Figure(title, _svg(title, (label, axis), panels), tuple(notes))


def trace(
    title: str,
    label: str,
    curves: Sequence[tuple[_Curve, _Floats]],
    notes: tuple[str, ...] = (),
    *,
    decades: bool = False,
) -> Figure:
    """Curves that have few points, each with its own places along the same axis.

    With `decades`, a curve of positive numbers that differ much is drawn over
    decades.
    """
    known = [along for _, along in curves if len(along)]
    first = min((float(own[0]) for own in known), default=0.0)
    last = max((float(own[-1]) for own in known), default=0.0)
    axis = _Axis(first, last, count=min(7, max(int(last - first), 1)) if decades else 7)
    panels: list[_Panel] = []
    for curve, along in curves:
        values = _finite(curve.values())[0]
        ends = _ends(values)
        if ends is None:
            panels.append((curve, None, "there is no value", []))
            continue
        scale: _Axis
        if curve.modes:
            scale = _Modes(curve.modes)
        elif decades and 0 < 20 * ends[0] < ends[1]:
            scale = _Decades(*ends, count=3)
        else:
            scale = _Axis(*ends, room=0.06)
        pieces = [(axis.places(along), scale.places(values))]
        panels.append((curve, scale, "" if curve.modes else _between(ends), pieces))
    return Figure(title, _svg(title, (label, axis), panels), notes)


def _svg(
    title: str,
    base: tuple[str, _Axis],
    panels: Sequence[_Panel],
) -> str:
    widest = [_wide(text) for _, own, _, _ in panels if own for _, text in own.ticks]
    left = min(max(6.4 * max(widest, default=0) + 16, 44), 150)
    height = HEAD + PANEL * len(panels) + 38
    bottom = HEAD + PANEL * len(panels)
    parts = [
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{WIDTH}" height="{height}" '
        f'viewBox="0 0 {WIDTH} {height}" role="img">\n<title>{escape(_cut(title, 200))}</title>\n'
        f'<style>{STYLE}</style>\n<rect class="page" width="{WIDTH}" height="{height}" rx="4"/>\n'
        f'<text class="title" x="{left:.0f}" y="18">{escape(_cut(title, 80))}</text>\n'
    ]
    label, axis = base
    span = RIGHT - left
    marks = [(left + place * span, text) for place, text in axis.ticks]
    for row, (curve, scale, shown, pieces) in enumerate(panels):
        top, low = HEAD + PANEL * row + NAME, HEAD + PANEL * (row + 1) - 4
        size = low - top
        unit = _cut(curve.unit, 24)
        name = _named(_cut(curve.name, 84 - _wide(shown) - _wide(unit)), unit)
        parts.append(
            f'<text class="name" x="{left:.0f}" y="{top - 8}">{escape(name)}</text>'
            f'<text class="end" x="{RIGHT}" y="{top - 8}">{escape(shown)}</text>\n'
        )
        for x, _ in marks:
            parts.append(f'<path class="grid" d="M{x:.1f} {top}V{low}"/>')
        for place, text in scale.ticks if scale else []:
            y = low - place * size
            parts.append(
                f'<path class="grid" d="M{left:.1f} {y:.1f}H{RIGHT}"/>'
                f'<text class="end" x="{left - 6:.0f}" y="{y + 4:.1f}">{escape(text)}</text>'
            )
        parts.append("\n")
        parts += [_path(left + x * span, low - y * size) + "\n" for x, y in pieces]
    for x, text in marks:
        # One at the edge would leave the picture.
        half = 3.2 * _wide(text)
        place = min(x, WIDTH - 4 - half)
        parts.append(
            f'<text class="middle" x="{place:.1f}" y="{bottom + 12}">{escape(text)}</text>'
        )
    middle = left + span / 2
    text = escape(_cut(label, 80))
    parts.append(f'<text class="middle" x="{middle:.0f}" y="{bottom + 29}">{text}</text>\n</svg>\n')
    return "".join(parts)


def _chosen(curves: Sequence[_Curve], how: str) -> tuple[list[_Curve], list[str]]:
    """The curves that say most if nobody chose any: those that change, the
    outermost parts first, and none twice. Also says what is missing."""

    def rank(k: int) -> tuple[bool, int, int]:
        name = curves[k].name
        return "#" in name or name.startswith("der("), name.count("."), k

    found: list[int] = []
    seen: list[tuple[str, tuple[float, float], _Floats]] = []

    def is_new(unit: str, ends: tuple[float, float], values: _Floats) -> bool:
        # Connected parts often have the same current.
        for other, limits, known in seen:
            if other == unit and np.allclose(limits, ends, rtol=1e-6, atol=0):
                axis = _Axis(*ends)
                own, same = axis.places(_finite(values)[0]), axis.places(_finite(known)[0])
                if np.allclose(own, same, rtol=0, atol=1e-6, equal_nan=True):
                    return False
        return True

    for k in sorted(range(len(curves)), key=rank):
        if len(found) == USUAL:
            break
        values = curves[k].values()
        ends = _ends(values)
        if ends is None or _Axis(*ends).is_flat:
            continue
        if is_new(curves[k].unit, ends, values):
            seen.append((curves[k].unit, ends, values))
            found.append(k)
    full = len(found) == USUAL
    found = sorted(found) or list(range(min(3, len(curves))))
    if len(found) == len(curves):
        return [curves[k] for k in found], []
    others = "" if full else " The others do not change, repeat one of these, or are never finite."
    text = f"{len(found)} of {len(curves)} variables are shown.{others} Choose with `{how}`."
    return [curves[k] for k in found], [text]


def _too_many(count: int) -> Error:
    text = f"{count} variables match, and a picture has at most {MOST}"
    return Error(f"{text}\nhelp: choose fewer of them", code="too-large", message=text)


# Units for times, with their seconds.
_TIMES = [("ns", 1e-9), ("µs", 1e-6), ("ms", 1e-3), ("s", 1.0), ("h", 3600.0), ("d", 86400.0)]


def _clock(times: _Floats) -> tuple[str, float]:
    """The unit in which times are easy to read, and its seconds."""
    first, last = float(times[0]), float(times[-1])
    size = max(abs(first), abs(last))
    if last - first < 1e-3 * size or size == 0:
        return "s", 1.0
    fits = [own for own in _TIMES if size >= own[1] * (1 if own[1] <= 1 else 4)]
    return fits[-1] if fits else _TIMES[0]


def plot(results: Results, names: list[str] | None, title: str | None) -> Figure:
    """The curves of results. Without names, some are chosen."""

    def read(own: Channel) -> _Curve:
        return _Curve(
            own.name,
            own.unit,
            lambda: results.values(own.name, own.unit),
            results.modes(own.name),
        )

    title = results.model if title is None else title
    columns = results.columns
    if len(results) == 0 or not columns:
        return Figure(title, _svg(title, ("time in s", _Axis(0, 0)), []), ("Nothing is recorded.",))
    if names is None:
        curves, notes = _chosen([read(own) for own in columns], 'results.plot(["name.*"])')
    else:
        wanted = set(names)
        curves, notes = [read(own) for own in columns if own.name in wanted], []
        if len(curves) > MOST:
            raise _too_many(len(curves))
    times = results.values("time") if "time" not in results else results.times
    unit, seconds = _clock(times)
    times = times / seconds
    axis = _Axis(float(times[0]), float(times[-1]), count=7)
    return _drawn(title, (f"time in {unit}", times, axis), curves, notes)


def _parts(table: NetlistTable, names: list[str]) -> list[_Curve]:
    """The columns of a table. A complex value becomes its size and its angle."""
    known, units = set(names), table.units

    def read(name: str) -> _Curve:
        return _Curve(name, units[name], lambda: table[name])

    curves = []
    for name in names:
        base = name[:-3]
        if name == f"{base}.im" and f"{base}.re" in known:
            continue
        if name != f"{base}.re" or f"{base}.im" not in known:
            curves.append(read(name))
            continue

        def size(base: str = base) -> _Floats:
            return np.hypot(table[f"{base}.re"], table[f"{base}.im"])

        def angle(base: str = base) -> _Floats:
            return np.degrees(np.arctan2(table[f"{base}.im"], table[f"{base}.re"]))

        curves.append(_Curve(f"|{base}|", units[name], size))
        curves.append(_Curve(f"angle of {base}", "deg", angle))
    return curves


def plot_table(table: NetlistTable, names: list[str] | None, title: str | None) -> Figure:
    """The columns of a table over the first one."""
    title = "Results of a netlist" if title is None else title
    first, *others = table.names
    along = table[first]
    if len(along) == 0:
        return Figure(title, _svg(title, (first, _Axis(0, 0)), []), ("The table is empty.",))
    if names is None:
        curves, notes = _chosen(_parts(table, others), 'table.plot(["name.*"])')
    else:
        curves, notes = _parts(table, [own for own in others if own in set(names)]), []
        if len(curves) > MOST:
            raise _too_many(len(curves))
    ends = float(along.min()), float(along.max())
    is_wide = first == "frequency" and 0 < 20 * ends[0] < ends[1]
    axis = _Decades(*ends) if is_wide else _Axis(*ends, count=7)
    return _drawn(title, (_named(first, table.units[first]), along, axis), curves, notes)


# --- Tables


def _table(head: Sequence[str], rows: Sequence[Sequence[str]]) -> str:
    """A table in HTML, and a note if it is cut."""
    notes = []
    if len(rows) > ROWS:
        notes.append(f"{ROWS} of {len(rows)} rows are shown.")
    if len(head) > COLUMNS:
        notes.append(f"{COLUMNS} of {len(head)} columns are shown.")

    def cells(kind: str, texts: Sequence[str]) -> str:
        cell = (f"<{kind}>{_words(_cut(own, 80))}</{kind}>" for own in texts[:COLUMNS])
        return f"<tr>{''.join(cell)}</tr>"

    body = "".join(cells("td", row) for row in rows[:ROWS])
    return (
        '<table class="tex2jax_ignore mathjax_ignore">'
        f"<thead>{cells('th', head)}</thead><tbody>{body}</tbody></table>{_paragraphs(notes)}"
    )


def show_table(table: NetlistTable) -> str:
    """A netlist's table: curves, or its values if there is one row."""
    if len(table) != 1:
        return plot_table(table, None, None)._repr_html_()
    units = table.units
    rows = [(name, _number(table[name][0], 6), units[name]) for name in table.names]
    return _table(("name", "value", "unit"), rows)


def show_faults(table: FaultTable) -> str:
    """The runs of a study with their values."""

    def short(text: str) -> str:
        try:
            return _number(float(text), 6)
        except ValueError:
            return text

    head, *rows = csv.reader(io.StringIO(table.to_csv()))
    rows = [[row[0] or "none", *map(short, row[1:])] for row in rows]
    # The reason is the last column and matters more than the last output.
    if len(head) > COLUMNS:
        head, rows = (
            [head[0], head[3], head[-1], *head[4:-1], *head[1:3]],
            [[row[0], row[3], row[-1], *row[4:-1], *row[1:3]] for row in rows],
        )
    return _table(head, rows)


# --- Models and runs


def show_model(
    name: str, svg: str | None, groups: Sequence[tuple[str, Sequence[Channel]]], notes: list[str]
) -> str:
    """The diagram of a model with what can be set, or lists if it has none."""
    if svg is not None:
        for kind, own in groups:
            if own and kind != "variable":
                listed = ", ".join(_named(_cut(one.name, 60), one.unit) for one in own[:10])
                more = f" and {len(own) - 10} more" if len(own) > 10 else ""
                notes.append(f"{kind.capitalize()}{'s' if len(own) > 1 else ''}: {listed}{more}.")
        return Figure(name, svg, tuple(notes))._repr_html_()
    known: set[str] = set()
    rows = []
    for kind, own in groups:
        # Inputs are variables too.
        rows += [(kind, one.name, one.unit) for one in own if one.name not in known]
        known.update(one.name for one in own)
    lists = _table(("", "name", "unit"), rows) if rows else ""
    return _paragraphs([f"{name} has no parts that a diagram could show.", *notes]) + lists


def show_simulation(simulation: Simulation, model: Callable[[], str]) -> str | None:
    """The motion of a run, or else its curves, or else its model."""
    try:
        results = simulation.results
    except Error:
        # Another thread uses it.
        return None
    if len(results) == 0:
        return model() + _paragraphs(["Nothing is recorded yet: `run()` starts the simulation."])
    try:
        motion = simulation.view()
    except Error as error:
        figure = results._repr_html_()
        # Most models have no mechanism.
        if error.code == "nothing-to-show" or figure is None:
            return figure
        return figure + _paragraphs([f"The motion is not shown: {error.message}."])
    return motion._repr_html_() + _paragraphs(["Its curves are in `results`."])
