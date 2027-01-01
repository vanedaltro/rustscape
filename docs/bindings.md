# What all languages share

Rust, C, C++, Python, Lua and the command line use the same engine through `rustscape::session`. This page fixes what must be the same in each of them. On one machine, the same model and options give the same numbers to the last bit; [a shared scenario](../bindings/scenario/README.md) checks this.

Pages for each language: [C](bindings/c.md), [C++](bindings/cpp.md), [Python](bindings/python.md), [Lua](bindings/lua.md).

## Four concepts

| Concept | Is | Rust |
|---|---|---|
| Model | A component with everything it contains, from files or text, or built by the program | `Project`, `Model` |
| Compiled model | A model prepared for running. It never changes | `CompiledModel` |
| Simulation | One run, which can pause, change inputs, go back and be analysed | `Simulation` |
| Results | The recorded values, a list of numbers for each variable | `Results` |

```mermaid
graph LR
  P[Project: files and texts] -->|component, overrides| M[Model]
  M -->|compile options| C[Compiled model]
  C -->|run options| S[Simulation]
  S --> R[Results]
  S -->|as a pattern| A[Analyses]
```

A later object keeps what it needs of an earlier one, which can be released first.

## Values and units

A number without a unit is in SI units: inputs, parameters, results, times and analyses. Every function that takes or gives one value also takes the name of a unit, such as `kOhm`, and converts. A temperature is a point on a scale (`20 degC` is 293.15 K) unless the name of a unit begins with `delta`.

An override is a text with a unit, as with `--set` on the command line: `R` = `4.7 kOhm`. The [command line](command-line.md) lists what it can change.

Names are those of the model: `motor.i`, and `der(x)` for a derivative that the equations contain. Elements of an array in a file are `u(2)`, counted from one; in a model that a program built they have a row and a column, counted from zero, such as `u[1, 0]`.

## Operations

