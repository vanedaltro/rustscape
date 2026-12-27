"""Runs, options, threads and Ctrl-C."""

from __future__ import annotations

import _thread
import hashlib
import math
import os
import platform
import signal
import statistics
import threading
import time
from collections.abc import Iterator
from typing import Any

import numpy as np
import pytest

import rustscape
from rustscape import CompiledModel, Error, Model, Project


def test_overrides_and_units(lag: CompiledModel) -> None:
    text = "component a\n parameters\n R = {1, 'Ohm'};\n end\n"
    text += " variables\n i = {0, 'A'};\n end\n equations\n R*i == {6, 'V'};\n end\nend\n"
    model = Project.from_text("a.scape", text).model("a", {"R": "2 kOhm"})
    simulation = model.compile().simulate()
    simulation.start()
    assert simulation.value("i") == pytest.approx(0.003)
    assert simulation.value("i", "mA") == pytest.approx(3)
    assert lag.to_si("u", 5, "mV") == pytest.approx(0.005)
    assert lag.from_si("u", 0.005, "mV") == pytest.approx(5)


def test_descriptions(lag: CompiledModel) -> None:
    assert lag.name == "lag"
    assert [own.name for own in lag.inputs] == ["u"]
    assert [(own.name, own.unit) for own in lag.parameters] == [("tau", "s")]
    assert "x" in [own.name for own in lag.variables]
    assert lag.functions == [] and lag.check() == []
    assert repr(lag).startswith("<rustscape.CompiledModel lag with ")
    simulation = lag.simulate(stop=3)
    assert repr(simulation) == "<rustscape.Simulation of lag at 0 s of 3 s>"
    assert repr(simulation.snapshot()) == "<rustscape.Snapshot at 0 s>"
    assert simulation.model.name == "lag" and "steps" in str(simulation.summary())


def test_defaults_are_those_of_the_documentation(lag: CompiledModel) -> None:
    assert lag.simulate().options == {
        "stop": 10,
        "rtol": 1e-6,
        "atol": 1e-9,
        "method": "bdf",
        "max_step": None,
        "record": ["**"],
        "without": [],
        "interval": None,
        "events": False,
        "conserve_impulses": False,
        "energy": False,
        "memory_limit": None,
        "threads": 1,
    }


def test_all_options_arrive(lag: CompiledModel) -> None:
    options: dict[str, Any] = {
        "stop": 2.0,
        "rtol": 1e-5,
        "atol": 1e-8,
        "method": "bdf2",
        "max_step": 0.5,
        "record": ["x"],
        "without": ["der*"],
        "interval": 0.25,
        "events": True,
        "conserve_impulses": True,
        "energy": False,
        "memory_limit": 4096,
        "threads": 2,
    }
    simulation = lag.simulate(**options)
    assert simulation.options == options
    simulation.run()
    assert np.allclose(simulation.results.values("time"), np.arange(9) / 4, atol=0, rtol=1e-15)


def test_unknown_options_are_refused(lag: CompiledModel) -> None:
    with pytest.raises(TypeError, match="tolerance"):
        lag.simulate(tolerance=1)  # type: ignore[call-arg]
    with pytest.raises(Error, match="euler"):
        lag.simulate(method="euler")  # type: ignore[arg-type]
    with pytest.raises(Error, match="stop"):
        lag.simulate(stop=-1)


def test_inputs_change_and_runs_go_back(lag: CompiledModel) -> None:
    simulation = lag.simulate(stop=4)
    assert simulation.advance_to(2) == "reached"
    snapshot, middle = simulation.snapshot(), simulation.value("x")
    assert middle == pytest.approx(1 - math.exp(-1), rel=1e-5)
    simulation.set("u", 3000, "mV")
    simulation.advance_by(2)
    first = simulation.value("x")
    assert first == pytest.approx(3 + (middle - 3) * math.exp(-1), rel=1e-5)
    simulation.restore(snapshot)
    assert simulation.time == snapshot.time == 2 and simulation.value("u") == 1
    simulation.set("tau", 1)
    simulation.run()
    assert simulation.value("x") == pytest.approx(1 - math.exp(-3), rel=1e-5)
    simulation.set_ramp("u", 0, 1)
    simulation.advance_by(1)
    assert simulation.value("u") == pytest.approx(1)


