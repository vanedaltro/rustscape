"""Analyses, compared with solutions on paper of `tau*der(x) == u - x`."""

from __future__ import annotations

import math
import threading

import numpy as np
import pytest

import rustscape
from rustscape import CompiledModel, Design, Distribution, Error, Measurement, Stop, Unknown
from rustscape.build import Library


def test_operating_points_and_trim(lag: CompiledModel) -> None:
    simulation = lag.simulate(stop=4)
    simulation.set("u", 3)
    point = simulation.operating_point()
    assert point.satisfied and point.simulation.value("x") == pytest.approx(3)
    assert [own.name for own in point.rates] == ["x"] and abs(point.rates[0].value) < 1e-9
    assert all(own.satisfied for own in point.equations) and point.equations
    assert simulation.time == 0 and not simulation.is_started
    wanted = simulation.trim({"x": 5}, [Unknown("u", bounds=(0, 10))])
    assert wanted.simulation.value("u") == pytest.approx(5)
    assert simulation.trim({"x": 5}, ["u"]).simulation.value("u") == pytest.approx(5)


def test_linear_models(lag: CompiledModel) -> None:
    simulation = lag.simulate()
    simulation.start()
    linear = simulation.linearise(["u"], ["x"])
    assert repr(linear) == "<rustscape.Linear from u to x>"
    poles = linear.poles()
    assert poles.dtype == np.complex128 and np.allclose(poles, [-0.5])
    assert linear.zeros("x", "u").shape == (0,)
    space = linear.state_space()
    assert space.a.shape == (1, 1) and space.a[0, 0] == pytest.approx(-0.5)
    assert space.b[0, 0] * space.c[0, 0] == pytest.approx(0.5) and space.d[0, 0] == 0
    corner = 1 / (4 * math.pi)
    response = linear.frequency_response("x", "u", [0, corner])
    assert np.allclose(response.values, [1, 1 / (1 + 1j)])
    assert np.allclose(response.gain_db, [0, -10 * math.log10(2)], atol=1e-9)
    assert np.allclose(response.phase, [0, -45])


def test_sweeps(lag: CompiledModel) -> None:
    simulation = lag.simulate(stop=2)
    design = Design.grid({"tau": np.array([1.0, 2.0]), "u": [1, 3]})
    assert design.names == ["tau", "u"] and len(design) == 4 and design.sample(1) == [1, 3]
    calls: list[tuple[int, int]] = []
    one = simulation.sweep(design, ["x"], threads=1, keep=True)
    four = simulation.sweep(
        design, ["x"], threads=4, progress=lambda done, total: calls.append((done, total))
    )
    assert [sample.outputs for sample in one] == [sample.outputs for sample in four]
    assert calls == [(k, 4) for k in range(1, 5)] or sorted(calls)[-1] == (4, 4)
    for index, sample in enumerate(one):
        assert sample.index == index and sample.status == "done" and sample.error is None
        tau, u = sample.values["tau"], sample.values["u"]
        assert sample.outputs is not None and sample.results is not None
        assert sample.outputs["x"] == pytest.approx(u * (1 - math.exp(-2 / tau)), rel=1e-5)
        assert sample.results["x"][-1] == sample.outputs["x"]
    assert four[0].results is None


def test_a_sample_that_fails_has_its_error() -> None:
    library = Library()
    own = library.component("limited")
    x = own.variable("x")
    level = own.parameter("level", 1)
    own.equation(x, level)
    own.require(level < 2, "the level is too high")
    simulation = library.model(own.finish()).compile(adjustable=["level"]).simulate(stop=1)
    samples = simulation.sweep(Design.list(["level"], [[3], [1]]), ["x"])
    assert [sample.status for sample in samples] == ["failed", "done"]
    assert isinstance(samples[0].error, Error) and samples[0].outputs is None
    assert "the level is too high" in str(samples[0].error)
    assert samples[1].outputs == {"x": 1}


def test_random_designs(lag: CompiledModel) -> None:
    within = Distribution.normal(2, 1).within(1, 3)
    assert repr(within) == "Distribution.normal(2, 1).within(1, 3)"
    parameters = {"tau": within, "u": Distribution.uniform(0, 1)}
    first, second = (Design.random(7, 50, parameters) for _ in range(2))
    rows = [first.sample(k) for k in range(50)]
    assert rows == [second.sample(k) for k in range(50)]
    assert all(row and 1 <= row[0] <= 3 and 0 <= row[1] <= 1 for row in rows)
    assert len({tuple(row or ()) for row in rows}) == 50 and first.sample(50) is None


def test_a_function_computes_each_sample(lag: CompiledModel) -> None:
    def pole(simulation: rustscape.Simulation) -> complex:
        if simulation.value("tau") == 4:
            raise LookupError("not this one")
        simulation.start()
        return complex(simulation.linearise(["u"], ["x"]).poles()[0])

    design = Design.grid({"tau": [1, 2, 4]})
    samples = lag.simulate().sweep_with(design, pole, threads=2)
    assert [sample.status for sample in samples] == ["done", "done", "failed"]
    assert [sample.value for sample in samples[:2]] == pytest.approx([-1, -0.5])
    assert isinstance(samples[2].error, LookupError)


def test_sweeps_stop(lag: CompiledModel) -> None:
    stop = Stop()
    stop.stop()
    samples = lag.simulate().sweep(Design.grid({"tau": [1, 2]}), ["x"], stop=stop)
    assert stop.is_stopped and [sample.status for sample in samples] == ["cancelled"] * 2

    def progress(done: int, total: int) -> None:
        raise LookupError(threading.get_ident())

    with pytest.raises(LookupError):
        lag.simulate().sweep(Design.grid({"tau": [1, 2, 3]}), ["x"], progress=progress)


