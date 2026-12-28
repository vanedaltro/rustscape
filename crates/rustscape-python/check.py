"""Builds the wheel and tests it in a new virtual environment.

    python check.py                  builds a wheel into target/python/wheels
    python check.py --wheels FOLDER  tests a wheel that exists
    python check.py --notebook       computes the notebook of the tutorial with a
                                     kernel of Jupyter, instead of the other tests

Everything goes below `target/python`. `just scenario` must run before, so that
the numbers can be compared with those of Rust. It installs tools from PyPI,
which is why `just check` does not include it.
"""

import argparse
import os
import shutil
import subprocess
import sys
import venv
import zipfile
from pathlib import Path

CRATE = Path(__file__).resolve().parent
TARGET = CRATE.parents[1] / "target" / "python"
MATURIN = "maturin==1.17.0"
# Not all of these exist for the newest Python yet. Tests without them are skipped.
OPTIONAL = ["mypy>=2.5,<3", "pandas>=2", "pandas-stubs", "anywidget>=0.9.13,<1"]


# What the notebook of the tutorial needs beside the package.
KERNEL = ["numpy", "anywidget>=0.9.13,<1", "nbclient>=0.10,<1", "ipykernel>=6.29,<8"]
INSTALL = ["-m", "pip", "install", "-q", "--only-binary", ":all:"]


def run(*command: object, **options: object) -> bool:
    print("+", *command, flush=True)
    return subprocess.run([str(part) for part in command], **options).returncode == 0  # type: ignore[call-overload,no-any-return]


def environment(name: str) -> Path:
    """Makes an empty virtual environment and returns its Python."""
    folder = TARGET / name
    venv.create(folder, clear=True, with_pip=True)
    return folder / ("Scripts/python.exe" if os.name == "nt" else "bin/python")


def build() -> Path:
    """Builds the wheel."""
    wheels = TARGET / "wheels"
    shutil.rmtree(wheels, ignore_errors=True)
    python = environment("build")
    manifest = CRATE / "Cargo.toml"
    # A wheel names the licences of all crates in it.
    licences = CRATE / "LICENSE-parts.txt"
    command = ["cargo", "xtask", "release", "licences", "rustscape-python", "host", licences]
    if not run(*command, cwd=CRATE.parents[1]):
        sys.exit("the licences were not collected")
    # A compiler writes the paths of its files into a library.
    flags = {"CARGO_ENCODED_RUSTFLAGS": f"--remap-path-prefix={Path.home()}=~"}
    command = ["build", "--release", "-m", manifest, "-i", python, "-o", wheels]
    if not run(python, "-m", "pip", "install", "-q", MATURIN) or not run(
        python, "-m", "maturin", *command, env={**os.environ, **flags}
    ):
        sys.exit("the wheel was not built")
    tells_nothing(wheels)
    return wheels


def tells_nothing(wheels: Path) -> None:
    """Fails if a wheel names the home directory of who built it."""
    home = Path.home()
    # A short one, such as `/root`, tells nothing and can be there by chance.
    if len(home.parts) <= 2:
        return
    for wheel in wheels.glob("*.whl"):
        with zipfile.ZipFile(wheel) as packed:
            for name in packed.namelist():
                if str(home).encode() in packed.read(name):
                    sys.exit(f"{wheel.name}: {name} names your home directory")


def notebook(wheels: Path, write: bool) -> None:
    """Computes the notebook of the tutorial with a kernel."""
    python = environment("notebook")
    own = ["--no-index", "--no-deps", "--find-links", wheels, "rustscape"]
    if not run(python, *INSTALL, *KERNEL) or not run(python, *INSTALL, *own):
        sys.exit("the package or Jupyter was not installed")
    # The kernel must be that of this environment, and nobody's settings count.
    kept = {key: value for key, value in os.environ.items() if not key.startswith("JUPYTER_")}
    folder = python.parents[1]
    places = {f"JUPYTER_{name}_DIR": str(folder / name.lower()) for name in ("CONFIG", "RUNTIME")}
    variables = {**kept, **places, "IPYTHONDIR": str(folder / "ipython")}
    options = ["--write"] if write else []
    if not run(python, CRATE / "notebook.py", *options, env=variables):
        sys.exit(1)


def main() -> None:
    parser = argparse.ArgumentParser(description="Builds and tests the Python package.")
    parser.add_argument("--wheels", type=Path, help="a folder with a wheel to test")
    parser.add_argument("--notebook", action="store_true", help="only compute the notebook")
    parser.add_argument("--write", action="store_true", help="save the outputs of the notebook")
    parser.add_argument("--strict", action="store_true", help="fail without the optional tools")
    options = parser.parse_args()
    wheels = options.wheels or build()
    if options.notebook or options.write:
        notebook(wheels, options.write)
        return
    python = environment("test")
    install = [python, *INSTALL]
    if not run(*install, "numpy", "pytest>=9,<10"):
        sys.exit("NumPy and pytest were not installed")
    # Nothing but the wheel itself may come from the folder.
    if not run(*install, "--no-index", "--no-deps", "--find-links", wheels, "rustscape"):
        sys.exit("there is no wheel for this platform")
    if not run(*install, *OPTIONAL) and options.strict:
        sys.exit("the optional tools were not installed")
    variables = {**os.environ, "RUSTSCAPE_SCENARIO": "1"}
    if not run(python, "-m", "pytest", "-ra", CRATE / "tests", cwd=TARGET, env=variables):
        sys.exit(1)
    # For `just scenario-compare`.
    folder = TARGET.parent / "scenario"
    scenario = CRATE / "examples" / "scenario.py"
    models = CRATE.parents[1] / "bindings" / "scenario"
    if not run(python, scenario, models, folder / "python.txt"):
        sys.exit("the scenario failed")


if __name__ == "__main__":
    main()
