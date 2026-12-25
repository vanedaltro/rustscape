"""Models that are built in Python."""

from __future__ import annotations

import inspect
import math

import numpy as np
import pytest

from rustscape import Error
from rustscape import build as b
from rustscape.build import Component, Definition, Domain, Library, der


def electrical(library: Library) -> Domain:
    return library.domain(
        "electrical", across={"v": "V"}, through={"i": "A"}, reference="add a ground"
    )


def two_pole(library: Library, domain: Domain, name: str) -> tuple[Component, b.Expr, b.Expr]:
    """A component with two nodes, its voltage and its current."""
    own = library.component(name)
    p, n = own.node("p", domain), own.node("n", domain)
    voltage, current = own.variable("v", "V"), own.branch("i", "i", p, n)
    own.equation(voltage, p["v"] - n["v"])
    return own, voltage, current


def circuit(library: Library) -> Definition:
    """A source of 10 V that charges a capacitor through a resistor."""
    domain = electrical(library)
    resistor, v, i = two_pole(library, domain, "resistor")
    resistor.equation(v, resistor.parameter("R", 1, "kOhm") * i)
    capacitor, v, i = two_pole(library, domain, "capacitor")
    capacitor.equation(i, capacitor.parameter("C", 1, "uF") * der(v))
    source, v, i = two_pole(library, domain, "source")
    source.equation(v, source.parameter("V", 10, "V"))
    whole = library.component("circuit")
    r = whole.child("r", resistor.finish(), R=b.quantity(2, "kOhm"))
    c, s = whole.child("c", capacitor.finish()), whole.child("s", source.finish())
    whole.target(c, "v", b.quantity(0, "V"), priority="high")
    whole.connect(s.node("p"), r.node("p"))
    whole.connect(r.node("n"), c.node("p"))
    whole.connect(c.node("n"), s.node("n"))
    whole.connect_reference(s.node("n"))
    drop = whole.variable("drop", "V")
    whole.equation(drop, r.value("v"))
    level = whole.variable("level", "V")
    whole.equation(level, c.node("p")["v"])
    return whole.finish()


def test_a_circuit() -> None:
    library = Library()
    model = library.model(circuit(library))
    assert model.name == "circuit" and repr(model) == "<rustscape.Model circuit>"
    simulation = model.compile(adjustable=["r.R"]).simulate(stop=4e-3, energy=True)
    simulation.run()
    level = 10 * (1 - math.exp(-2))
    assert simulation.value("c.v") == pytest.approx(level, rel=1e-5)
    assert simulation.value("level") == pytest.approx(level, rel=1e-5)
    assert simulation.value("drop") == pytest.approx(10 - level, rel=1e-4)
    accounts = {own.component: own for own in simulation.energy().accounts}
    assert accounts["c"].stored == pytest.approx(0.5e-6 * level**2, rel=1e-3)
    assert accounts["r"].heat == 0.0


def test_heat_that_goes_on() -> None:
    """A heater of 50 W on a body of 100 J/K that starts at 0 K."""
    library = Library()
    domain = library.domain("thermal", across={"T": "K"}, through={"Q": "W"})
    heater = library.component("heater")
    node = heater.node("n", domain)
    flow = heater.branch("Q", "Q", node, None)
    heater.equation(flow, b.quantity(-50, "W"))
    body = library.component("body")
    node = body.node("n", domain)
    flow = body.branch("Q", "Q", node, None)
    body.equation(flow, b.quantity(100, "J/K") * der(node["T"]))
    whole = library.component("circuit")
    a, c = whole.child("heater", heater.finish()), whole.child("body", body.finish())
    whole.connect(a.node("n"), c.node("n"))
    simulation = library.model(whole.finish()).compile().simulate(stop=2.0, energy=True)
    simulation.run()
    accounts = {own.component: own for own in simulation.energy().accounts}
    assert accounts["heater"].heat == pytest.approx(100, rel=1e-6)
    assert accounts["heater"].supplied == pytest.approx(100, rel=1e-6)
    assert accounts["body"].heat == pytest.approx(-100, rel=1e-6)
    assert accounts["body"].stored == pytest.approx(100, rel=1e-6)


