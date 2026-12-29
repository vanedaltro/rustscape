"""Plain values that the package returns or takes."""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any, Literal

if TYPE_CHECKING:
    from collections.abc import Callable, Mapping, Sequence
    from pathlib import Path

    import numpy as np
    from numpy.typing import ArrayLike, NDArray

    from ._native import Network, Results, Simulation

    _Floats = NDArray[np.float64]
    _Complexes = NDArray[np.complex128]


@dataclass(frozen=True)
class Channel:
    """The name of a value with its declared unit and its SI unit."""

    name: str
    unit: str
    si_unit: str


@dataclass(frozen=True)
class Signature:
    """A function that the program must supply, with the units of its arguments
    and its result."""

    name: str
    arguments: tuple[str, ...]
    result: str


@dataclass(frozen=True)
class Place:
    """A place that a message is about, and what is there."""

    text: str
    file: str | None
    line: int | None
    column: int | None


@dataclass(frozen=True)
class Message:
    """An error, a warning or a note about a model."""

    severity: Literal["error", "warning", "note"]
    code: str | None
    message: str
    places: tuple[Place, ...]
    excerpt: str | None
    help: str | None
    text: str

    def __str__(self) -> str:
        """The message with its source line."""
        return self.text


@dataclass(frozen=True)
class ModelMessage:
    """Something that a program in Verilog-A or digital Verilog wrote.

    Ordinary output, as with `$display`, has its own line breaks; others have
    none at the end. `file` and `line` tell where the task stands, if this is
    known.
    """

    time: float
    level: Literal["output", "info", "warning", "error", "fatal"]
    text: str
    file: str | None
    line: int | None

    def __str__(self) -> str:
        """What it says."""
        return self.text


@dataclass(frozen=True)
class End:
    """One end of a link between a digital part, an analog part and pins.

    The methods make one; the fields are what they need.
    """

    kind: Literal["pin", "net", "levels", "threshold", "number"]
    name: str
    low: float = 0.0
    high: float = 0.0

    @staticmethod
    def pin(name: str) -> End:
        """A pin, which `MixedSimulation.exchange` drives or reads."""
        return End("pin", name)

    @staticmethod
    def net(path: str) -> End:
        """A net or variable of the digital part by its path, such as `top.pwm`."""
        return End("net", path)

    @staticmethod
    def levels(input: str, low: float, high: float) -> End:
        """An input of the analog part that has one of two values, in SI units."""
        return End("levels", input, low, high)

    @staticmethod
    def threshold(variable: str, rising: float, falling: float | None = None) -> End:
        """A variable of the analog part that is a level: one above `rising`, and
        zero below `falling`, in SI units. Without `falling`, both are the same."""
        return End("threshold", variable, rising if falling is None else falling, rising)

    @staticmethod
    def number(name: str) -> End:
        """A number in SI units: an input that gets the value of a digital vector or
        real number, or a variable that the digital part reads."""
        return End("number", name)


@dataclass(frozen=True)
class Edge:
    """A change of a pin.

    `time` is in picoseconds since the beginning of the run, and `pin` a position
    in `MixedModel.pins`.
    """

    time: int
    pin: int
    level: bool


@dataclass(frozen=True)
class Converter:
    """A converter that was inserted between nets of the analog and the digital
    part.

    `module` is what it is made of, and `rule` the `connectrules` that asked for it.
    `analog` and `digital` are the disciplines at its ends, `above` the net to which
    it belongs, and `below` the nets that it connects with that.
    """

    path: str
    module: str
    rule: str
    flow: Literal["to-digital", "to-analog", "both"]
    analog: str
    digital: str
    above: str
    below: tuple[str, ...]
    parameters: dict[str, str]


@dataclass(frozen=True)
class ModeChange:
    """A change of the active mode of a chart. `before` is `None` at the start."""

    time: float
    chart: str
    before: str | None
    after: str


@dataclass(frozen=True)
class EventSource:
    """How often a condition of a component caused an event."""

    description: str
    component: str
    place: str | None
    count: int


@dataclass(frozen=True)
class Summary:
    """What a run did so far. `elapsed` is the computing time in seconds."""

    model: str
    time: float
    steps: int
    rejected_steps: int
    newton_iterations: int
    factorisations: int
    events: int
    elapsed: float
    sources: list[EventSource]
    text: str

    def __str__(self) -> str:
        """The summary for people."""
        return self.text


