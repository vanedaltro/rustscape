# Python

The package `rustscape` loads or builds models, runs them, and gives the results as NumPy arrays without copying them. [What all languages share](../bindings.md) describes names, options, errors and threads; this page describes what is particular to Python.

It needs CPython 3.11 or later and NumPy. One wheel for each platform serves all versions, because it uses the stable interface of Python. The build of Python without a global lock is not supported yet.

The package is not published yet, so [build it](#build-it) first.

The examples on this page belong together, and a test runs them. [A tutorial as a notebook](../tutorial/notebook.md) goes from a model to its best design.

## Build it

This needs [Rust](https://rustup.rs) and [maturin](https://www.maturin.rs). In a copy of the repository:

```sh
maturin build --release --manifest-path crates/rustscape-python/Cargo.toml --out dist
pip install --find-links dist rustscape
```

## A run

A project holds model files and texts. A model is compiled once and then runs any number of times:

```python
import rustscape

OVEN = """component oven
  inputs
    heater = {0, 'W'};
    room = {20, 'degC'};
  end
  parameters
    C = {500, 'J/K'};
    G = {2, 'W/K'};
  end
  variables
    T = {value = {20, 'degC'}, priority = priority.high};
  end
  equations
    C*der(T) == heater - G*(T - room);
  end
end
"""

project = rustscape.Project.from_text("oven.scape", OVEN)
model = project.model(overrides={"C": "0.6 kJ/K"})
compiled = model.compile(adjustable=["G"])

simulation = compiled.simulate(stop=600, record=["T"])
simulation.set("heater", 0.4, "kW")
simulation.run()
print(f"{simulation.value('T', 'degC'):.1f} degC after {simulation.time:.0f} s")
```

```text
192.9 degC after 600 s
```

`Project("models")` loads a file or a directory instead. `simulate` takes the [shared options](../bindings.md#running) as keyword arguments. An unknown one raises `TypeError`, as for any function in Python.

A simulation can stop anywhere, change its inputs and go back:

```python
simulation = compiled.simulate(stop=600)
simulation.set("heater", 400)
simulation.advance_to(300)
halfway = simulation.snapshot()
for power in [0, 800]:
    simulation.restore(halfway)
    simulation.set("heater", power)
    simulation.run()
    print(f"{power} W: {simulation.value('T', 'degC'):.1f} degC")
```

```text
0 W: 66.5 degC
800 W: 319.4 degC
```

## Results

`results["T"]` is a NumPy array in SI units, and `results.times` the times in seconds that belong to it:

```python
results = simulation.results
print(list(results))
print(results["T"].max() - 273.15 < 400, results.times[-1])
print(results["T"].flags.writeable, results["T"].flags.owndata)
```

```text
['heater', 'room', 'T']
True 600.0
False False
```

The array shows the memory of the engine, so even large results cost nothing, and it cannot be written to. It keeps that memory alive: the results, the simulation and the model can go. If the simulation goes on, the array stays as it is. `results.values("T", "degC")` is a copy in another unit, which can be changed.

With the option `memory_limit`, long results move to a file. Then only `values` works, also for the times: `results.values("time")`.

`results.to_pandas()` gives a `DataFrame` with the time as index, and `results.save("run.parquet")` writes a file. Install `rustscape[pandas]` for the first.

```python
frame = results.to_pandas()
print(frame.attrs["units"]["T"], frame.index.name)
```

```text
K time
```

## In a notebook

In Jupyter, the last line of a cell is enough to see something. This needs no other package:

| Last line of a cell | What it shows |
|---|---|
| A model or a compiled model | Its block diagram, and what can be set. A component without parts has a list of its inputs, parameters and variables instead |
| `Results`, or a simulation | Curves over the time |
| A simulation with a mechanism | The motion, which can be played, turned and zoomed |
| A `NetlistTable` | A table for `op`, and curves for `dc` and `ac` |
| A `FaultTable` | A table |

`print` and `repr` give the same text as elsewhere.

Of many variables, a cell shows six that change, those of the outermost parts first. Below them, it says how many there are. `plot` chooses others by their names, and `diagram` opens the parts of a model:

```python
simulation = compiled.simulate(stop=600)
simulation.set("heater", 400)
simulation.run()

figure = simulation.results.plot(["heater", "T"], title="An oven")
figure.save("oven.svg")
print(figure, model.diagram(levels=2))
```

```text
<rustscape.Figure of An oven> <rustscape.Figure of oven>
```

The curves have the units of the model. If there are more values than the picture has columns, each column has the smallest and the largest of its values, so no peak is lost. A picture has at most 40 curves. If a netlist repeats a sweep for each value of a second source, at most 50 sweeps are drawn for each curve. Long pictures can be scrolled. They are for a quick look: for other pictures, use a package for plotting with the arrays of the results.

`view` shows the motion of a mechanism with plots beside it:

```python
PENDULUM = """mechanism pendulum
  bodies
    bob = sphere({1, 'kg'}, {0.1, 'm'}, at = {[0.5 0 0], 'm'});
  end
  joints
    hinge = revolute(ground, bob, [0 -1 0]);
  end
end
"""
swing = rustscape.Project.from_text("pendulum.scape", PENDULUM).model().compile().simulate(stop=20)
swing.run()
motion = swing.view(["hinge.q"], title="A pendulum", limit=100_000, height=360)
print(motion, motion.notes[1])
```

```text
<rustscape.Motion of A pendulum> Boxes stand for the shapes of bob.
```

- **Size:** an object adds at most 2 MB to the notebook. For a motion, `limit` is another number of bytes: moments are left out until it fits, and shapes with many triangles become boxes if they need too much room. The cell says what was left out, and so does `motion.notes`. `save_view` writes [the page](../multibody.md#a-page-with-the-motion) without this limit.
- **Saved notebooks:** diagrams, curves and motions stay in the file. They need no network, no Python and not this package.
- **Trust:** JupyterLab does not trust a notebook that somebody else ran, and then removes the frame with the motion. Its place says so. Diagrams and curves are there in any case. **Trust Notebook** in the command palette shows the motion, and so does a page from `jupyter nbconvert --to html`. As with any notebook, look at its cells before trusting it.
- **Safety:** names and titles of a model are only text. Pictures are images, which run nothing, and the page with the motion has a frame of its own that cannot reach the notebook, the network or your files.
- **Dark notebooks:** diagrams and curves follow the theme of JupyterLab in Chrome and Firefox. In Safari, in an exported page, and for the motion, the setting of the browser can count instead. Each has a background of its own, so it can be read on any page.

## A run that a notebook shows while it goes on

`live` starts a run and shows it while it goes on: curves that grow, a mechanism in motion, and controls to pause, choose the pace and stop. Each input that you name gets a slider between its limits. This needs `anywidget`, which the extra `notebook` installs:

```sh
pip install 'rustscape[notebook]'
```

```python
run = compiled.simulate(stop=600)
view = run.live(["T"], inputs={"heater": (0, 800), "room": (10, 30, "degC")}, pace=600)
view
```

Limits are in SI units or in the unit that you name. Parameters that are `adjustable` can have sliders too. Without names of variables, the view chooses up to six of the outermost parts. Without `pace`, the run is as fast as it can be, and `paused=True` lets it wait for your first click.

**Results:** the run stays in Python, in a thread of its own, and the page only looks at it. If nobody changes an input, the results are the same to the last bit as those of `run()`. `run.changes` has what was changed, and `repeat` lets it happen again without anybody.

**Waiting:** the cell above ends at once, and the run goes on. So the controls work, and you can compute other cells meanwhile. The simulation itself is in use until the run has ended. A cell that needs the results waits for them:

```python
print(view.wait(), f"{run.results.values('T', 'degC').max():.1f} degC")
```

```text
reached 20.0 degC
```

`wait` returns `"reached"`, or `"cancelled"` if somebody has stopped the run, and raises the error of a run that failed. `run.live().wait()` in one cell shows the run and waits for it. While a cell waits, the kernel does not hear the page in most notebooks: curves and motion go on, but the controls answer only after the cell. Stop the cell instead, with **Interrupt the kernel**. This ends the run, which keeps its results until then, and later cells do not start. If no cell waits, use **Stop** in the view or `view.stop()`. A run that was stopped can go on with `run.run()`.

**After the end,** a picture takes the place of the view, with all recorded values of the curves and, for a mechanism, with its motion. It stays in the saved notebook and needs neither Python nor the extra.

- **Closing the view or the page** does not disturb the run. If you load the page again, the view goes on with its curves. But a page that was loaded again before the end does not get the picture: compute a cell with `view` once more before you save the notebook.
- **The same view twice:** a second cell with `view` shows the same run, and its controls do the same. A second `live` of a simulation whose run goes on is an error.
- **A cell that you compute again** ends the run that it had started before. Restarting the kernel ends all runs, and the views say so.
- **Long and fast runs:** a view gets at most 30 messages in a second, and about 400 kB. Its curves keep the smallest and largest values of what it was shown. Short peaks between two pictures are only in the picture at the end.
- **Safety:** the package brings the script of the view, and it loads nothing from a network. Names and titles are only text, as in all pictures.
- **Where Jupyter runs:** if JupyterLab is in another environment than your kernel, install `anywidget` there too.

## Which notebooks show it

[The tutorial as a notebook](../tutorial/notebook.md) was computed in the first three, with a light and a dark theme, on macOS with Python 3.13, ipykernel 7.4.0, anywidget 0.11.0 and ipywidgets 8.1.9:

| | Pictures, tables | Motion | Live view with sliders | Progress | Tried with |
|---|---|---|---|---|---|
| JupyterLab | Yes | Yes | Yes | Yes | 4.7.0 in Chromium |
| Jupyter Notebook | Yes | Yes | Yes | Yes | 7.7.0 in Chromium, and light in Firefox |
| VS Code | Yes | Yes | Yes | Yes | 1.148.0 with the extension Jupyter 2025.9.1 |
| Google Colab | Expected | Expected | Expected | Expected | **Not tried** |

- **VS Code** shows an output when it comes into sight, so a short run can be over before you see it. The live view is dark with a dark theme. Diagrams, curves and motions follow the setting of the computer instead, so they can be light in a dark window.
- **Google Colab:** the first four columns are what its parts promise, not what was seen. `anywidget` names Colab among the places where it runs, and allows widgets of other packages there by itself. Pictures and motions are ordinary HTML, but how Colab treats the frame of a motion was not found in its documentation. The package is not at PyPI yet, so you would have to upload a wheel for Linux. The run is on a computer of Google, so the controls answer later.
- **Others,** such as marimo or Safari, were not tried with the live view. A notebook that shows HTML shows at least the pictures.

## Functions

A Python function can supply an input. Its argument is the time in seconds:

```python
import math

simulation = compiled.simulate(stop=600)
simulation.set_input_function("heater", lambda t: 400 if t % 60 < 30 else 0, every=30)
simulation.set_input_function(
    "room", lambda t: 20 + math.sin(t / 100), continuous=True, unit="degC"
)
simulation.run()
print(f"{simulation.value('T', 'degC'):.1f} degC")
```

```text
101.9 degC
```

By default a function is sampled: the input keeps each value until the next sample after `every` seconds. Declare smooth functions as `continuous`. [Functions of the program](../bindings.md#functions-of-the-program) explains the difference. A sampled function is much quicker, because each call of Python takes time.

If the function raises an exception, the run stops at its last good step and raises a `rustscape.Error`. The exception itself, with its traceback, is `original` and `__cause__`, so Python prints both:

```python
class SensorLost(Exception):
    pass


def measured(t):
    if t > 100:
        raise SensorLost("no signal")
    return 400


simulation = compiled.simulate(stop=600)
simulation.set_input_function("heater", measured, every=50)
try:
    simulation.run()
except rustscape.Error as error:
    print(error.code, error.time, repr(error.original))
print(simulation.time, len(simulation.results) > 0)
```

```text
host-function-failed 150.0 SensorLost('no signal')
150.0 True
```

A function must not use the simulation that calls it; that raises an error.

Equations can call a function too. Declare its name, the units of its arguments and the unit of its result before building the model, and supply it to each simulation:

```python
BOAT = """component boat
  variables
    v = {value = {0, 'm/s'}, priority = priority.high};
  end
  equations
    {2, 's'}*der(v) == wind(time) - v;
  end
end
"""

project = rustscape.Project.from_text("boat.scape", BOAT)
project.add_function("wind", ["s"], "m/s")
boat = project.model().compile().simulate(stop=10)
boat.set_function("wind", lambda t: 1 + t)
boat.run()
print(f"{boat.value('v'):.3f} m/s")
```

```text
9.007 m/s
```

## Errors

Every problem in a model or a run raises `rustscape.Error`. Its text has the source lines, and its [fields](../bindings.md#errors) are for programs:

```python
try:
    rustscape.Project.from_text("oven.scape", OVEN.replace("'W/K'", "'W'")).model()
except rustscape.Error as error:
    print(error.code, error.file, error.line)
```

```text
unit-mismatch oven.scape 14
```

`error.messages` has all messages, and `project.check()` returns such a list without raising. A wrong type of an argument raises `TypeError`, as usual.

## Threads and Ctrl-C

The package releases the interpreter lock while it compiles, runs and analyses, so threads really work at the same time:

```python
from concurrent.futures import ThreadPoolExecutor


def final(power):
    run = compiled.simulate(stop=600)
    run.set("heater", power)
    run.run()
    return round(run.value("T", "degC"), 1)


with ThreadPoolExecutor() as pool:
    print(list(pool.map(final, [100, 200, 300])))
```

```text
[63.2, 106.5, 149.7]
```

Compiled models and results can be shared. A simulation belongs to one thread at a time; a second one gets an error with the code `invalid-request`. `simulation.canceller().cancel()` stops a run from another thread, and `run()` then returns `"cancelled"` instead of `"reached"`.

Ctrl-C raises `KeyboardInterrupt` within a step or about 50 ms. The simulation stands at its last step and can go on. One step, or the start of a run, cannot be interrupted.

## While a run goes on

`watch` shows [a run while another thread computes it](../live-view.md), with the places of the bodies of a mechanism and the values of chosen variables. This does not change the results:

```python
import threading

run = compiled.simulate(stop=600)
run.set("heater", 200)
watch = run.watch(["T"], pace=6000)
thread = threading.Thread(target=run.run)
thread.start()
while (picture := watch.wait(1)) is not None:
    # Draw `picture.places` and `picture.values` here.
    if picture.state == "resting":
        print(f"{picture.time:.0f} s, {picture.values[0]:.1f} K")
        break
thread.join()
```

```text
600 s, 379.6 K
```

`watch.pause()`, `watch.resume()`, `watch.pace = 0.5` and `watch.set("heater", 100)` work from any thread. `run.changes` has what was changed, and `repeat` lets it happen in another run. A program with one thread uses `run.advance_for(600, seconds=0.02)`, which returns None until the time is reached, and `watch.latest()`.

## Analyses

The methods of a simulation compute operating points, linear models, sweeps, sensitivities and fits. They leave the simulation as it is. Numbers are in SI units.

```python
import numpy as np
from rustscape import Design, Measurement, Unknown

simulation = compiled.simulate(stop=600)
simulation.set("heater", 400)

rest = simulation.operating_point().simulation
print(f"rests at {rest.value('T', 'degC'):.1f} degC")

linear = rest.linearise(["heater"], ["T"])
print("pole", linear.poles().real.round(6))

design = Design.grid({"G": [1, 2, 4], "heater": [400]})
for sample in simulation.sweep(design, ["T"]):
    print(sample.values["G"], round(sample.outputs["T"], 2))

times = np.array([100, 200, 400])
measurement = Measurement("T", times, [349.8, 390.5, 440.4])
fit = simulation.fit([measurement], [Unknown("G", bounds=(0.5, 10))])
print(f"G = {fit['G']:.2f} W/K")
```

```text
rests at 220.0 degC
pole [-0.003333]
1.0 546.0
2.0 466.08
4.0 391.32
G = 2.00 W/K
```

`sweep_with(design, function)` calls a function with a simulation for each sample, for example to linearise each of them. What it returns is the `value` of the sample. If it raises an exception, only its sample fails, which gets the exception as `error`. `rustscape.fit` fits several simulations at once.

`progress` of a fit is a function that gets a `FitProgress` each time that all runs are computed: `evaluations`, the best `sum_of_squares` so far, and the `values` that belong to it. A `ProgressView` is such a function. It draws this in the cell and needs no extra:

```python
view = rustscape.ProgressView("Losses of the oven")
fit = simulation.fit([measurement], ["G"], progress=view)
print(fit.evaluations == view.state.evaluations)
```

```text
True
```

Stopping the cell ends the fit with `KeyboardInterrupt`, and the picture keeps the best values so far. An exception in your own function ends the fit too, and comes back as it is.

`noise(output, frequencies, input=None)`, `noise_total(output, lowest, highest)` and `stimulated(output, frequencies, analysis="ac")` look at small signals around the present point. Ask the `simulation` of `operating_point_for("noise")` or `operating_point_for("frequency")`.

## Amplitudes at one frequency

With `phasor`, a compiled model computes [amplitudes](../phasors.md) instead of waves, and `rotating` names angles that turn with the network. `phasor` is a number in hertz or a text with a unit:

```python
COIL = """component coil
  variables
    i = {value = {0, 'A'}, priority = priority.high};
    theta = {value = {0, 'rad'}, priority = priority.high};
  end
  equations
    der(theta) == {100*pi, 'rad/s'};
    {325, 'V'}*sin(theta) == {10, 'mH'}*der(i) + {2, 'Ohm'}*i;
  end
end
"""
coil = rustscape.Project.from_text("coil.scape", COIL).model()
waves = coil.compile(phasor="50 Hz", rotating=["theta"]).simulate(stop=60)
waves.run()
slow = waves.results
print(f"{slow.amplitude('i', 'A')[-1]:.1f} A", f"{slow.phase('i')[-1]:.3f} rad")
print([f"{own:.1f}" for own in slow.waveform("i", [59.99, 59.995])], slow.phasor_frequency)
```

```text
87.3 A -1.004 rad
['73.6', '-46.9'] 50.0
```

## Faults

`project.model(..., faults=[...])` builds a model with [faults](../faults.md), and `project.fault_study` compares several:

```python
TANK = """component tank
  parameters
    leak = {0.1, '1/s'};
  end
  variables
    level = {value = {2, 'm'}, priority = priority.high};
  end
  equations
    law : der(level) == -leak*level;
  end
  faults
    fault worn % It leaks more
      parameters
        factor = 3; % How many times as much
      end
      changes
        leak = leak*(1 + (factor - 1)*severity);
      end
    end
    fault blocked % Nothing leaves
      equations
        law : der(level) == {0, 'm/s'};
      end
    end
  end
end
"""
tank = rustscape.Project.from_text("tank.scape", TANK)
called = tank.model(faults=["worn(from = call)"]).compile().simulate(stop=10)
called.advance_to(5)
called.start_fault("worn")
called.run()
print(called.fault_changes[0], f"{called.value('level'):.3f} m")

table = tank.fault_study(cases=["worn", "blocked(from = 5 s)"], outputs=["level"], stop=10)
for case in table.cases:
    if case.values:
        print(case.faults or "none", case.status, f"{case.values['level']:.3f}")
```

```text
FaultChange(fault='worn', time=5.0, began=True) 0.271 m
none done 0.736
worn done 0.100
blocked(from = 5 s) done 1.213
```

`model.stated_faults` lists the faults of the parts. A case that fails has no `values`; its error is in `case.error`. [bindings.md](../bindings.md#faults) has all options.

## Tests of models

`run_tests` runs the [tests that stand beside models](../model-tests.md), such as `motor.test.toml` beside `motor.scape`, like the command `rustscape test`:

```python
from pathlib import Path

folder = Path("tank-tests")
folder.mkdir(exist_ok=True)
(folder / "tank.scape").write_text(TANK, encoding="utf-8")
(folder / "tank.test.toml").write_text("""stop = "10 s"

[[test]]
name = "empties"
cases = ["usual:", "tight: leak = 0.01 Hz"]
limits = ["level <= 1 m"]
""", encoding="utf-8")

report = rustscape.run_tests(folder)
print(report.status)
for file in report.files:
    for run in file.runs:
        for check in run.checks:
            print(run.test, run.case, check.status, f"{check.value:.3f} {check.unit}")
```

```text
failed
empties usual passed 0.736 m
empties tight failed 1.810 m
```

A `TestCheck` says what was wanted, what came and when, as numbers and in words. `print(report)` shows what the command shows, and `report.to_junit()` is for services. In a test for pytest, `assert report.passed, report` is enough.

`Project.difference` compares [two versions of a model](../model-tests.md#two-versions-of-a-model) like the command `rustscape diff`, and `Project.add_revision` reads one from a commit:

```python
old = rustscape.Project.from_text("tank.scape", TANK)
new = rustscape.Project.from_text("tank.scape", TANK.replace("leak", "outflow"))

found = old.difference(new)
print(found.same)
Path("changes.svg").write_text(found.svg(), encoding="utf-8")
```

```text
False
```

## Why a run did what it did

A run can say [why it did what it did](../why.md):

```python
simulation = compiled.simulate(stop=600)
simulation.set("heater", 400)
simulation.run()
value = simulation.explain_value("T", 600)
for reason in value.reasons:
    print(reason.level, reason.kind, reason.name, reason.variables, f"line {reason.line}")
change = simulation.explain_change("T", 300, 600)
print(change.reasons[0].kind, f"{change.reasons[0].value:.2f} K, doubtful: {change.doubtful}")
```

```text
0 rate der(T) ['der(T)'] line 11
1 equation C * der(T) = heater - G * (T - room) [] line 14
1 term heater / C ['heater'] line 3
1 term -(G * (T - room)) / C ['T', 'room'] line 11
state 46.51 K, doubtful: False
```

`explain_slow(start, end)` says what made a stretch slow. `print` shows a whole answer for people, as the command line does. [bindings.md](../bindings.md#why-a-run-did-what-it-did) describes the answers.

## Radio circuits

`s_parameters` gives the network between the ports of a model, `Network` reads a Touchstone file, `Line` computes strips and cables, and `periodic_state` finds [states that repeat](../periodic.md) for large signals:

```python
from rustscape import Board, Line

strip = Line.with_impedances("microstrip", Board(permittivity=4.3, height=1.6e-3), 50, 2.4e9)
print(f"{1e3 * strip.width:.2f} mm wide")
piece = strip.network(0.03, [1e9, 2.4e9])
print(piece.element(2, 1).dtype, piece.decibels(1, 1).max() < -40)
```

```text
3.12 mm wide
complex128 True
```

Lists over frequency are arrays. [Designing radio circuits](../radio-design.md) has whole programs for a matching network, an amplifier and a mixer, and [bindings.md](../bindings.md#radio-circuits) lists all operations.

## The best design

`optimise` finds values that make a measure of a run as small or as large as possible while limits hold. This load is pulled to its place by a spring with a damper. It should come there as early as possible, but never more than 5 cm too far, whether it is light or heavy:

```python
from rustscape import DesignParameter, Goal, Limit, Measure

LIFT = """component lift
  parameters
    load = {1, 'kg'};
    damping = {5, 'N*s/m'};
    stiffness = {100, 'N/m'};
  end
  variables
    x = {value = {0, 'm'}, priority = priority.high};
    v = {value = {0, 'm/s'}, priority = priority.high};
  end
  equations
    der(x) == v;
    load*der(v) == stiffness*({1, 'm'} - x) - damping*v;
  end
end
"""
lift = rustscape.Project.from_text("lift.scape", LIFT)


def show(progress):
    # Called now and then. An exception would end the search.
    assert progress.goal is None or progress.design["damping"] > 0


found = lift.optimise(
    [
        DesignParameter.between("damping", 1, 40),
        DesignParameter.list("stiffness", [50, 100, 200]),
    ],
    Goal(Measure.reaches("x", 0.9)),
    [Limit(Measure.largest("x"), upper=1.05)],
    cases={"light": {"load": 1}, "heavy": {"load": 1.5}},
    stop=3,
    progress=show,
)
best = found.best
print(f"damping {best['damping']:.2f}, stiffness {best['stiffness']:.0f}")
print(f"there after {best.goals[0].value:.3f} s")
print(best.limits[0].text, "decides" if best.limits[0].decides else "does not matter")
```

```text
damping 23.91, stiffness 200
there after 0.225 s
the largest value of `x` <= 1.05 decides
```

`simulation.optimise` does the same with the adjustable parameters of a compiled model. `print(found)` shows everything. `DesignParameter.whole` and `DesignParameter.parts` choose whole numbers and parts, and a list of two goals gives a curve in `found.designs`. If no design keeps all limits, `found.kept` is false and `found.conflict` names those that cannot be kept together.

A goal or a limit can also be a function that gets the finished `Simulation`, for what no measure expresses. The search then has no derivatives and needs many more runs. Several threads call the function; what the run recorded is in `run.results`:

```python
def effort(run):
    force = 100 * (1 - run.results["x"]) - run.value("damping") * run.results["v"]
    return float(np.sqrt(np.mean(force**2)))


pattern = lift.model().compile(adjustable=["damping"]).simulate(stop=3, interval=0.01)
choice = DesignParameter.list("damping", [5, 10, 20])
gentle = pattern.optimise([choice], Goal(effort), [Limit(Measure.reaches("x", 0.9), upper=0.4)])
print(gentle.best["damping"], gentle.coverage)
```

```text
20.0 all
```

An exception of such a function, or of `progress`, ends the search and is raised as it is. `progress` gets a `SearchProgress` with `runs`, `failed`, `goal`, `kept` and `design`, always in the thread that called `optimise`; while it works, the search goes on, and it is then called with the latest state. Ctrl-C raises `KeyboardInterrupt`. A `Stop`, given as `stop` or, for a project, as `canceller`, ends the search with the best design so far. [bindings.md](../bindings.md#the-best-design) describes all options and the answer.

A `ProgressView` shows this in the cell of a notebook, as for a fit: the runs, the goal of the best design so far, whether it keeps all limits, and its parameters.

```python
view = rustscape.ProgressView("Damper of the lift")
found = pattern.optimise([choice], Goal(Measure.reaches("x", 0.9)), progress=view)
print(view.state.design == found.best.values, view.state.kept)
```

```text
True True
```

Stopping the cell ends the search with `KeyboardInterrupt`. There is no answer then, but the picture and `view.state` keep the best design so far. If you want the answer, use a `Stop` instead. A search that ends by itself can still make its best design slightly better, so the answer counts and not the picture.

## Verilog

`Project` also opens programs in Verilog-A and digital Verilog, and `project.add_verilog(path)` adds modules in Verilog-A to components. `simulation.take_messages()` gives what a program wrote. A design in [digital Verilog](../bindings.md#digital-verilog) has a run of its own:

```python
from pathlib import Path

COUNTER = """module counter(input clock, output reg [3:0] count);
  initial count = 0;
  always @(posedge clock) count <= count + 1;
endmodule
"""

Path("counter.v").write_text(COUNTER)
digital = rustscape.Project("counter.v").digital().simulate(record=["counter.*"])
for k in range(6):
    digital.set("counter.clock", k % 2)
    digital.advance_by(0)
print(digital.value("counter.count"), digital.bits("counter.count"))
print(digital.trace("counter.count").values)
```

```text
3.0 0011
[0. 1. 2. 3.]
```

## Digital and analog parts

`project.mixed()` builds a program in Verilog-AMS, and `model.coupled(digital, links)` joins a model with a digital design or with pins of your program. Links are pairs of `End`, and pins change at exact times, in picoseconds. Here a coil gets 0 V or 5 V from a pin, and another pin tells when the current is above 0.3 A. The resistance is 10 ohms and the time constant 1 ms:

```python
from rustscape import Edge, End

COIL = """component coil
  inputs
    u = {0, 'V'};
  end
  variables
    i = {value = {0, 'A'}, priority = priority.high};
  end
  equations
    {10, 'mH'}*der(i) == u - {10, 'Ohm'}*i;
  end
end
"""
links = [
    (End.pin("switch"), End.levels("u", 0, 5)),
    (End.threshold("i", 0.3), End.pin("pulled")),
]
coil = rustscape.Project.from_text("coil.scape", COIL).model().coupled(None, links)
run = coil.simulate(stop=0.01, rtol=1e-9, atol=1e-12)
for edge in run.exchange([Edge(1_000_000_000, 0, True)], 5_000_000_000):
    print(coil.pins[edge.pin], edge.level, f"{edge.time * 1e-9:.3f} ms")
```

```text
pulled True 1.916 ms
```

[bindings.md](../bindings.md#digital-and-analog-parts) lists what a `MixedSimulation` can do.

## Large networks

The option `threads` lets several threads compute a [large network](../large-networks.md), and `run_split` runs it in pieces, split at the couplers in it. Both give the same numbers with any number of threads:

```python
import rustscape

coil = rustscape.Project.from_text(
    "coil.scape",
    """component coil
  components
    source = foundation.electrical.sources.dc_voltage(v0 = {12, 'V'});
    line = foundation.electrical.couplers.split_inductor(l = {10, 'mH'}, delay_time = {20, 'us'});
    load = foundation.electrical.elements.resistor(R = {10, 'Ohm'});
    ground = foundation.electrical.elements.reference;
  end
  connections
    connect(source.p, line.p);
    connect(line.n, load.p);
    connect(source.n, load.n, ground.V);
  end
end
""",
)
split = coil.model().run_split(stop=0.01, interval=1e-4, threads=2)
print(f"{split.results['load.i'][-1]:.3f} A", split.couplers[0].name)
```

```text
1.200 A line
```

`split.text` is what the command line shows, and `places_to_split` proposes places for couplers.

## Netlists, robots and simulation units

A `Netlist` computes what a [SPICE netlist](../spice.md) asks for:

```python
NETLIST = """A divider
v1 in 0 12
r1 in out {r}
r2 out 0 1k
.param r=1k
.op
.end
"""
divider = rustscape.Netlist.from_text("divider.cir", NETLIST, parameters={"r": "2k"})
table = divider.run(0)
print(divider.analyses, f"{table['out.v'][0]:.3f}", table.units["out.v"])
```

```text
['op'] 4.000 V
```

`run` returns a `NetlistTable` for `op`, `dc` and `ac`, and `Results` for `tran`. `project.add_robot(path, meshes)` adds a robot from a file, and its meshes if you name their folder. `run.save_view("run.html", ["robot.*.q"])` writes [a page that shows the motion](../multibody.md#a-page-with-the-motion). `project.set_simulator_value("gmin", 1e-12)` answers programs in Verilog-A, and `project.set_dialect("ltspice")` says how to read netlists. `project.add_unit(path, isolate=True)` uses a simulation unit in a process of its own, and `model.export_unit("tank.fmu")` writes one. A wheel does not contain the runtime library that a unit needs; name one with `runtimes=[...]`. [bindings.md](../bindings.md#simulation-units) has all options.

`Assembly` reads a STEP file and makes a mechanism from it; [cad.md](../cad.md#in-each-language) has a program.

## Building models in Python

`rustscape.build` makes models without a file. A `Library` holds domains and components. Equations are written with the usual operators:

```python
from rustscape.build import Library, der, quantity

library = Library()
electrical = library.domain(
    "electrical", across={"v": "V"}, through={"i": "A"}, reference="add a ground"
)


def two_pole(name):
    part = library.component(name)
    p, n = part.node("p", electrical), part.node("n", electrical)
    v, i = part.variable("v", "V"), part.branch("i", "i", p, n)
    part.equation(v, p["v"] - n["v"])
    return part, v, i


resistor, v, i = two_pole("resistor")
resistor.equation(v, resistor.parameter("R", 1, "Ohm") * i)
capacitor, v, i = two_pole("capacitor")
capacitor.equation(i, capacitor.parameter("C", 1, "uF") * der(v))
source, v, i = two_pole("source")
source.equation(v, source.input("V", "V", 5))

circuit = library.component("circuit")
r = circuit.child("r", resistor.finish(), R=quantity(1, "kOhm"))
c = circuit.child("c", capacitor.finish())
s = circuit.child("s", source.finish())
circuit.target(c, "v", quantity(0, "V"), priority="high")
circuit.connect(s.node("p"), r.node("p"))
circuit.connect(r.node("n"), c.node("p"))
circuit.connect(c.node("n"), s.node("n"))
circuit.connect_reference(s.node("n"))

simulation = library.model(circuit.finish()).compile().simulate(stop=1e-3)
simulation.run()
print(f"{simulation.value('c.v'):.3f} V")
```

```text
3.161 V
```

- A plain number has no unit in an equation. Write `quantity(5, "V")`. Defaults and initial values take the unit that stands next to them.
- `rustscape.build` has functions such as `sin`, `sqrt`, `minimum`, `select(condition, yes, no)` and `previous`. Those of `math` do not work with expressions.
- Conditions use `&`, `|` and `~`. `and`, `or`, `not` and `if` raise an error, because an expression has no truth value yet.
- Events are `when(condition, [(variable, value)])` for variables from `discrete`, and `chart` adds modes with equations of their own.
- `library.function(name, arguments, result)` declares a function that Python supplies for each run with `simulation.set_function`.
- Mistakes name the line of your program.

These components cannot contain parts of the built-in library or of files. To combine those, write the outer component as text and give it to `Project.add_text`.
