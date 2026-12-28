"""The installed package as a whole: stubs, descriptions, examples."""

from __future__ import annotations

import inspect
import math
import os
import re
import subprocess
import sys
from importlib import metadata, util
from pathlib import Path

import pytest

import rustscape
import rustscape.build

HERE = Path(__file__).parent
ROOT = HERE.parents[2]
PAGES = [ROOT / "docs/bindings/python.md", HERE.parent / "README.md"]


def run(*arguments: str, cwd: Path) -> str:
    result = subprocess.run(
        [sys.executable, *arguments], cwd=cwd, capture_output=True, text=True, check=False
    )
    assert result.returncode == 0, result.stdout + result.stderr
    return result.stdout


def test_the_wheel_is_tested_and_not_the_source() -> None:
    assert ROOT not in Path(rustscape.__file__).parents or "site-packages" in rustscape.__file__
    assert rustscape.__version__ == metadata.version("rustscape")
    tags = metadata.distribution("rustscape").read_text("WHEEL") or ""
    assert "cp311-abi3-" in tags
    assert (Path(rustscape.__file__).parent / "py.typed").is_file()


needs_mypy = pytest.mark.skipif(util.find_spec("mypy") is None, reason="mypy is not installed")


@needs_mypy
def test_everything_has_stubs(tmp_path: Path) -> None:
    assert "Success" in run("-m", "mypy.stubtest", "rustscape", cwd=tmp_path)


@needs_mypy
def test_the_types_fit_the_programs(tmp_path: Path) -> None:
    config = tmp_path / "mypy.ini"
    config.write_text("[mypy]\nstrict = True\n")
    options = ["--config-file", str(config), "--cache-dir", str(tmp_path / "cache")]
    run("-m", "mypy", *options, "-p", "rustscape", cwd=tmp_path)
    # A program for one system must not hide a mistake that another one shows.
    for system in ("linux", "darwin", "win32"):
        own = [*options, "--platform", system, str(HERE), str(HERE.parent / "examples")]
        run("-m", "mypy", *own, cwd=tmp_path)


def test_everything_has_a_description() -> None:
    missing = []
    for module in [rustscape, rustscape.build]:
        for name in module.__all__:
            own = getattr(module, name)
            if name in ("__version__", "Operand"):
                continue
            if not inspect.getdoc(own):
                missing.append(name)
            if inspect.isclass(own):
                public = [part for part in vars(own) if not part.startswith("_")]
                fields = getattr(own, "__dataclass_fields__", {})
                missing += [
                    f"{name}.{part}"
                    for part in public
                    if part not in fields and not inspect.getdoc(getattr(own, part))
                ]
    assert missing == []


@pytest.mark.parametrize("page", PAGES, ids=lambda page: page.name)
def test_the_examples_of_the_documentation(page: Path, tmp_path: Path) -> None:
    pytest.importorskip("pandas")
    pytest.importorskip("anywidget")
    text = page.read_text(encoding="utf-8")
    blocks = re.findall(r"```(python|text)\n(.*?)```", text, re.DOTALL)
    programs = [body for kind, body in blocks if kind == "python"]
    expected = "".join(body for kind, body in blocks if kind == "text")
    assert programs and expected
    file = tmp_path / "example.py"
    file.write_text("\n".join(programs), encoding="utf-8")
    assert run(str(file), cwd=tmp_path) == expected


@pytest.mark.parametrize("page", ["README.md", "docs/cad.md"])
def test_the_only_example_of_a_page(page: str, tmp_path: Path) -> None:
    text = (ROOT / page).read_text(encoding="utf-8")
    found = re.findall(r"```python\n([^`]*)```\s*```text\n(.*?)```", text, re.DOTALL)
    assert len(found) == 1
    file = tmp_path / "example.py"
    file.write_text(found[0][0], encoding="utf-8")
    assert run(str(file), cwd=ROOT) == found[0][1]


def test_the_model_of_the_tutorial() -> None:
    model = rustscape.Project(ROOT / "docs/tutorial/circuit").model("rc")
    simulation = model.compile().simulate(stop=10e-3, interval=2e-3, record=["store.vc"])
    simulation.run()
    levels = [9 * (1 - math.exp(-k)) for k in range(6)]
    assert simulation.results["store.vc"] == pytest.approx(levels, abs=1e-3)


def test_the_shared_scenario(tmp_path: Path) -> None:
    file = tmp_path / "python.txt"
    example = HERE.parent / "examples/scenario.py"
    run(str(example), str(ROOT / "bindings/scenario"), str(file), cwd=tmp_path)
    other = ROOT / "target/scenario/rust.txt"
    if not other.exists():
        assert "RUSTSCAPE_SCENARIO" not in os.environ, "`just scenario` did not run"
        pytest.skip("run `just scenario` first")
    assert file.read_text() == other.read_text()


def test_the_licences_of_all_parts_are_there() -> None:
    files = metadata.files("rustscape") or []
    texts = {file.name: file.read_text() for file in files if "LICENSE" in file.name}
    assert "Permission is hereby granted" in texts["LICENSE"]
    assert "\nflatbuffers " in texts["LICENSE-parts.txt"]
