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
from rustscape import (
    Assembly,
    Board,
    CompiledModel,
    Design,
    DesignParameter,
    Distribution,
    Drive,
    Edge,
    End,
    Error,
    Explanation,
    FoundGoal,
    FoundLimit,
    Goal,
    JointChoice,
    Limit,
    Line,
    Measure,
    Measurement,
    ModelMessage,
    Netlist,
    NetlistTable,
    Network,
    NetworkFile,
    Optimum,
    Part,
    PeriodicState,
    Project,
    Simulation,
    TimeModel,
    Unknown,
    read_changes,
    write_changes,
)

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

    def matrices(self, own: Any, names: str) -> None:
        for name in names:
            self.column(name, getattr(own, name).ravel())

    def ended(self, progress: str, time: float) -> None:
        self.text("ended", progress)
        self.value("time", time)

    def messages(self, messages: list[ModelMessage]) -> None:
        for own in messages:
            self.value("message.time", own.time)
            self.text("message", f"{own.level} {own.text}".rstrip("\n"))


    def edges(self, edges: list[Edge]) -> None:
        for own in edges:
            self.text("edge", f"{own.pin} {own.time} {int(own.level)}")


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


def pattern(compiled: CompiledModel) -> Simulation:
    run = compiled.simulate(**{**OPTIONS, "stop": 100})
    run.set("draw", 1.8, "kW")
    return run


def analyses(record: Record, compiled: CompiledModel) -> None:
    run = pattern(compiled)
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


def matrices(record: Record, run: Simulation) -> None:
    point = run.trim({"T": 330}, [Unknown("draw", bounds=(0, 2000))]).simulation
    record.section("trim")
    record.value("draw", point.value("draw"))
    record.value("loss", point.value("loss"))

    linear = point.linearise(["draw", "room"], ["T", "loss"])
    record.section("state-space")
    record.matrices(linear.state_space(), "abcd")
    for zero in linear.zeros("loss", "room"):
        record.value("zero.real", zero.real)
        record.value("zero.imaginary", zero.imag)
    record.section("descriptor")
    record.matrices(linear.descriptor(), "eabcd")


def studies(record: Record, run: Simulation) -> None:
    conductance = Distribution.normal(5, 1).within(4, 6)
    design = Design.random(7, 6, {"G": conductance, "draw": Distribution.uniform(1000, 1500)})
    samples = run.sweep(design, ["T"], threads=2)
    record.section("random")
    for name in ["G", "draw"]:
        record.column(name, [sample.values[name] for sample in samples])
    record.column("T", [sample.outputs["T"] for sample in samples if sample.outputs])

    def rest(own: Simulation) -> tuple[float, float]:
        if own.value("G") == 8:
            raise TapClosed(42)
        point = own.operating_point().simulation
        return point.value("T"), point.value("loss")

    samples = run.sweep_with(Design.list(["G", "draw"], [[5, 1800], [8, 1700], [10, 1600]]), rest)
    done = [sample.value for sample in samples if sample.status == "done"]
    record.section("study")
    record.column("T", [own[0] for own in done])
    record.column("loss", [own[1] for own in done])
    for sample in samples:
        if isinstance(sample.error, TapClosed):
            record.text("original", sample.error.number)


def sail(record: Record, directory: Path) -> None:
    def push(time: float, speed: float) -> float:
        if time > 3:
            raise TapClosed(42)
        return 3 * speed - time

    project = Project(directory / "sail.scape")
    project.add_function("push", ["s", "m/s"], "m/s")
    run = project.model().compile().simulate(stop=4, rtol=1e-7, atol=1e-10)
    run.set_function("push", push)
    run.advance_to(2)
    record.section("equation-function")
    record.value("v", run.value("v"))
    try:
        run.run()
    except Error as error:
        assert isinstance(error.original, TapClosed) and error.time is not None
        record.text("code", error.code)
        record.text("original", error.original.number)
        record.value("time", error.time)
    record.column("time", run.results.times)
    record.column("v", run.results["v"])


