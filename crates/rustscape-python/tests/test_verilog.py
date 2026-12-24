"""Programs in Verilog-A and digital Verilog, noise and stimuli.

The models are those of the shared scenario, whose comments say what to expect.
"""

from __future__ import annotations

import math
import threading
from pathlib import Path

import numpy as np
import pytest

import rustscape
from rustscape import CompiledModel, Design, DigitalSimulation, Error, Project, Simulation

MODELS = Path(__file__).parents[3] / "bindings/scenario"

# The filter behind a source that the program sets.
DRIVEN = """component driven
  inputs
    u = {0, 'V'};
  end
  components
    source = foundation.electrical.sources.controlled_voltage;
    stage = filter;
    ground = foundation.electrical.elements.reference;
  end
  connections
    connect(u, source.vT);
    connect(source.p, stage.a);
    connect(source.n, stage.g, ground.V);
  end
end
"""

# A discipline of its own needs a domain.
LANE = """
nature Push
  units = "N"; access = Push; abstol = 1e-9;
endnature
nature Speed
  units = "m/s"; access = Speed; abstol = 1e-9;
endnature
discipline lane
  potential Speed; flow Push;
enddiscipline
module damper(p, n);
  inout p, n; lane p, n;
  analog Push(p, n) <+ 2.0 * Speed(p, n);
endmodule
"""


def bench() -> Simulation:
    project = Project(MODELS / "bench.scape")
    project.add_verilog(MODELS / "filter.va")
    assert not project.is_digital
    return project.model().compile().simulate(stop=10e-3)


def counter(**options: object) -> DigitalSimulation:
    model = Project(MODELS / "counter.v").digital(overrides={"LAST": "6"})
    return model.simulate(**options)  # type: ignore[arg-type]


def code_of(raised: pytest.ExceptionInfo[Error]) -> str:
    return raised.value.code


def test_a_program_pauses_ends_and_writes() -> None:
    simulation = bench()
    with pytest.raises(Error, match="not started"):
        simulation.finish()
    assert simulation.run() == "paused" and simulation.time == pytest.approx(2e-3)
    assert simulation.run() == "finished" and simulation.time == pytest.approx(4e-3)
    simulation.finish()
    written = simulation.take_messages()
    assert [(own.level, str(own).rstrip()) for own in written] == [
        ("output", "starts with 2 V"),
        ("info", "$stop in `stage`"),
        ("info", "$finish in `stage`"),
        ("output", "ends after 4 ms"),
    ]
    assert [own.time for own in written] == pytest.approx([0, 2e-3, 4e-3, 4e-3])
    assert simulation.take_messages() == []


def test_disciplines_get_a_domain(tmp_path: Path) -> None:
    (tmp_path / "damper.va").write_text(LANE)
    text = """component cart
  components
    damper = damper;
    wall = foundation.translational.world;
  end
  connections
    connect(damper.p, damper.n, wall.R);
  end
end
"""
    text = text.replace("damper = damper", "own = damper").replace("damper.", "own.")
    project = Project.from_text("cart.scape", text)
    project.add_verilog(tmp_path / "damper.va")
    project.add_discipline("lane", "foundation.translational.translational")
    assert project.model().name == "cart"
    project.add_discipline("lane", "foundation.electrical.electrical")
    with pytest.raises(Error):
        project.model()
    with pytest.raises(Error, match=r"none\.va"):
        project.add_verilog(tmp_path / "none.va")