def test_a_canceller_stops_from_another_thread(chain: CompiledModel) -> None:
    simulation = chain.simulate(stop=1e6, record=["x0"])
    timer = threading.Timer(0.2, simulation.canceller().cancel)
    timer.start()
    assert simulation.run() == "cancelled"
    stopped = simulation.time
    assert 0 < stopped < 1e6
    assert simulation.advance_by(0.01) == "reached" and simulation.time > stopped


def busy(simulation: rustscape.Simulation) -> threading.Thread:
    """Runs in another thread and waits until it began."""
    thread = threading.Thread(target=simulation.run)
    thread.start()
    while True:
        try:
            simulation.time  # noqa: B018
        except Error:
            return thread
        time.sleep(0.001)


def test_a_simulation_that_is_in_use_refuses(chain: CompiledModel) -> None:
    simulation = chain.simulate(stop=1e6, record=["x0"])
    thread = busy(simulation)
    try:
        with pytest.raises(Error, match="another thread") as caught:
            simulation.advance_by(1)
        assert caught.value.code == "invalid-request"
        assert "in use" in repr(simulation)
    finally:
        simulation.canceller().cancel()
        thread.join()
    before = simulation.time
    assert simulation.advance_by(0.01) == "reached" and simulation.time > before


def test_other_threads_go_on_during_a_run(chain: CompiledModel) -> None:
    simulation = chain.simulate(stop=1e6, record=["x0"])
    thread = busy(simulation)
    count, end = 0, time.perf_counter() + 0.2
    while time.perf_counter() < end:
        count += 1
    simulation.canceller().cancel()
    thread.join()
    assert count > 1000


def interrupt_soon() -> None:
    # On Windows the operating system cannot send this to one process alone.
    if os.name == "nt":
        _thread.interrupt_main()
    else:
        os.kill(os.getpid(), signal.SIGINT)


@pytest.fixture
def ctrl_c() -> Iterator[None]:
    """Lets Ctrl-C raise an exception, also where a shell in the background
    turned it off."""
    before = signal.signal(signal.SIGINT, signal.default_int_handler)
    yield
    signal.signal(signal.SIGINT, before)


@pytest.mark.usefixtures("ctrl_c")
def test_ctrl_c_stops_a_run(chain: CompiledModel) -> None:
    simulation = chain.simulate(stop=1e6, record=["x0"])
    timer = threading.Timer(0.3, interrupt_soon)
    timer.start()
    begin = time.perf_counter()
    with pytest.raises(KeyboardInterrupt):
        simulation.run()
    assert time.perf_counter() - begin < 10
    stopped = simulation.time
    assert 0 < stopped < 1e6 and len(simulation.results) > 0
    simulation.advance_by(0.01)
    assert simulation.time > stopped


@pytest.mark.usefixtures("ctrl_c")
def test_ctrl_c_stops_a_sweep(chain: CompiledModel) -> None:
    simulation = chain.simulate(stop=1e6, record=["x0"])
    design = rustscape.Design.list([], [[]] * 3)
    timer = threading.Timer(0.3, interrupt_soon)
    timer.start()
    with pytest.raises(KeyboardInterrupt):
        simulation.sweep(design, ["x0"], threads=2)


@pytest.mark.usefixtures("ctrl_c")
def test_ctrl_c_stops_runs_that_a_function_began(chain: CompiledModel) -> None:
    simulation = chain.simulate(stop=1e6, record=["x0"])
    timer = threading.Timer(0.3, interrupt_soon)
    timer.start()
    with pytest.raises(KeyboardInterrupt):
        simulation.sweep_with(rustscape.Design.list([], [[]] * 2), lambda own: own.run(), threads=2)


@pytest.mark.usefixtures("ctrl_c")
def test_ctrl_c_stops_analyses_in_other_threads(chain: CompiledModel) -> None:
    simulation = chain.simulate(stop=1e6, record=["x0"])
    design = rustscape.Design.list([], [[]] * 4)
    # If they do not end, this does it later without an exception for a signal.
    late = rustscape.Stop()
    guard = threading.Timer(20, late.stop)
    guard.start()
    timer = threading.Timer(0.3, interrupt_soon)
    timer.start()
    begin = time.perf_counter()
    with pytest.raises(KeyboardInterrupt):
        simulation.sweep_with(
            design, lambda own: own.sweep(design, ["x0"], threads=2, stop=late), threads=4
        )
    guard.cancel()
    assert time.perf_counter() - begin < 10