def bench(record: Record, directory: Path) -> None:
    output = "stage.b.v"
    project = Project(directory / "bench.scape")
    project.add_verilog(directory / "filter.va")
    compiled = project.model().compile()
    run = compiled.simulate(stop=0.01, record=[output])
    record.section("verilog-a")
    for _ in range(2):
        progress = run.run()
        record.ended(progress, run.time)
    run.finish()
    record.messages(run.take_messages())
    record.column("time", run.results.times)
    record.column(output, run.results[output])

    run = compiled.simulate(stop=0.01, record=[output])
    point = run.operating_point_for("noise").simulation
    noise = point.noise(output, [1, 100, 10000])
    record.section("noise")
    record.column("density", noise.density)
    for source, own in zip(noise.sources, noise.contributions, strict=True):
        record.column(source.label, own)
    total = point.noise_total(output, 1, 1000)
    record.value("rms", total.rms)
    record.column("powers", total.powers)

    found = run.operating_point_for("frequency").simulation.stimulated(output, [0, 100])
    record.section("stimulated")
    record.column("real", found.real)
    record.column("imaginary", found.imaginary)


def counter(record: Record, directory: Path) -> None:
    model = Project(directory / "counter.v").digital(overrides={"LAST": "6"})
    run = model.simulate(stop=60e-9, record=["counter.*"])
    run.set("counter.enable", 1)
    record.section("digital")
    for _ in range(2):
        progress = run.run()
        record.ended(progress, run.time)
    record.messages(run.take_messages())
    trace = run.trace("counter.count")
    record.column("time", trace.times)
    record.column("count", trace.values)
    record.text("count", trace.bits[-1])
    run.set("counter.enable", 0)
    run.set_bits("counter.bus", "01xz")
    run.advance_by(0)
    record.text("bus", run.bits("counter.bus"))
    record.text("level", run.bits("counter.level"))


def charge(record: Record, directory: Path) -> None:
    links = [
        (End.pin("go"), End.net("charge.go")),
        (End.threshold("out.V", 2.5), End.pin("half")),
    ]
    model = Project(directory / "charge.vams").mixed(overrides={"r1.r": "1900"}, links=links)
    record.section("mixed")
    for own in model.converters:
        record.text("converter", f"{own.path} {own.module} {own.above}")
    record.text("pins", " ".join(model.pins))
    run = model.simulate(stop=8e-3, rtol=1e-8, atol=1e-10, record=["out.V"])
    run.record_digital(["charge.*"])
    seen = run.exchange([Edge(1_000_000_000, 0, True)], 2_000_000_000)
    record.messages(run.take_messages())
    snapshot = run.snapshot()
    seen += run.exchange([], 6_000_000_000)
    record.edges(seen)
    record.value("out.V", run.value("out.V"))
    record.value("changes", run.digital_value("charge.changes"))
    run.restore(snapshot)
    record.edges(run.exchange([Edge(2_500_000_000, 0, False)], 5_000_000_000))
    progress = run.run()
    record.ended(progress, run.time)
    record.messages(run.take_messages())
    record.column("time", run.results.times)
    record.column("out.V", run.results["out.V"])
    trace = run.trace("charge.go")
    record.column("go.time", trace.times)
    record.text("go", " ".join(trace.bits))
    record.text("level", int(run.level(1)))


def relay(record: Record, directory: Path) -> None:
    digital = Project(directory / "relay.v").digital()
    links = [
        (End.net("relay.on"), End.levels("u", 0, 1)),
        (End.threshold("v", 0.6, 0.4), End.net("relay.high")),
        (End.net("relay.on"), End.pin("on")),
    ]
    model = Project(directory / "lag.scape").model().coupled(digital, links)
    run = model.simulate(stop=3e-3, rtol=1e-8, atol=1e-10)
    record.section("coupled")
    record.edges(run.exchange([], 2_000_000_000))
    record.value("v", run.value("v"))
    record.value("switched", run.digital_value("relay.switched"))
    run.set_digital_bits("relay.on", "0")
    run.advance_by(1e-4)
    record.value("v.later", run.value("v"))
    record.text("on", run.digital_bits("relay.on"))


