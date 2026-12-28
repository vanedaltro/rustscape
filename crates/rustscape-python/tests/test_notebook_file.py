"""The notebook of the tutorial, computed from top to bottom without Jupyter.

`just notebook` does the same with a kernel.
"""

from __future__ import annotations

import ast
import contextlib
import io
import json
import re
from pathlib import Path
from typing import Any

import pytest

NOTEBOOK = Path(__file__).parents[3] / "docs/tutorial/crane.ipynb"
BOOK: dict[str, Any] = json.loads(NOTEBOOK.read_text(encoding="utf-8"))
CELLS = [cell for cell in BOOK["cells"] if cell["cell_type"] == "code"]


def compute(source: str, names: dict[str, Any]) -> tuple[str, object]:
    """Computes a cell, and returns what it prints and the value of its last line."""
    program = ast.parse(source)
    last = program.body[-1]
    value = None
    printed = io.StringIO()
    with contextlib.redirect_stdout(printed):
        if isinstance(last, ast.Expr):
            exec(compile(ast.Module(program.body[:-1], []), "cell", "exec"), names)
            value = eval(compile(ast.Expression(last.value), "cell", "eval"), names)
        else:
            exec(compile(program, "cell", "exec"), names)
    return printed.getvalue(), value


def test_the_saved_outputs_are_those_of_the_cells() -> None:
    pytest.importorskip("anywidget")
    names: dict[str, Any] = {}
    compared = 0
    for cell in CELLS:
        printed, value = compute("".join(cell["source"]), names)
        saved = cell["outputs"]
        streams = [own for own in saved if own["output_type"] == "stream"]
        assert printed == "".join("".join(own["text"]) for own in streams), cell["id"]
        for own in saved:
            if own["output_type"] == "execute_result":
                assert repr(value) == "".join(own["data"]["text/plain"]), cell["id"]
                compared += 1
        compared += len(streams)
    assert compared >= 9


def test_every_cell_was_computed_once_and_in_order() -> None:
    assert [cell["execution_count"] for cell in CELLS] == list(range(1, len(CELLS) + 1))
    assert not [cell["id"] for cell in CELLS for own in cell["outputs"] if own["output_type"] == "error"]


def test_the_file_is_small_and_tells_nothing_about_its_computer() -> None:
    text = NOTEBOOK.read_text(encoding="utf-8")
    assert len(text.encode()) < 1_000_000
    assert not re.search(r"/Users/|/home/|/private/|/tmp/|[A-Z]:\\\\", text)
    assert set(BOOK["metadata"]) == {"kernelspec", "language_info"}
    assert BOOK["metadata"]["language_info"] == {"name": "python"}
    assert all(cell["metadata"] == {} for cell in BOOK["cells"])


def test_pictures_and_motions_are_saved_with_it() -> None:
    outputs = [own for cell in CELLS for own in cell["outputs"] if "data" in own]
    pages = ["".join(own["data"]["text/html"]) for own in outputs]
    assert sum("data:image/svg+xml" in page for page in pages) >= 5
    # Two that were asked for, and that of the run that was live.
    assert sum("<iframe" in page for page in pages) == 3
    # Nothing needs a kernel or a network to be shown.
    assert all(set(own["data"]) == {"text/html", "text/plain"} for own in outputs)
