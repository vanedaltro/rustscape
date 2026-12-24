# Models in other simulation tools

`rustscape export` writes a model as a unit of the [Functional Mock-up Interface](https://fmi-standard.org), FMI 3.0. Tools that import such units can run it without rustscape.

```sh
rustscape export docs/tutorial/circuit/rc.scape --tunable R -o rc.fmu
```

In Rust, `Model::export_unit` does the same. The bindings for other languages do not have it yet.

## Which kind

| | Co-Simulation (`--kind cs`) | Model Exchange (`--kind me`) |
|---|---|---|
| Who solves the equations | The unit, with the solver of rustscape | The solver of the other tool |
| What the tool sees | Inputs and outputs at the times that it chooses | States, their derivatives, and event indicators |
| Restrictions | None | No delays and no signals with a limited rate, which need the past |

Co-Simulation is the recommended kind. By default a unit has both, if the model allows it, and otherwise the command says why not.

**States in Model Exchange.** The unit solves simultaneous equations itself, and the tool sees only independent states. Two inertias on one shaft have one speed. If the states depend on the position, as in a pendulum described by `x` and `y`, they are called `state(1)`, `state(2)` and so on. The unit then chooses at events what they stand for, and tells the tool that their values changed. A state that another mode takes away, as when a clutch locks, stays in the list and follows from the others.

**Events in Co-Simulation** happen inside a step, at their exact time. The tool sees only the values at the end of the step.

## On which platforms a unit runs

A unit contains the equations and, for each platform, a finished library that solves them. The library is the same for all models, so nobody needs a compiler to export one. The command prints the platforms of the unit in the words of the standard, such as `x86_64-linux`.

Without `--runtime`, the library is the one installed beside `rustscape` or in `../lib`, and the unit runs only on systems like yours. For others, name their libraries, one for each:

```sh
rustscape export motor.scape --runtime linux/librustscape_fmu.so --runtime windows/rustscape_fmu.dll
```

`cargo xtask fmu install DIRECTORY` builds the library for the present system and puts it into `DIRECTORY/lib`. Use this and not `cargo build`, because a compiler writes the paths of its files into a library, and they would become part of every unit. The export refuses a library that contains the path of your home directory. It reads only the header of a library and never loads it.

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
