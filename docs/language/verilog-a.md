# Verilog-A

`rustscape-vams` reads models in Verilog-A, the analog part of Verilog-AMS. This page describes what it accepts and where it differs. It assumes that you know the language; the [manual](../references.md#verilog-ams) of 2023 is the reference.

```verilog
`include "disciplines.vams"

module diode(a, c);
    inout a, c;
    electrical a, c;
    (* desc = "saturation current", units = "A" *)
    parameter real is = 1e-14 from (0:inf);
    parameter real n = 1 from [0.1:10];
    parameter real cj = 0 from [0:inf);

    analog begin
        I(a, c) <+ is * (limexp(V(a, c) / (n * $vt)) - 1);
        I(a, c) <+ ddt(cj * V(a, c));
    end
endmodule
```

## Simulating a program

```text
rustscape run rc.va --stop "5 ms" --set "r1.r=2k"
rustscape check rc.va --model rc
```

A file is a program of its own; `--library` names a directory for `` `include ``. If it has several modules, name the uppermost one after the file. In Rust, `Project::model` builds a model like that of a Scape component, and `Project::model_at` also takes the temperature. Parameters are fixed when the model is built. Their new values are written as in the language, such as `4.7k`, `"text"` or `{1, 2}`, and those of instances have the path in front.

A run starts from rest. All other analyses work as with Scape, with `ac_stim` and the noise sources of the program.

| Result | Is |
|---|---|
| `out.V`, `x1.mid.V` | The potential of a net, named by its access function; the uppermost module is left out |
| `x1.I(p,n)`, `x1.I(name)` | The flow of an unnamed or named branch of one device |
| `x1.gain` | A variable with a `desc` or `units` attribute |

A variable of type `string` is no result.

## Both languages in one project

```text
rustscape run bench.scape --verilog devices.va
```

Modules are components with the same name, and components are modules. Each can contain the other, to any depth. In Rust, `Project::foreign` of the Scape front end takes the `Modules` of a program:

```rust
let devices = rustscape::verilog::Project::new().file("devices.va");
let project = rustscape::language::model::Project::new()
    .root("models")
    .foreign(Modules::new(devices));
```

**Disciplines.** A net that meets a component stands for a node of a domain. The units of potential and flow must have the same dimensions as those of the domain; other multiples, such as mV, are converted.

| Discipline | Domain |
|---|---|
| `electrical` | `foundation.electrical.electrical` |
| `magnetic` | `foundation.magnetic.magnetic` |
| `thermal` | `foundation.thermal.thermal` |
| `kinematic` | `foundation.translational.translational` |
| `kinematic_v` | `foundation.mechanical.translational.translational` |
| `rotational` | `foundation.rotational.rotational` |
| `rotational_omega` | `foundation.mechanical.rotational.rotational` |

A discipline of your own with the same units has the same domain. For others, `--discipline NAME=DOMAIN` or `Modules::discipline` names the domain, also in place of one above. Without a match, there is the error `no-domain`. A signal such as `voltage` or `current` has no flow or no potential, so it has no domain. `kinematic` counts positions and `kinematic_v` speeds; `foundation.translational.interface` and `foundation.rotational.interface` connect them.

**Parameters.** In Scape, a value for a module is converted to the unit in the attribute `units` of the parameter; a plain number is taken in that unit. If there is none, or none that is known, only plain numbers are possible. The value must be known before the run. In Verilog-A, a value for a component is in SI units. Values from outside, as with `--set`, are written as in the language of the component they belong to, so `d.r1.r=4.7k` sets a parameter of an instance in the module `d`.

**Names.** A bus is a row of nodes, numbered from one in the order of its declaration. A name with a point, as in the library, needs an escaped name: `\foundation.electrical.elements.resistor #(.R(50)) load(.p(a), .n(b));`. `%m` shows the whole path.

**Start.** The run starts as one in Scape. Derivatives of the modules are zero at the start if no component asks for something else with a priority.

These are missing:

| | |
|---|---|
| Domains with bundles, enumerations and signals as inputs of a component in a module | An error |
| `$mfactor` on a component, and the flow of a port that leads into one | An error |
| `aliasparam` names and parameters of generate blocks in Scape | Use the name itself, or `--set` with its path |
| Lists for a component with another size than its default | An error |
| Nodes of a component that exist only with certain values | Not visible in a module |
| A module as the base of a component | An error |

## Reading a program

All files are one text for the language: a macro or module of an earlier file is known in the later ones. Included files are searched next to the file that includes them, then in the given directories, then among the standard files. `disciplines.vams`, `constants.vams` and `driver_access.vams` are always there. Files with the old ending `.h` instead of `.vams` are found as well.

The macro `__VAMS_ENABLE__` is defined. `` `begin_keywords `` selects the reserved words of an earlier edition, so that old models can use a newer word as a name.

One run reports the mistakes of all modules. Mistakes in the grammar come first: the meaning is checked when there are none left. A message about a macro shows where it is used and where it is defined.

## What is supported

| Part of the language | Supported |
|---|---|
| Directives | `` `define `` with arguments and defaults, `` `undef ``, conditions, `` `include ``, `` `line ``, `` `timescale ``, `` `default_transition ``, `` `default_discipline ``, `` `default_nettype ``, `` `begin_keywords ``, `` `resetall ``, `` `__FILE__ ``, `` `__LINE__ `` |
| Types | `real`, `integer`, `string` and arrays of them; `genvar`; named events |
| Parameters | `parameter`, `localparam`, `aliasparam`, ranges and exclusions, arrays, `$mfactor` and the other system parameters |
| Natures and disciplines | Declarations, derived natures, changed attributes, compatibility |
| Nets | Buses, `ground`, start potentials, implicit nets, nets of other modules, named branches and branches of ports |
| Expressions | All operators for numbers and texts, mathematical functions, functions of the module |
| Analog operators | `ddt`, `ddx`, `idt`, `idtmod`, `absdelay`, `transition`, `slew`, `last_crossing`, `limexp`, `laplace_*`, `zi_*` |
| Small signals | `ac_stim`, `white_noise`, `flicker_noise`, `noise_table`, `noise_table_log`, `analysis` |
| Statements | Assignments, contributions, indirect contributions, `if`, `case`, all loops, `break`, `continue`, `return`, `disable`, events |
| Events | `initial_step`, `final_step`, `cross`, `above`, `timer`, named events |
| Hierarchy | Ordered and named connections, arrays of instances, `defparam`, `generate`, paramsets, names of other instances |
| Simulator | Tasks for output, files and control, random numbers, `$table_model`, `$limit`, `$simparam` and more |

## What is refused

Nothing is left out silently. These give an error:

| Construct | Code | |
|---|---|---|
| `reg`, `always`, gates, tasks, `wait`, `connectrules` and the rest of the digital part | `needs-mixed-signal` | Release 0.7 |
| Circuit primitives such as `vsine` without a module of that name | `not-available` | Release 0.6 |
| Random numbers in parameters and paramsets | `not-available` | Later in 0.4 |
| Contributions to branches of other instances | `invalid-target` | Missing so far |
| Functions of other instances | `unknown-function` | Missing so far |
| Start potentials for nets of other instances, arrays of events | `misplaced` | Missing so far |
| A row of an array with several ranges as a value, as in `row = grid[1]` | `wrong-size` | Missing so far |
| Files: `$fopen`, `$fstrobe` and the like. `$table_model` and `noise_table` read their data. `$sscanf` | `unsupported` | Not planned |
| `$analog_node_alias`, `$analog_port_alias` | `unsupported` | Not planned |
| `$monitor` in the statement of an event, `->` outside of events | `unsupported` | Not planned |
| `disable` in the statement of an event for a block around the event | `misplaced` | Not planned |
| The flow of a port that shares its net with another port of the instance | `unsupported` | Not planned |
| Texts that are put together or ordered, coefficients of filters, data of tables and seeds without a variable, if they depend on the simulation | `not-constant` | Not planned |
| `config`, values such as `1:2:3`, arrays of buses, arrays of instances with two ranges, `$realtobits`, `$bitstoreal` | `unsupported` | Not planned |

An operator with a memory, such as `ddt`, must run at every point of a simulation. It may only stand under a condition of parameters, `analysis(...)` and other things that stay the same during a simulation. An indirect contribution and an event need a condition that stays the same in all parts of an analysis as well, so `analysis("ic")`, `analysis("nodeset")` and `analysis("static")` are not possible there.

## How a program becomes equations

The statements run once with symbols for what only the simulation knows. Both sides of a condition become a choice, loops are repeated for each pass, and functions for each call. What is left are the equations of nodes and branches.

- A variable keeps its value from one solution to the next if the program can read it before it is assigned. During the search for one solution it does not change.
- A condition on a voltage or current holds for each trial solution, as compact models expect. One on the time or on what events assign is an event: the solver finds its moment. Use `cross` or `above` for the exact moment of a voltage.
- `transition`, `absdelay` and `slew` find the moment at which their input jumps, also if it depends on a voltage.
- A branch that is only read is a short circuit if its flow is read, and changes nothing otherwise. Reading both its flow and its potential is an error. The kind of the last contribution decides whether a branch is a source of potential or flow.
- A potential that jumps, such as one that an event assigns, moves charge at once if there are only capacitors in its way. Turn on the setting `conserve_impulses` of the solver, or `--conserve-impulses` of the command line, so that they share the charge as they should. Without it their potentials after the jump only satisfy the equations.
- A capacitor directly at a source of potential needs its derivative in time, which `transition`, `absdelay` and `slew` do not have. The run then ends with an error. Put a small resistance in series.
- `V(a, b) <+ 0` that always holds joins both nets, so a series resistance of zero costs nothing.
- An index outside its array, a division of whole numbers by zero and a number that does not fit into 32 bits end the run with an error, which names the line.
- Random numbers are the same in each run. A call without a variable for the seed has a sequence of its own.
- `$limit` has `pnjlim`, `fetlim` and functions of the program. Limits change how a solution is found, not the solution.

## Details worth knowing

- A net needs a discipline to have a potential or flow. A net without one takes part in connections and gets the discipline of what it is connected to.
- Nets of different disciplines can be connected if the disciplines are compatible: they have the same units and the same kinds of quantities. The strictest tolerance of all holds for the node.
- A module without an instance is checked with its default values. A default value may be out of range as long as nobody uses it.
- `**` groups from the left like all other operators with two operands: `2 ** 3 ** 2` is 64.
- A whole number must fit into 32 bits. Write `3e9` or `3000000000.0` for a larger one.
- `&&` and `||` leave out their second operand if the first one decides, unless it contains an operator with a memory.
- A parameter may have a default such as `$simparam("minr", 1e-3)`. It takes the value that the caller gives the simulator parameter with `Project::simulator_value`, or else the second argument.
- A text may go on in the next line after a backslash, as published models do. The language does not allow it, so there is a warning.
- The flow of an instance is multiplied by `$mfactor` by itself. A model that also does so gets a warning.

## Limits

| Limit | |
|---|---|
| Included files within each other | 64 |
| Macros within each other | 200 |
| Blocks and brackets within each other | 200 |
| Instances within each other | 200 |
| Instances of a design | 1,000,000 |
| Generate blocks of a module | 65,536 |
| Elements of an array or bus | 1,048,576 |
| Elements of all arrays, buses and lists of a design together. Each use of a whole array counts, and each module with parameter values of its own counts as 64 | 8,388,608 |
| Characters of a text in a constant | 1,048,576 |
| Functions that call each other in a row | 200 |
| Paramsets that refer to each other in a row | 200 |
| Passes of a loop whose end depends on the simulation | 10,000 |
| Steps to build a model: statements, operands and passes | 10,000,000 |
| Parts of the expressions of a model | 2,000,000 |

All messages are explained in the [list of messages](diagnostics.md#verilog-a).