@dataclass(frozen=True)
class EnergyAccount:
    """The energy of a component in joules, since the start of the run.

    Attributes:
        component: Its name; that of the model for the outermost component.
        absorbed: What it received through its nodes minus what it gave away.
        supplied: What it brought into the model, as a source does.
        stored: The increase of what is stored in it.
        dissipated: What was lost, usually as heat. What leaves through a thermal
            node is not lost.
        unresolved: What it received if it is not known how much is stored.
        exchanged: The size of all energy that passed its nodes in either
            direction. It tells which other numbers are only rounding errors.
        lost: What was lost, added up over the steps with a loss.
        gained: What came from nowhere, added up over the steps with a gain.
        lowest: The least value that `absorbed` had at any moment.
        mismatch: If losses were declared, how much they differ from
            `absorbed - stored`.
        resolved: Whether it is known how much is stored.
        heat: What left as heat through thermal nodes minus what entered there.
            It is a part of `absorbed` with the opposite sign.
    """

    component: str
    absorbed: float
    supplied: float
    stored: float
    dissipated: float
    unresolved: float
    exchanged: float
    lost: float
    gained: float
    lowest: float
    mismatch: float | None
    resolved: bool
    heat: float = 0.0


@dataclass(frozen=True)
class EnergyReport:
    """The energy accounts of all components, and what has none."""

    model: str
    accounts: list[EnergyAccount]
    left_out: list[str]


@dataclass(frozen=True)
class Reason:
    """One line of an `Explanation`.

    Attributes:
        kind: What it is. For a value: `equation`, `term`, `condition`,
            `variable`, `share`, `event` or `rate`. For a change: `state`,
            `input`, `parameter`, `event`, `signal` or `time`. For a slow stretch:
            `work`, `limit`, `event`, `failed` or `component`.
        name: The variable, term, equation or condition; empty if its text is too
            long to be useful.
        component: The component that it belongs to.
        place: Where it was written, or what it was made from.
        value: What it contributes, or its value, in SI units. For a condition 1
            if it holds and 0 if not.
        time: When it happened first, in seconds.
        count: How often it happened, or 0 if that has no meaning.
        variables: The variables to ask about next.
        level: 0, or more for reasons behind a `rate`.
        file: The file of the place, or an empty text.
        line: The line of the place, counted from one, or 0.
        column: The column of the place, counted from one, or 0.
    """

    kind: str
    name: str
    component: str
    place: str
    value: float | None
    time: float | None
    count: int
    variables: list[str]
    level: int = 0
    file: str = ""
    line: int = 0
    column: int = 0


@dataclass(frozen=True)
class Explanation:
    """Why a run did what it did. Numbers are in SI units; `print` shows all.

    Attributes:
        question: `value`, `change` or `slow`.
        name: The variable, or an empty text for a slow stretch.
        component: The component that the variable belongs to.
        unit: The unit in which the variable was declared.
        si_unit: The SI unit of the values.
        determination: What determines a value: `equation`, `group`, `state`,
            `event`, `input`, `parameter` or `signal`. Empty for the others.
        start: When the span begins, in seconds, or the moment of a value.
        end: When the span ends, in seconds, or the moment of a value.
        before: The value at the beginning of a span. For a slow stretch, the mean
            step before it.
        after: The value at the end. For a slow stretch, its mean step.
        remainder: What the contributions leave of the change, or the terms of
            the value.
        doubtful: Whether more than a tenth of a change is not explained.
        solved: Whether the terms add up to the value. If the equation cannot be
            solved for the variable, they add up to zero.
        reasons: For each kind the largest first.
        text: The answer for people.
    """

    question: str
    name: str
    component: str
    unit: str
    si_unit: str
    determination: str
    start: float
    end: float
    before: float | None
    after: float
    remainder: float
    doubtful: bool
    solved: bool
    reasons: list[Reason]
    text: str

    def __str__(self) -> str:
        """The answer for people."""
        return self.text


@dataclass(frozen=True)
class Quantity:
    """The value of a variable in SI units."""

    name: str
    unit: str
    value: float


@dataclass(frozen=True)
class EquationCheck:
    """How well an equation holds at an operating point."""

    component: str
    text: str
    error: float
    relative_error: float
    satisfied: bool


@dataclass(frozen=True)
class OperatingPoint:
    """A point at which a model rests.

    `simulation` stands there and can be analysed or run. `rates` are the
    rates of change of all states, which should be nearly zero.
    """

    simulation: Simulation
    satisfied: bool
    equations: list[EquationCheck]
    rates: list[Quantity]


