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
| | `is_digital`, `digital(module, overrides)` | See [digital Verilog](#digital-verilog) |
| | `components`, `check` | Names that can be built; mistakes in all files |
| | `model(component, overrides)` | Builds a component; without a name the only one |
| Model | `name`, `warnings`, `parameters` | |
| | `compile(options)` | |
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
| | `canceller` | Stops the run from another thread |
| | `results`, `energy`, `summary`, `warnings` | |
| Results | `times`, `column(name)` | Numbers without a copy, in SI units |
| | `values(name, unit)` | A copy in a unit; `time` stands for the times |
| | `columns`, `modes`, `mode_changes`, `events` | |
| | `save(path, units)` | `.csv`, `.parquet` or `.arrow` |

Advancing tells how it ended: `reached`, `cancelled`, or `paused` and `finished` if the model itself stopped it with `$stop` or `$finish`.

Programs [with a digital and an analog part](language/mixed-signal.md), and models that run together with a digital one, are only for Rust and the command line so far. A path that ends in `.va` is a program in [Verilog-A](language/verilog-a.md) and a project of its own. Its modules are the components, libraries are directories for included files, overrides are written as in the language, and runs begin at the operating point. With `add_verilog`, components in Scape can contain modules, and modules components. A path that ends in `.v` is a design in [digital Verilog](#digital-verilog).

Results never change once they were given out. If the simulation goes on, it continues with a list of its own. The memory of a column is valid as long as the results that it came from.

After `restore`, results that were recorded later are dropped. If the snapshot belongs to another simulation or to a branch that was left, the results begin anew at the snapshot. Functions in equations are not part of a snapshot; those of the simulation stay.

So far only Rust and the command line [install and describe packages](packages.md), draw diagrams, [explain a start and profile a run](debugging.md) (`explain_start`, `profile`).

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

## Options

Names, meanings and defaults are the same everywhere. Languages with keyword arguments or tables use the names as they are; the command line has `-` for `_`. Times are in seconds.

### Compiling

| Option | Default | Meaning |
|---|---|---|
| `adjustable` | none | Parameters that can change without compiling again |
| `input_derivatives` | none | For inputs whose rate of change matters: `zero`, `supplied`, or the time constant of a filter such as `10 ms` |
| `phasor` | none | Computes [amplitudes at one frequency](phasors.md), with the angles in `rotating`. Only for Rust and the command line so far, as are `amplitude`, `phase` and `waveform` of the results |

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
| `noise(output, frequencies, input)` | At the present point: the density of the noise at an output, the part of each source and, with an input, the density there that would cause it |
| `noise_total(output, lowest, highest)` | The noise between two frequencies: root of the mean square, and the part of each source |
| `stimulated(output, analysis, frequencies)` | The oscillation that sources such as `ac_stim("ac", 1)` in Verilog-A cause together; `analysis` is `ac` if it is not given |
| `logarithmic(lowest, highest, per_decade)` | A free function: frequencies in Hz that grow by a constant factor |
| `sensitivities(outputs, parameters, times)` | Outputs and their derivatives |
| `fit(measurements, unknowns, options)` | Parameters, deviations, intervals and residuals. Options: `evaluations` 100, `tolerance` 1e-8, `confidence` 0.95. A free function `fit` takes several simulations |

A sample of a sweep that fails has its own error, with the original one of a function, and the others go on. Results do not depend on the number of threads.

## Threads

- Projects, models, compiled models, results, snapshots and errors can be used by several threads at once.
- A simulation can move to another thread, but only one can use it at a time. A binding must refuse a second use, or wait, and never compute with two.
- The canceller can be used from any thread at any time. A run ends after its current step, says so with `cancelled` instead of an error, and can go on. If nothing is running, the next advance stops at once.
- `interruptible(check, work)` asks a function of the program between the steps of all runs that `work` makes on this thread, also in analyses. If it fails, everything ends with the code `interrupted` and its error as `original`. A binding uses it for what must be noticed on the calling thread, such as Ctrl-C.
- `sweep` calls functions of the program and `progress` from its own threads. Functions can be called at the same time, `progress` only by one thread at a time.
- Bindings release a global lock of their language while they compute, and take it for each call of a function.
- With one thread, `sweep` calls functions and `progress` only from the thread of its caller, as all other operations do. A language whose lock cannot be released during a call, such as Lua, must use one thread as soon as a function or `progress` belongs to it; with more, they would wait for the lock forever.