def test_noise_has_the_density_of_theory() -> None:
    rest = bench().operating_point_for("noise").simulation
    frequencies = np.array([1.0, 100.0, 1e4])
    found = rest.noise("stage.b.v", frequencies)
    gain = 1e6 / (1 + (2e-3 * math.pi * frequencies) ** 2)
    parts = np.array([4e-24 * gain, 1e-21 / frequencies * gain])
    assert np.allclose(found.contributions, parts, rtol=1e-9, atol=0)
    assert np.allclose(found.density, parts.sum(axis=0), rtol=1e-9, atol=0)
    assert [(own.component, own.label) for own in found.sources] == [
        ("stage", "thermal"),
        ("stage", "flicker"),
    ]
    assert found.output.si_unit == "V" and found.input is None and found.input_density is None

    # Between 1 Hz and 1 kHz: atan(w) / 1 ms / 2 pi, and ln(f^2 / (1 + w^2)) / 2.
    total = rest.noise_total("stage.b.v", 1, 1000)
    w = [2e-3 * math.pi, 2 * math.pi]
    white = 4e-18 * (math.atan(w[1]) - math.atan(w[0])) / (2e-3 * math.pi)
    flicker = 5e-16 * (math.log(1e6 / (1 + w[1] ** 2)) - math.log(1 / (1 + w[0] ** 2)))
    assert np.allclose(total.powers, [white, flicker], rtol=1e-6, atol=0)
    assert total.rms**2 == pytest.approx(white + flicker, rel=1e-6)
    assert total.power == pytest.approx(white + flicker, rel=1e-6) and total.band == (1, 1000)
    with pytest.raises(Error, match="band"):
        rest.noise_total("stage.b.v", 2, 1)
    with pytest.raises(Error) as raised:
        rest.operating_point_for("ac")  # type: ignore[arg-type]
    assert code_of(raised) == "invalid-setting"


def test_noise_can_be_referred_to_an_input() -> None:
    project = Project.from_text("driven.scape", DRIVEN)
    project.add_verilog(MODELS / "filter.va")
    simulation = project.model().compile().simulate()
    rest = simulation.operating_point_for("noise").simulation
    found = rest.noise("stage.b.v", [1, 100], input="u")
    assert found.input is not None and found.input.name == "u"
    # The current of a resistor of 1 kOhm counts as a voltage behind it.
    expected = [(4e-24 + 1e-21) * 1e6, (4e-24 + 1e-23) * 1e6]
    assert found.input_density is not None
    assert np.allclose(found.input_density, expected, rtol=1e-9, atol=0)


def test_a_stimulus_gives_a_response() -> None:
    rest = bench().operating_point_for("frequency").simulation
    found = rest.stimulated("stage.b.v", [0, 100])
    expected = np.array([1, 1 / (1 + 0.2j * math.pi)])
    assert np.allclose(found.values, expected, rtol=1e-9)
    assert np.allclose(found.phase, np.degrees(np.angle(expected)))
    assert np.all(rest.stimulated("stage.b.v", [0, 100], analysis="other").values == 0)


def test_all_matrices_of_a_linear_model(lag: CompiledModel) -> None:
    simulation = lag.simulate()
    simulation.start()
    own = simulation.linearise(["u"], ["x"]).descriptor()
    column = [variable.name for variable in own.variables].index("x")
    row = np.flatnonzero(own.b[:, 0])[0]
    # 2 der(x) == u - x, up to a factor.
    assert own.e[row, column] / own.b[row, 0] == pytest.approx(2)
    assert own.a[row, column] / own.b[row, 0] == pytest.approx(-1)
    assert own.c[0, column] == 1 and own.d.shape == (1, 1) and own.d[0, 0] == 0
    assert own.e.shape == own.a.shape and own.inputs[0].name == "u" and own.outputs[0].name == "x"


def test_studies_of_programs() -> None:
    """Every analysis works for the samples of a study."""
    project = Project.from_text("driven.scape", DRIVEN)
    project.add_verilog(MODELS / "filter.va")
    simulation = project.model().compile().simulate()

    def study(run: Simulation) -> tuple[float, float]:
        rest = run.operating_point_for("noise").simulation
        return rest.value("stage.b.v"), float(rest.noise("stage.b.v", [1e-3]).density[0])

    samples = simulation.sweep_with(Design.list(["u"], [[1], [3]]), study, threads=2)
    # The filter lets a constant voltage pass, and its noise does not depend on it.
    for sample in samples:
        assert sample.value[0] == pytest.approx(sample.values["u"])
        assert sample.value[1] == pytest.approx((4e-24 + 1e-18) * 1e6, rel=1e-9)