@dataclass(frozen=True)
class Unknown:
    """An input or adjustable parameter to solve for.

    Args:
        name: Its name.
        guess: Where the search begins; the present value if it is not given.
        bounds: Its lowest and highest value.
    """

    name: str
    guess: float | None = None
    bounds: tuple[float, float] = (float("-inf"), float("inf"))


@dataclass(frozen=True, eq=False)
class Measurement:
    """Measured values of a variable in SI units.

    Args:
        output: The name of the variable.
        times: When it was measured, in seconds.
        values: What was measured at each time.
        deviation: The standard deviation of the noise. It is needed to weigh
            variables with different units against each other.
    """

    output: str
    times: ArrayLike
    values: ArrayLike
    deviation: float | None = None


@dataclass(frozen=True, eq=False)
class StateSpace:
    """A linear model `der(x) = a x + b u`, `y = c x + d u`."""

    states: list[Channel]
    inputs: list[Channel]
    outputs: list[Channel]
    a: _Floats
    b: _Floats
    c: _Floats
    d: _Floats


@dataclass(frozen=True, eq=False)
class Descriptor:
    """A linear model with all variables of the equations:
    `e der(x) = a x + b u`, `y = c x + d u`."""

    variables: list[Channel]
    inputs: list[Channel]
    outputs: list[Channel]
    e: _Floats
    a: _Floats
    b: _Floats
    c: _Floats
    d: _Floats


@dataclass(frozen=True)
class NoiseSource:
    """A source of noise in a model.

    `component` is empty for the model itself. `label` is the name of the source
    if it has no label.
    """

    component: str
    label: str


@dataclass(frozen=True, eq=False)
class NoiseSpectrum:
    """The density of the noise at an output, at frequencies in Hz.

    Densities are for positive frequencies only, in the square of the SI unit for
    each hertz. `input_density` at an input would cause that of the output; it is
    infinite where the input has no effect. `contributions` has a row for each
    source and a column for each frequency.
    """

    frequencies: _Floats
    output: Channel
    input: Channel | None
    density: _Floats
    input_density: _Floats | None
    sources: list[NoiseSource]
    contributions: _Floats


@dataclass(frozen=True, eq=False)
class NoiseTotal:
    """The noise at an output between two frequencies in Hz.

    `rms` is the root of the mean square in the SI unit of the output, `power` the
    mean square, and `powers` what each source adds to it.
    """

    band: tuple[float, float]
    output: Channel
    rms: float
    power: float
    sources: list[NoiseSource]
    powers: _Floats


@dataclass(frozen=True)
class DigitalSignal:
    """A net, a variable or a named event of a design in digital Verilog.

    `kind` is the word that declares it, such as `wire` or `reg`. `width` is the
    number of bits, that of one element for an array, or 0 for real numbers and
    events. `range` has the first and the last index of a vector, `elements` those
    of an array.
    """

    name: str
    kind: str
    width: int
    is_signed: bool
    range: tuple[int, int] | None
    elements: tuple[int, int] | None


@dataclass(frozen=True, eq=False)
class Trace:
    """Every recorded change of a net or variable, with the first value.

    `values` are not a number where some bits are unknown. `bits` has the highest
    bit first and is empty for real numbers. A named event has a time for each
    time it happened, with the value 1.
    """

    times: _Floats
    values: _Floats
    bits: list[str]


@dataclass(frozen=True, eq=False)
class FrequencyResponse:
    """The response of an output at frequencies in Hz.

    `gain_db` is in decibels and `phase` in degrees without jumps.
    """

    frequencies: _Floats
    real: _Floats
    imaginary: _Floats
    gain_db: _Floats
    phase: _Floats

    @property
    def values(self) -> NDArray[np.complex128]:
        """The response as complex numbers."""
        result: NDArray[np.complex128] = self.real + 1j * self.imaginary
        return result


@dataclass(frozen=True)
class NetworkFile:
    """What a part such as `rf.two_port` does.

    With `hold`, the values at the ends of the network also count beyond its frequencies,
    where the analysis fails otherwise. `temperature` is that of a passive network without
    noise data in K.
    """

    network: Network
    hold: bool = False
    temperature: float | None = None


