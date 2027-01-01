# Exchange with other simulation tools

The [Functional Mock-up Interface](https://fmi-standard.org) (FMI) is a format for simulation units, which many tools write and read. rustscape writes units of FMI 3.0 and uses units of FMI 2.0 and 3.0.

- [Export](#export): a model of rustscape runs in another tool
- [Import](#import): a unit of another tool is a component in a model of rustscape
- [A process of its own](#a-process-of-its-own) for units that you do not trust to work

# Export

`rustscape export` writes a model as a unit. Tools that import units of FMI 3.0 can run it without rustscape.

```sh
rustscape export docs/tutorial/circuit/rc.scape --tunable R -o rc.fmu
```

In Rust, C, C++, Python and Lua, [`export_unit`](bindings.md#simulation-units) of a model does the same.

## Which kind

| | Co-Simulation (`--kind cs`) | Model Exchange (`--kind me`) |
|---|---|---|
| Who solves the equations | The unit, with the solver of rustscape | The solver of the other tool |
| What the tool sees | Inputs and outputs at the times that it chooses | States, their derivatives, and event indicators |
| Restrictions | None | No delays, signals with a limited rate or filters of samples, which need the past, and no events of Verilog-A that depend on steps, such as timers |

Co-Simulation is the recommended kind. By default a unit has both, if the model allows it, and otherwise the command says why not.

**States in Model Exchange.** The unit solves simultaneous equations itself, and the tool sees only independent states. Two inertias on one shaft have one speed. If the states depend on the position, as in a pendulum described by `x` and `y`, they are called `state(1)`, `state(2)` and so on. The unit then chooses at events what they stand for, and tells the tool that their values changed. A state that another mode takes away, as when a clutch locks, stays in the list and follows from the others.

**Programs in Verilog-A** begin at their operating point, and units at their initial values. So a program in a `.va` file of its own is refused, and `rustscape export` has no option for modules in Verilog-A. A program in Rust, C, C++, Python or Lua can add the file to a project with `add_verilog`, and export a component or module of that project. If a model ends its run with `$finish`, the unit asks the tool to end, too. What it displays is not passed on.

**Events in Co-Simulation** happen inside a step, at their exact time. The tool sees only the values at the end of the step.

## On which platforms a unit runs

A unit contains the equations and, for each platform, a finished library that solves them. The library is the same for all models, so nobody needs a compiler to export one. The command prints the platforms of the unit in the words of the standard, such as `x86_64-linux`.

Without `--runtime`, the library is the one installed beside `rustscape` or in `../lib`, and the unit runs only on systems like yours. For others, name their libraries, one for each:

```sh
rustscape export motor.scape --runtime linux/librustscape_fmu.so --runtime windows/rustscape_fmu.dll
```

`cargo xtask fmu install DIRECTORY` builds the library for the present system and puts it into `DIRECTORY/lib`. Use this and not `cargo build`, because a compiler writes the paths of its files into a library, and they would become part of every unit. The export refuses a library that contains the path of your home directory. It reads only the header of a library and never loads it. Beside the library it writes a file that ends in `.licences.txt`, with the licences of what the library contains; if it is there, `export` puts it into the unit.

## Variables

| In the model | In the unit |
|---|---|
| Input | `input`, which can change continuously |
| Rate of an input, with `--input-rate u=supplied` | `input` named `der(u)` |
| Output of the component, or `--with-output NAME` | `output` |
| Parameter named by `--tunable` | `tunable` parameter |
| Variable with an initial value | `local` or `output` with an approximate start, which the tool can change before the run. If it follows from tunable parameters, it is calculated |
| Mode chart | `discrete` number of the active mode; the description lists the modes |
| Everything else | `local`, can be read |

Names are those of rustscape, such as `motor.i` and `der(x)`. All values are in SI units; the declared unit is the display unit. Other parameters are fixed at the export and not in the list; `--set` changes them.

An input keeps its value during a step of Co-Simulation. If its rate is supplied, it grows at this rate from the start of the step.

## Accuracy

`--rtol`, `--atol`, `--method` and `--max-step` have the meaning of `rustscape run`, for Co-Simulation. A tolerance that the tool gives replaces `--rtol` and changes `--atol` by the same factor. Without `--max-step`, a step of the solver covers at most a fiftieth of the run. In Model Exchange, the accuracy is that of the other solver.

## What tools can do

- Several instances in one process, which share the compiled model.
- Steps of any length, and other start times than 0.
- Saving the state of an instance and returning to it. Saved states cannot be written to a file (`canSerializeFMUState` is false).
- Messages through the callback of the tool. Errors are always sent, warnings if the tool switches logging on.

Not offered are Scheduled Execution, Event Mode in Co-Simulation, clocks, and directional derivatives. The description says so, and these functions return an error.

A model that calls functions of your program cannot be exported.

## What a unit tells about you

The equations are in the unit as readable JSON, with all names and the values of all parameters. There are no paths and no dates: only the names of source files, for messages. The same model, options and libraries give the same file.

# Import

A unit is a component like any other. Its name is that of the file, or one that you give. `_` stands for characters that names cannot have, and `v_` comes before a digit.

```sh
rustscape unit engine.fmu                      # what it offers; nothing in it is run
rustscape run car.scape --unit engine.fmu      # `car.scape` uses the component `engine`
rustscape run car.scape --unit engine=v2.fmu   # the same with another file
rustscape run engine.fmu --stop 5              # the unit alone
```

```text
component car
  components
    drive = engine(displacement = {1.6, 'l'});
    chassis = body;
  end
  connections
    connect(drive.torque, chassis.torque);
    connect(chassis.speed, drive.speed);
  end
end
```

In Rust, `Project::add_unit` adds a unit with options, and `Project::add_path` accepts a `.fmu` file. The other languages use the latter, with the options at their defaults.

**A unit contains native code, which runs with your rights** as soon as a run starts. So a unit is used only if you name its file. Units in a directory of models are not found by themselves, and `check` and `unit` only read the description.

## Ports

| In the unit | In the component |
|---|---|
| `input` | Input |
| `output` | Output. In Rust, `UnitOptions::outputs` adds other variables |
| `parameter` | Parameter. Only `tunable` ones can change during a run |
| Start value of another variable that may be set | Parameter with `_start` after its name |
| Element of an array, `A[1,2]` | One port for each, `A_1_2` |
| Other characters, as in `der(x)` or `motor.i` | `_` in their place. `rustscape unit` shows both names |

All numbers, booleans (0 or 1) and enumerations are signals. Units of measurement come from the definitions in the unit, and values are shown in the unit for display if there is one. If a unit of measurement cannot be read, the port is a pure number and there is a warning. Texts, binary data and clocks are not available: their inputs keep their start values, with a warning. Structural parameters keep their start values too, so arrays have a fixed size. Units that offer only Scheduled Execution are refused.

## Coupling

| | Model Exchange (`--unit-kind me`, the default if the unit offers both) | Co-Simulation (`--unit-kind cs`) |
|---|---|---|
| Who solves the equations | The solver of rustscape, together with the rest of the model | The unit |
| Inputs and outputs | Continuous. Loops through several units are solved | Exchanged at fixed times |
| Accuracy | `--rtol` and `--atol` | Depends on the time between exchanges, and on the unit |

**Model Exchange.** Steps end exactly at the time events that the unit announces. Its event indicators and requests for events are located like conditions of the model. Discrete and whole-number outputs change only at events. A discrete input must not be connected to a signal that changes continuously, because every change of it is an event.

**Co-Simulation.** The unit exchanges values at the start and then every `--unit-step`; without it, the step that the unit suggests, or else a thousandth of the suggested length of a run, or 1 ms. The shortest is 1 ps. At each of these times

1. the unit computes the step that ends now, with the inputs from its beginning,
2. its outputs change to the new values, and
3. it takes the inputs that belong to them, once.

Between them its outputs are constant and changes of its inputs wait. So every connection between two such units delays signals by one step, except for the part of an output that follows an input at once. The step has no error control: compare with a shorter one. With `--interval`, a row at the time of an exchange has the values before it, as for all events.

**At the start** a unit is initialized with the inputs that it has then. If these depend on outputs of the unit, this is repeated until they fit together, at most 12 times.

**Rejected steps and going back.** The solver tries steps that it then rejects. A unit in Model Exchange is only asked for derivatives then, which leaves no trace in it. What cannot be undone, such as an event or a step of Co-Simulation, happens only after a step is accepted. Going further back, as when a snapshot is restored, needs a unit that can save its state (`canGetAndSetFMUState`). A unit that cannot, moves only forward, and the attempt is the error `unit-cannot-return`; `rustscape unit` tells you beforehand.

**Wrong descriptions.** Which states and inputs a derivative or output depends on comes from the description of the unit, and rustscape relies on it to compute less. An empty list for an output is not believed, because some units have one by mistake.

## Studies

- Sweeps, fits and sensitivities work with units. Each run has instances of its own, so the studies can use several threads. Units that allow only one instance in a process need [isolation](#a-process-of-its-own) for this. Sensitivities come from pairs of runs.
- Linear models contain the slopes of units in Model Exchange. Parameters of a unit cannot be inputs of a linear model. A unit in Co-Simulation counts as constant, with a warning.
- Models with imported units cannot be exported, nor run with a fixed cost.

# A process of its own

Code in a unit can crash, never return, or print without end. With `--isolate`, or `UnitOptions::isolation` in Rust, each instance runs in a process of its own. A failure then ends the run with an error that names the unit, and the results up to that moment remain. The results are the same to the last digit; a call takes longer, by about the time of two switches between processes.

| What the unit does | What happens |
|---|---|
| It crashes | The run ends with `unit-failed`, which says how the process ended and what it printed last |
| It gives no answer within a minute, or `--unit-timeout` | The process is ended, and the run ends with an error |
| It prints more than 16 MB without an answer | The same |
| It starts other processes | On Linux and macOS, they are ended with it |
| Your program is killed | The process of the unit ends within two seconds |

The process is another `rustscape`. In a Rust program, `Isolation::program` names it. It can be the program itself, if that calls `rustscape::fmi::import::host()` when its first argument is `HOST_ARGUMENT`.

Without `--isolate`, what a unit prints to standard output mixes with the results that `rustscape run` prints there. Write them to a file with `-o`, or isolate the unit.

Isolation protects against mistakes, not against attacks: the process has all your rights, and no limit on its memory.
