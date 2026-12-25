"""Functions of the program that a run calls."""

from __future__ import annotations

import gc
import math
import threading
import time
import traceback
import weakref
from pathlib import Path

import numpy as np
import pytest

from rustscape import CompiledModel, Design, Error, Project
from rustscape.build import Library, der, quantity


class Broken(Exception):
    """An exception of the program with something in it."""


def test_a_continuous_function_supplies_an_input(lag: CompiledModel) -> None:
    simulation = lag.simulate(stop=4, rtol=1e-8, atol=1e-10)
    simulation.set_input_function("u", lambda t: 1000 * t, continuous=True, unit="mV")
    simulation.run()
    # tau*der(x) = t - x from x(0) = 0.
    assert simulation.value("x") == pytest.approx(4 - 2 + 2 * math.exp(-2), rel=1e-6)


def test_a_sampled_function_is_called_at_its_times(lag: CompiledModel) -> None:
    times: list[float] = []

    def sampled(t: float) -> float:
        times.append(t)
        return t

    simulation = lag.simulate(stop=4)
    simulation.set_input_function("u", sampled, every=0.5)
    simulation.run()
    assert sorted(set(times)) == [k / 2 for k in range(len(set(times)))]
    assert 8 <= len(set(times)) <= 9
    # The input is a staircase between the samples.
    results = simulation.results
    assert set(results["u"]) <= {k / 2 for k in range(9)}


def fail_after_one(t: float) -> float:
    if t > 1:
        raise Broken("the sensor is gone", 42)
    return 1.0


def test_the_original_exception_reaches_the_caller(lag: CompiledModel) -> None:
    raised: list[BaseException] = []

    def broken(t: float) -> float:
        try:
            return fail_after_one(t)
        except Broken as error:
            raised.append(error)
            raise

    simulation = lag.simulate(stop=4)
    simulation.set_input_function("u", broken, every=0.5)
    with pytest.raises(Error) as caught:
        simulation.run()
    error = caught.value
    assert error.code == "host-function-failed" and error.time == 1.5
    assert error.original is raised[0] and error.__cause__ is raised[0]
    assert raised[0].args == ("the sensor is gone", 42)
    frames = traceback.extract_tb(raised[0].__traceback__)
    assert [own.name for own in frames][-2:] == ["broken", "fail_after_one"]
    text = "".join(traceback.format_exception(error))
    assert 'raise Broken("the sensor is gone", 42)' in text and "rustscape.Error" in text
    # The run stands at its last good step and can go on.
    assert simulation.results.times[-1] == simulation.time == pytest.approx(1.5)
    simulation.set("u", 1)
    simulation.run()
    assert simulation.value("x") == pytest.approx(1 - math.exp(-2), rel=1e-5)


def test_what_is_not_a_number_is_an_error(lag: CompiledModel) -> None:
    simulation = lag.simulate()
    simulation.set_input_function("u", lambda t: "warm")  # type: ignore[arg-type,return-value]
    with pytest.raises(Error) as caught:
        simulation.run()
    assert isinstance(caught.value.original, TypeError)
    simulation.set_input_function("u", lambda t: math.nan)
    with pytest.raises(Error) as caught:
        simulation.run()
    assert caught.value.code == "invalid-value"
    with pytest.raises(TypeError, match="function"):
        simulation.set_input_function("u", 3)  # type: ignore[arg-type]
    with pytest.raises(Error, match="every"):
        simulation.set_input_function("u", math.sin, every=1, continuous=True)


@pytest.mark.parametrize("kind", [KeyboardInterrupt, SystemExit])
def test_exceptions_that_are_not_errors_pass_through(
    lag: CompiledModel, kind: type[BaseException]
) -> None:
    own = kind("enough")

    def stop(t: float) -> float:
        raise own

    simulation = lag.simulate()
    simulation.set_input_function("u", stop)
    with pytest.raises(kind) as caught:
        simulation.run()
    assert caught.value is own
    with pytest.raises(kind):
        simulation.sweep(Design.grid({"tau": [1, 2]}), ["x"], threads=2)


def test_a_function_cannot_use_the_simulation_that_calls_it(lag: CompiledModel) -> None:
    simulation = lag.simulate()
    simulation.set_input_function("u", lambda t: simulation.value("x"))
    with pytest.raises(Error) as caught:
        simulation.run()
    assert isinstance(caught.value.original, Error)
    assert caught.value.original.code == "invalid-request"


def test_functions_are_freed_with_their_simulation(lag: CompiledModel) -> None:
    class Owner:
        """Refers to a simulation that refers to it."""

        def __init__(self) -> None:
            self.simulation = lag.simulate(stop=1)
            self.simulation.set_input_function("u", self.supply)
            self.simulation.run()
            self.snapshot = self.simulation.snapshot()

        def supply(self, t: float) -> float:
            return t

    owner = Owner()
    gone = weakref.ref(owner)
    gc.collect()
    owner.simulation.advance_by(1)
    assert owner.simulation.value("x") > 0
    del owner
    gc.collect()
    assert gone() is None