@dataclass(frozen=True, eq=False)
class Stability:
    """The stability of a two-port at frequencies in Hz.

    `k` is the factor of Rollett and `delta` the size of the determinant of the
    S-parameters. If `mu` is above 1, no passive parts at the ports can cause oscillation
    at that frequency; `mu_source` says the same from the other side. `available_gain` is
    the largest gain with both ports matched, NaN if `mu` is not above 1, and
    `stable_gain` is `|S21/S12|`. Gains are ratios of powers.
    """

    frequencies: _Floats
    k: _Floats
    delta: _Floats
    mu: _Floats
    mu_source: _Floats
    available_gain: _Floats
    stable_gain: _Floats


@dataclass(frozen=True, eq=False)
class NoiseParameters:
    """The noise that a two-port adds at frequencies in Hz, for a source with 290 K.

    `figure` is the noise figure in decibels for a source with the reference of the port,
    and `minimum_figure` that for the best source. `minimum` is the latter as a ratio,
    `best_source` the reflection of the best source, and `resistance` the equivalent noise
    resistance in ohms.
    """

    frequencies: _Floats
    figure: _Floats
    minimum_figure: _Floats
    minimum: _Floats
    best_source: _Complexes
    resistance: _Floats


@dataclass(frozen=True)
class TimeModel:
    """A component for runs over time, as `str` gives it too.

    `error` is the largest difference of an S-parameter from what the component stands
    for, at the frequency `worst` in Hz. `states` counts its states, and `delays` has the
    delay of each mode of a line in seconds.
    """

    text: str
    error: float
    worst: float
    states: int
    delays: list[float]

    def __str__(self) -> str:
        return self.text


@dataclass(frozen=True)
class Board:
    """A board with strips.

    `height` is the thickness of the board in metres, or the distance of both planes for
    strip lines. `thickness` is that of the metal, 0 for a very thin one, `conductivity`
    is in S/m, and `roughness` is the effective value in metres.
    """

    permittivity: float
    height: float
    thickness: float = 0.0
    loss_tangent: float = 0.0
    conductivity: float = float("inf")
    roughness: float = 0.0


@dataclass(frozen=True)
class LineWave:
    """What a wave on a line does at one frequency.

    `impedance` is in ohms and without losses, and `permittivity` the effective one.
    `conductor` and `dielectric` are the attenuation by the metal and by the board in
    nepers for each metre; one neper is 8.686 dB. `wavelength` is in metres.
    """

    impedance: float
    permittivity: float
    conductor: float
    dielectric: float
    wavelength: float


@dataclass(frozen=True)
class Drive:
    """A wave for an input: `mean + amplitude cos(2 pi frequency t + phase)`.

    Values are in the SI unit of the input, and `phase` is in radians. Several waves for
    one input are added.
    """

    input: str
    amplitude: float
    frequency: float
    phase: float = 0.0
    mean: float = 0.0


@dataclass(frozen=True)
class PeriodicAccuracy:
    """How well a periodic state was computed.

    Each error is relative to how far a variable moves, with the name of the variable
    where it is, or None if it is not known: `omitted` is the largest amplitude among the
    harmonics that were left out, `truncation` how much they would change those that were
    kept, `aliasing` how much more moments in a period would change them, and `highest`
    the amplitude of the highest harmonics that were kept. `residual` is the largest error
    of an equation, relative to its terms, and 0 if all hold within the tolerance.
    """

    omitted: tuple[float, str] | None
    truncation: tuple[float, str] | None
    aliasing: tuple[float, str] | None
    highest: tuple[float, str]
    residual: float


@dataclass(frozen=True)
class Followed:
    """The largest difference of a run from a periodic state in its `first` and in its
    `last` period, relative to how far a variable moves, each with that variable."""

    first: tuple[float, str]
    last: tuple[float, str]


@dataclass(frozen=True, eq=False)
class Sample:
    """What a sweep found for one combination of values.

    `outputs` are the values at the end of the run, `results` the whole run if it
    was to be kept, and `value` what the function of `sweep_with` returned. A
    sample that failed has its `error`.
    """

    index: int
    values: dict[str, float]
    status: Literal["done", "failed", "cancelled"]
    outputs: dict[str, float] | None
    results: Results | None
    value: Any
    error: BaseException | None


@dataclass(frozen=True)
class FaultParameter:
    """A parameter of a fault, with the value that it has if none is chosen."""

    name: str
    value: str
    description: str


@dataclass(frozen=True)
class Fault:
    """A fault that a part of a model states.

    `name` includes the part, such as `lamp.burnt`. If it `grows`, it can take the
    time `growth` to become complete.
    """

    name: str
    description: str
    grows: bool
    parameters: list[FaultParameter]


@dataclass(frozen=True)
class FaultChange:
    """The begin of a fault, or its end if `began` is false."""

    fault: str
    time: float
    began: bool


