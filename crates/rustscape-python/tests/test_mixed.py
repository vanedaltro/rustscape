"""Programs with a digital and an analog part, netlists, robots and simulation
units. The scenario has the rest.

The expected numbers are closed forms.
"""

from __future__ import annotations

import gc
import math
import weakref
from collections.abc import Callable
from pathlib import Path

import pytest

import rustscape
from rustscape import CompiledModel, Edge, End, Error, Netlist, NetlistTable, Project

MODELS = Path(__file__).resolve().parents[3] / "bindings" / "scenario"


def test_a_program_in_verilog_ams(tmp_path: Path) -> None:
    project = Project(MODELS / "charge.vams")
    assert project.is_mixed and not project.is_digital
    assert repr(project) == "<rustscape.Project in Verilog-AMS>"
    model = project.mixed("charge", links=[(End.pin("go"), End.net("charge.go"))])
    own = model.converters[0]
    assert (own.flow, own.analog, own.digital) == ("both", "electrical", "logic")
    assert len(own.below) == 1 and own.parameters and own.rule
    assert model.digital is not None and not model.warnings and model.analog.variables
    run = model.simulate(stop=2e-3, energy=True)
    with pytest.raises(Error) as error:
        run.trace("charge.go")
    assert error.value.code == "invalid-request"
    run.start()
    run.record_digital(["charge.*"], ["charge.drive"])
    run.set_digital("charge.go", 1)
    assert run.advance_to(1e-3) == "reached"
    # 5 V charge 1 uF through 1 kilohm.
    assert run.value("out.V", "mV") == pytest.approx(5000 * (1 - math.exp(-1)), abs=1)
    assert run.digital_bits("charge.changes") == "0001" and not run.level(0)
    run.undrive_digital("charge.go")
    run.advance_by(0)
    assert run.digital_bits("charge.go") == "0"
    with pytest.raises(Error) as error:
        run.level(1)
    assert error.value.code == "invalid-argument"
    run.canceller().cancel()
    assert run.run() == "cancelled"
    assert run.run() == "reached"
    run.finish()
    assert len(run.signals) >= 3 and run.trace("charge.go").bits[-1] == "0"
    run.save_digital(tmp_path / "mixed.vcd")
    assert (tmp_path / "mixed.vcd").stat().st_size > 0
    assert run.summary().steps > 0 and run.energy().accounts and not run.warnings


def test_other_projects_have_no_digital_part(lag: CompiledModel) -> None:
    project = Project.from_text("a.scape", "component a\nend\n")
    assert not project.is_mixed
    with pytest.raises(Error) as error:
        project.mixed()
    assert error.value.code == "invalid-request"
    wrong = End("socket", "x")  # type: ignore[arg-type]
    with pytest.raises(Error) as error:
        Project(MODELS / "lag.scape").model().coupled(None, [(wrong, End.pin("a"))])
    assert error.value.code == "invalid-setting"


def test_functions_supply_inputs_of_coupled_runs() -> None:
    model = Project(MODELS / "lag.scape").model()
    names = [channel.name for channel in model.compile().inputs]
    mixed = model.coupled(None, [(End.threshold("v", 0.5), End.pin("high"))])
    assert mixed.digital is None and mixed.pins == ["high"]
    assert names == ["u"]

    class Source:
        def __call__(self, time: float) -> float:
            if time > 0.02:
                raise ValueError("empty")
            return 1.0

    source = Source()
    run = mixed.simulate(stop=0.01, rtol=1e-8, atol=1e-10)
    run.set_input_function("u", source, every=0.005)
    edges = run.exchange([], 10_000_000_000)
    # The time constant is 1 ms: 0.5 = 1 - exp(-t).
    assert [(own.pin, own.level) for own in edges] == [(0, True)]
    assert edges[0].time == pytest.approx(1e9 * math.log(2), rel=1e-5)
    snapshot = run.snapshot()
    assert snapshot.time == run.time == pytest.approx(0.01)
    with pytest.raises(Error) as error:
        run.advance_to(0.03)
    assert isinstance(error.value.original, ValueError)
    run.restore(snapshot)
    run.set("u", 0)
    run.advance_by(1e-3)
    assert run.value("v") == pytest.approx(math.exp(-1), rel=1e-4)
    with pytest.raises(Error) as error:
        run.exchange([Edge(0, 0, True)], 5)
    assert error.value.code == "invalid-request"
    # The function belongs only to the run and the snapshot.
    seen = weakref.ref(source)
    del source, run, snapshot, error
    gc.collect()
    assert seen() is None


def test_a_netlist(tmp_path: Path) -> None:
    text = "Divider\nv1 in 0 4\nr1 in out {r}\nr2 out 0 3k\n.param r=9k\n.op\n.tran 1m 10m\n.end\n"
    netlist = Netlist.from_text("d.cir", text, parameters={"r": "1k"})
    assert netlist.title == "Divider" and netlist.analyses == ["op", "tran"]
    assert not netlist.warnings
    table = netlist.run(0)
    assert isinstance(table, NetlistTable) and len(table) == 1
    assert table["out.v"] == pytest.approx([3]) and table.units["out.v"] == "V"
    table.save(tmp_path / "divider.csv")
    assert (tmp_path / "divider.csv").stat().st_size > 0
    run = netlist.simulate(1)
    assert run.run() == "reached" and run.time == pytest.approx(0.01)
    assert run.value("out.v") == pytest.approx(3)
    point = netlist.model(0).compile().simulate().operating_point().simulation
    assert point.value("out.v") == pytest.approx(3)
    requests: list[tuple[Callable[[], object], str]] = [
        (lambda: netlist.run(2), "invalid-argument"),
        (lambda: netlist.simulate(0), "invalid-request"),
        (lambda: table["x"], "unknown-name"),
        (lambda: Netlist("d.cir", dialect="other"), "invalid-setting"),  # type: ignore[arg-type]
        (lambda: Project().set_dialect("other"), "invalid-setting"),  # type: ignore[arg-type]
    ]
    for request, code in requests:
        with pytest.raises(Error) as error:
            request()
        assert error.value.code == code


