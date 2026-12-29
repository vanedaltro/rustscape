"""Radio circuits and states that repeat.

The shared scenario compares the numbers of a larger circuit with other languages. Here
are closed forms, mistakes, and the programs of the guide.
"""

from __future__ import annotations

import math
import re
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any

import numpy as np
import pytest

import rustscape
from rustscape import Board, Drive, Error, Line, Network, NetworkFile, Project

ROOT = Path(__file__).parents[3]
FILTER = ROOT / "bindings/scenario/radio/filter.s2p"

CURVE = """component curve
  inputs
    u = {0, 'V'};
  end
  variables
    v = {0, 'V'};
    w = {0, 'V'};
  end
  equations
    v == u + {0.1, '1/V^2'}*u^3;
    der(w) == (u - w)/{1, 'ms'};
  end
end
"""


def code(function: Any, *arguments: Any, **options: Any) -> str:
    with pytest.raises(Error) as caught:
        function(*arguments, **options)
    return caught.value.code


def curve() -> rustscape.Simulation:
    return Project.from_text("curve.scape", CURVE).model().compile().simulate()


def test_networks() -> None:
    # A resistor of 100 ohms in series between ports of 50 ohms: S11 = S21 = 1/2.
    one = [[1, 100], [0, 1]]
    own = Network.from_matrices([1e9, 2e9], [one, one], references=50, parameter="ABCD")
    assert len(own) == 2 and len(own.ports) == 2 and not own.has_noise
    assert own.element(1, 1) == pytest.approx([0.5, 0.5])
    assert own.decibels(2, 1) == pytest.approx([20 * math.log10(0.5)] * 2)
    assert own.matrices("ABCD") == pytest.approx(np.array([one, one]))
    assert own.matrices().shape == (2, 2, 2)
    # Two of them are one of 200 ohms.
    assert own.then(own).element(2, 1) == pytest.approx([1 / 3] * 2)
    # Between ports of 100 ohms, S11 is 100/(100 + 200).
    assert own.renormalised(100).element(1, 1) == pytest.approx([1 / 3] * 2)
    assert code(own.element, 3, 1) == code(own.decibels, 1, 0)
    assert code(own.matrices, "Q") == "invalid-argument"
    assert code(own.to_text, format="XY") == "invalid-argument"
    # As many numbers as a matrix of two rows with three, but not in such rows.
    with pytest.raises(ValueError, match="differ in length"):
        Network.from_matrices([1e9], [[[1, 0], [0], [0, 0, 1]]])


def test_touchstone_files(tmp_path: Path) -> None:
    file = Network(FILTER)
    path = tmp_path / "again.s2p"
    file.save(path, format="DB", unit="MHz")
    assert "# MHz S DB" in path.read_text()
    assert Network(path).matrices() == pytest.approx(file.matrices(), abs=1e-12)
    assert np.array_equal(Network.from_text("own.s2p", file.to_text()).matrices(), file.matrices())
    model = file.over_time("filter", error=0.001, poles=12)
    assert model.error <= 0.001 and model.states > 0
    assert "component filter" in str(model)
    assert Project.from_text("filter.scape", str(model)).check() == []
    with pytest.raises((Error, OSError)):
        Network(tmp_path / "missing.s2p")


def test_a_file_as_a_part() -> None:
    project = Project(ROOT / "bindings/scenario/radio")
    front = project.model("front").compile().simulate(stop=1).operating_point().simulation
    file = Network(FILTER)
    beyond = [2 * file.frequencies[-1]]
    assert code(front.s_parameters, beyond, files={"filter": file}) == "outside-data"
    assert code(front.s_parameters, [1e9]) == "unfit-part"
    held = front.s_parameters(beyond, files={"filter": NetworkFile(file, hold=True)})
    assert held.warnings


def test_lines() -> None:
    # A quarter of a wave with 100 ohms makes 200 ohms of 50 ohms.
    quarter = Line(100, 1).network(0.25, [299792458.0], [50, 200])
    assert quarter.element(2, 1) == pytest.approx([-1j], abs=1e-9)
    board = Board(permittivity=4.3, height=1.6e-3)
    strip = Line.with_impedances("microstrip", board, 50, 2.4e9)
    assert strip.waves(2.4e9)[0].impedance == pytest.approx(50)
    assert strip.width is not None
    again = Line.on_board("microstrip", board, strip.width)
    assert again.waves(2.4e9) == strip.waves(2.4e9) and again.gap is None
    assert strip.warnings(1e9, 3e9) == []
    assert code(Line.on_board, "microstrip", board, -1.0) == "invalid-argument"


def test_states_that_repeat() -> None:
    run = curve()
    state = run.periodic_state(50, drives=[Drive("u", 0.2, 50, mean=0.5)])
    # For `m + A cos`, the gain is `1 + 3 a (m^2 + A^2/4)`.
    assert state.gain(("v", 1), ("u", 1)) == pytest.approx(1 + 0.3 * (0.25 + 0.01))
    assert state.tones == [50] and state.unit("v") == "V" and "v" in state.names
    times, values = state.waveform("v", 4)
    assert values[0] == pytest.approx(0.7 + 0.1 * 0.7**3) and times[1] == pytest.approx(0.005)
    assert state.spectrum("v", "mV") == pytest.approx(1e3 * state.spectrum("v"))
    assert run.follow_periodic(state, 2).last[0] < 1e-3

    # Two waves for one input are added.
    drives = [Drive("u", 0.5, 50), Drive("u", 0.2, 63)]
    state = run.periodic_state([50, 63], drives=drives)
    assert state.amplitude("v", (2, -1)) == pytest.approx(0.75 * 0.1 * 0.25 * 0.2)
    assert code(state.spectrum, "nothing") == "unknown-name"
    assert code(run.periodic_state, 50, drives=[Drive("nothing", 1, 50)]) == "unknown-name"
    assert code(state.power, "u", "v") == "unit-mismatch"


def test_the_guide(tmp_path: Path) -> None:
    page = (ROOT / "docs/radio-design.md").read_text(encoding="utf-8")
    shutil.copytree(ROOT / "packs/rf/models", tmp_path / "packs/rf/models")
    blocks = re.findall(r"```(\w+)\n(.*?)```", page, re.DOTALL)
    for kind, body in blocks:
        if kind == "scape":
            name = body.split()[1] + ".scape"
        elif kind == "verilog":
            name = re.findall(r"^module (\w+)", body, re.MULTILINE)[0] + ".va"
        elif kind == "spice":
            name = body.split()[1]
        else:
            continue
        (tmp_path / name).write_text(body, encoding="utf-8")
    program = tmp_path / "guide.py"
    programs = [body for kind, body in blocks if kind == "python"]
    program.write_text("\n".join(programs), encoding="utf-8")
    result = subprocess.run(
        [sys.executable, str(program)], cwd=tmp_path, capture_output=True, text=True, check=False
    )
    assert result.returncode == 0, result.stderr
    assert result.stdout == "".join(body for kind, body in blocks if kind == "text")