@dataclass(frozen=True)
class InputChange:
    """A change of an input or an adjustable parameter during a run, at a time in
    seconds, to a value in its SI unit."""

    time: float
    name: str
    value: float


@dataclass(frozen=True)
class Pose:
    """Where a body is and how it is turned.

    `position` is the place of its origin in m, with z upwards, and `turn` a unit
    quaternion with the real part first.
    """

    position: tuple[float, float, float]
    turn: tuple[float, float, float, float]


@dataclass(frozen=True, eq=False)
class Picture:
    """A run at one moment, from a `Watch`.

    `places` are in the order of `Watch.bodies` and `values`, in SI units, in that
    of `Watch.variables`. `behind` is how many seconds of the clock the run is behind
    its pace. A run that is `resting` is not being advanced. `number` counts the
    pictures of the run from one; some are missing for whoever is too slow for them.
    """

    time: float
    places: list[Pose]
    values: _Floats
    behind: float
    state: Literal["running", "paused", "resting"]
    number: int


@dataclass(frozen=True, eq=False)
class FaultCase:
    """One run of a study of faults.

    `faults` is the text that was given, empty for the healthy run. `values` are
    the outputs. `began` is when a fault first began, and `ended` when the last one
    ended, if none was active at the end. `results` is the whole run if it was to be
    kept. A run that failed has its `error`.
    """

    faults: str
    status: Literal["done", "failed", "cancelled"]
    values: dict[str, float] | None
    began: float | None
    ended: float | None
    changes: list[FaultChange]
    results: Results | None
    error: BaseException | None


@dataclass(frozen=True, eq=False)
class AssemblyPart:
    """A part of a STEP file that has solids.

    Texts and options use its `name`, such as `bolt#2`. `bodies` are the uses of it
    in the assembly. `volume_error` says how much of the volume may be wrong.
    `inertia` is about the `centre`, as a matrix. What is not known is None: the mass
    without a density, and all numbers if there is a `problem`.
    """

    name: str
    bodies: list[str]
    solids: int
    volume: float | None
    volume_error: float | None
    mass: float | None
    centre: tuple[float, float, float] | None
    inertia: _Floats | None
    problem: Message | None


@dataclass(frozen=True)
class AssemblyFeature:
    """A hole, a pin or a flat face, as its part sees it.

    `position` is its middle, and `axis` the direction of its axis or out of the
    face. A flat face has an `area`, and the others a `radius` and a `length`.
    """

    kind: Literal["hole", "pin", "flat"]
    position: tuple[float, float, float]
    axis: tuple[float, float, float]
    radius: float | None
    length: float | None
    area: float | None


@dataclass(frozen=True, eq=False)
class AssemblyBody:
    """One use of a part, which is a body of the mechanism.

    `path` has the names in the file, with `/` between them. The columns of
    `rotation` are the axes of the part in the whole file.
    """

    name: str
    path: str
    part: str
    position: tuple[float, float, float]
    rotation: _Floats


@dataclass(frozen=True)
class AssemblyJoint:
    """A joint that the shapes of two bodies suggest.

    `others` are kinds that the shapes permit too. If it is `clear`, nothing speaks
    against accepting it without a look. `position` is on its axis.
    """

    kind: Literal["revolute", "prismatic", "cylindrical", "fixed"]
    others: list[str]
    confidence: Literal["high", "medium", "low"]
    clear: bool
    reason: str
    bodies: tuple[str, str]
    position: tuple[float, float, float]
    axis: tuple[float, float, float]


@dataclass(frozen=True)
class JointChoice:
    """A joint that the program wants.

    `joint` is its place in `Assembly.joints`, counted from zero. It can become
    another `kind` than the proposed one, and get a `name`.
    """

    joint: int
    name: str | None = None
    kind: Literal["revolute", "prismatic", "cylindrical", "fixed"] | None = None


@dataclass(frozen=True)
class AssemblyChange:
    """A difference between a STEP file and the text that was made from it."""

    kind: Literal["added", "removed", "reshaped", "moved", "renamed"]
    bodies: list[str]
    text: str


@dataclass(frozen=True)
class AssemblyText:
    """A mechanism in Scape, as `str` gives it too, with what there is to say.

    `changes` is what an update found to be different in the file.
    """

    text: str
    changes: list[AssemblyChange]
    messages: list[Message]

    def __str__(self) -> str:
        return self.text


