"""Differences between two versions of a model."""

from __future__ import annotations

import json
import subprocess
from pathlib import Path

import pytest
import rustscape
from rustscape import Project

LAMP = """component lamp
  components
    wire = foundation.electrical.elements.resistor(R = {10, 'Ohm'}); % The filament
  end
end
"""


def test_two_texts() -> None:
    old = Project.from_text("lamp.scape", LAMP)
    found = old.difference(Project.from_text("lamp.scape", LAMP.replace("10", "20")), "lamp")
    assert not found.same
    [wire] = json.loads(found.to_json())["parts"]
    assert (wire["name"], wire["changes"]) == ("wire", ["changed"])
    assert wire["values"] == [{"name": "R", "old": "{10, 'Ohm'}", "new": "{20, 'Ohm'}"}]
    assert "R: {10, 'Ohm'} -> {20, 'Ohm'}" in str(found)
    assert found.to_text() == str(found)
    assert repr(found) == "<rustscape.Comparison with 1 differences>"
    assert "prefers-color-scheme" in found.svg()
    assert found.svg(adaptive=False) == found._repr_svg_()

    # One project can be both versions.
    assert old.difference(old).same
    with pytest.raises(rustscape.Error, match="in the new version, "):
        old.difference(Project.from_text("lamp.scape", LAMP.replace("10", "none")))


def test_a_commit(tmp_path: Path) -> None:
    def git(*arguments: str) -> str:
        user = ["-c", "user.name=Test", "-c", "user.email=test@example.org"]
        command = ["git", *user, "-c", "commit.gpgsign=false", *arguments]
        done = subprocess.run(command, cwd=tmp_path, check=True, capture_output=True, text=True)
        return done.stdout.strip()

    model = tmp_path / "lamp.scape"
    model.write_text(LAMP, encoding="utf-8")
    git("init", "--quiet")
    git("add", ".")
    git("commit", "--quiet", "--message", "one")
    model.write_text(LAMP.replace("10", "30"), encoding="utf-8")
    old = Project()
    assert old.add_revision(model, "HEAD") == git("rev-parse", "HEAD")
    assert "R: {10, 'Ohm'} -> {30, 'Ohm'}" in str(old.difference(Project(model)))
    for wrong in ["none", "--help", ""]:
        with pytest.raises(rustscape.Error) as error:
            Project().add_revision(model, wrong)
        assert error.value.code == "unknown-revision"
