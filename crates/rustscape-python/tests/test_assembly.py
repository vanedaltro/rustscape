"""Mechanisms from CAD assemblies.

The arm is that of the shared scenario, which compares what the functions give
with other languages.
"""

from __future__ import annotations

import math
from pathlib import Path
from typing import Any

import numpy as np
import pytest

from rustscape import Assembly, AssemblyText, Error, JointChoice, Project

ROBOT = Path(__file__).parents[3] / "bindings/scenario/robot"
ARM = ROBOT / "arm.step"


def code(function: Any, *arguments: Any, **options: Any) -> str:
    with pytest.raises(Error) as caught:
        function(*arguments, **options)
    return caught.value.code


def test_masses_by_density_and_by_hand() -> None:
    own = Assembly(ARM)
    assert own.warnings == [] and "4 bodies" in repr(own)
    # A plate of 60 x 40 x 10 mm with a hole that has a radius of 5 mm.
    hole = 250 * math.pi
    volume = 24000 - hole
    stand = own.parts()[0]
    assert (stand.name, stand.bodies, stand.solids) == ("stand", ["stand"], 1)
    assert stand.mass is None and stand.inertia is None and stand.problem is None
    assert stand.volume == pytest.approx(1e-9 * volume, rel=1e-9)
    by_hand = "0.8 kg; [20 0 0] mm; [2 3 4] kg*cm^2"
    parts = own.parts(density=7850, masses={"arm": by_hand, "weight#2": "20 g"})
    assert parts[0].mass == pytest.approx(7850e-9 * volume, rel=1e-9)
    assert parts[0].centre is not None and parts[1].inertia is not None
    assert parts[0].centre[0] == pytest.approx(1e-3 * (24000 * 30 - hole * 20) / volume, rel=1e-9)
    assert parts[1].mass == 0.8 and parts[1].centre == pytest.approx((0.02, 0, 0))
    assert np.allclose(parts[1].inertia, np.diag([2e-4, 3e-4, 4e-4]), atol=1e-18)
    assert parts[3].mass == pytest.approx(0.02)


def test_bodies_features_and_joints() -> None:
    own = Assembly(str(ARM))
    near = own.bodies[2]
    assert (near.name, near.path, near.part) == ("near", "near", "weight#1")
    assert near.position[0] == pytest.approx(0.12)
    assert np.array_equal(near.rotation, np.eye(3))
    hole, flat = own.features("stand")[:2]
    assert (hole.kind, flat.kind) == ("hole", "flat")
    assert hole.radius == pytest.approx(0.005) and hole.area is None
    assert flat.radius is None and flat.length is None and flat.area
    assert [joint.bodies for joint in own.joints] == [
        ("stand", "arm"),
        ("arm", "near"),
        ("arm", "far"),
    ]
    assert own.joints[0].kind == "revolute" and own.joints[0].clear and own.notes == []
    made = own.write(density=2700)
    assert isinstance(made, AssemblyText) and str(made) == made.text
    clear = own.accept_clear(made.text, base="stand")
    assert "revolute(stand, arm" in clear.text
    assert own.accept(made.text, range(3), base="stand") == clear
    named = own.accept(made.text, [JointChoice(0, "swivel")], base="stand")
    assert "swivel = revolute" in named.text


def test_a_changed_file() -> None:
    text = Assembly(ARM).write(density=2700).text
    assert Assembly(ARM).update(text).changes == []
    found = Assembly(ROBOT / "arm_new.step").update(text)
    assert [(own.kind, own.bodies) for own in found.changes] == [
        ("moved", ["near"]),
        ("reshaped", ["near"]),
    ]


def test_a_number_that_means_another_part_is_noticed(tmp_path: Path) -> None:
    text = Assembly(ARM).write(density=2700).text
    (tmp_path / "arm.scape").write_text(text, encoding="utf-8")
    (tmp_path / "arm.step").write_bytes(ARM.read_bytes())
    assert Project(tmp_path).model().warnings == []
    (tmp_path / "arm.step").write_bytes((ROBOT / "arm_new.step").read_bytes())
    warnings = Project(tmp_path).model().warnings
    assert [own.code for own in warnings] == ["other-part", "other-part"]


def test_a_text_without_a_file(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> None:
    text = Assembly.from_text("arm.step", ARM.read_bytes()).write(density=2700).text
    assert text == Assembly.from_text("arm.step", ARM.read_text()).write(density=2700).text
    assert Project.from_text(str(ROBOT / "arm.scape"), text).model().name == "arm"
    monkeypatch.chdir(tmp_path)
    assert code(Project.from_text("arm.scape", text).model) == "unreadable-file"
    monkeypatch.chdir(ROBOT)
    assert Project.from_text("arm.scape", text).model().name == "arm"


def test_mistakes(tmp_path: Path) -> None:
    assert code(Assembly, tmp_path / "missing.step") == "unreadable-file"
    assert code(Assembly.from_text, "bad.step", b"\xff\x00") == "invalid-step"
    own = Assembly(ARM)
    text = own.write(density=2700).text
    assert code(own.features, "bolt") == "unknown-part"
    assert code(own.parts, masses={"bolt": "1 kg"}) == "unknown-part"
    assert code(own.parts, masses={"arm": "1 second"}) == "invalid-value"
    assert code(own.write) == "unknown-density"
    assert code(own.accept, text, [3], base="stand") == "invalid-argument"
    welded: Any = "welded"
    assert code(own.accept, text, [JointChoice(0, kind=welded)]) == "invalid-argument"
    for wrong in ["1"], [True], [None], [1.5]:
        with pytest.raises(TypeError):
            own.accept(text, wrong)  # type: ignore[arg-type]