@dataclass(frozen=True, eq=False)
class Sensitivities:
    """Outputs at some times, and their derivatives.

    `values` has a row for each time and a column for each output. `slopes` has
    the derivatives with the parameter as third index.
    """

    times: _Floats
    outputs: list[Channel]
    parameters: list[Channel]
    values: _Floats
    slopes: _Floats
    warnings: list[Message]

    def of(self, output: str, parameter: str) -> _Floats:
        """The derivatives of an output by a parameter at each time."""
        column = _index(self.outputs, output)
        result: _Floats = self.slopes[:, column, _index(self.parameters, parameter)]
        return result


def _index(channels: Sequence[Channel], name: str) -> int:
    names = [channel.name for channel in channels]
    if name not in names:
        raise KeyError(f"there is no {name!r}; there are {', '.join(names)}")
    return names.index(name)


@dataclass(frozen=True)
class Estimate:
    """A parameter that was found.

    `deviation` is its standard deviation, and `interval` contains the true value
    with the wanted confidence, if the measurements tell.
    """

    name: str
    unit: str
    value: float
    deviation: float | None
    interval: tuple[float, float] | None
    is_at_bound: bool


@dataclass(frozen=True)
class Residual:
    """A measured value and the computed one.

    `trial` and `measurement` count from zero.
    """

    trial: int
    measurement: int
    time: float
    measured: float
    computed: float


@dataclass(frozen=True)
class FitProgress:
    """How far a fit has come: the best parameters so far, by name and in SI units,
    their sum of squares, and how often all runs were computed."""

    evaluations: int
    sum_of_squares: float
    values: dict[str, float]


@dataclass(frozen=True, eq=False)
class Fit:
    """The parameters that agree best with measurements."""

    parameters: list[Estimate]
    covariance: _Floats
    residuals: list[Residual]
    sum_of_squares: float
    evaluations: int
    converged: bool
    warnings: list[Message]

    def __getitem__(self, name: str) -> float:
        """The value that was found for a parameter."""
        for own in self.parameters:
            if own.name == name:
                return own.value
        raise KeyError(name)


@dataclass(frozen=True)
class CouplerError:
    """The largest error of a coupler during a run in pieces, in SI units, and the
    largest value of the same kind at its ends."""

    name: str
    error: float
    largest: float


@dataclass(frozen=True, eq=False)
class SplitRun:
    """A complete run of a model in pieces.

    `warnings` are problems that did not prevent the run, beside those of the model.
    """

    results: Results
    couplers: list[CouplerError]
    warnings: list[Message]
    text: str

    def __str__(self) -> str:
        return self.text


@dataclass(frozen=True)
class SplitPlace:
    """A component that a coupler could replace.

    `gain` says how many times faster the run would be with this coupler alone, if
    `delay_time` is chosen so that the error is about one percent.
    """

    component: str
    coupler: str
    delay_time: float
    error: float
    largest: float
    gain: float


@dataclass(frozen=True)
class SplitPlaces:
    """Places where a model could be split.

    `together` names those that should be replaced together, for a run that is `gain`
    times faster. It is empty if nothing is to be gained, and `reason` says why.
    """

    places: list[SplitPlace]
    together: list[str]
    gain: float
    reason: str | None
    text: str

    def __str__(self) -> str:
        return self.text


@dataclass(frozen=True)
class Part:
    """Something that is chosen as a whole, such as a motor from a catalogue.

    Args:
        name: Its name.
        values: Parameters and inputs with their values in SI units.
        settings: Parameters with texts as values, such as `{"R": "4.7 kOhm"}`.
            They need `Project.optimise`.
    """

    name: str
    values: Mapping[str, float] = field(default_factory=dict)
    settings: Mapping[str, str] = field(default_factory=dict)


@dataclass(frozen=True)
class DesignParameter:
    """Something that can be chosen. Use the methods below to make one.

    `guess` is where the first search begins; the present value if it is not
    given. For parts, it is the name of one.
    """

    name: str
    kind: Literal["between", "whole", "list", "parts"]
    values: tuple[Any, ...]
    guess: float | str | None = None

    @staticmethod
    def between(
        name: str, lower: float, upper: float, *, guess: float | None = None
    ) -> DesignParameter:
        """Any value from one to another, in SI units."""
        return DesignParameter(name, "between", (lower, upper), guess)

    @staticmethod
    def whole(name: str, lower: int, upper: int, *, guess: int | None = None) -> DesignParameter:
        """A whole number from one to another."""
        return DesignParameter(name, "whole", (lower, upper), guess)

    @staticmethod
    def list(
        name: str, values: Sequence[float], *, guess: float | None = None
    ) -> DesignParameter:
        """One of some values in SI units."""
        return DesignParameter(name, "list", tuple(values), guess)

    @staticmethod
    def parts(name: str, parts: Sequence[Part], *, guess: str | None = None) -> DesignParameter:
        """One of some parts. The name is only a name for this choice."""
        return DesignParameter(name, "parts", tuple(parts), guess)