def test_a_replaced_function_is_freed(lag: CompiledModel) -> None:
    def function(t: float) -> float:
        return t

    gone = weakref.ref(function)
    simulation = lag.simulate()
    simulation.set_input_function("u", function)
    del function
    gc.collect()
    assert gone() is not None
    simulation.set("u", 1)
    gc.collect()
    assert gone() is None


def test_a_function_that_ends_can_use_its_simulation(lag: CompiledModel) -> None:
    seen: list[object] = []

    class Last:
        """Looks at the simulation when nobody needs it any more."""

        def __call__(self, t: float) -> float:
            return t

        def __del__(self) -> None:
            try:
                seen.append(simulation.sweep_with(Design.grid({"tau": [1]}), repr))
            except Error as error:
                seen.append(error.code)

    simulation = lag.simulate()
    simulation.set_input_function("u", Last())
    simulation.set("u", 1)
    gc.collect()
    assert seen == ["invalid-request"]


def test_functions_in_equations() -> None:
    library = Library()
    cooling = library.function("cooling", ["K", "s"], "K/s")
    body = library.component("body")
    temperature = body.variable("T", "K", initial=400)
    body.equation(der(temperature), cooling(temperature, quantity(2, "s")))
    compiled = library.model(body.finish()).compile()
    assert [(own.name, own.arguments, own.result) for own in compiled.functions] == [
        ("cooling", ("K", "s"), "K/s")
    ]
    simulation = compiled.simulate(stop=1, rtol=1e-8)
    with pytest.raises(Error) as caught:
        simulation.start()
    assert caught.value.code == "missing-host-function"

    threads = set()

    def fall(own: float, scale: float) -> float:
        threads.add(threading.get_ident())
        return (300 - own) / scale

    simulation.set_function("cooling", fall)
    simulation.run()
    assert simulation.value("T") == pytest.approx(300 + 100 * math.exp(-0.5), rel=1e-6)
    assert threads == {threading.get_ident()}

    def broken(own: float, scale: float) -> float:
        raise Broken

    simulation.set_function("cooling", broken)
    with pytest.raises(Error) as caught:
        simulation.advance_by(1)
    assert isinstance(caught.value.original, Broken)


def test_equations_in_files_call_the_program() -> None:
    project = Project(Path(__file__).parents[3] / "bindings/scenario/sail.scape")
    project.add_function("push", ["s", "m/s"], "m/s")
    with pytest.raises(Error, match="twice"):
        project.add_function("push", [], "1")
    with pytest.raises(Error, match="parsnip"):
        project.add_function("pull", ["parsnip"], "1")
    simulation = project.model().compile().simulate(stop=4, rtol=1e-9)

    def push(time: float, v: float) -> float:
        if time > 3:
            raise Broken
        return 3 * v

    simulation.set_function("push", push)
    simulation.advance_to(2)
    # 2 der(v) = 3 v - v
    assert simulation.value("v") == pytest.approx(math.exp(2), rel=1e-6)
    with pytest.raises(Error) as caught:
        simulation.run()
    assert isinstance(caught.value.original, Broken)


def test_functions_are_called_from_the_threads_of_a_sweep(lag: CompiledModel) -> None:
    simulation = lag.simulate(stop=2)
    simulation.set_input_function("u", lambda t: 1.0)
    samples = simulation.sweep(Design.grid({"tau": [1, 2, 4]}), ["x"], threads=3)
    values = [sample.outputs["x"] for sample in samples if sample.outputs]
    assert np.allclose(values, [1 - math.exp(-2 / tau) for tau in (1, 2, 4)], rtol=1e-5)


GAPS = [2e-3, 4e-3, 7e-3, 1e-2, 1.5e-2, 2e-2]


def test_functions_in_use_are_not_collected(lag: CompiledModel) -> None:
    ended: list[str] = []
    stop = threading.Event()

    class Source:
        """Notes calls after its end, which the garbage collector brings about
        if it takes the object for unused."""

        alive = True

        def __call__(self, t: float) -> float:
            if not self.alive:
                ended.append("called after its end")
            return 1.0

        def __del__(self) -> None:
            self.alive = False

    def run(every: float) -> None:
        while not stop.is_set() and not ended:
            simulation = lag.simulate(stop=0.5, max_step=1e-5, interval=1)
            simulation.set_input_function("u", Source(), every=every)
            simulation.run()

    # A call must begin in the middle of a collection. So there are many objects,
    # and calls are about as far apart as a collection takes.
    rubbish = [[k] for k in range(300_000)]
    threads = [threading.Thread(target=run, args=[gap]) for gap in GAPS]
    for thread in threads:
        thread.start()
    end = time.perf_counter() + 4
    while time.perf_counter() < end and not ended:
        gc.collect()
    stop.set()
    for thread in threads:
        thread.join()
    assert ended == [] and len(rubbish) == 300_000