def circuit(record: Record, directory: Path) -> None:
    netlist = Netlist(directory / "filter.cir", dialect="ltspice", parameters={"c": "2u"})
    record.section("netlist")
    for index, name in enumerate(netlist.analyses):
        record.text("analysis", name)
        found = netlist.run(index, record=["out.v"])
        if isinstance(found, NetlistTable):
            for column in found.names:
                record.column(f"{name}.{column}", found[column])
        else:
            record.column(f"{name}.time", found.times)
            record.column(f"{name}.out.v", found["out.v"])


def parts(record: Record, directory: Path) -> None:
    project = Project(directory / "swing.scape")
    project.add_robot(directory / "arm.urdf")
    run = project.model().compile().simulate(stop=2, record=["robot.hinge.q"])
    run.run()
    record.section("robot")
    record.column("time", run.results.times)
    record.column("robot.hinge.q", run.results["robot.hinge.q"])

    project = Project(directory / "probe.scape")
    project.add_verilog(directory / "leak.va")
    project.set_simulator_value("gmin", 0.001)
    run = project.model().compile().simulate()
    run.start()
    record.section("simulator-value")
    record.value("source.i", run.value("source.i"))


def feeder(record: Record, directory: Path) -> None:
    model = Project(directory / "feeder.scape").model()
    run = model.compile(phasor="50 Hz", rotating=["theta"]).simulate(stop=0.5)
    run.run()
    results = run.results
    record.section("phasor")
    record.column("time", results.times)
    for name in ["i.re", "T", "P"]:
        record.column(name, results[name])
    record.column("amplitude", results.amplitude("i", "mA"))
    record.column("phase", results.phase("i"))
    record.column("waveform", results.waveform("i", [0, 0.001, 0.25, 0.5], "mA"))
    record.value("frequency", results.phasor_frequency or 0)


def reach(record: Record, directory: Path) -> None:
    model = Project(directory / "reach").model("reach")
    run = model.compile().simulate(stop=1, record=["arm.**"])
    run.run()
    results = run.results
    record.section("mechanism")
    record.column("time", results.times)
    for name in ["arm.shoulder.q", "arm.elbow.effort", "arm.bearing.fz"]:
        record.column(name, results[name])
    record.value("arm.tip.x", run.value("arm.tip.x", "mm"))


def faults(record: Record, directory: Path) -> None:
    options: dict[str, Any] = {"stop": 8e-3, "rtol": 1e-8, "atol": 1e-10, "record": ["coil.i"]}
    project = Project(directory / "faults")
    chosen = [
        "lamp.worn(factor = 5, from = coil.i > {2, 'A'}, growth = 1 ms)",
        "open(coil.p, from = call)",
    ]
    model = project.model("circuit", faults=chosen)
    record.section("faults")
    for own in model.stated_faults:
        record.text("fault", f"{own.name} {int(own.grows)} {own.description}")
        for parameter in own.parameters:
            record.text("parameter", f"{parameter.name} {parameter.value}")
    run = model.compile().simulate(**options)
    run.advance_to(5e-3)
    run.start_fault("open(coil.p)")
    run.advance_to(6e-3)
    run.end_fault("open(coil.p)")
    run.run()
    record.column("time", run.results.times)
    record.column("coil.i", run.results["coil.i"])
    for change in run.fault_changes:
        record.text("change", f"{change.fault} {int(change.began)}")
        record.value("change.time", change.time)

    cases = [
        "lamp.worn",
        "lamp.dark(from = 3 ms) + touch(lamp.p, lamp.n, from = 5 ms, until = 6 ms)",
        "lamp.broken(from = 1 ms)",
    ]
    shown = ["coil.i", "max(lamp.v)"]
    table = project.fault_study("circuit", cases=cases, outputs=shown, threads=2, **options)
    record.section("fault-study")
    for case in table.cases:
        record.text("case", f"{case.status} {case.faults}")
        record.column("values", case.values.values() if case.values else [])
        if isinstance(case.error, Error):
            record.text("code", case.error.code)
    for line in table.to_csv().splitlines():
        record.text("csv", line)


