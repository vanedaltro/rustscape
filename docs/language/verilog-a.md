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

A file is a program of its own; `--library` names a directory for `` `include ``. If it has several modules, name the uppermost one after the file. In Rust, C, C++, Python and Lua, the project of a file that ends in `.va` works like one with components; see [what all languages share](../bindings.md). In Rust, `verilog::Project::model_at` also takes the temperature. Parameters are fixed when the model is built. Their new values are written as in the language, such as `4.7k`, `"text"` or `{1, 2}`, and those of instances have the path in front.

A run starts from rest. All other analyses work as with Scape, with `ac_stim` and the noise sources of the program.

| Result | Is |
|---|---|
| `out.V`, `x1.mid.V` | The potential of a net, named by its access function; the uppermost module is left out |
| `x1.I(p,n)`, `x1.I(name)` | The flow of an unnamed or named branch of one device |
| `x1.gain` | A variable with a `desc` or `units` attribute |

A variable of type `string` is no result.

`rustscape realtime` and `rustscape generate` accept the same files. A program cannot run at a fixed cost if it has, for example, `cross`, `above`, `timer`, `final_step`, `absdelay`, `transition`, `slew`, `zi_*` or `$bound_step`, or if it draws random numbers, writes messages or stops the run after its start. An error names each of these places.

## Both languages in one project

```text
rustscape run bench.scape --verilog devices.va
```

Modules are components with the same name, and components are modules. Each can contain the other, to any depth. In every language, `add_verilog` of a project adds the modules of a file. In Rust, `Project::foreign` of the Scape front end takes the `Modules` of a program:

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

**Parameters.** In Scape, a value for a module is converted to the unit in the attribute `units` of the parameter; a plain number is taken in that unit. If there is none, or none that is known, only plain numbers are possible. The value must be known before the run. In Verilog-A, a value for a component is in SI units. Values from outside, as with `--set`, follow the same rule for the parameters of a module that is a part of a Scape component: `d.g=4700`, or `d.r=4.7 kOhm` if the parameter has the attribute `units`. Parameters of instances inside the module are written as in Verilog-A, as in `d.r1.r=4.7k`.

**Names.** A bus is a row of nodes, numbered from one in the order of its declaration. A name with a point, as in the library, needs an escaped name: `\foundation.electrical.elements.resistor #(.R(50)) load(.p(a), .n(b));`. `%m` shows the whole path.

**Start.** The run starts as one in Scape. Derivatives of the modules are zero at the start if no component asks for something else with a priority.

These are missing:

| | |
|---|---|
| Domains with bundles, enumerations and signals as inputs of a component in a module | An error |
| `$mfactor` on a component, and the flow of a port that leads into one | An error |
| A paramset as a component | Write a module that has an instance of it |
| `aliasparam` names and parameters of generate blocks in Scape | Use the name itself, or `--set` with its path |
| Lists for a component with another size than its default | An error |
| Nodes of a component that exist only with certain values | Not visible in a module |
| A module as the base of a component | An error |

## Reading a program

All files are one text for the language: a macro or module of an earlier file is known in the later ones. Included files are searched next to the file that includes them, then in the given directories, then among the standard files. `disciplines.vams`, `constants.vams` and `driver_access.vams` are always there. Files with the old ending `.h` instead of `.vams` are found as well.