| On | Operation | Meaning |
|---|---|---|
| Project | `add_path`, `add_library`, `add_text` | Files, directories, and texts with the path they would have. A file can be a [simulation unit](fmi.md#import) or a library of [compiled compact models](osdi.md), whose code runs from then on. [Subcircuits of SPICE netlists](spice.md#subcircuits-in-scape) among them are parts for models |
| | `add_verilog`, `add_discipline` | Files in Verilog-A whose modules the components use; the domain of a discipline of their own |
| | `add_function(name, arguments, result)` | Declares a function that equations call, with the units of its arguments and its result |
| | `add_robot(path, meshes)` | A [robot from a file](multibody.md#robots-from-files) in URDF as a component. `meshes` is the folder with the files of its meshes and can be left out; in C, `add_robot_with_meshes` has it |
| | `add_unit(path, name, options)` | A [simulation unit](fmi.md#import) with a name and [options](#simulation-units) of its own. Gives notes for the user |
| | `set_simulator_value(name, value)` | What `$simparam` gives in Verilog-A, such as `gmin` |
| | `set_dialect(name)` | For which program netlists among the files were written: `ngspice` (the default), `ltspice` or `pspice` |
| | `is_digital`, `digital(module, overrides)` | See [digital Verilog](#digital-verilog) |
| | `is_mixed`, `mixed(module, overrides, options)` | See [digital and analog parts](#digital-and-analog-parts) |
| | `components`, `check` | Names that can be built; mistakes in all files |
| | `model(component, overrides, faults)` | Builds a component; without a name the only one. `faults` are texts that choose [faults](#faults) |
| | `fault_study(...)` | Compares [faults](#faults) |
| | `optimise(...)` | Finds the [best design](#the-best-design) |
| Model | `name`, `warnings`, `parameters` | |
| | `stated_faults` | The [faults](#faults) that its parts state |
| | `compile(options)` | |
| | `coupled(digital, links, options)` | Joins the model with a digital design or with pins; see [digital and analog parts](#digital-and-analog-parts) |
| | `run_split(options)` | Runs the model in [pieces with steps of their own](large-networks.md#pieces), split at the couplers in it. Needs `interval`. Gives the results, the error of each coupler, warnings, and a text for people |
| | `places_to_split(options)` | Runs the model once and [proposes couplers](large-networks.md#finding-places), each with the gain and error to expect, or says why none would help |
| | `export_unit(path, options)` | Writes a [simulation unit](#simulation-units). Gives notes for the user |
| Compiled model | `inputs`, `parameters`, `variables`, `functions` | Names with the declared and the SI unit |
| | `check` | Solves for the start, which finds missing equations |
| | `simulate(options)` | |
| Simulation | `set(name, value, unit)` | Sets an input or adjustable parameter from now on |
| | `set_ramp(name, value, rate, unit)` | An input that grows at a constant rate |
| | `set_input_function`, `set_function` | See below |
| | `start`, `advance_to(time)`, `advance_by(time)`, `run` | `run` goes to `stop`. Each starts the run if necessary |
| | `time`, `value(name, unit)` | Before the start, only inputs and parameters have values |
| | `snapshot`, `restore` | Values, inputs, parameters and results return to that moment |
| | `finish` | Runs what a program in Verilog-A does at its end |
| | `take_messages` | What the model wrote since the last call: time, level, text and, if known, file and line |
| | `start_fault(name)`, `end_fault(name)`, `fault_changes` | See [faults](#faults) |
| | `canceller` | Stops the run from another thread |
| | `watch`, `advance_for`, `changes`, `repeat` | See [looking at a run](#looking-at-a-run) |
| | `results`, `energy`, `summary`, `warnings` | |
| | `explain_value`, `explain_change`, `explain_slow` | See [why a run did what it did](#why-a-run-did-what-it-did) |
| | `save_view(path, plots, title)` | One file in HTML that [shows the mechanisms](multibody.md#a-page-with-the-motion) of the model in motion, with plots of the variables that match patterns |
| Results | `times`, `column(name)` | Numbers without a copy, in SI units |
| | `values(name, unit)` | A copy in a unit; `time` stands for the times |
| | `columns`, `modes`, `mode_changes`, `events` | |
| | `amplitude(name, unit)`, `phase(name)` | For a model compiled with `phasor`: the peak value and the phase in radians of a variable that alternates, at each recorded time |
| | `waveform(name, times, unit)` | The variable of the model without phasors at any times |
| | `phasor_frequency` | The frequency in hertz, or nothing without `phasor`; 0 in C |
| | `save(path, units)` | `.csv`, `.parquet` or `.arrow` |

Advancing tells how it ended: `reached`, `cancelled`, or `paused` and `finished` if the model itself stopped it with `$stop` or `$finish`.

A path that ends in `.va` is a program in [Verilog-A](language/verilog-a.md) and a project of its own. Its modules are the components, libraries are directories for included files, overrides are written as in the language, and runs begin at the operating point. With `add_verilog`, components in Scape can contain modules, and modules components. A path that ends in `.v` is a design in [digital Verilog](#digital-verilog), and one that ends in `.vams` a program [with a digital and an analog part](#digital-and-analog-parts).

Results never change once they were given out. If the simulation goes on, it continues with a list of its own. The memory of a column is valid as long as the results that it came from.

After `restore`, results that were recorded later are dropped. If the snapshot belongs to another simulation or to a branch that was left, the results begin anew at the snapshot. Functions in equations are not part of a snapshot; those of the simulation stay.

So far only Rust and the command line [install and describe packages](packages.md) and [explain a start and profile a run](debugging.md) (`explain_start`, `profile`). [Diagrams](packages.md#diagrams) are there in Rust, on the command line and in Python, which also [shows models, results and motions in notebooks](bindings/python.md#in-a-notebook).

### Looking at a run

[Looking at a run while it goes on](live-view.md) describes what this is for.

| On | Operation | Meaning |
|---|---|---|
| Simulation | `watch(options)` | Lets somebody look. Options: `variables`, patterns of what is in each picture (none); `rate`, the most pictures in a second (60); `pace`, seconds of the model in a second of the clock (none, or 0 in C); `paused`, to wait at the start (false) |
| | `advance_for(time, seconds)` | Advances to a time, but returns after about so many seconds of the clock. Without a result there is more to do: call it again with the same time. In C, `done` says so |
| | `changes` | The noted changes of inputs: time, name, and value in SI units |
| | `repeat(changes)` | Lets them happen in this run. In Lua `repeat_changes`, since `repeat` is a word of that language |
| Watch | `bodies`, `variables` | The names of the bodies; the variables of the pictures |
| | `latest`, `wait(seconds)` | The newest picture that was not taken yet, if there is one. `wait` needs another thread that runs the simulation, so Lua does not have it |
| | `pause`, `resume`, `is_paused`, `pace`, `set_pace` | From any thread. In Python, `pace` is a property |
| | `set(name, value, unit)` | Changes an input or adjustable parameter from the moment on that is shown |
| | `is_over` | The run is gone and its last picture was taken, so there will be no more |
| Picture | `time`, `behind`, `state`, `number` | The time in the model; seconds behind the pace; `running`, `paused` or `resting`; which picture it is |
| | `places` | For each body its `position` in m and its `turn`, a unit quaternion with the real part first. In C seven numbers in this order |
| | `values` | In SI units |
| | `write_changes(changes)`, `read_changes(text)` | The text of a file with changes. In C `rustscape_input_changes_text` and `_read` |

### Why a run did what it did

[The guide](why.md) says what the answers mean and what they cost.

| On | Operation | Answers |
|---|---|---|
| Simulation | `explain_value(name, time)` | Which equation gives a variable its value, and what is each term? |
| | `explain_change(name, from, to)` | What does a change come from? |
| | `explain_slow(from, to)` | What made a stretch slow? |

Times are in seconds and at most the present time of the simulation, which stays as it is. The simulation makes its run again, so functions of the program must give the same results again. If they do not, or if one that the run used was replaced since, the error is `cannot-repeat`.

The answer is an `Explanation` with the fields that [the command line writes as JSON](command-line.md#why-a-run-did-what-it-did); in Python, the span is `start` and `end`. Its reasons have places in the text and names of variables, so that a program can show them where they belong. In Rust the three questions give `ExplainedValue`, `ExplainedChange` and `SlowStretch` with more details, and each converts into an `Explanation`.

### Faults

[faults.md](faults.md) explains faults and the texts that choose them.

| On | Operation | Meaning |
|---|---|---|
| Project | `model(component, overrides, faults)` | A model with chosen faults, given as a list of texts. `model_with_faults` in Rust, C and C++ |
| | `fault_study(component, options)` | A run without faults and one for each case |
| Model | `stated_faults` | For each fault of a part: its name, its description, whether it can grow, and its parameters with defaults and descriptions |
| Simulation | `start_fault(name)`, `end_fault(name)` | For faults that were chosen with `from = call`, from the present time on |
| | `fault_changes` | What began and ended: the fault, the time, and whether it began |

A study has the options below besides those for [compiling](#compiling) and [running](#running). Rust, C and C++ take all of those. Python and Lua take only `input_derivatives`, `phasor`, `rotating`, `stop`, `rtol`, `atol`, `method`, `max_step`, `conserve_impulses` and `record`, and Lua also `without`.

| Option | Default | Meaning |
|---|---|---|
| `overrides` | none | As for `model` |
| `cases` | every stated fault alone | Texts; ` + ` joins several faults for one run |
| `outputs` | the outputs of the model | Variables, whose values at the end count, or `max(NAME)` and `min(NAME)` |
| `threads` | 0 | How many runs at the same time; 0 for all cores |
| `keep` | false | Keep the whole results of each run |
| `progress` | none | A function that gets the number of finished runs and of all |

Its table has the names of the outputs with their units, and the cases in their order, the healthy model first. Each has the chosen faults as a text, the times at which the first began and the last ended, all changes, the values, and an error if it failed. A failed run does not end the study. `to_csv`, `to_json` and `to_text` give the table as text, in the declared units or in SI units.

### Digital Verilog

A design in [digital Verilog](language/verilog.md) has no equations, so it has a model and a run of its own. Names are paths such as `top.counter.q`, and `top.memory[3]` is an element of an array.

| On | Operation | Meaning |
|---|---|---|
| Project | `digital(module, overrides)` | Builds a module, or the uppermost one. Overrides are written as in Verilog |
| Model | `simulate(options)` | Options: `stop` (none), and `record` and `without`, patterns of what to record. Without patterns, the design decides with `$dumpvars` |
| Run | `advance_to(time)`, `advance_by(time)`, `run` | Times are rounded to the precision of the design. Without `stop`, `run` ends at `$finish` or when nothing happens any more |
| | `time`, `next_time`, `precision` | `next_time` is that of the next event, if there is one |
| | `value(name)`, `bits(name)` | A number, which fails with `unknown-value` if a bit is `x` or `z`; or all bits as text, the highest one first |
| | `set(name, value)`, `set_bits(name, bits)`, `undrive(name)` | Drives a net or changes a variable. Other parts see it at the next advance, also one by 0 |
| | `snapshot`, `restore`, `canceller`, `take_messages` | As for a simulation. If the options name what to record, this stays so with the snapshot of a run that recorded something else, and the records begin anew |
| | `signals`, `trace(name)` | What there is to ask; every recorded change with its time. A named event has the value 1 each time it happens |
| | `save(path)` | `.vcd` |

### Digital and analog parts

A program in Verilog-AMS has [a digital and an analog part](language/mixed-signal.md), and so has a model that is joined with a digital design. Both have one model and one run.

| On | Operation | Meaning |
|---|---|---|
| Project | `mixed(module, overrides, options)` | Builds a program in Verilog-AMS. Options: `rules`, the name of the `connectrules`; `detailed`, the detailed way to find disciplines; `links`; and those for [compiling](#compiling) |
| Model | `coupled(digital, links, options)` | Joins a model of components with a digital design. Without a design, the links lead to pins |
| Mixed model | `analog`, `digital` | The compiled model and the digital model in it |
| | `pins`, `converters`, `warnings` | The names of the pins; the converters that were inserted, with the names of their nets |
| | `simulate(options)` | The options of a [run](#running), which concern the analog part |
| Run | `start`, `advance_to`, `advance_by`, `run`, `finish`, `time`, `canceller`, `snapshot`, `restore`, `take_messages` | As for a simulation, for both parts |
| | `set`, `set_ramp`, `set_input_function`, `set_function`, `value`, `results`, `save_view`, `energy`, `summary`, `warnings` | As for a simulation, for the analog part |
| | `signals`, `digital_value`, `digital_bits`, `set_digital`, `set_digital_bits`, `undrive_digital` | As for a digital run, for the digital part. Where a pin drives a net too, `undrive_digital` gives it the level of the pin again |
| | `record_digital(record, without)`, `trace(name)`, `save_digital(path)` | Records nets by patterns from now on, and gives what was recorded |
| | `exchange(edges, time)` | Advances to a time in whole picoseconds while the program changes pins, and gives the changes of the others |
| | `level(pin)` | The present level of a pin |

A **link** goes from one end to another, which gets what the first one has:

| End | Is |
|---|---|
| `pin(name)` | A pin of the program, which it drives or reads with `exchange`. Pins have the order in which the links name them |
| `net(path)` | A net or variable of the digital part |
| `levels(input, low, high)` | An input of the analog part that has one of two values |
| `threshold(variable, rising, falling)` | A variable of the analog part as a level: one above `rising`, zero below `falling`. Without `falling`, both are the same |
| `number(name)` | An input that gets the number in a digital vector, or a variable that the digital part reads |

An **edge** has a time in picoseconds since the beginning of the run, the position of a pin and its new level. Positions count from 0, in Lua from 1.

### Netlists

A [SPICE netlist](spice.md) says itself what to compute, so it is not a project.

| On | Operation | Meaning |
|---|---|---|
| | `Netlist(path, options)`, `from_text(name, text, options)` | Reads a netlist. Options: `dialect`, `libraries` (directories for included files) and `parameters` (other values for those of the circuit) |
| Netlist | `title`, `warnings`, `analyses` | `analyses` has `op`, `dc`, `ac` or `tran` for each analysis. The others take the position in this list, which counts from 0, in Lua from 1 |
| | `run(analysis, options)` | Gives a table for `op`, `dc` and `ac`, and in Rust, Python and Lua results for `tran`. C and C++ use `simulate` for that |
| | `simulate(analysis, options)` | A simulation for an analysis `tran`, to go through it in steps |
| | `model(analysis)` | The circuit as a model |
| Table | names of the columns, `column(name)`, `warnings`, `save(path)` | Columns of the same length. `save` writes `.csv` |

`simulate` takes the options of a [run](#running) except `stop`, since the netlist always decides about the length. It also decides about options that are not given. For `op`, `dc` and `ac`, only `rtol`, `atol`, `record` and `without` count; in Python, `run` has only these.

### Radio circuits

[Radio circuits](radio.md) says what the numbers mean, and [designing radio circuits](radio-design.md) uses them in Python. All frequencies are in Hz, impedances in ohms and lengths in metres. Ports count from 1.

| On | Operation | Meaning |
|---|---|---|
| Simulation | `s_parameters(frequencies, options)` | The network between the ports of the model, for small signals around the present values. Ask the simulation that `operating_point()` gives. Options: `files`, what parts such as `rf.two_port` do, each with a network, `hold` for its ends beyond its frequencies, and a `temperature`; `noise` and `group_delay` (both off); `temperature` (290 K), and `temperatures` of single parts |
| Network | from a file, a text or matrices | `Network(path)`, `from_text`, `from_matrices` in Python; `open`, `from_text`, `from_matrices` in C and C++; `rustscape.network`, `network_from_text`, `network_from_matrices` in Lua; `RadioNetwork` in Rust |
| | `ports`, `frequencies`, `references`, `warnings` | |
| | `element(to, from, parameter)`, `decibels(to, from)` | One element of `S`, `Y`, `Z`, `H`, `G` or `ABCD` at all frequencies |
| | `stability`, `largest_gains`, `group_delay(to, from)` | See [radio.md](radio.md#what-follows-from-a-network) |
| | `noise(to, from)` | Noise figure, the least one, the best source and the noise resistance, if the network has noise |
| | `renormalised(references)`, `then(next)` | Other references; two networks in a chain, without their noise. In Lua `followed_by`, since `then` is a word of that language |
| | `text(options)`, `save(path, options)` | A Touchstone file. In Python `to_text`. Options: `version`, `parameter`, `format`, `unit`, `digits` |
| | `over_time(name, options)` | A component for runs over time as text, with its `error`, the frequency where that is `worst`, and the number of its `states`. Options: `error` (0.005), `poles` (40), `gain` (0.001) |
| Line | by its impedances, by its dimensions, or by the impedances that it should have | `Line(...)`, `Line.on_board`, `Line.with_impedances` in Python; `uniform`, `on_board`, `with_impedances` in C and C++; `rustscape.line`, `line_on_board`, `line_with_impedances` in Lua; `RadioLine` in Rust |
| | `kind`, `width`, `gap`, `conductors`, `open_end` | |
| | `waves(frequency)`, `warnings(lowest, highest)` | Impedance, effective permittivity, losses and wavelength of each wave; where a formula is used outside of its range |
| | `network(length, frequencies, references)` | The S-parameters of a piece |
| | `over_time(name, length, highest, options)` | A component of a piece. Options: `at`, the frequency whose values count, `error` (0.001), `poles` (30). Outside of Python, `highest` is one of the options and has to be given, in Lua `line:over_time("piece", 0.03, { highest = 10e9 })` |

### States that repeat

[States that repeat](periodic.md) says which models fit, and how far to trust the answer. A product of the tones is a pair `(a, b)` for `a f1 + b f2`; for one tone, the number of the harmonic is enough outside of C.

| On | Operation | Meaning |
|---|---|---|
| Simulation | `periodic_state(tones, options)` | The state for one tone or two, in Hz. Options: `harmonics`, for all tones or for each (20, or 7 for two tones); `order`; `oscillation`, the variable of an oscillator; `drives`, waves for inputs, each with `input`, `amplitude`, `frequency`, `phase` and `mean`, where several for one input are added; `tolerance` (1e-9), `iterations` (100), `points` |
| | `follow_periodic(state, periods)` | A run over time that starts in the state: how far it is away in the `first` and in the `last` period |
| State | `tones`, `products`, `frequencies`, `names`, `unit(name)` | |
| | `spectrum(name, unit)`, `amplitude(name, product, unit)` | Complex peak amplitudes |
| | `value(name, time, unit)`, `waveform(name, points, unit)` | The signal over time |
| | `power(across, through)` | The mean power at each frequency in watts |
| | `gain(output, input)` | The ratio of two amplitudes, each a name with a product |
| | `accuracy`, `warnings` | |

A model of a [netlist](#netlists) can be used too: compile and simulate what `model` gives for an analysis over time. Models with a digital part can only be asked in Rust and on the command line. A library that was built without the feature `periodic` answers with `not-in-this-build`.

### Assemblies

An assembly in a [STEP file](cad.md) becomes a mechanism in Scape, step by step. No operation writes a file.

| On | Operation | Meaning |
|---|---|---|
| | `Assembly(path)`, `from_text(name, text)` | Reads a STEP file, or its content. In Rust and C++ `Assembly::open`; in Rust `read` takes the content as bytes |
| Assembly | `warnings` | What was left out of the file or is not known |
| | `parts(options)` | Each part with solids: name, bodies, number of solids, volume and its possible error, mass, centre, inertia, and the problem if it cannot be computed |
| | `features(part)` | Its holes, pins and flat faces: kind, position, axis, radius, length, area |
| | `bodies` | Each use of a part: name, path in the file, part, position, rotation |
| | `joints`, `notes` | [Proposed joints](cad.md#proposed-joints): kind, others, confidence, clear, reason, bodies, position, axis; and what is not certain about them |
| | `write(options)` | The mechanism, in which every part keeps its place |
| | `accept(text, joints, base)` | Puts joints into a text. Each is its place in `joints`, which counts from 0, in Lua from 1, and perhaps a name and another kind |
| | `accept_clear(text, base)` | Puts in all that are clear and not in the text yet |
| | `update(text, options)` | Brings a text [up to date](cad.md#when-the-file-changes) with this file |

The last four give the new `text`, `messages`, and from `update` the `changes`: the kind (`added`, `removed`, `reshaped`, `moved` or `renamed`), the bodies, and the change in words. Places in their messages name the text `mechanism.scape`, since it has no path. In C, lists such as `rustscape_assembly_list_parts` are objects of their own.

| Option | For | Meaning |
|---|---|---|
| `density` | `parts`, `write`, `update` | In kg/m^3, of all parts for which `masses` has nothing; in `update` only of new parts |
| `masses` | the same | Names of parts with [a density, a mass, or all by hand](cad.md#on-the-command-line) as text |
| `name` | `write` | The name of the mechanism; without it, that of the file |
| `file` | `write`, `update` | The path of the STEP file as the text names it, from the folder of the text |

Inertia is about the centre as a matrix, with the products as they are in it. The text finds the STEP file from the folder in its own path, also if it is given with `add_text` or `from_text`.

### Simulation units

`add_unit` and `export_unit` do what `--unit` and `rustscape export` do on the [command line](fmi.md).

| Option of `add_unit` | Default | Meaning |
|---|---|---|
| `kind` | `auto` | `me` for Model Exchange, `cs` for Co-Simulation. `auto` is Model Exchange if the unit has it |
| `step` | of the unit | Seconds between two communication points of Co-Simulation |
| `tolerance` | of the unit | Relative tolerance for a solver in the unit |
| `outputs` | none | Other variables of the unit that shall be outputs too |
| `isolate` | false | Runs the unit in [a process of its own](fmi.md#a-process-of-its-own) |
| `host` | beside the program, or in the search path | The program `rustscape` that hosts the isolated unit |
| `time_limit` | 60 | Seconds that an isolated unit may take for one answer |

| Option of `export_unit` | Default | Meaning |
|---|---|---|
| `kinds` | `auto` | `cs`, `me` or `both`. `auto` is all that the model allows |
| `name` | from the model | The name of the libraries in the unit |
| `outputs` | none | Variables that are outputs, besides the declared ones |
| `runtimes` | the one beside the program | Libraries for the [platforms](fmi.md#on-which-platforms-a-unit-runs) on which the unit shall run |
| those for compiling, and `stop`, `rtol`, `atol`, `method`, `max_step` | as below | What is tunable, and the usual length and solver of a run |

## Options

Names, meanings and defaults are the same everywhere. Languages with keyword arguments or tables use the names as they are; the command line has `-` for `_`. Times are in seconds.

### Compiling

| Option | Default | Meaning |
|---|---|---|
| `adjustable` | none | Parameters that can change without compiling again |
| `input_derivatives` | none | For inputs whose rate of change matters: `zero`, `supplied`, or the time constant of a filter such as `10 ms` |
| `phasor` | none | Computes [amplitudes at one frequency](phasors.md): a number in hertz, or a text such as `50 Hz`. In C it is a number, and `rustscape_hertz` reads a text |
| `rotating` | none | With `phasor`, variables that hold angles turning with the network, such as `generator.theta` |

### Running

| Option | Default | Meaning |
|---|---|---|
| `stop` | 10 | How long a complete run is |
| `rtol` | 1e-6 | Error allowed relative to the value of a variable |
| `atol` | 1e-9 | Error allowed relative to the typical size of a variable |
| `method` | `bdf` | `bdf`, `bdf1` to `bdf5`, `trapezoidal`, `backward-euler` |
| `max_step` | `stop`/50 | Longest step of the solver |
| `record` | `**` | Patterns of variables to record |
| `without` | none | Patterns of variables not to record |
| `interval` | none | Record at multiples of this time instead of after each step |
| `events` | false | With `interval`, also record just before and after events |
| `conserve_impulses` | false | Keep momentum and charge when states jump |
| `energy` | false | Keep energy accounts |
| `memory_limit` | none | Bytes that recorded values may use before older ones move to a file and can only be copied. The command line uses 256 MiB |
| `threads` | 1 | How many threads compute the steps of a [large network](large-networks.md#threads) or its pieces. The results are the same. For all processors, give 0, or -1 in C, where 0 is the default. In Python, `run_split` and `places_to_split` use all processors by default |

`max_step` depends on `stop`, not on how a run is divided, so set `stop` to the length of the run even when a program advances in small parts.

A binding refuses an option that it does not know, and names it.

Requests that would fill the memory or never end are errors: more than a billion samples of results or of an input in one advance (`invalid-setting`), more than a million samples in a sweep, ten million frequencies or, in C and C++, a hundred million outputs of `sweep_with` (`invalid-argument`), and more than two million values in the variables of a model (`too-large`).

## Functions of the program

| | Input function | Function in equations |
|---|---|---|
| Set with | `set_input_function(name, function, ...)` | `set_function(name, function)` |
| Arguments | The time in seconds | As the model declares, in SI units |
| Result | The value, in SI units or in a unit that is named | In SI units |
| Choices | `every` (seconds between samples), `continuous`, `rate`, `unit` | none |

Setting an input, or choosing its values in `sweep`, `trim` or `fit`, takes the place of its function. A function that is set during a run applies from the present time on, as an event.

An input function is **sampled** by default: it is called at the start and at multiples of `every`, which is `stop`/100 if it is not given, and the input keeps each value until the next sample. The solver treats each sample as an event. A function that is declared **continuous** is called whenever the solver needs a value, also for times that it then rejects. This is more exact for smooth functions and wrong for noisy ones.

A component in a file calls a function by the name that `add_function` gave it, as in `tau*der(v) == push(time, v) - v`. It can be used where `time` can. A model needs only the functions that its equations call, and a run cannot start without them. A program that builds its model declares functions with its library instead.

A function must depend on nothing but its arguments. It can be called more than once for one time, and by several threads in a sweep.

It can fail in the way of its language: an exception, a Lua error, a status in C. Then

- the run stops at the last good step, and its results up to there can be read,
- the original error, the same object and not a text about it, reaches the caller,
- the error has the code `host-function-failed` and the time for which the function was asked,
- the run can go on once the cause is gone.

A result that is not finite counts as a failure with the code `invalid-value`.

## Errors

| Field | Always there | Meaning |
|---|---|---|
| `code` | yes | The kind of problem, such as `unit-mismatch`; [diagnostics.md](language/diagnostics.md) lists them. Programs should look at this. `general` if it has no kind of its own |
| `message` | yes | What is wrong, in one sentence. The text can change |
| `file`, `line`, `column` | no | Where the first problem is. Lines and columns count from 1; a column counts characters. For an override, `file` is ``override of `NAME` `` |
| `help` | no | Advice |
| `time` | no | The time in seconds, for errors in a run |
| `original` | no | The error of a function of the program |

The error as text has all messages with their source lines, as on the command line. One error can have several messages; bindings also give the list, each with its severity (`error`, `warning` or `note`), code, places, excerpt and help.

A binding adds two codes for what cannot happen in Rust: `invalid-argument` for a wrong handle, type or name of an option, and `internal` for a panic, after which only the object that it happened in is unusable.

## Analyses

A simulation is also the pattern for analyses. They make runs of their own, from the beginning, with its options, functions and present inputs and parameters, and leave it as it is. The exceptions are `linearise`, `noise`, `noise_total` and `stimulated`, which look at the present moment of the simulation itself. Ask the simulation that an operating point gives.

| Operation | Gives |
|---|---|
| `operating_point()` | A simulation at rest, how well each equation holds, and the rates of change |
| `operating_point_for(analysis)` | The same for `operating-point`, `transient`, `frequency` or `noise`. This matters only for programs in Verilog-A that ask for the kind of analysis |
| `trim(request)` | An operating point with values that are held, and inputs or parameters that are free |
| `linearise(inputs, outputs)` | `state_space` (matrices row by row), `descriptor` (the same with all variables of the equations), `poles`, `zeros`, `frequency_response` (in Hz) |
| `sweep(design, outputs, options)` | The outputs at the end of a run for each sample of a grid, a list or random numbers. Options: `threads` (0 for all), `keep` for the whole results, `stop`, `progress` |
| `sweep_with(design, function, options)` | What a function of the program returns for each sample. It gets a simulation with the values of the sample, which has not started |
| `noise(output, frequencies, input)` | At the present point: the density of the noise at an output, the part of each source and, with an input, the density there that would cause it. Only programs in Verilog-A and compiled compact models have sources; parts of the library and of SPICE netlists have none, not even resistors |
| `noise_total(output, lowest, highest)` | The noise between two frequencies: root of the mean square, and the part of each source |
| `stimulated(output, analysis, frequencies)` | The oscillation that sources such as `ac_stim("ac", 1)` in Verilog-A cause together. In Python and Lua, `stimulated(output, frequencies)` with the option `analysis`, which is `ac` if it is not given; in C, null stands for `ac` |
| `logarithmic(lowest, highest, per_decade)` | A free function: frequencies in Hz that grow by a constant factor |
| `sensitivities(outputs, parameters, times)` | Outputs and their derivatives |
| `fit(measurements, unknowns, options)` | Parameters, deviations, intervals and residuals. Options: `evaluations` 100, `tolerance` 1e-8, `confidence` 0.95. A free function `fit` takes several simulations. In Python, `progress` is told how far it is and can end it; in Rust, `fit_with`. Warnings name parameters that hide each other, and differences that are not random. [`rustscape fit`](command-line.md#parameters-from-measurements) reads tables, which so far only Rust can do too, with `MeasuredTable` and `FitTexts` |
| `optimise(problem, options)` | The [best design](#the-best-design) |

A sample of a sweep that fails has its own error, with the original one of a function, and the others go on. Results do not depend on the number of threads.

### The best design

`optimise` finds values that make a measure of a run as small or as large as possible while limits hold. The answer is the same in every language and for every number of threads.

| On | Operation | Meaning |
|---|---|---|
| Simulation | `optimise(problem, options)` | Chooses values of inputs and adjustable parameters. The runs begin like this simulation |
| Project | `optimise(component, problem, options)` | Makes adjustable what can be chosen, and builds a model for each choice of what cannot be, such as the size of an array. Such lists should be short. It also has `overrides` and the options for [compiling](#compiling) and [running](#running). Of these, Python and Lua take only `input_derivatives`, `phasor`, `rotating`, `stop`, `rtol`, `atol`, `method`, `max_step` and `conserve_impulses`, and Python also `record` |

A problem consists of these. All numbers are in SI units.

| Part | Is |
|---|---|
| Parameters | What can be chosen: any value `between` two, a `whole` number between two, one from a `list`, or one of several `parts`. A part has a name, `values` of parameters and inputs, and `settings`, which are texts with units as for `overrides` and need a project. `guess` says where the first search begins |
| Goals | One measure that shall be small or large, or two for a curve of designs of which none is better than another in both. With several cases, the worst counts, or their mean, or a single one |
| Limits | A measure with a lower or an upper value or both, how far it may be beyond (`tolerance`, by default a part of 1e-5), and the only case for which this must hold |
| Cases | Names with values of parameters and inputs, such as a light and a heavy load. The design has to work in all of them |

A measure is the value of a variable at the `end` of a run, its `largest` or `smallest` value also between the steps, its `mean`, its `integral` over time, or the time when it `reaches` a value from either side, `rising` or `falling`. Rust and Python also take a function of the finished run. A search with a function has no derivatives and needs many more runs.

| Option | Default | Meaning |
|---|---|---|
| `starts` | 8 | From how many places the search starts |
| `seed` | 1 | Chooses the random numbers |
| `runs` | 20000 | About how many runs it may take |
| `combinations` | 10000 | Up to so many combinations of whole numbers, lists and parts are all computed |
| `points` | 11 | How many designs a curve has |
| `tolerance` | 1e-6 | The search ends when parameters change by less than this part of their range |
| `threads` | 0 | 0 for all cores |
| `stop`, or `canceller` in C, C++ and for a project | none | Ends the search early, with the best design so far |
| `progress` | none | A function that gets the number of runs and of those that failed, the first goal of the best design so far, whether this keeps all limits, and its parameters. A goal is missing if it is a time that never came |

If `progress` fails, the search ends and the program gets this error. A `stop` or `canceller` that was given is then used up, and would end another search at once. Rust, C and C++ call it from any thread, but only one at a time; Python and Lua from the thread that called `optimise`. If a function of the model fails, only that design counts as failed.

The answer has:

| Field | Content |
|---|---|
| `designs` | The best design or the curve. If none keeps all limits, this is no error: `kept` is false, and the design is the one that comes closest |
| `conflict` | The positions of limits that cannot be kept together |
| `ending` | `complete` if all was computed, `settled` if nothing better was near, `runs-used` or `stopped` |
| `coverage`, `combinations` | `all` if every combination was computed, so that no better design exists; `each` if the ranges were searched for each combination; `searched` if a better one can exist |
| `starts`, `reached` | How many searches there were, and how many ended at a design as good as the answer |
| `runs`, `failed`, `failures` | How many runs there were and how many failed; some of the designs that did, with their errors |
| `notes`, `text` | What to know about the answer; everything for people |

| Of a design | Fields |
|---|---|
| Parameter | `name`, `unit`, `value`, the name of the `part`, and whether it is `at` the lowest or highest end of its range. `slopes` says how much each goal changes for each unit, unless a goal is a time that never came. Whole numbers, lists and parts have `neighbours` instead: what the nearest other choices would give, except in a curve |
| Goal | `value`, the case that it belongs to, and what was measured in each case |
| Limit | `text`, what was measured in each case, `kept`, the case that is closest to its value with the `margin` to it, `decides` if the goal would be better without it, and `price`, how much the first goal changes for each unit by which the value of the limit grows |

Positions and numbers of parts begin with 0, but with 1 in Lua.

## Threads

- Projects, models, compiled models, results, snapshots and errors can be used by several threads at once.
- A simulation can move to another thread, but only one can use it at a time. A binding must refuse a second use, or wait, and never compute with two.
- A watch can be used from any thread at any time, also while the simulation is in use. Only one thread at a time can take pictures from it.
- The canceller can be used from any thread at any time. A run ends after its current step, says so with `cancelled` instead of an error, and can go on. If nothing is running, the next advance stops at once.
- `interruptible(check, work)` asks a function of the program between the steps of all runs that `work` makes on this thread, also in analyses. If it fails, everything ends with the code `interrupted` and its error as `original`. A binding uses it for what must be noticed on the calling thread, such as Ctrl-C.
- `sweep` and `optimise` call functions of the program and `progress` from threads of their own. Functions can be called at the same time, `progress` only by one thread at a time.
- Bindings release a global lock of their language while they compute, and take it for each call of a function.
- With one thread, `sweep` calls functions and `progress` only from the thread of its caller, as all other operations do. A language whose lock cannot be released during a call, such as Lua, must use one thread as soon as a function or `progress` belongs to it; with more, they would wait for the lock forever.