def test_a_unit_is_written_and_used(tmp_path: Path) -> None:
    # The header of a library for Linux with the mark of the runtime. Nobody
    # loads it.
    head = b"\x7fELF\x02\x01\x01" + bytes(9) + b"\x03\0\x3e\0"
    runtime = tmp_path / "fmu.so"
    runtime.write_bytes(head + b"rustscape-fmu-runtime-format-1;")
    model = Project(MODELS / "lag.scape").model()
    path = tmp_path / "lag.fmu"
    model.export_unit(path, runtimes=[runtime], kinds="cs", name="own", stop=1)
    with pytest.raises(Error) as error:
        model.export_unit(path, runtimes=[runtime], kinds="none")  # type: ignore[arg-type]
    assert error.value.code == "invalid-setting"
    project = Project()
    project.add_unit(path, "part", kind="cs", step=0.5, isolate=True, time_limit=5)
    assert project.components() == ["part"]
    with pytest.raises(Error) as error:
        project.add_unit(path, "other", time_limit=0)
    assert error.value.code == "invalid-setting"
    with pytest.raises(rustscape.Error) as error:
        project.model().compile().simulate().start()
    assert error.value.code == "unit-failed"


COIL = """component coil
  variables
    i = {value = {0, 'A'}, priority = priority.high};
    P = {0, 'W'};
  end
  equations
    {100, 'V'}*sin({100*pi, 'rad/s'}*time) == {10, 'mH'}*der(i) + {2, 'Ohm'}*i;
    P == {2, 'Ohm'}*i^2;
  end
end
"""


def test_everything_that_compiles_takes_a_phasor(tmp_path: Path) -> None:
    model = Project.from_text("coil.scape", COIL).model()
    links = [(End.threshold("P", 700), End.pin("hot"))]
    run = model.coupled(None, links, phasor="50 Hz").simulate(stop=0.2)
    run.run()
    # The mean power of 26.85 A in 2 Ohm.
    assert run.value("P") == pytest.approx(1e4 / (4 + math.pi**2), rel=1e-4)
    assert run.results.phasor_frequency == 50
    with pytest.raises(Error) as error:
        Project(MODELS / "charge.vams").mixed("charge", phasor=50)
    assert error.value.code == "phasor-unsupported"
    runtime = tmp_path / "fmu.so"
    head = b"\x7fELF\x02\x01\x01" + bytes(9) + b"\x03\0\x3e\0"
    runtime.write_bytes(head + b"rustscape-fmu-runtime-format-1;")
    path = tmp_path / "coil.fmu"
    model.export_unit(path, runtimes=[runtime], outputs=["i.re"], phasor=50)
    with pytest.raises(Error) as error:
        model.export_unit(path, runtimes=[runtime], outputs=["i.re"])
    assert "i.re" in str(error.value)
    with pytest.raises(TypeError, match="bool"):
        model.compile(phasor=True)


def test_a_page_shows_a_mechanism(tmp_path: Path) -> None:
    text = """mechanism pendulum
  bodies
    bob = sphere({1, 'kg'}, {0.1, 'm'}, at = {[0.5 0 0], 'm'});
  end
  joints
    hinge = revolute(ground, bob, [0 -1 0]);
  end
end"""
    project = Project.from_text("pendulum.scape", text)
    run = project.model("pendulum").compile().simulate(stop=0.1)
    run.run()
    page = tmp_path / "view.html"
    run.save_view(page, ["hinge.*"], title="<A pendulum>")
    shown = page.read_text(encoding="utf-8")
    assert "&lt;A pendulum&gt;" in shown and "hinge.w" in shown
    run.save_view(page)
    assert "hinge.w" not in page.read_text(encoding="utf-8")
    with pytest.raises(Error):
        run.save_view(page, plots=["nothing"])


def test_robots_have_meshes(tmp_path: Path) -> None:
    (tmp_path / "a.obj").write_text("v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n")
    robot = tmp_path / "brick.urdf"
    robot.write_text(
        """<robot name="brick"><link name="base"/><link name="arm"><inertial>
        <mass value="1"/><inertia ixx="1" iyy="1" izz="1"/></inertial><visual>
        <geometry><mesh filename="a.obj"/></geometry></visual></link>
        <joint name="hinge" type="continuous"><parent link="base"/>
        <child link="arm"/></joint></robot>"""
    )
    use = "component use\n  components\n    robot = brick;\n  end\nend"
    for meshes, count in ((None, 1), (tmp_path, 0)):
        project = Project.from_text("use.scape", use)
        project.add_robot(robot, meshes)
        about = [own for own in project.model("use").warnings if "mesh" in own.message]
        assert len(about) == count
