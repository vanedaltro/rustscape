# Verilog-A

`rustscape-vams` reads models in Verilog-A, the analog part of Verilog-AMS. This page describes what it accepts and where it differs. It assumes that you know the language; the [manual](../references.md#verilog-ams) of 2023 is the reference.

> The front end checks programs and builds designs. Simulating them needs the next step of the change `add-verilog-a`, which turns a design into equations.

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
| `config`, values such as `1:2:3`, arrays of buses, arrays of instances with two ranges, `$realtobits`, `$bitstoreal` | `unsupported` | Not planned |

An operator with a memory, such as `ddt`, must run at every point of a simulation. It may only stand under a condition of parameters, `analysis(...)` and other things that stay the same during a simulation. An indirect contribution and an event need a condition that stays the same in all parts of an analysis as well, so `analysis("ic")`, `analysis("nodeset")` and `analysis("static")` are not possible there.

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

All messages are explained in the [list of messages](diagnostics.md#verilog-a).