def drive(record: Record, folder: Path, text: str) -> None:
    """Runs the motor with a text of the arm."""
    project = Project(folder)
    project.add_text(str(folder / "arm.scape"), text)
    run = project.model("drive").compile().simulate(stop=0.3, record=["arm.shoulder.w"])
    run.run()
    record.column("time", run.results.times)
    record.column("arm.shoulder.w", run.results["arm.shoulder.w"])


def assembly(record: Record, directory: Path) -> None:
    folder = directory / "robot"
    own = Assembly(folder / "arm.step")
    masses = {"weight#1": "5 g"}
    record.section("assembly")
    for part in own.parts(density=2700, masses=masses):
        assert part.volume and part.mass and part.centre and part.inertia is not None
        record.text("part", part.name)
        record.value("volume", part.volume)
        record.value("mass", part.mass)
        record.column("centre", part.centre)
        record.column("inertia", part.inertia.ravel())
    for feature in own.features("arm"):
        record.text("feature", feature.kind)
        record.column("position", feature.position)
    for joint in own.joints:
        facts = f"{joint.kind} {joint.confidence} {int(joint.clear)}"
        record.text("joint", f"{facts} {' '.join(joint.bodies)}")
        record.column("position", joint.position)
        record.column("axis", joint.axis)
    text = own.write(density=2700, masses=masses, name="arm").text
    joints = [
        JointChoice(0, "shoulder"),
        JointChoice(1, kind="fixed"),
        JointChoice(2, "far_seat", "fixed"),
    ]
    text = own.accept(text, joints, base="stand").text
    for line in text.splitlines():
        record.text("line", line)
    drive(record, folder, text)

    found = Assembly(folder / "arm_new.step").update(text, file="arm_new.step")
    record.section("assembly-update")
    for change in found.changes:
        record.text("change", " ".join([change.kind, *change.bodies]))
    for line in found.text.splitlines():
        record.text("line", line)
    drive(record, folder, found.text)


def watched(record: Record, directory: Path) -> None:
    compiled = Project(directory / "reach").model("reach").compile(adjustable=["winding.R"])
    options: dict[str, Any] = {"stop": 1, "record": ["arm.shoulder.q"]}
    run = compiled.simulate(**options)
    watch = run.watch(["arm.tip.x"])
    record.section("watch")
    for body in watch.bodies:
        record.text("body", body)

    def advance(time: float) -> None:
        while run.advance_for(time, 0) is None:
            pass
        picture = watch.latest()
        assert picture is not None, "a run that rests has a picture"
        record.value("time", picture.time)
        record.column("values", picture.values)
        numbers = [number for own in picture.places for number in (*own.position, *own.turn)]
        record.column("places", numbers)

    advance(0.5)
    watch.set("winding.R", 0.01, "kOhm")
    advance(1)
    for change in run.changes:
        record.text("change", change.name)
        record.value("change.time", change.time)
        record.value("change.value", change.value)
    again = compiled.simulate(**options)
    again.repeat(read_changes(write_changes(run.changes)))
    again.advance_to(0.5)
    again.advance_to(1)
    record.column("time", again.results.times)
    record.column("arm.shoulder.q", again.results["arm.shoulder.q"])


def known(value: float | None) -> float:
    return -1.0 if value is None else value