@dataclass(frozen=True)
class Measure:
    """A number that sums up a run, in SI units. Use the methods below to make one."""

    kind: Literal["end", "largest", "smallest", "mean", "integral", "reaches"]
    name: str
    level: float = 0.0
    way: Literal["either", "rising", "falling"] = "either"

    @staticmethod
    def end(name: str) -> Measure:
        """The value of a variable or adjustable parameter at the end of the run."""
        return Measure("end", name)

    @staticmethod
    def largest(name: str) -> Measure:
        """Its largest value at any time, also between the steps."""
        return Measure("largest", name)

    @staticmethod
    def smallest(name: str) -> Measure:
        """Its smallest value at any time."""
        return Measure("smallest", name)

    @staticmethod
    def mean(name: str) -> Measure:
        """Its mean over the time of the run."""
        return Measure("mean", name)

    @staticmethod
    def integral(name: str) -> Measure:
        """Its integral over the time of the run."""
        return Measure("integral", name)

    @staticmethod
    def reaches(
        name: str, level: float, way: Literal["either", "rising", "falling"] = "either"
    ) -> Measure:
        """The time in seconds at which it first meets a value."""
        return Measure("reaches", name, level, way)


@dataclass(frozen=True)
class Goal:
    """What a design is for.

    Args:
        measure: A `Measure`, or a function that gets the finished `Simulation` and
            returns a number. With a function, the search has no derivatives and
            needs many more runs. Several threads call it.
        large: Whether it shall be large and not small.
        over: Whether the worst of several cases counts, or their mean.
        in_case: The only case that counts.
    """

    measure: Measure | Callable[[Simulation], float]
    large: bool = False
    over: Literal["worst", "mean"] = "worst"
    in_case: str | None = None


@dataclass(frozen=True)
class Limit:
    """What must hold for a design.

    Args:
        measure: A `Measure` or a function, as for a `Goal`.
        lower: Its lowest value, if it has one.
        upper: Its highest value, if it has one.
        tolerance: How far it may be beyond nevertheless; by default a part of 1e-5
            of the value.
        only_in: The only case for which this must hold; all if it is not given.
    """

    measure: Measure | Callable[[Simulation], float]
    lower: float | None = None
    upper: float | None = None
    tolerance: float | None = None
    only_in: str | None = None


@dataclass(frozen=True)
class SearchProgress:
    """How far a search has come.

    `runs` have ended, of which `failed` gave nothing. `goal` is the first goal of
    the best design so far, `kept` says whether this keeps all limits, and `design`
    has its parameters by name, with the names of parts. Both are `None` before the
    first design, and `goal` also if it is a time that never came.
    """

    runs: int
    failed: int
    goal: float | None
    kept: bool
    design: dict[str, float | str] | None


@dataclass(frozen=True)
class Reading:
    """What was measured in one case.

    `value` is `None` if a variable never met the value whose time was asked for.
    `time` is when an extreme or a crossing was.
    """

    value: float | None
    time: float | None


@dataclass(frozen=True)
class Neighbour:
    """A design in which only one parameter differs.

    `value` is that of this parameter, or the number of the part from 0 on. `goals`
    is empty if a run failed.
    """

    value: float
    part: str | None
    goals: list[float]
    kept: bool


@dataclass(frozen=True)
class FoundParameter:
    """A parameter of a design that was found.

    `value` is in SI units; for a choice of parts, it is the number of the part from
    0 on, and `part` its name. `at` says that it is at an end of its range. `slopes`
    says how much each goal changes for each unit of the parameter; it is empty for
    whole numbers, lists and parts, which have `neighbours` instead, and if a goal is
    a time that never came.
    """

    name: str
    unit: str
    value: float
    part: str | None
    at: Literal["lowest", "highest"] | None
    slopes: list[float]
    neighbours: list[Neighbour]


@dataclass(frozen=True)
class FoundGoal:
    """A goal of a design that was found.

    `case` is the position of the case that `value` belongs to, or `None` for a
    mean. `readings` has the measure in each case.
    """

    value: float | None
    case: int | None
    readings: list[Reading]


