# Mixed signals

rustscape runs programs in Verilog-AMS that have a digital and an analog part, and joins models in Scape with digital Verilog. Both engines run together and exchange events at exact times. This page says how to use them, which rules hold where the manual leaves things open, and what is supported. The parts themselves have their own pages: [Verilog-A](verilog-a.md) and [digital Verilog](verilog.md). The [manual](../references.md#verilog-ams) of 2023 is the reference.

```verilog
`include "connect.vams"
`timescale 1ns/1ps

// Two values between which the capacitor goes up and down.
module relaxation(output q);
    logic q;
    reg q;
    electrical c;
    initial begin q = 0; #10 q = 1; end
    always @(cross(V(c) - 3, +1)) q = 0;
    always @(cross(V(c) - 2, -1)) q = 1;
    analog I(c) <+ 1n * ddt(V(c)) - (5 * q - V(c)) / 1k;
endmodule

module top;
    electrical out;
    relaxation u(out);
    analog I(out) <+ V(out) / 1k;
endmodule
```

## Running a program

```text
rustscape run top.vams --stop 20us --converters --waves top.vcd -o top.csv
rustscape check top.vams
```

A file whose name ends in `.vams` can have both parts. Further files come with `` `include `` or `--verilog`, and `--set` changes parameters as in the other two languages. Names that only one part reserves are free in the others: a `.va` file stays analog, and a `.v` file digital.

| Option | Does |
|---|---|
| `--output`, `--record`, ... | The table has the analog variables |
| `--waves FILE` | Writes the digital nets and variables to a file that ends in `.vcd` or `.fst` |
| `--converters` | Lists the converters that were inserted |
| `--connect-rules NAME` | Chooses among several `connectrules` |
| `--discipline-resolution basic\|detailed` | Where converters stand, see [disciplines](#disciplines) |

What the program displays goes to standard error, since the table goes to standard output. Without `--waves`, `$dumpfile` and `$dumpvars` decide about the waveforms, as in [digital Verilog](verilog.md): they write a `.vcd` or `.fst` file in the current directory or below it. With `--waves` they have no effect. A run ends at `--stop` or with `$finish`.

In Rust, `Project::mixed` of the module `session` builds such a program, and `MixedModel::simulate` runs it. C, C++, Python and Lua have [the same operations](../bindings.md#digital-and-analog-parts).

## Nets and converters

**Real nets.** A `wreal` carries one real number without any equation. It is zero without a driver, and it may have one driver. A `wire` or `tri` that a port connects with it becomes such a net. For several drivers, rustscape has an attribute of its own: `(* resolution = "sum" *) wreal i;`, or `"average"`, `"min"` and `"max"`.

**Converters.** Where a port connects an analog net with a digital one, a `connectmodule` has to stand between them. The `connectrules` of the program say which. `` `include "connect.vams" `` brings rules for `electrical` with logic of 5 V and with real nets; for other levels, use its modules with your own values:

```verilog
`include "connect_modules.vams"
connectrules logic_3v3;
    connect logic_to_electrical #(.high(3.3), .rout(50));
    connect electrical_to_logic #(.up(1.8), .down(1.5));
endconnectrules
```

| Module | Does |
|---|---|
| `logic_to_electrical` | Levels `high`, `low` and `unknown` behind `rout`; only `roff` for `z`; edges take `rise` and `fall` |
| `electrical_to_logic` | One above `up`, zero below `down`, the last value in between; loads the net with `rin` |
| `electrical_and_logic` | Both, for an `inout` port |
| `wreal_to_electrical` | A voltage behind `rout` |
| `electrical_to_wreal` | The potential every `period` |

If no rule fits, the program is not built, and the error `no-connect-rule` names both nets and their disciplines. If two fit, it is `ambiguous-rule`. `--converters` or `MixedModel::converters` lists what was inserted, with the nets, the rule and all parameters:

```text
logic_to_electrical (logic -> electrical) between `top.out` and `top.u.q`
    instance: top.out__logic_to_electrical__logic
    rule: connect logic_to_electrical (connect.vams:14)
    parameters: high = 5.0, low = 0.0, unknown = 2.5, rout = 100.0, ...
```

The names are those of the manual, so `defparam top.out__logic_to_electrical__logic.rout = 50;` changes one of them. Ports of a net share a converter unless the rule says `split`. Terminals of gates count as ports.

### Disciplines

A net without a discipline takes one from what it is connected with. In the basic way, a net takes the discipline of the ports below it, and is analog if any of these is; converters then stand as high in the hierarchy as possible. In the detailed way, analog disciplines reach all undeclared nets that are connected with an analog one, and converters stand as low as possible. A declaration always wins, also one from outside such as `electrical top.u.m;`. A rule with `resolveto` decides between digital disciplines.

## What each part sees of the other

| In an analog block | |
|---|---|
| A digital net or variable | Its value as `integer` or `real`; up to 32 bits at once. The index of an array must be constant |
| `===`, `!==`, `case`, `casex`, `casez` | Also see `x` and `z` |
| An unknown bit elsewhere | Ends the run; the message names the net and the time |
| `@(posedge q)`, `@(count)`, `@(named_event)` | React to digital events, also together with `cross` and `timer` |

| In digital code | |
|---|---|
| `V(a)`, `I(b)`, an analog variable | The value at the time of the digital event, in a statement of a procedure; `wait`, `assign` and `force` cannot follow it |
| `@(cross(...))`, `@(above(...))`, `@(timer(...))` | Wait for analog events |
| An analog variable that only events assign | Can also stand in `assign`, and `@(name)` waits for each assignment |

Only one part can assign to a variable. Digital code cannot drive an analog net with `assign`; use a port, so that a converter stands between.

## Time and synchronisation

- The analog part leads. If a digital event within its step changes something that an analog block reads, the step is taken back and made again up to this event. If digital code reads analog values, each digital event ends a step.
- In a program in Verilog-AMS, digital time is counted in femtoseconds, or finer if a `` `timescale `` asks for it, so a run lasts at most about five hours. A design in a `.v` file that is linked to another model keeps the precision of its own `` `timescale ``. An analog event or an edge of a pin comes to the digital part at the first of these ticks that is not before it; choose a fine precision if this matters. The analog part sees what follows without delay at its own time.
- How exactly a crossing is found depends on the tolerances of `cross` and `above`, as in `cross(V(a) - 1, +1, 1p)`.
- At the start, both parts are solved in turn until neither changes the other. If this never ends, or the parts keep changing each other at one time, the error is `endless-loop`.
- Each digital change that an analog block reads interrupts the integration, which then goes on with small steps. A clock that only digital code uses costs nothing of this kind.

## Scape and digital Verilog

A compiled model in Scape, or any other analog model, runs together with a design in digital Verilog. Links say what drives what:

```text
rustscape run motor.scape --digital control.v --link u=control.pwm,0,12 --link control.mark=speed,99,101
```

| `--link` | In Rust | Does |
|---|---|---|
| `u=control.pwm,0,12` | `Link::new(End::net("control.pwm"), End::levels("u", 0.0, 12.0))` | An input of the model has one of two values |
| `control.mark=speed,99,101` | `Link::new(End::hysteresis("speed", 101.0, 99.0), End::net("control.mark"))` | A net is one above the second value and zero below the first |
| `u=control.duty` | `Link::new(End::net("control.duty"), End::number("u"))` | An input has the number of a net or variable |
| `control.level=speed` | `Link::new(End::number("speed"), End::net("control.level"))` | A `real` or `wreal` follows a variable of the model |

All values are in SI units. `Model::coupled` takes the links in Rust, and `MixedOptions::links` adds them to a program in Verilog-AMS. [Other languages](../bindings.md#digital-and-analog-parts) have both too.

### Pins of another program

`End::pin` names a pin whose edges the calling program gives or reads, for example an emulator of a microcontroller. All times are whole picoseconds, so nothing is lost between the programs:

```rust
let links = [
    Link::new(End::pin("gate"), End::levels("u", 0.0, 3.3)),
    Link::new(End::threshold("v", 1.5), End::pin("ready")),
];
let model = project.model(Some("board"), &[])?.coupled(None, &links, &CompileOptions::default())?;
let mut run = model.simulate(&Options::until(1.0))?;
// Pin 0 rises after 1.5 us; what happens up to 1 ms?
let edges = run.exchange(&[Edge { time: 1_500_000, pin: 0, level: true }], 1_000_000_000)?;
for edge in edges {
    println!("{} is {} from {} ps on", model.pins()[edge.pin], edge.level, edge.time);
}
```

`exchange` takes edges with their times and returns the crossings up to the given time. The solver finds each to a picosecond on its own curve; how close this curve is to the exact one depends on `rtol` and `atol`. If the program pauses or finishes, `time()` shows that the run is not there yet. A caller that learns too late of an edge takes a `snapshot` before and goes back with `restore`.

## What is refused

| Construct | Code |
|---|---|
| `absdelta`, `driver_update` and the functions for drivers of clause 9.22 | `unsupported` |
| An instance of a `connectmodule` that the program places itself; instances within a `connectmodule`; values from a rule or `defparam` for a converter with parameters that are texts or arrays | `unsupported` |
| A digital array with a varying index in an analog block | `not-constant` |
| `assign` to an analog net | `type-mismatch` |
| Switches such as `nmos` and `tran`, `specify`, SystemVerilog, programs in C | as in [digital Verilog](verilog.md) |

## Coverage by clause

The numbers are those of the manual, for what a program with both parts adds to the [analog](verilog-a.md#coverage-by-clause) and the [digital](verilog.md#coverage-by-clause) part. The programs in `conformance/mixed` show each supported clause and each error.

<!-- coverage: begin -->
| Clause | About | Status | Cases | Notes |
|---|---|---|---|---|
| 3.7 | Nets with real values | supported | 3 |  |
| 4.2.6 | Equality with unknown bits | supported | 1 |  |
| 4.2.10 | Reduction | supported | 2 |  |
| 5.10.5 | Digital events in analog blocks | supported | 1 |  |
| 6.5.3 | Ports with real values | supported | 1 |  |
| 6.9.3 | Elaboration of connect modules | supported | 1 |  |
| 7.2.2 | Contexts | supported | 1 |  |
| 7.2.4 | Disciplines of digital nets | supported | 1 |  |
| 7.3.1 | Digital values in analog blocks | partly | 2 | The index of an array must be constant |
| 7.3.2 | Unknown bits in analog blocks | supported | 3 |  |
| 7.3.3 | Analog values in digital code | supported | 1 |  |
| 7.3.4 | Digital events in analog blocks | supported | 1 |  |
| 7.3.5 | Analog events in digital code | partly | 3 | Without `absdelta` and `driver_update` |
| 7.3.6 | Concurrency | supported | 1 |  |
| 7.3.6.1 | Analog events start digital code | supported | 2 |  |
| 7.3.6.2 | Digital events start analog statements | supported | 1 |  |
| 7.3.6.3 | Time of an analog value | supported | 1 |  |
| 7.3.6.4 | Analog variables in continuous assignments | supported | 1 |  |
| 7.3.6.5 | Time of a digital value | supported | 1 |  |
| 7.3.7 | Calls of functions of the other part | supported | 2 |  |
| 7.4.1 | Compatible disciplines | supported | 1 |  |
| 7.4.2 | Several digital disciplines on a net | supported | 2 |  |
| 7.4.3 | Several analog disciplines on a net | supported | 2 |  |
| 7.4.4 | Nets with both | supported | 1 |  |
| 7.4.4.1 | Basic resolution | supported | 1 |  |
| 7.4.4.2 | Detailed resolution | supported | 1 |  |
| 7.4.4.3 | Declarations against both | supported | 1 |  |
| 7.4.5 | Disciplines of analog nets | supported | 2 |  |
| 7.5 | Connect modules | partly | 3 | Only inserted by rules, and without instances in them |
| 7.6 | Description of connect modules | partly | 2 | Without new values if a parameter is a text or an array |
| 7.7.1 | Rules for insertion | supported | 1 |  |
| 7.7.2 | Rules for disciplines | supported | 1 |  |
| 7.7.3 | Parameters in rules | partly | 2 | As in 7.6 |
| 7.7.4 | `merged` and `split` | supported | 1 |  |
| 7.8 | Automatic insertion | supported | 1 |  |
| 7.8.1 | Choice of a connect module | supported | 2 |  |
| 7.8.2 | Parts of a signal | supported | 1 |  |
| 7.8.3 | Mode of a rule | supported | 1 |  |
| 7.8.4 | Which ports share a converter | supported | 1 |  |
| 7.8.5 | Names of converters | supported | 1 |  |
| 7.8.5.1 | Names of the ports of gates | supported | 1 |  |
| 7.9 | Drivers and receivers apart | supported | 1 |  |
| 8.4.1 | Start values | supported | 1 |  |
| 8.4.2 | Operating point | supported | 1 |  |
| 8.4.3 | Transient analysis | supported | 1 |  |
| 8.4.4 | Synchronisation | supported | 1 |  |
| 8.4.5 | Exchange of values and events | supported | 1 |  |
| 8.4.6 | Events of `absdelta` | an error | 1 | Not planned |
| 8.4.7 | Assumptions about both engines |  |  | For information |
| 8.5 | Order of digital events | supported | 1 |  |
| 8.5.1 | Regions of a time | supported | 1 |  |
| 8.5.3 | Order of assignments | supported | 1 |  |
| 9.4.7 | `%r` in digital code | supported | 1 |  |
| 9.6 | Time scales | supported | 1 |  |
| 9.8 | Arrays of logic | an error | 1 | Not planned |
| 9.9 | Queues | an error | 1 | Not planned |
| 9.10 | Time | supported | 1 |  |
| 9.22 | Drivers in connect modules | an error | 2 | Not planned |
| F.2.1 | Basic resolution as an algorithm | supported | 1 |  |
| F.2.2 | Detailed resolution as an algorithm | supported | 1 |  |
<!-- coverage: end -->