def test_sensitivities(lag: CompiledModel) -> None:
    times = np.array([1.0, 2.0, 3.0])
    simulation = lag.simulate(stop=3, rtol=1e-9, atol=1e-11)
    found = simulation.sensitivities(["x"], ["u", "tau"], times)
    decay = np.exp(-times / 2)
    assert found.values.shape == (3, 1) and found.slopes.shape == (3, 1, 2)
    assert np.allclose(found.values[:, 0], 1 - decay, rtol=1e-6)
    assert np.allclose(found.of("x", "u"), 1 - decay, rtol=1e-5)
    assert np.allclose(found.of("x", "tau"), -decay * times / 4, rtol=1e-5)
    with pytest.raises(KeyError, match="tau"):
        found.of("x", "R")


def test_fits(lag: CompiledModel) -> None:
    # Two trials with other inputs, computed on paper for tau = 3 s.
    times = np.linspace(0.5, 4, 8)
    trials = []
    for u in [1, 5]:
        simulation = lag.simulate(stop=4, rtol=1e-9, atol=1e-11)
        simulation.set("u", u)
        trials.append((simulation, [Measurement("x", times, u * (1 - np.exp(-times / 3)))]))
    fit = rustscape.fit(trials, [Unknown("tau", guess=1, bounds=(0.1, 10))])
    assert fit.converged and fit["tau"] == pytest.approx(3, rel=1e-5)
    assert len(fit.residuals) == 16 and fit.residuals[-1].trial == 1
    assert fit.covariance.shape == (1, 1) and fit.parameters[0].unit == "s"
    alone = trials[1][0].fit(trials[1][1], ["tau"])
    assert alone["tau"] == pytest.approx(3, rel=1e-5)
    # One simulation can have several trials.
    twice = rustscape.fit([trials[0], trials[0]], ["tau"])
    assert twice["tau"] == pytest.approx(3, rel=1e-5)
    with pytest.raises(ValueError, match="2 times but 1 values"):
        trials[0][0].fit([Measurement("x", [1, 2], [1])], ["tau"])
    with pytest.raises(TypeError, match="Unknown"):
        trials[0][0].fit(trials[0][1], [3])  # type: ignore[list-item]
    with pytest.raises(TypeError, match="Measurement"):
        trials[0][0].fit([None], ["tau"])  # type: ignore[list-item]


def test_logarithmic_frequencies() -> None:
    assert np.allclose(rustscape.logarithmic(1, 100, 1), [1, 10, 100])


@pytest.mark.parametrize("own", [(1, 1e300, 2**32 - 1), (0, 1, 10), (1, 10, 0), (math.nan, 1, 1)])
def test_impossible_lists_of_frequencies(own: tuple[float, float, int]) -> None:
    with pytest.raises(Error) as caught:
        rustscape.logarithmic(*own)
    assert caught.value.code == "invalid-argument"


def test_requests_that_would_fill_the_memory(lag: CompiledModel) -> None:
    many = Design.random(1, 2**32 - 1, {"tau": Distribution.uniform(1, 2)})
    with pytest.raises(Error, match="at most 1000000 samples") as caught:
        lag.simulate(stop=1).sweep(many, ["x"])
    assert caught.value.code == "invalid-argument"
    with pytest.raises(Error, match="longer interval") as caught:
        lag.simulate(stop=1, interval=1e-300).run()
    assert caught.value.code == "invalid-setting"
    library = Library()
    large = library.component("large")
    x = large.variable("x", size=(2**31, 2**31))
    large.equation(x, 1)
    with pytest.raises(Error) as caught:
        library.model(large.finish()).compile()
    assert caught.value.code == "too-large"


def test_reasons(lag: CompiledModel) -> None:
    simulation = lag.simulate(stop=2, rtol=1e-9, atol=1e-12)
    simulation.set("u", 3)
    simulation.run()
    value = simulation.explain_value("x", 1)
    assert value.question == "value" and value.determination == "state" and value.before is None
    assert value.start == value.end == 1 and value.solved and str(value) == value.text
    assert value.after == pytest.approx(3 * (1 - math.exp(-0.5)), rel=1e-6)
    rate = value.reasons[0]
    assert rate.kind == "rate" and rate.value == pytest.approx(1.5 * math.exp(-0.5), rel=1e-5)
    terms = [own for own in value.reasons if own.kind == "term"]
    assert sum(own.value or 0 for own in terms) == pytest.approx(rate.value)
    assert {name for own in terms for name in own.variables} == {"u", "x"}
    change = simulation.explain_change("x", 0, 2)
    assert change.before == 0 and not change.doubtful
    total = sum(own.value or 0 for own in change.reasons) + change.remainder
    assert total == pytest.approx(change.after)
    slow = simulation.explain_slow(0, 2)
    assert [own.name for own in slow.reasons[:2]] == ["steps", "rejected"]
    assert slow.reasons[0].count > 0 and slow.reasons[0].value is None
    assert simulation.time == 2
    with pytest.raises(Error, match="nothing"):
        simulation.explain_value("nothing", 1)
    with pytest.raises(Error):
        simulation.explain_slow(1, 3)


def test_reasons_need_functions_that_repeat(lag: CompiledModel) -> None:
    calls = iter(range(1_000_000))
    simulation = lag.simulate(stop=1)
    simulation.set_input_function("u", lambda time: float(next(calls)))
    simulation.run()
    with pytest.raises(Error) as caught:
        simulation.explain_value("x", 1)
    assert caught.value.code == "cannot-repeat"
