"""Computes the numbers behind the scenes of the tour and writes data.json beside this file.

Needs the command line of rustscape, built for speed:
python site/tour/data.py [COMMAND]. Run it again after a change of one of these models.
"""

import base64
import csv
import json
import re
import struct
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
COMMAND = sys.argv[1] if len(sys.argv) > 1 else str(ROOT / "target/release/rustscape")
DIGITS = 4


def short(values, digits=DIGITS):
    return [float(f"{float(own):.{digits}g}") if abs(float(own)) > 1e-9 else 0 for own in values]


def table(model, options, names):
    """The columns of a run, by a short name."""
    with tempfile.TemporaryDirectory() as folder:
        file = Path(folder) / "run.csv"
        subprocess.run([COMMAND, "run", model, *options, "-o", str(file)], cwd=ROOT, check=True,
                       capture_output=True)
        rows = list(csv.reader(file.open()))
    heads = [own.rsplit(" [", 1)[0] for own in rows[0]]
    return {own: short(row[heads.index(name)] for row in rows[1:]) for own, name in names.items()}


def numbers(text, kind):
    data = base64.b64decode(text)
    return struct.unpack(f"<{len(data) // struct.calcsize(kind)}{kind}", data)


def motion(model, options):
    """What the page that plays a motion gets."""
    with tempfile.TemporaryDirectory() as folder:
        file = Path(folder) / "motion.html"
        subprocess.run([COMMAND, "run", model, *options, "--view", str(file), "-o", str(Path(folder) / "run.csv")],
                       cwd=ROOT, check=True, capture_output=True)
        text = file.read_text()
        rows = list(csv.reader((Path(folder) / "run.csv").open()))
    own = json.loads(re.search(r'<script[^>]*type="application/json"[^>]*>(.*?)</script>', text, re.S)[1])
    times, poses, count = numbers(own["times"], "d"), numbers(own["poses"], "f"), len(own["bodies"])
    frames = [[poses[(k * count + n) * 7:(k * count + n + 1) * 7] for n in range(count)] for k in range(len(times))]
    return own, times, frames, {head.rsplit(" [", 1)[0]: short(row) for head, *row in zip(*rows)}


def arm():
    _, times, frames, columns = motion("docs/examples/mechanisms/moved_arm.scape", ["--stop", "4.2 s", "--interval", "20 ms"])
    return {"t": short(times), "effort": columns["shoulder.effort"],
            "upper": [short(own) for own in zip(*(frame[1] for frame in frames))],
            "lower": [short(own) for own in zip(*(frame[2] for frame in frames))]}


def buoy():
    own, times, frames, _ = motion("docs/examples/water/moored.scape", ["--stop", "40 s", "--interval", "200 ms"])
    bends, points = numbers(own["bends"], "f"), sum(own["between"] for own in own["strands"])
    lines = []
    for k in range(0, len(times), 2):
        at, line = k * points * 3, []
        for strand in own["strands"]:
            line += [bends[at + n * 3 + c] for n in range(0, strand["between"], 2) for c in range(3)]
            at += strand["between"] * 3
        lines.append([round(value, 2) for value in line])
    return {"t": short(times), "pose": [short(own) for own in zip(*(frame[1] for frame in frames))], "lines": lines,
            "ends": [[end[1] for end in strand["ends"]] for strand in own["strands"]],
            "soft_start": own["sea"]["soft_start"], "waves": short(numbers(own["sea"]["waves"], "d"), 6)}


SCENES = {
    "motor": lambda: table("docs/examples/motor.scape", ["--stop", "0.5 s"],
                           {"t": "time", "w": "rotor.w", "i": "coil.i_L"}),
    "drone": lambda: table("packs/propulsion/examples/flight_quadcopter.scape", ["--stop", "1200 s", "--interval", "5 s"],
                           {"t": "time", "h": "quad.height", "soc": "quad.soc", "w": "quad.drive.w",
                            "p": "quad.P_battery", "all": "quad.E_cells", "wake": "quad.E_wake"}),
    "car": lambda: table("packs/vehicle/examples/urban_cycle.scape",
                         ["--stop", "120 s", "--interval", "0.5 s", "--rtol", "1e-4", "--atol", "1e-7"],
                         {"t": "time", "v": "car.v", "x": "car.distance", "p": "car.P", "soc": "car.soc"}),
    "robot": lambda: table("packs/electronics/examples/parking_robot.scape", ["--stop", "5 s", "--interval", "20 ms"],
                           {"t": "time", "x": "robot.x", "heard": "robot.distance", "wheel": "robot.left.counter.angle",
                            "arm": "robot.servo.angle"}),
    "house": lambda: table("packs/energy/examples/house_day.scape",
                           ["--set", "home.hour=0", "--phasor", "50 Hz", "--stop", "24 hr", "--interval", "10 min"],
                           {"t": "time", "sun": "home.P_solar", "load": "home.P_load", "grid": "home.P_grid",
                            "level": "home.level"}),
    "arm": arm,
    "buoy": buoy,
}

with ThreadPoolExecutor(4) as pool:
    found = dict(zip(SCENES, pool.map(lambda own: own(), SCENES.values())))
target = Path(__file__).with_name("data.json")
target.write_text(json.dumps(found, separators=(",", ":")) + "\n")
print(f"{target.name} has {target.stat().st_size} bytes")