def optimum(record: Record, found: Optimum) -> None:
    """Everything about the best design."""

    def readings(own: FoundGoal | FoundLimit) -> None:
        record.column("readings", [known(v) for r in own.readings for v in (r.value, r.time)])

    words = {True: "kept", False: "missed"}
    counts = (found.combinations or 0, found.starts, found.reached, found.runs, found.failed)
    record.text("found", " ".join(map(str, (found.ending, found.coverage, *counts))))
    for position in found.conflict:
        record.text("conflict", position)
    for design in found.designs:
        record.text("design", words[design.kept])
        for own in design.parameters:
            at = own.at or "-"
            record.text("parameter", f"{own.name} {own.unit or '-'} {own.part or '-'} {at}")
            record.value("value", own.value)
            record.column("slopes", own.slopes)
            for other in own.neighbours:
                record.text("neighbour", f"{other.part or '-'} {words[other.kept]}")
                record.value("value", other.value)
                record.column("goals", other.goals)
        for goal in design.goals:
            record.text("goal", "mean" if goal.case is None else goal.case)
            record.value("value", known(goal.value))
            readings(goal)
        for limit in design.limits:
            record.text("limit", limit.text)
            decides = "decides" if limit.decides else "-"
            record.text("state", f"{words[limit.kept]} {decides} {limit.case}")
            record.value("margin", known(limit.margin))
            record.value("price", known(limit.price))
            readings(limit)
    for failure in found.failures:
        record.text("failure", f"{failure.case} {failure.errors[0].code or '-'}")
        # Parts are named here, and numbered in the file.
        numbers = {own.name: own for own in found.best.parameters}
        parts = {"broken": 0.0, "small": 1.0, "big": 2.0}
        values = [
            value if numbers[name].part is None else parts[str(value)]
            for name, value in failure.design.items()
        ]
        record.column("values", [float(value) for value in values])
    for note in found.notes:
        record.text("note", note.code or "-")


def designs(record: Record, directory: Path) -> None:
    project = Project(directory / "lift.scape")
    options: dict[str, Any] = {"stop": 1, "rtol": 1e-8, "atol": 1e-10}
    compiled = project.model().compile(adjustable=["damping", "stiffness", "load"])
    run = compiled.simulate(**options)
    highest = Limit(Measure.largest("x"), upper=1.05)
    limits = [
        highest,
        Limit(Measure.end("v"), upper=0.2, tolerance=0.001, only_in="heavy"),
        Limit(Measure.integral("v"), 0.9, 1.1),
    ]
    cases = {"light": {"load": 1.0}, "heavy": {"load": 1.5}}
    parameters = [
        DesignParameter.between("damping", 1, 40, guess=10),
        DesignParameter.list("stiffness", [50, 100, 200]),
    ]
    goal = Goal(Measure.reaches("x", 0.9))
    found = run.optimise(parameters, goal, limits, cases=cases, starts=2, seed=3, threads=2)
    record.section("design")
    optimum(record, found)

    parameters = [
        DesignParameter.whole("filters", 2, 3),
        DesignParameter.list("damping", [10, 15, 25]),
        DesignParameter.parts(
            "motor",
            [
                Part("broken", {"price": -1}),
                Part("small", {"price": 1}, {"strength": "1"}),
                Part("big", {"price": 2}, {"strength": "2.5"}),
            ],
        ),
    ]
    found = project.optimise(
        parameters,
        [Goal(Measure.end("cost")), Goal(Measure.reaches("x", 0.9, "rising"))],
        [highest, Limit(Measure.end("noise"), upper=1.5)],
        component="lift",
        overrides={"lag": "4 ms"},
        points=4,
        threads=2,
        **options,
    )
    record.section("design-curve")
    optimum(record, found)

    parameters = [DesignParameter.between("damping", 1, 3)]
    goal = Goal(Measure.mean("x"), large=True, over="mean")
    found = run.optimise(parameters, goal, limits, cases=cases, starts=2, seed=3, threads=2)
    record.section("design-conflict")
    optimum(record, found)


def answer(record: Record, own: Explanation) -> None:
    flags = f"{int(own.doubtful)} {int(own.solved)}"
    record.text("answer", f"{own.question} {own.determination or '-'} {flags}")
    record.value("from", own.start)
    record.value("to", own.end)
    record.value("before", -1.0 if own.before is None else own.before)
    record.value("after", own.after)
    record.value("remainder", own.remainder)
    for reason in own.reasons:
        head = f"{reason.level} {reason.kind} {reason.count} {reason.line} {reason.column}"
        record.text("reason", f"{head} {reason.component or '-'} {reason.name or '-'}")
        record.value("value", -1.0 if reason.value is None else reason.value)
        record.value("time", -1.0 if reason.time is None else reason.time)
        for name in reason.variables:
            record.text("variable", name)