def test_signals_of_a_design() -> None:
    simulation = counter(record=["counter.**"])
    signals = {own.name: own for own in simulation.signals}
    level, store = signals["counter.level"], signals["counter.store"]
    assert (level.kind, level.width, level.is_signed, level.range) == ("reg", 8, True, (7, 0))
    assert store.elements == (0, 3) and level.elements is None
    assert signals["counter.share"].width == 0
    assert simulation.precision == pytest.approx(1e-10)
    assert simulation.options == {"stop": None, "record": ["counter.**"], "without": []}

    simulation.advance_to(0)
    with pytest.raises(Error) as raised:
        simulation.value("counter.enable")
    assert code_of(raised) == "unknown-value"
    simulation.set("counter.enable", 1)
    assert simulation.advance_to(12.5e-9) == "reached"
    assert simulation.value("counter.count") == 3 and simulation.bits("counter.count") == "0011"
    assert simulation.value("counter.store[2]") == 6 and simulation.value("counter.level") == -6
    assert simulation.next_time == pytest.approx(15e-9)
    simulation.set("counter.enable", 0)
    simulation.set_bits("counter.bus", "01xz")
    simulation.advance_by(0)
    assert simulation.bits("counter.bus") == "01xz"
    simulation.undrive("counter.bus")
    simulation.advance_by(0)
    assert simulation.bits("counter.bus") == "zzzz"
    for wrong in [
        lambda: simulation.set("counter.level", 256),
        lambda: simulation.set("counter.level", math.nan),
        lambda: simulation.set_bits("counter.bus", "2222"),
        lambda: simulation.value("counter.store"),
        lambda: simulation.undrive("counter.count"),
    ]:
        with pytest.raises(Error) as raised:
            wrong()  # type: ignore[no-untyped-call]
        assert code_of(raised) == "invalid-value"


def test_a_digital_run_pauses_ends_and_goes_back(tmp_path: Path) -> None:
    simulation = counter(stop=60e-9, record=["counter.*"])
    simulation.set("counter.enable", 1)
    simulation.advance_to(10e-9)
    early = simulation.snapshot()
    assert early.time == 10e-9
    # The clock rises at 2.5 ns + 5 ns k; the seventh edge finds the count 6.
    assert simulation.run() == "paused" and simulation.time == pytest.approx(32.5e-9)
    (written,) = simulation.take_messages()
    assert written.text == "full at 6\n" and written.file is None
    assert simulation.run() == "reached"
    trace = simulation.trace("counter.count")
    assert np.allclose(trace.times, [0, *(2.5e-9 + 5e-9 * np.arange(12))], atol=1e-20)
    assert list(trace.values) == list(range(13)) and trace.bits[12] == "1100"
    assert len(simulation.trace("counter.full").times) == 1
    simulation.save(tmp_path / "counter.vcd")
    assert "$enddefinitions" in (tmp_path / "counter.vcd").read_text()

    simulation.restore(early)
    assert len(simulation.trace("counter.count").times) == 3
    simulation.canceller().cancel()
    assert simulation.run() == "cancelled"
    whole = simulation.model.simulate()
    whole.restore(early)
    assert whole.run() == "paused" and whole.run() == "finished"
    assert whole.time == pytest.approx(100e-9) and whole.next_time is None
    with pytest.raises(Error) as raised:
        counter().restore(early)
    assert code_of(raised) == "wrong-snapshot"


def test_a_digital_run_can_be_stopped(tmp_path: Path) -> None:
    file = tmp_path / "clock.v"
    file.write_text("module clock; reg a = 0; always #1 a = ~a; endmodule\n")
    simulation = Project(file).digital().simulate()
    timer = threading.Timer(0.2, simulation.canceller().cancel)
    timer.start()
    assert simulation.run() == "cancelled"
    timer.join()
    ended: list[str] = []
    thread = threading.Thread(target=lambda: ended.append(simulation.run()))
    thread.start()
    refused = None
    while thread.is_alive() and refused is None:
        try:
            simulation.value("clock.a")
        except Error as error:
            refused = error
    simulation.canceller().cancel()
    thread.join()
    assert refused is not None and "in use" in str(refused)
    assert ended == ["cancelled"]


def test_digital_projects_are_another_kind() -> None:
    project = Project(MODELS / "counter.v")
    assert project.is_digital and "digital Verilog" in repr(project)
    with pytest.raises(Error):
        project.model()
    with pytest.raises(Error) as raised:
        project.digital("none")
    assert code_of(raised) == "unknown-module"
    with pytest.raises(Error):
        project.digital(overrides={"NONE": "1"})
    model = project.digital("counter")
    assert model.warnings == [] and isinstance(model, rustscape.DigitalModel)
    with pytest.raises(Error):
        model.simulate(stop=math.nan)