def test_events_and_charts() -> None:
    library = Library()
    ball = library.component("heater")
    warmth = ball.variable("T", "K", initial=300)
    count = ball.discrete("count")
    mode = ball.chart(
        "mode",
        {
            "heating": [(der(warmth), b.quantity(10, "K/s"))],
            "resting": [(der(warmth), b.quantity(-5, "K/s"))],
        },
        [
            ("heating", "resting", warmth > b.quantity(310, "K")),
            ("resting", "heating", warmth < b.quantity(305, "K")),
        ],
        entry={"heating": [(count, b.previous(count) + 1)]},
    )
    is_warm = ball.variable("is_warm")
    ball.equation(is_warm, b.select((mode == 1) & (warmth > b.quantity(300, "K")), 1, 0))
    simulation = library.model(ball.finish()).compile().simulate(stop=2.4)
    simulation.run()
    # Up to 310 K at 1 s, down to 305 K at 2 s, then up again.
    assert simulation.value("T") == pytest.approx(309, abs=1e-4)
    changes = simulation.results.mode_changes
    assert [(own.before, own.after) for own in changes if own.before] == [
        ("heating", "resting"),
        ("resting", "heating"),
    ]
    assert [own.time for own in changes if own.before] == pytest.approx([1, 2], abs=1e-6)
    assert simulation.results.modes("mode") == ["heating", "resting"]
    assert simulation.value("is_warm") == 0


def test_a_clause_assigns_at_events() -> None:
    library = Library()
    own = library.component("steps")
    state = own.discrete("state", initial=5)
    own.clause(
        [
            (None, [(state, 1)]),
            (b.time() > b.quantity(1, "s"), [(state, b.previous(state) + 10)]),
            (b.time() > b.quantity(2, "s"), [(state, 0)]),
        ]
    )
    simulation = library.model(own.finish()).compile().simulate(stop=3)
    simulation.advance_to(0.5)
    assert simulation.value("state") == 1
    simulation.advance_to(1.5)
    assert simulation.value("state") == 11
    simulation.run()
    assert simulation.value("state") == 0


@pytest.mark.parametrize(
    ("expression", "expected"),
    [
        (lambda x: 3 - x, 1.0),
        (lambda x: 3 / x, 1.5),
        (lambda x: x**3 - 2**x, 4.0),
        (lambda x: (7 % x) + (x % 1.5), 1.5),
        (lambda x: -x + abs(-x) + +x, 2.0),
        (lambda x: np.float64(3) * x, 6.0),
        (lambda x: b.sqrt(x + 2) + b.atan2(0, x), 2.0),
        (lambda x: b.minimum(x, 1) + b.maximum(x, 4), 5.0),
        (lambda x: b.select(~(x > 3) | (x == 7), x, 0), 2.0),
        (lambda x: b.floor(x + 0.5) + b.ceil(x + 0.5) + b.sign(-x), 4.0),
        (lambda x: b.log(b.exp(x)) + b.log10(100) + b.erf(0), 4.0),
    ],
)
def test_operators(expression, expected) -> None:  # type: ignore[no-untyped-def]
    library = Library()
    own = library.component("numbers")
    x, y = own.parameter("x", 2), own.variable("y")
    own.equation(y, expression(x))
    simulation = library.model(own.finish()).compile().simulate()
    simulation.start()
    assert simulation.value("y") == pytest.approx(expected, abs=1e-12)