@dataclass(frozen=True)
class FoundLimit:
    """A limit of a design that was found.

    `margin` is how far the measure is from a value that is not allowed, in the case
    with this position, or below zero if it is beyond. `decides` says that the goal
    would be better without this limit, and `price` how much the first goal changes
    for each unit by which the value of the limit grows, if this is known.
    """

    text: str
    readings: list[Reading]
    kept: bool
    case: int
    margin: float | None
    decides: bool
    price: float | None


@dataclass(frozen=True)
class FoundDesign:
    """A design that was found. `design["R"]` is the value of a parameter, or the
    name of the part that was chosen."""

    parameters: list[FoundParameter]
    goals: list[FoundGoal]
    limits: list[FoundLimit]
    kept: bool

    @property
    def values(self) -> dict[str, float | str]:
        """All parameters by name."""
        return {own.name: own.value if own.part is None else own.part for own in self.parameters}

    def __getitem__(self, name: str) -> float | str:
        return self.values[name]


@dataclass(frozen=True)
class FailedDesign:
    """A design that could not be computed, with the position of the case."""

    design: dict[str, float | str]
    case: int
    errors: list[Message]


@dataclass(frozen=True)
class Optimum:
    """The answer to a question about a design, in SI units.

    `designs` has the best design, or a curve for two goals. If no design keeps all
    limits, it is the one that comes closest, and `conflict` has the positions of
    limits that cannot all be kept together.

    `ending` says why the search ended: all was computed, nothing better was found,
    `runs` were used up, or somebody stopped it. `coverage` is `all` if every one of
    the `combinations` was computed, so that no better design exists, `each` if the
    best continuous parameters were searched for each, and `searched` otherwise.
    `reached` of the `starts` searches ended at a design as good as the answer.
    """

    designs: list[FoundDesign]
    conflict: list[int]
    ending: Literal["complete", "settled", "runs-used", "stopped"]
    coverage: Literal["searched", "all", "each"]
    combinations: int | None
    starts: int
    reached: int
    runs: int
    failed: int
    failures: list[FailedDesign]
    notes: list[Message]
    text: str

    @property
    def best(self) -> FoundDesign:
        """The best design; with two goals, that with the best first goal."""
        return self.designs[0]

    @property
    def kept(self) -> bool:
        """Whether the best design keeps all limits."""
        return self.best.kept

    def __str__(self) -> str:
        return self.text


@dataclass(frozen=True)
class TestDeviation:
    """A moment at which a run was too far from a stored curve, in the unit of the
    `TestCheck`. The `difference` is what is left if times may differ as the test
    allows."""

    __test__ = False  # for pytest

    time: float
    stored: float
    value: float
    difference: float


@dataclass(frozen=True)
class TestCheck:
    """One thing that a test wanted, and what came.

    `text` is that of the file, such as `max(T) <= 80 degC`, at `line` and `column`.
    `value`, `lower` and `upper` are in `unit`, and times in seconds. `value` is the
    measure, which is None for a time that never came, or where the run first left the
    stored curve. `first` and `largest` are the first and the largest difference from
    it, and `ends` the times at which the stored curve and the run end, if they
    differ. `updated` says that the curve was stored and not compared. `message` says
    all this in words.
    """

    __test__ = False  # for pytest

    kind: Literal["limit", "curve", "error"]
    text: str
    line: int
    column: int
    status: Literal["passed", "failed", "broken"]
    variable: str
    unit: str
    lower: float | None
    upper: float | None
    value: float | None
    time: float | None
    first: TestDeviation | None
    largest: TestDeviation | None
    ends: tuple[float, float] | None
    updated: bool
    message: str


@dataclass(frozen=True)
class TestRun:
    """One run of a test, in one of its cases if it has some.

    `status` is `broken` if it could not run, which `messages` explain. `line` and
    `column` are those of its name, and `seconds` says how long it took.
    """

    __test__ = False  # for pytest

    test: str
    case: str | None
    line: int
    column: int
    status: Literal["passed", "failed", "broken"]
    checks: list[TestCheck]
    messages: list[Message]
    seconds: float


@dataclass(frozen=True)
class TestFile:
    """The runs of a file with tests.

    `messages` are the mistakes of the file, because of which none of its tests ran.
    `unused` are files with stored curves that no test uses.
    """

    __test__ = False  # for pytest

    path: Path
    runs: list[TestRun]
    messages: list[Message]
    unused: list[Path]