The macro `__VAMS_ENABLE__` is defined. `` `begin_keywords `` selects the reserved words of an earlier edition, so that old models can use a newer word as a name.

One run reports the mistakes of all modules. Some are found only when a module is built, such as `$fopen` or a branch whose flow and potential are both read: `rustscape check` does this for the module named with `--model`. Mistakes in the grammar come first: the meaning is checked when there are none left. A message about a macro shows where it is used and where it is defined.

## What is supported

| Part of the language | Supported |
|---|---|
| Directives | `` `define `` with arguments and defaults, `` `undef ``, conditions, `` `include ``, `` `line ``, `` `timescale ``, `` `default_transition ``, `` `default_discipline ``, `` `default_nettype ``, `` `begin_keywords ``, `` `resetall ``, `` `__FILE__ ``, `` `__LINE__ `` |
| Types | `real`, `integer`, `string` and arrays of them; `genvar`; named events |
| Parameters | `parameter`, `localparam`, `aliasparam`, ranges and exclusions, arrays, `$mfactor` and the other system parameters |
| Natures and disciplines | Declarations, derived natures, changed attributes, compatibility |
| Nets | Buses, `ground`, start potentials, implicit nets, nets of other modules, named branches and branches of ports |
| Expressions | The operators for numbers and texts that analog blocks may use, mathematical functions, functions of the module |
| Analog operators | `ddt`, `ddx`, `idt`, `idtmod`, `absdelay`, `transition`, `slew`, `last_crossing`, `limexp`, `laplace_*`, `zi_*` |
| Small signals | `ac_stim`, `white_noise`, `flicker_noise`, `noise_table`, `noise_table_log`, `analysis` |
| Statements | Assignments, contributions, indirect contributions, `if`, `case`, all loops, `break`, `continue`, `return`, `disable`, events |
| Events | `initial_step`, `final_step` at the end of a run (`Simulator::finish` for callers of the library), `cross`, `above`, `timer`, named events |
| Hierarchy | Ordered and named connections, arrays of instances, `defparam`, `generate`, paramsets, names of other instances |
| Simulator | Tasks for output, files and control, random numbers, `$table_model`, `$limit`, `$simparam` and more |

## Coverage by clause

The numbers are those of the manual of 2023. The [conformance suite](../../conformance/README.md) has the cases: each supported clause has at least one that works, and each that gives an error one that shows it. Overviews and examples of the manual are left out, and only what belongs to analog models counts.

<!-- coverage: begin -->
| Clause | About | Status | Cases | Notes |
|---|---|---|---|---|
| 2.3 | White space | supported | 1 |  |
| 2.4 | Comments | supported | 1 |  |
| 2.5 | Operators as tokens | supported | 1 |  |
| 2.6.1 | Whole numbers | supported | 1 |  |
| 2.6.2 | Real numbers and scale letters | supported | 1 |  |
| 2.7 | Texts | supported | 1 |  |
| 2.8.1 | Escaped names | supported | 1 |  |
| 2.8.2 | Reserved words | supported | 2 |  |
| 2.8.3 | Names of system tasks | supported | 1 |  |
| 2.8.4 | Compiler directives | supported | 2 |  |
| 2.9.1 | Attributes | supported | 1 |  |
| 2.9.2 | Attributes with a meaning | supported | 1 |  |
| 3.2 | Whole and real variables | supported | 1 |  |
| 3.2.1 | Output variables | supported | 1 |  |
| 3.3 | Texts as variables | supported | 1 |  |
| 3.4.1 | Types of parameters | supported | 1 |  |
| 3.4.2 | Ranges of parameters | supported | 2 |  |
| 3.4.3 | Units and descriptions of parameters | supported | 1 |  |
| 3.4.4 | Arrays of parameters | supported | 1 |  |
| 3.4.5 | Local parameters | supported | 2 |  |
| 3.4.6 | Texts as parameters | supported | 1 |  |
| 3.4.7 | Other names of parameters | supported | 1 |  |
| 3.5 | Loop variables of the elaboration | supported | 1 |  |
| 3.6.1 | Natures | supported | 1 |  |
| 3.6.2 | Disciplines | supported | 1 |  |
| 3.6.3 | Nets with a discipline | supported | 1 |  |
| 3.6.4 | The reference | supported | 1 |  |
| 3.6.5 | Implicit nets | supported | 1 |  |
| 3.7 | Nets with real values | an error | 1 | Only in [`.vams`](mixed-signal.md) |
| 3.8 | Default discipline | supported | 1 |  |
| 3.9 | Disciplines of primitives | supported | 1 |  |
| 3.10 | Precedence of disciplines | supported | 1 |  |
| 3.11.1 | Compatible disciplines and natures | supported | 2 |  |
| 3.12 | Branches | supported | 1 |  |
| 3.12.1 | Branches of ports | supported | 1 |  |
| 3.13 | Name spaces | supported | 2 |  |
| 3.13.1 | Names of natures and disciplines | supported | 1 |  |
| 3.13.2 | Names of access functions | supported | 1 |  |
| 3.13.3 | Names of nets | supported | 1 |  |
| 3.13.4 | Names of branches | supported | 1 |  |
| 4.2.1 | Operators for real numbers | supported | 1 |  |
| 4.2.2 | Precedence of operators | supported | 1 |  |
| 4.2.3 | Order of evaluation | supported | 1 |  |
| 4.2.4 | Arithmetic | supported | 1 |  |
| 4.2.5 | Comparisons | supported | 1 |  |
| 4.2.6 | Equality with unknown bits | an error | 1 | Only in [`.vams`](mixed-signal.md) |
| 4.2.7 | Equality | supported | 1 |  |
| 4.2.8 | Logic | supported | 1 |  |
| 4.2.9 | Bits | supported | 1 |  |
| 4.2.10 | Reduction | an error | 1 | Only in [`.vams`](mixed-signal.md) |
| 4.2.11 | Shifts | supported | 1 |  |
| 4.2.12 | Choice | supported | 1 |  |
| 4.2.13 | Joining | partly | 2 | Texts, not bits |
| 4.2.14 | Lists of values | supported | 1 |  |
| 4.3.1 | Standard functions | supported | 1 |  |
| 4.3.2 | Transcendental functions | supported | 1 |  |
| 4.4 | Access to signals | supported | 1 |  |
| 4.5.1 | Arrays as arguments of operators | supported | 1 |  |
| 4.5.2 | Operators and equations | supported | 1 |  |
| 4.5.3 | Derivative in time | supported | 1 |  |
| 4.5.4 | Integral in time | supported | 1 |  |
| 4.5.5 | Circular integral | supported | 1 |  |
| 4.5.6 | Partial derivative | supported | 1 |  |
| 4.5.7 | Delay | supported | 1 |  |
| 4.5.8 | Transition | supported | 1 |  |
| 4.5.9 | Slew | supported | 1 |  |
| 4.5.10 | Last crossing | supported | 1 |  |
| 4.5.11 | Laplace filters | supported | 2 |  |
| 4.5.12 | Sampled filters | supported | 1 |  |
| 4.5.13 | Limited exponential | supported | 1 |  |
| 4.5.14 | Constant and changing arguments | supported | 1 |  |
| 4.5.15 | Restrictions for operators | supported | 3 |  |
| 4.6.1 | Questions about the analysis | supported | 1 |  |
| 4.6.2 | Operating points | supported | 1 |  |
| 4.6.3 | Stimulus for small signals | supported | 1 |  |
| 4.6.4 | Noise | supported | 1 |  |
| 4.7.1 | Functions of a module | supported | 1 |  |
| 4.7.2 | Results of functions | supported | 1 |  |
| 4.7.3 | Calls of functions | supported | 1 |  |
| 5.2 | Analog blocks | supported | 1 |  |
| 5.2.1 | Initial blocks | supported | 1 |  |
| 5.3.1 | Sequences | supported | 1 |  |
| 5.3.2 | Named blocks | supported | 1 |  |
| 5.4.1 | Access functions | supported | 1 |  |
| 5.4.2 | Probes and sources | supported | 1 |  |
| 5.4.3 | Flow through a port | supported | 1 |  |
| 5.4.4 | Branches without a source | supported | 1 |  |
| 5.5.1 | Signals of nets and branches | supported | 1 |  |
| 5.5.2 | Signals of buses | supported | 1 |  |
| 5.5.3 | Attributes of natures | supported | 1 |  |
| 5.5.4 | Unnamed branches | supported | 1 |  |
| 5.5.5 | Signals of other instances | supported | 1 |  |
| 5.6.1 | Contributions | supported | 1 |  |
| 5.6.3 | Resistor and conductor | supported | 1 |  |
| 5.6.4 | Circuits with memory | supported | 1 |  |
| 5.6.5 | Switch branches | supported | 1 |  |
| 5.6.6 | Implicit contributions | supported | 1 |  |
| 5.6.7 | Indirect contributions | supported | 2 |  |
| 5.6.8 | Contributions to other instances | later | 1 | Missing so far |
| 5.7 | Assignments | supported | 1 |  |
| 5.8.1 | Conditions | supported | 1 |  |
| 5.8.3 | Cases | supported | 1 |  |
| 5.8.4 | Restrictions for conditions | supported | 2 |  |
| 5.9.1 | Loops with a count or a condition | supported | 1 |  |
| 5.9.2 | Loops with a counter | supported | 1 |  |
| 5.9.3 | Analog loops | supported | 1 |  |
| 5.10 | Events | supported | 1 |  |
| 5.10.1 | Either of several events | supported | 1 |  |
| 5.10.2 | Start and end | supported | 2 |  |
| 5.10.3 | Crossings and timers | supported | 1 |  |
| 5.10.4 | Named events | supported | 1 |  |
| 5.10.5 | Digital events | an error | 1 | Only in [`.vams`](mixed-signal.md) |
| 5.11 | Jumps | supported | 1 |  |
| 6.2.1 | Uppermost modules | supported | 1 |  |
| 6.2.2 | Instances | supported | 1 |  |
| 6.3.1 | `defparam` | supported | 1 |  |
| 6.3.2 | Parameters by order | supported | 1 |  |
| 6.3.3 | Parameters by name | supported | 1 |  |
| 6.3.4 | Parameters that depend on others | supported | 1 |  |
| 6.3.5 | Questions about given parameters | supported | 1 |  |
| 6.3.6 | System parameters | supported | 1 |  |
| 6.4.1 | Paramsets | supported | 1 |  |
| 6.4.2 | Choice of a paramset | supported | 1 |  |
| 6.4.3 | Outputs of paramsets | supported | 1 |  |
| 6.5.1 | Lists of ports | supported | 1 |  |
| 6.5.2 | Declarations of ports | supported | 1 |  |
| 6.5.3 | Ports with real values | an error | 1 | Only in [`.vams`](mixed-signal.md) |
| 6.5.4 | Connections by order | supported | 1 |  |
| 6.5.5 | Connections by name | supported | 1 |  |
| 6.5.6 | Questions about connections | supported | 1 |  |
| 6.5.7 | Rules for connections | supported | 2 |  |
| 6.5.8 | Natures of ports | supported | 1 |  |
| 6.6.1 | Generate loops | supported | 1 |  |
| 6.6.2 | Generate conditions | supported | 1 |  |
| 6.6.3 | Names of blocks without a name | supported | 1 |  |
| 6.7 | Hierarchical names | supported | 1 |  |
| 6.7.1 | Use of hierarchical names | supported | 1 |  |
| 6.8 | Scopes | supported | 1 |  |
| 6.9.1 | Joining of analog blocks | supported | 1 |  |
| 6.9.2 | Elaboration of paramsets | supported | 1 |  |
| 6.9.3 | Elaboration of connect modules | an error | 1 | Only in [`.vams`](mixed-signal.md) |
| 6.9.4 | Order of elaboration | supported | 1 |  |
| 7 | Mixed signals | an error | 1 | Only in [`.vams`](mixed-signal.md) |
| 8.2 | Start of a simulation | supported | 1 |  |
| 8.3.1 | Equations of nodes | supported | 1 |  |
| 8.3.2 | Simulation in time | supported | 1 |  |
| 8.3.3 | Convergence | supported | 1 |  |
| 8.4 | Simulation of mixed signals | an error | 1 | Only in [`.vams`](mixed-signal.md) |
| 8.5 | Order of digital events | an error | 1 | Only in [`.vams`](mixed-signal.md) |
| 9.4.1 | Output | supported | 1 |  |
| 9.4.2 | Special characters | supported | 1 |  |
| 9.4.3 | Formats | supported | 1 |  |
| 9.4.4 | Path of an instance | supported | 1 |  |
| 9.4.5 | Texts in output | supported | 1 |  |
| 9.4.6 | Output while a solution is sought | supported | 1 |  |
| 9.4.7 | Output of digital values | an error | 1 | Only in [`.vams`](mixed-signal.md) |
| 9.5.1 | Opening files | an error | 1 | Not planned |
| 9.5.2 | Writing files | an error | 1 | Not planned |
| 9.5.3 | Texts from values | partly | 2 | Without `$sscanf` |
| 9.5.4 | Reading files | an error | 1 | Not planned; tables read their files |
| 9.5.5 | Positions in files | an error | 1 | Not planned |
| 9.5.6 | Flushing files | an error | 1 | Not planned |
| 9.5.7 | Errors of files | an error | 1 | Not planned |
| 9.5.8 | End of files | an error | 1 | Not planned |
| 9.5.9 | Files while a solution is sought | an error | 1 | Not planned |
| 9.6 | Time scales | an error | 1 | Only in [`.vams`](mixed-signal.md) |
| 9.7.1 | `$finish` | supported | 1 |  |
| 9.7.2 | `$stop` | supported | 1 |  |
| 9.7.3 | Messages of a severity | supported | 2 |  |
| 9.8 | Arrays of logic | an error | 1 | Not planned |
| 9.9 | Queues | an error | 1 | Not planned |
| 9.10 | Time | partly | 2 | `$abstime`, not the digital `$time`, `$stime` and `$realtime` |
| 9.11 | Conversions | partly | 2 | Without bit patterns of real numbers |
| 9.12 | Arguments of the command line | supported | 1 | There are none |
| 9.13.1 | `$random` and `$arandom` | supported | 1 |  |
| 9.13.2 | Distributions | supported | 1 |  |
| 9.13.3 | Algorithm of the distributions | supported | 1 | The numbers follow the same laws, but are others |
| 9.14 | Mathematical functions | supported | 1 |  |
| 9.15 | Temperature and simulator parameters | supported | 1 |  |
| 9.16 | `$simprobe` | supported | 1 |  |
| 9.17.1 | `$discontinuity` | supported | 1 |  |
| 9.17.2 | `$bound_step` | supported | 1 |  |
| 9.17.3 | `$limit` | supported | 1 |  |
| 9.18 | System parameters as functions | supported | 1 |  |
| 9.19 | Given parameters and connected ports | supported | 1 |  |
| 9.20 | Aliases of nodes | an error | 1 | Not planned |
| 9.21 | Tables | supported | 1 |  |
| 9.21.1 | Data of tables | supported | 1 |  |
| 9.21.2 | Control text of tables | supported | 1 |  |
| 9.21.4 | Interpolation | supported | 1 |  |
| 9.22 | Drivers of digital nets | an error | 1 | Only in [`.vams`](mixed-signal.md) |
| 10.2 | `` `default_discipline `` | supported | 1 |  |
| 10.3 | `` `default_transition `` | supported | 1 |  |
| 10.4 | Macros | supported | 1 |  |
| 10.5 | Predefined macros | supported | 1 |  |
| 10.6 | Reserved words of other editions | supported | 1 |  |
| 10.7 | Names of file and line | supported | 1 |  |
| 11, 12 | Interface for programs in C |  |  | Not a part of models |
| A, B | Grammar and reserved words |  |  | See clauses 2 to 6 |
| C | Analog subset | supported | 1 | See the rows above |
| D.1 | `disciplines.vams` | supported | 1 |  |
| D.2 | `constants.vams` | supported | 1 |  |
| D.3 | `driver_access.vams` | supported | 1 |  |
| E | Parts of circuit simulators | partly | 2 | No `mesfet`; see [netlists](../spice.md#parts-in-verilog) |
| F | Resolution of disciplines with digital nets | an error | 1 | Only in [`.vams`](mixed-signal.md) |
| G | Changes of the manual |  |  | For information |
<!-- coverage: end -->

## What is refused

Nothing is left out silently. These give an error, some of them [only when the module is built](#reading-a-program), as by a run or by `rustscape check` with `--model`:

| Construct | Code | |
|---|---|---|
| `reg`, `always`, gates, tasks, `wait`, `connectrules` and the rest of the digital part | `needs-mixed-signal` | Only in files that end in [`.vams`](mixed-signal.md) |
| `ccvs`, `cccs` and `mesfet` without a module of that name | `not-available` | The manual has no way to name the controlling element; put it into a [netlist](../spice.md#parts-in-verilog) |
| Random numbers in parameters and paramsets | `not-available` | Missing so far |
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
- `$stop` pauses the run. A caller of the library can go on; the command line ends there.
- Random numbers are the same in each run. A call without a variable for the seed has a sequence of its own.
- `$limit` has `pnjlim`, `fetlim` and functions of the program. Limits change how a solution is found, not the solution.

## Comparison with ngspice

Four devices were compared with ngspice 47 in December 2026: between sources whose voltages were swept, and in an amplifier for small signals from 1 kHz to 10 GHz (1 MHz to 1 THz for the field-effect transistors) and for a pulse. Each error must be at most 0.1 percent: of the value itself for currents, those below 1 pA counting as 1 pA, and for complex voltages, and of the range of each voltage for the pulse.

| Model | Compared with | Largest error: DC | AC | Transient |
|---|---|---|---|---|
| Diode, our own Verilog-A | The diode in ngspice | 5.7e-5 | 1.8e-8 | 6.5e-6 |
| Bipolar transistor after Gummel and Poon, our own Verilog-A | The one in ngspice | 9.1e-4 | 1.9e-6 | 1.5e-5 |
| PSP 104.0, the text of its authors | The same text in ngspice, translated by OpenVAF 23.5 | 1.2e-4 | 3.7e-15 | 3.2e-5 |
| BSIM4, a translation into Verilog-A by others | The C code of Berkeley in ngspice | 5.6e-4 | 2.0e-5 | 1.6e-4 |

This says something about these parameters and circuits, all at 27 degrees Celsius, and not about others. The Verilog-A of BSIM4 has other defaults than the C code for `tnom` and `cvchargemod`, so the comparison gives both. Its licence forbids commercial use, and Berkeley published no Verilog-A.

`just validate DIRECTORY` repeats the comparison and checks that the large models stay small. It fetches ngspice, OpenVAF and the models into a directory outside the repository.

## Details worth knowing

- A net needs a discipline to have a potential or flow. A net without one takes part in connections and gets the discipline of what it is connected to.
- Nets of different disciplines can be connected if the disciplines are compatible: they have the same units and the same kinds of quantities. The strictest tolerance of all holds for the node.
- A module without an instance is checked with its default values. A default value may be out of range as long as nobody uses it.
- `**` groups from the left like all other operators with two operands: `2 ** 3 ** 2` is 64.
- A whole number must fit into 32 bits. Write `3e9` or `3000000000.0` for a larger one.
- `&&` and `||` leave out their second operand if the first one decides, unless it contains an operator with a memory.
- A parameter may have a default such as `$simparam("minr", 1e-3)`. It takes the value that the caller gives the simulator parameter with `Project::set_simulator_value`, or else the second argument.
- A text may go on in the next line after a backslash, as published models do. The language does not allow it, so there is a warning.
- The flow of an instance is multiplied by `$mfactor` by itself. A model that also does so gets a warning.

## Limits

| Limit | |
|---|---|
| Size of a file | 256 MiB |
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