def test_arrays_and_tables() -> None:
    library = Library()
    table = library.table([([0, 1, 2], "A")], ([0, 10, 40], "V"), extrapolation="nearest")
    plane = library.table([([0, 1], "1"), ([0, 1], "1")], ([[0, 1], [2, 3]], "1"))
    own = library.component("lookup")
    volts, both = own.variable("volts", "V"), own.variable("both")
    pair = own.variable("pair", "V", size=2)
    own.equation(volts, table(b.quantity(1.5, "A")))
    own.equation(both, plane(0.5, 1))
    own.equation(pair, b.array([[volts], [2 * volts]]))
    assert repr(table) == "<rustscape.build.Table with 1 coordinates>"
    simulation = library.model(own.finish()).compile().simulate()
    simulation.start()
    assert simulation.value("volts") == pytest.approx(25)
    assert simulation.value("both") == pytest.approx(2)
    assert simulation.value("pair[1, 0]") == pytest.approx(50)
    with pytest.raises(Error, match="shape"):
        library.table([([0, 1], "A")], ([0, 1, 2], "V"))


def test_operators_with_memory() -> None:
    library = Library()
    own = library.component("memory")
    ramp = own.input("u", "V", 2)
    seconds = b.quantity(1, "s")
    total = own.integral("total", ramp, b.quantity(1, "V*s"))
    recent = own.moving_integral("recent", ramp, seconds)
    late = own.delay("late", total, seconds, history=b.quantity(0, "V*s"))
    out = own.variable("out", "V*s")
    own.equation(out, total + recent + late)
    own.last_crossing("crossing", total - b.quantity(3, "V*s"), "rising")
    simulation = library.model(own.finish()).compile().simulate(stop=3)
    simulation.run()
    # total = 1 + 2 t, recent = 2 and late = 1 + 2 (t - 1).
    assert simulation.value("total") == pytest.approx(7, rel=1e-5)
    assert simulation.value("recent") == pytest.approx(2, rel=1e-4)
    assert simulation.value("late") == pytest.approx(5, rel=1e-4)
    assert simulation.value("crossing") == pytest.approx(1, rel=1e-5)


def test_a_mistake_names_the_line_of_the_program() -> None:
    library = Library()
    own = library.component("wrong")
    x = own.variable("x", "V")
    line = inspect.currentframe().f_lineno + 2  # type: ignore[union-attr]
    with pytest.raises(Error) as caught:
        own.equation(x, b.quantity(3, "A"))
        library.model(own.finish())
    error = caught.value
    assert error.code == "unit-mismatch"
    assert (error.file, error.line, error.column) == (__file__, line, 9)
    assert 'own.equation(x, b.quantity(3, "A"))' in str(error)


def test_parts_of_another_component_are_refused() -> None:
    library, other = Library(), Library()
    first, second = library.component("first"), library.component("second")
    x, y = first.variable("x"), second.variable("y")
    with pytest.raises(Error) as caught:
        second.equation(x, 1)
    assert caught.value.code == "foreign-name"
    with pytest.raises(Error, match="another component"):
        x + y  # noqa: B018
    with pytest.raises(Error, match="another library"):
        first.node("p", electrical(other))
    with pytest.raises(Error, match="another library"):
        first.equation(x, other.function("f", ["1"], "1")(x))
    with pytest.raises(Error, match="another library"):
        first.child("c", other.component("empty").finish())
    with pytest.raises(Error, match="another component"):
        first.connect(*[second.node("p", electrical(library))] * 2)


def test_wrong_use_is_refused() -> None:
    library = Library()
    own = library.component("a")
    x = own.variable("x")
    with pytest.raises(TypeError, match="neither true nor false"):
        bool(x > 1)
    with pytest.raises(TypeError):
        x + "1"  # type: ignore[operator]
    with pytest.raises(Error, match="has 1 arguments, not 2"):
        library.function("f", ["1"], "1")(x, x)
    with pytest.raises(Error, match="cube"):
        x.apply("cube")
    with pytest.raises(Error):
        own.variable("x")
    with pytest.raises(Error, match="number"):
        own.parameter("n", x, structural=True)
    own.equation(x, 1)
    own.finish()
    with pytest.raises(Error, match="finished"):
        own.equation(x, 1)
    assert repr(own) == "<rustscape.build.Component a>"