def why(record: Record, compiled: CompiledModel) -> None:
    run = compiled.simulate(**{**OPTIONS, "stop": 200})
    run.set("draw", 1500)
    run.advance_to(60)
    run.set("G", 7)
    run.advance_to(120)
    run.set("draw", 400)
    run.run()
    record.section("why")
    answer(record, run.explain_value("T", 200))
    answer(record, run.explain_value("loss", 100))
    answer(record, run.explain_change("T", 50, 200))
    answer(record, run.explain_slow(100, 200))


def numbers(record: Record, name: str, own: Any) -> None:
    """Writes complex numbers as two columns."""
    record.column(f"{name}.real", own.real)
    record.column(f"{name}.imaginary", own.imag)


def text_lines(record: Record, text: str) -> None:
    for line in text.split("\n"):
        if line:
            record.text("line", line)


def codes(record: Record, warnings: list[rustscape.Message]) -> None:
    for own in warnings:
        record.text("warning", own.code or "-")


def over_time(record: Record, own: TimeModel) -> None:
    text_lines(record, own.text)
    record.value("error", own.error)
    record.value("worst", own.worst)
    record.value("states", own.states)
    record.column("delays", own.delays)


def radio(record: Record, directory: Path) -> None:
    file = Network(directory / "radio" / "filter.s2p")
    model = Project(directory / "radio").model("front").compile()
    run = model.simulate(stop=1).operating_point().simulation
    own = run.s_parameters(
        [0.5e9, 1.25e9, 3e9, 5e9],
        files={"filter": NetworkFile(file, hold=True)},
        noise=True,
        group_delay=True,
        temperature=300,
        temperatures={"amplifier.entry": 77},
    )
    record.section("radio")
    for port in own.ports:
        record.text("port", port)
    numbers(record, "references", own.references)
    for to in (1, 2):
        for start in (1, 2):
            numbers(record, "S", own.element(to, start))
    record.column("decibels", own.decibels(2, 1))
    record.column("delay", own.group_delay(2, 1))
    record.column("gains", own.largest_gains())
    stable = own.stability()
    for name in ("k", "delta", "mu", "mu_source"):
        record.column(name, getattr(stable, name))
    record.column("available", [-1.0 if gain != gain else gain for gain in stable.available_gain])
    record.column("stable", stable.stable_gain)
    noise = own.noise(2, 1)
    record.column("figure", noise.figure)
    record.column("minimum_figure", noise.minimum_figure)
    record.column("minimum", noise.minimum)
    numbers(record, "best", noise.best_source)
    record.column("resistance", noise.resistance)
    codes(record, own.warnings)
    numbers(record, "Y", own.element(1, 2, parameter="Y"))
    text_lines(record, own.to_text(version="2", format="MA", unit="MHz", digits=9))
    numbers(record, "other", own.renormalised(60 + 10j).element(2, 1))
    numbers(record, "chain", file.then(file).element(2, 1))
    try:
        own.element(3, 1)
    except Error as error:
        record.text("error", error.code)

    record.section("network-file")
    over_time(record, file.over_time("filter", error=0.001, poles=12))


def waves(record: Record, line: Line, frequency: float) -> None:
    for own in line.waves(frequency):
        losses = [own.conductor, own.dielectric]
        record.column("wave", [own.impedance, own.permittivity, *losses, own.wavelength])


def strips(record: Record) -> None:
    record.section("line")
    board = Board(
        permittivity=4.3,
        height=0.0016,
        thickness=35e-6,
        loss_tangent=0.02,
        conductivity=5.8e7,
        roughness=1e-6,
    )
    strip = Line.with_impedances("microstrip", board, 50, 2e9)
    record.value("width", strip.width or -1.0)
    record.value("open_end", strip.open_end or -1.0)
    waves(record, strip, 2e9)
    network = strip.network(0.03, [1e9, 2e9, 20e9], [50, 75])
    numbers(record, "S", network.element(1, 1))
    numbers(record, "S", network.element(2, 1))
    codes(record, strip.warnings(0.1e9, 50e9))
    over_time(record, strip.over_time("strip", 0.03, 10e9, at=2e9, error=0.002, poles=20))

    pair = Line.on_board("coupled-stripline", Board(2.2, 0.001), 0.001, 0.0003)
    waves(record, pair, 2e9)
    pair = Line(
        [60, 42],
        [3.2, 2.8],
        resistance=5,
        skin=0.001,
        conductance=0.0001,
        loss_tangent=0.01,
        frequency=2e9,
    )
    waves(record, pair, 1e9)
    numbers(record, "S", pair.network(0.1, [1e9]).element(4, 1))


