"""Errors have the fields that all languages share."""

from __future__ import annotations

import pickle
from pathlib import Path

import pytest

import rustscape
from rustscape import Error, Project

WRONG = """component mix
  parameters
    R = {1, 'Ohm'};
  end
  variables
    i = {0, 'A'};
  end
  equations
    R*i == {3, 'A'};
  end
end
"""


def test_a_mistake_in_a_model_has_a_place(tmp_path: Path) -> None:
    file = tmp_path / "mix.scape"
    file.write_text(WRONG)
    with pytest.raises(Error) as caught:
        Project(file).model()
    error = caught.value
    assert isinstance(error, Exception) and error.code == "unit-mismatch"
    assert error.file is not None and error.file.endswith("mix.scape")
    assert (error.line, error.column) == (9, 5)
    assert error.time is None and error.original is None and error.__cause__ is None
    assert "R*i == {3, 'A'};" in str(error) and error.message in str(error)
    assert repr(error) == f"<rustscape.Error unit-mismatch: {error.message}>"
    first = error.messages[0]
    assert (first.severity, first.code, first.message) == ("error", error.code, error.message)
    assert first.places[0].line == 9 and str(first).startswith("error[unit-mismatch]")


def test_check_lists_messages_without_raising() -> None:
    project = Project()
    project.add_text("mix.scape", WRONG)
    assert "unit-mismatch" in [message.code for message in project.check()]
    assert project.components() == ["mix"]
    assert repr(project) == "<rustscape.Project with mix>"


def test_errors_can_move_to_another_process() -> None:
    with pytest.raises(Error) as caught:
        Project.from_text("mix.scape", WRONG).model()
    copy = pickle.loads(pickle.dumps(caught.value))
    assert type(copy) is Error and copy.__dict__ == caught.value.__dict__
    assert str(copy) == str(caught.value)


def test_a_wrong_override_is_named() -> None:
    text = WRONG.replace("'A'};\n  end\nend", "'V'};\n  end\nend")
    project = Project.from_text("mix.scape", text)
    with pytest.raises(Error) as caught:
        project.model(overrides={"R": "3 kg"})
    assert caught.value.file == "override of `R`"
    with pytest.raises(TypeError):
        project.model(overrides={"R": 3})  # type: ignore[dict-item]


def test_times_with_units() -> None:
    assert rustscape.seconds("2 ms") == 0.002
    with pytest.raises(Error):
        rustscape.seconds("2 kg")
    assert Error("own").code == "general" and Error("own").message == "own"