def cores() -> int:
    """Processors that compute independently. On x86, two share one core."""
    usable = getattr(os, "sched_getaffinity", None)
    count = len(usable(0)) if usable else os.cpu_count() or 1
    return count if platform.machine().lower() in ("arm64", "aarch64") else count // 2


def hashing_in_threads() -> float:
    """Time of four threads by that of one after the other, without rustscape."""
    data = bytes(20_000_000)
    begin = time.perf_counter()
    for _ in range(4):
        hashlib.sha256(data).digest()
    middle = time.perf_counter()
    threads = [threading.Thread(target=hashlib.sha256, args=(data,)) for _ in range(4)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    return (time.perf_counter() - middle) / (middle - begin)


@pytest.mark.skipif(cores() < 4, reason="needs four cores")
def test_four_threads_take_less_than_half_the_time(chain: CompiledModel) -> None:
    def runs() -> list[rustscape.Simulation]:
        return [chain.simulate(stop=150, record=["x0"]) for _ in range(4)]

    def in_sequence() -> float:
        ready = runs()
        begin = time.perf_counter()
        for simulation in ready:
            simulation.run()
        return time.perf_counter() - begin

    def in_threads() -> float:
        threads = [threading.Thread(target=simulation.run) for simulation in runs()]
        begin = time.perf_counter()
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join()
        return time.perf_counter() - begin

    # Other programs disturb single measurements in both directions, so the
    # median of several pairs counts.
    ratios = [in_threads() / in_sequence() for _ in range(9)]
    print("time in threads by time in sequence:", [round(ratio, 2) for ratio in ratios])
    if statistics.median(ratios) >= 0.5:
        # Is it the machine? Hashing needs no memory and no lock.
        possible = statistics.median(hashing_in_threads() for _ in range(9))
        print("the same for hashing:", round(possible, 2))
        if possible >= 0.45:
            pytest.skip(f"four threads are not twice as fast here in any work ({possible:.2f})")
    assert statistics.median(ratios) < 0.5


NET = """component net
components
    source = foundation.electrical.sources.ac_voltage(amp = {100, 'V'}, frequency = {50, 'Hz'});
    r = foundation.electrical.elements.resistor(R = {1, 'Ohm'});
    line = COUPLER;
    c = foundation.electrical.elements.capacitor(c = {20, 'uF'}, r = {0.1, 'Ohm'});
    load = foundation.electrical.elements.resistor(R = {20, 'Ohm'});
    ground = foundation.electrical.elements.reference;
end
connections
    connect(source.p, r.p);
    connect(r.n, line.p);
    connect(line.n, c.p, load.p);
    connect(source.n, c.n, load.n, ground.V);
end
equations
    assert(load.v < {50, 'V'}, 'too much', Action = simscape.enum.assert.action.warn);
end
end
"""


def net(coupler: str) -> Model:
    return Project.from_text("net.scape", NET.replace("COUPLER", coupler)).model()


def test_a_network_runs_in_pieces() -> None:
    coupler = "foundation.electrical.couplers.split_inductor"
    model = net(coupler + "(l = {10, 'mH'}, delay_time = {20, 'us'})")
    runs = [model.run_split(stop=0.02, interval=1e-4, threads=threads) for threads in (1, 2, 4)]
    first = runs[0]
    assert "2 pieces" in str(first) and len(first.results["load.v"]) == 201
    (line,) = first.couplers
    assert line.name == "line" and 0 < line.error < 0.03 * line.largest
    assert "too much" in str(first.warnings[0])
    for other in runs[1:]:
        assert np.array_equal(first.results["load.v"], other.results["load.v"])
    with pytest.raises(Error, match="interval"):
        model.run_split(stop=0.02)

    found = net("foundation.electrical.elements.inductor").places_to_split(stop=0.02, threads=2)
    assert [own.component for own in found.places] == ["line"]
    assert found.places[0].coupler == coupler and found.places[0].delay_time > 0
    assert found.together == [] and found.reason is not None and found.reason in str(found)
