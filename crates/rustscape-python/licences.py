"""Collects the licences of the crates in the wheel for this system.

The wheel takes the file `LICENSE-parts.txt` along. It needs only Python 3.8, so
that it runs where wheels are built.
"""

import subprocess
import sys
from pathlib import Path

CRATE = Path(__file__).resolve().parent


def main() -> int:
    version = subprocess.run(["rustc", "-vV"], check=True, stdout=subprocess.PIPE)
    lines = version.stdout.decode().splitlines()
    host = next(line.split(": ")[1] for line in lines if line.startswith("host: "))
    command = ["cargo", "xtask", "release", "licences", "rustscape-python", host]
    command.append(str(CRATE / "LICENSE-parts.txt"))
    return subprocess.run(command, cwd=str(CRATE.parents[1])).returncode


if __name__ == "__main__":
    sys.exit(main())
