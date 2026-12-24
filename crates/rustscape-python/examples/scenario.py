"""The scenario that every language computes; `bindings/scenario/README.md`
describes it.

    python scenario.py DIRECTORY_OF_THE_MODELS FILE
"""

import struct
import sys
from collections.abc import Iterable
from pathlib import Path
from typing import Any

import rustscape
from rustscape import CompiledModel, Design, Error, Measurement, Project, Unknown

OPTIONS: dict[str, Any] = {
    "stop": 300,
    "rtol": 1e-7,
    "atol": 1e-10,
    "max_step": 5,
    "record": ["T", "on", "loss"],
}


class Record:
    """Lines of the file format."""

    def __init__(self) -> None:
        self.lines = ["rustscape-scenario 1"]

    def section(self, name: str) -> None:
        self.lines.append(f"section {name}")

    def column(self, name: str, values: Iterable[float]) -> None:
        numbers = [struct.pack(">d", value).hex() for value in values]
        self.lines += [f"column {name} {len(numbers)}", *numbers]

    def value(self, name: str, value: float) -> None:
        self.lines.append(f"value {name} {struct.pack('>d', value).hex()}")

    def text(self, name: str, text: object) -> None:
        self.lines.append(f"text {name} {text}")


def draw(time: float) -> float:
    """The shower: 100 W, and 2 W more each second."""
    return 100 + 2 * time


def room(time: float) -> float:
    """The room in degrees Celsius, along a parabola."""
    part = time / 300
    return 20 + part * (1 - part)


def runs(record: Record, compiled: CompiledModel) -> None:
    run = compiled.simulate(**OPTIONS)
    run.set_input_function("draw", draw, every=10)
    run.set_input_function("room", room, continuous=True, unit="degC")
    run.advance_to(60)
    snapshot = run.snapshot()
    for section, conductance in [("run", 8), ("other", 6), ("again", 8)]:
        if section != "run":
            run.restore(snapshot)
        run.set("G", conductance / 1000, "kW/K")
        run.run()
        results = run.results
        record.section(section)
        record.column("time", results.times)
        for name in ["T", "on", "loss"]:
            record.column(name, results[name])
        record.value("T", run.value("T", "degC"))


def steps(record: Record, compiled: CompiledModel) -> None:
    run = compiled.simulate(**OPTIONS)
    run.start()
    times, values = [], []
    for k in range(40):
        run.set("draw", 1500 if k % 2 else 500)
        run.advance_by(0.25)
        times.append(run.time)
        values.append(run.value("T"))
    record.section("steps")
    record.column("time", times)
    record.column("T", values)


def analyses(record: Record, compiled: CompiledModel) -> None:
    run = compiled.simulate(**{**OPTIONS, "stop": 100})
    run.set("draw", 1.8, "kW")
    point = run.operating_point().simulation
    record.section("rest")
    record.value("T", point.value("T"))
    record.value("loss", point.value("loss"))

    linear = point.linearise(["draw"], ["T"])
    record.section("linear")
    for pole in linear.poles():
        record.value("pole.real", pole.real)
        record.value("pole.imaginary", pole.imag)
    response = linear.frequency_response("T", "draw", [0, 1e-4, 1e-3])
    record.column("real", response.real)
    record.column("imaginary", response.imaginary)

    design = Design.grid({"G": [4, 8], "draw": [1000, 1500]})
    samples = run.sweep(design, ["T"], threads=2)
    record.section("sweep")
    record.column("T", [sample.outputs["T"] for sample in samples if sample.outputs])

    found = run.sensitivities(["T"], ["G", "draw"], [50, 100])
    record.section("sensitivities")
    record.column("T", found.values[:, 0])
    record.column("G", found.of("T", "G"))
    record.column("draw", found.of("T", "draw"))

    measured = Measurement("T", [25, 50, 75, 100], [320.25, 320.5, 320.625, 320.75])
    fit = run.fit([measured], [Unknown("G", bounds=(1, 20))])
    record.section("fit")
    record.value("G", fit["G"])
    record.value("deviation", fit.parameters[0].deviation or float("nan"))
    record.value("sum_of_squares", fit.sum_of_squares)


class TapClosed(Exception):
    """An error of the program that carries a number."""

    def __init__(self, number: int) -> None:
        super().__init__("tap closed")
        self.number = number


def errors(record: Record, compiled: CompiledModel, wrong: str) -> None:
    def broken(time: float) -> float:
        if time > 25:
            raise TapClosed(42)
        return 1000

    run = compiled.simulate(**OPTIONS)
    run.set_input_function("draw", broken, every=10)
    record.section("function-error")
    try:
        run.run()
    except Error as error:
        assert isinstance(error.original, TapClosed) and error.time is not None
        record.text("code", error.code)
        record.value("time", error.time)
        record.text("original", error.original.number)
    record.column("time", run.results.times)
    record.column("T", run.results["T"])

    record.section("model-error")
    try:
        Project.from_text("wrong.scape", wrong).model()
    except rustscape.Error as error:
        for field in ["code", "file", "line", "column"]:
            record.text(field, getattr(error, field))


def compute(directory: Path) -> str:
    """Computes everything and returns the text of the file."""
    model = Project(directory / "boiler.scape").model(overrides={"C": "8 kJ/K"})
    compiled = model.compile(adjustable=["G"])
    record = Record()
    runs(record, compiled)
    steps(record, compiled)
    analyses(record, compiled)
    errors(record, compiled, (directory / "wrong.scape").read_text(encoding="utf-8"))
    record.lines.append("end")
    return "\n".join(record.lines) + "\n"


if __name__ == "__main__":
    text, file = compute(Path(sys.argv[1])), Path(sys.argv[2])
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(text, encoding="utf-8", newline="\n")
