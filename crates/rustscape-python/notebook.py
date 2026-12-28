"""Computes the notebook of the tutorial with a kernel, as Jupyter does.

    python notebook.py          compares its texts with those that are saved
    python notebook.py --write  saves its outputs, after a change

It needs the package with the extra `notebook`, and `nbclient` and `ipykernel`.
`just notebook` installs all of them in an environment of their own. The usual
tests compute the same cells without a kernel; see `tests/test_notebook_file.py`.
"""

from __future__ import annotations

import argparse
import re
import sys
import tempfile
from pathlib import Path
from typing import Any

import nbformat
from nbclient import NotebookClient

NOTEBOOK = Path(__file__).resolve().parents[2] / "docs/tutorial/crane.ipynb"
# A notebook of the tutorial should open quickly everywhere.
MOST = 1_000_000


def texts(book: Any) -> list[str]:
    """What a reader without pictures sees of each output."""
    found = []
    for cell in book.cells:
        for own in cell.get("outputs", []):
            text = own.text if own.output_type == "stream" else own.data.get("text/plain", "")
            if own.output_type == "display_data":
                # A view says how far it has come, which depends on the computer.
                text = re.split(r"[ >]", text)[0]
            found.append(f"{cell.id}: {text}")
    return found


def compute(book: Any) -> Any:
    """The notebook with new outputs, computed in an empty folder."""
    book = nbformat.from_dict(book)  # type: ignore[no-untyped-call]
    with tempfile.TemporaryDirectory() as folder:
        client = NotebookClient(
            book,
            timeout=600,
            kernel_name="python3",
            record_timing=False,
            # The views of a run have become pictures, so their state is of no use.
            store_widget_state=False,
            resources={"metadata": {"path": folder}},
        )
        client.execute()
    # What the kernel says about itself, such as its version.
    book.metadata.language_info = {"name": "python"}
    return book


def main() -> None:
    parser = argparse.ArgumentParser(description="Computes the notebook of the tutorial.")
    parser.add_argument("--write", action="store_true", help="save the outputs")
    options = parser.parse_args()
    saved = nbformat.read(NOTEBOOK, as_version=4)  # type: ignore[no-untyped-call]
    before = texts(saved)
    book = compute(saved)
    if options.write:
        text = nbformat.writes(book)  # type: ignore[no-untyped-call]
        if len(text.encode()) > MOST:
            sys.exit(f"the notebook has {len(text.encode())} bytes, more than {MOST}")
        NOTEBOOK.write_text(text + "\n", encoding="utf-8", newline="\n")
        print(f"{NOTEBOOK.name} was written with {len(text.encode())} bytes")
        return
    after = texts(book)
    if before != after:
        for old, new in zip(before, after, strict=False):
            if old != new:
                print(f"saved:\n{old}\nnow:\n{new}")
        sys.exit("the outputs differ from those that are saved; see `--write`")
    print(f"{len(after)} outputs are as saved")


if __name__ == "__main__":
    main()