def share(record: Record, name: str, own: tuple[float, str] | None) -> None:
    value, variable = own or (-1.0, "")
    record.value(name, value)
    record.text(name, variable or "-")


def repeating(record: Record, directory: Path) -> None:
    project = Project(directory / "radio")
    run = project.model("mixer").compile().simulate(stop=1)
    state: PeriodicState = run.periodic_state(
        [1e9, 1.1e9],
        harmonics=5,
        order=6,
        tolerance=1e-10,
        drives=[
            Drive("signal", 0.01, 1e9),
            Drive("carrier", 0.5, 1.1e9, phase=0.25, mean=0.02),
        ],
    )
    record.section("periodic")
    record.column("tones", state.tones)
    record.column("a", [float(a) for a, _ in state.products])
    record.column("b", [float(b) for _, b in state.products])
    record.column("frequency", state.frequencies)
    record.text("unit", state.unit("output.v"))
    numbers(record, "spectrum", state.spectrum("output.v", "mV"))
    amplitude = state.amplitude("output.v", (-1, 2))
    record.value("amplitude.real", amplitude.real)
    record.value("amplitude.imaginary", amplitude.imag)
    record.value("value", state.value("output.v", 1e-10))
    times, values = state.waveform("output.v", 7)
    record.column("times", times)
    record.column("values", values)
    record.column("power", state.power("output.v", "output.i"))
    gain = state.gain(("output.v", (-1, 2)), ("signal", 1))
    record.value("gain.real", gain.real)
    record.value("gain.imaginary", gain.imag)
    accuracy = state.accuracy
    for name in ("omitted", "truncation", "aliasing", "highest"):
        share(record, name, getattr(accuracy, name))
    record.value("residual", accuracy.residual)
    codes(record, state.warnings)
    followed = run.follow_periodic(state, 2)
    share(record, "first", followed.first)
    share(record, "last", followed.last)
    try:
        state.unit("nothing")
    except Error as error:
        record.text("error", error.code)

    state = project.model("beat").compile().simulate(stop=1).periodic_state(150e3, oscillation="x")
    record.column("tones", state.tones)
    numbers(record, "spectrum", state.spectrum("x"))


def compute(directory: Path) -> str:
    """Computes everything and returns the text of the file."""
    model = Project(directory / "boiler.scape").model(overrides={"C": "8 kJ/K"})
    compiled = model.compile(adjustable=["G"])
    record = Record()
    runs(record, compiled)
    steps(record, compiled)
    analyses(record, compiled)
    errors(record, compiled, (directory / "wrong.scape").read_text(encoding="utf-8"))
    run = pattern(compiled)
    matrices(record, run)
    studies(record, run)
    sail(record, directory)
    bench(record, directory)
    counter(record, directory)
    charge(record, directory)
    relay(record, directory)
    circuit(record, directory)
    parts(record, directory)
    feeder(record, directory)
    reach(record, directory)
    faults(record, directory)
    assembly(record, directory)
    watched(record, directory)
    designs(record, directory)
    why(record, compiled)
    radio(record, directory)
    strips(record)
    repeating(record, directory)
    record.lines.append("end")
    return "\n".join(record.lines) + "\n"


if __name__ == "__main__":
    text, file = compute(Path(sys.argv[1])), Path(sys.argv[2])
    file.parent.mkdir(parents=True, exist_ok=True)
    file.write_text(text, encoding="utf-8", newline="\n")
