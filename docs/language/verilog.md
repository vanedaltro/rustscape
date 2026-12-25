# Digital Verilog

rustscape runs programs in digital Verilog, IEEE Std 1364-2005, with an event engine of its own. This page says what is supported and which choices rustscape makes where the standard leaves them open. It assumes that you know the language. The analog part has [its own page](verilog-a.md); programs [with both](mixed-signal.md) end in `.vams`.

```verilog
`timescale 1ns/1ps

module counter #(parameter WIDTH = 4) (input clk, reset, output reg [WIDTH-1:0] count);
    always @(posedge clk or posedge reset)
        if (reset) count <= 0;
        else count <= count + 1;
endmodule

module bench;
    reg clk = 0, reset = 1;
    wire [3:0] count;
    counter dut(clk, reset, count);

    always #5 clk = ~clk;
    initial begin
        $dumpfile("counter.vcd");
        $dumpvars;
        #12 reset = 0;
        #100 $display("%0d after %0t", count, $time);
        $finish;
    end
endmodule
```

## Running a program

```text
rustscape run bench.v
rustscape run bench.v --verilog counter.v --set WIDTH=8 -o bench.fst
rustscape check bench.v counter.v
```

A file whose name ends in `.v` is digital, with the reserved words of 2005; `` `begin_keywords `` changes them. Further files are given with `--verilog`, and `--library` names a directory for `` `include `` and for `$readmemh`. All modules that no other one uses are at the top, unless one is named after the file. `--set` changes parameters of the first of them, or of instances with their path: `--set dut.WIDTH=8`.

What the program displays goes to standard output. A run ends with `$finish` or `$stop`, when nothing is left to do, or at `--stop "20 us"`. There is no limit otherwise.

**Waveforms.** `--output` writes all nets and variables, or those that `--record` and `--without` choose, as VCD or FST: the ending of the file decides. The tasks of the program for this have no effect then. Without `--output`, `$dumpfile` and `$dumpvars` decide. They can only write files that end in `.vcd` or `.fst`, in the current directory or below it. Arrays are not part of waveforms, as usual.

In Rust, C, C++, Python and Lua, the project of a file that ends in `.v` has the operation `digital`, whose run can be advanced, asked for values, given values and set back; see [what all languages share](../bindings.md#digital-verilog). Rust can also use [the engine](#the-engine) itself.

## Choices of rustscape

The standard leaves some things open. In rustscape, each run of a program gives the same result, and these rules hold:

- Events of the same region happen in the order in which they were scheduled. If several processes wait for one event, the one that began to wait first goes on first.
- At the time zero, variables get the values of their declarations first. Then continuous assignments and gates have their turn, then all `always`, then all `initial`, each in the order of the text and the hierarchy. So an `always @*` whose inputs never change after their declaration does not run.
- A process runs until it waits. No other one runs in between.
- Without `` `timescale ``, the unit and the precision of time are 1 ns.
- Of three delays as in `#(1:2:3)`, the second one counts.
- `&&`, `||` and `? :` do not evaluate an operand that cannot matter, so a function in it is not called.
- A width in a format that begins with a zero, as in `%05d`, is filled with zeros.
- Files cannot be opened, and no code outside the program can be called.

| Limit of | |
|---|---|
| Bits of a vector | 65536 |
| All nets, variables and arrays | 2^24 words of 64 bits |
| Inputs of a primitive | 64 |
| Levels of instances | 400 |
| Values that wait in non-blocking assignments | about 256 MB |
| A delay | 2^63 - 2 ticks |
| Operations without time going on | 50 million; more are an error, `endless-loop` |

## The engine

`rustscape_digital`, or `rustscape::digital`, runs any design that is described as a `Program`; the front end makes one from Verilog.

```rust
let model = Project::open("bench.v")?.digital(None, &[])?;
let mut engine = model.engine()?;
engine.advance(100)?;
let count = engine.find("bench.dut.count").unwrap();
println!("{:?} at {}", engine.value(count), engine.time());
```

Time is a whole number of ticks. A tick is the finest precision of all modules, `10^program().tick` seconds, so that time never drifts; it is converted to seconds only outside.

| Method | Does |
|---|---|
| `next_time` | The time of the next event, if there is one |
| `advance`, `step` | Everything up to a time, or everything at the time of the next event |
| `find`, `value`, `element` | The present value of a net or variable by its path |
| `set` | A value from outside: a variable gets it, and a net gets one more driver with it |
| `prepare` | Gives variables the values of their declarations. Before that, `set` has no lasting effect on them |
| `approach` | Moves the time forward without doing what is due then, so that `set` comes first |
| `snapshot`, `restore` | Copy the complete state, with all events that wait, and go back to it |
| `record`, `take_moments` | The changes of chosen nets and variables with their times |
| `take_messages` | What the program has displayed |

A net can also carry a real number, `SignalKind::RealNet`, with a rule for several drivers.

This is also what the [coupling to analog models](mixed-signal.md#time-and-synchronisation) uses. It stands in the facade, above both engines.

## Coverage by clause

The numbers are those of IEEE Std 1364-2005. The programs in `conformance/digital` show each supported clause and each error. What is not supported gives an error with the code `unsupported`, which names the construct and its clause. Overviews and examples of the standard are left out.

<!-- coverage: begin -->
| Clause | About | Status | Cases | Notes |
|---|---|---|---|---|
| 3.2 | White space | supported | 1 |  |
| 3.3 | Comments | supported | 1 |  |
| 3.4 | Operators as tokens | supported | 1 |  |
| 3.5 | Numbers | supported | 1 |  |
| 3.5.1 | Whole numbers | supported | 1 |  |
| 3.5.2 | Real numbers | supported | 1 |  |
| 3.5.3 | From real to whole numbers | supported | 1 |  |
| 3.6 | Texts | supported | 1 |  |
| 3.7 | Names | supported | 1 |  |
| 3.7.1 | Escaped names | supported | 1 |  |
| 3.7.2 | Reserved words | supported | 2 |  |
| 3.7.3 | Names of system tasks | supported | 1 |  |
| 3.7.4 | Compiler directives | supported | 1 |  |
| 3.8 | Attributes | supported | 1 | They are read and have no effect |
| 4.1 | The four states | supported | 1 |  |
| 4.2 | Nets and variables | supported | 1 |  |
| 4.2.1 | Declarations of nets | supported | 1 |  |
| 4.2.2 | Declarations of variables | supported | 1 |  |
| 4.3 | Vectors | supported | 1 | Up to 65536 bits |
| 4.3.1 | Ranges | supported | 1 |  |
| 4.3.2 | `vectored` and `scalared` | supported | 1 | They have no effect |
| 4.4 | Strengths | supported | 1 |  |
| 4.4.1 | Strengths of charges | supported | 1 |  |
| 4.4.2 | Strengths of drivers | supported | 1 |  |
| 4.5 | Nets without a declaration | supported | 1 |  |
| 4.6 | Kinds of nets | supported | 1 |  |
| 4.6.1 | `wire` and `tri` | supported | 1 |  |
| 4.6.2 | Wired logic | supported | 1 |  |
| 4.6.3 | `trireg` | supported | 1 |  |
| 4.6.4 | `tri0` and `tri1` | supported | 1 |  |
| 4.6.5 | `uwire` | supported | 2 |  |
| 4.6.6 | Supplies | supported | 1 |  |
| 4.7 | `reg` | supported | 1 |  |
| 4.8 | `integer`, `real`, `time` and `realtime` | supported | 1 |  |
| 4.8.1 | Operators for real numbers | supported | 2 |  |
| 4.8.2 | Conversion | supported | 1 |  |
| 4.9 | Arrays | supported | 2 |  |
| 4.9.1 | Arrays of nets | supported | 1 |  |
| 4.9.2 | Arrays of variables | supported | 1 |  |
| 4.9.3 | Memories | supported | 1 |  |
| 4.10 | Parameters | supported | 1 |  |
| 4.10.1 | `parameter` | supported | 1 |  |
| 4.10.2 | `localparam` | supported | 2 |  |
| 4.10.3 | `specparam` | an error | 1 | Belongs to delays of paths |
| 4.11 | Name spaces | supported | 1 |  |
| 5.1 | Operators | supported | 1 |  |
| 5.1.1 | Real operands | supported | 1 |  |
| 5.1.2 | Precedence | supported | 1 |  |
| 5.1.3 | Whole numbers in expressions | supported | 1 |  |
| 5.1.4 | Order of evaluation | supported | 1 | `&&`, `||` and `? :` skip operands that cannot matter |
| 5.1.5 | Arithmetic | supported | 1 |  |
| 5.1.6 | Arithmetic with `reg` and `integer` | supported | 1 |  |
| 5.1.7 | Order of numbers | supported | 1 |  |
| 5.1.8 | Equality | supported | 1 |  |
| 5.1.9 | Logic | supported | 1 |  |
| 5.1.10 | Bit by bit | supported | 1 |  |
| 5.1.11 | Reduction | supported | 1 |  |
| 5.1.12 | Shifts | supported | 1 |  |
| 5.1.13 | Conditional operator | supported | 1 |  |
| 5.1.14 | Concatenation | supported | 2 |  |
| 5.2.1 | Bits and parts | supported | 1 |  |
| 5.2.2 | Elements of arrays | supported | 1 |  |
| 5.2.3 | Texts as operands | supported | 1 |  |
| 5.3 | Smallest, typical and largest delays | supported | 1 | The typical value is used |
| 5.4 | Sizes | supported | 1 |  |
| 5.4.1 | Rules for sizes | supported | 1 |  |
| 5.4.2 | A problem with sizes | supported | 1 |  |
| 5.5 | Signs | supported | 1 |  |
| 5.5.1 | Rules for types | supported | 1 |  |
| 5.5.2 | Steps of an evaluation | supported | 1 |  |
| 5.5.3 | Steps of an assignment | supported | 1 |  |
| 5.5.4 | `x` and `z` with a sign | supported | 1 |  |
| 5.6 | Truncation | supported | 1 |  |
| 6.1 | Continuous assignments | supported | 1 |  |
| 6.1.1 | With a declaration | supported | 1 |  |
| 6.1.2 | `assign` | supported | 1 |  |
| 6.1.3 | Delays | partly | 2 | Delays outside of procedures must be constant |
| 6.1.4 | Strengths | supported | 1 |  |
| 6.2 | Assignments of variables | supported | 1 |  |
| 6.2.1 | With a declaration | supported | 1 |  |
| 6.2.2 | In procedures | supported | 1 |  |
| 7.1 | Declarations of gates | supported | 1 |  |
| 7.1.1 | Their strengths | supported | 1 |  |
| 7.1.2 | Their kinds | supported | 1 |  |
| 7.1.3 | Their delays | supported | 1 |  |
| 7.1.4 | Their names | supported | 1 |  |
| 7.1.5 | Arrays of gates | supported | 1 |  |
| 7.1.6 | Their connections | supported | 1 |  |
| 7.2 | `and`, `nand`, `or`, `nor`, `xor`, `xnor` | supported | 1 |  |
| 7.3 | `buf` and `not` | supported | 1 |  |
| 7.4 | `bufif0`, `bufif1`, `notif0`, `notif1` | supported | 1 |  |
| 7.5 | MOS switches | an error | 1 | Switches need another method |
| 7.6 | Switches in both directions | an error | 2 | Switches need another method |
| 7.7 | CMOS switches | an error | 1 | Switches need another method |
| 7.8 | `pullup` and `pulldown` | supported | 1 |  |
| 7.9 | Strengths as a model | supported | 1 |  |
| 7.10 | Several drivers | supported | 1 |  |
| 7.10.1 | Certain strengths | supported | 1 |  |
| 7.10.2 | Ambiguous strengths | supported | 1 |  |
| 7.10.3 | Ambiguous and certain strengths | supported | 1 |  |
| 7.10.4 | Wired logic | supported | 1 |  |
| 7.11 | Strengths through switches | an error | 1 | There are no switches |
| 7.12 | Strengths through resistive switches | an error | 1 | There are no switches |
| 7.13 | Strengths of kinds of nets | supported | 1 |  |
| 7.13.1 | `tri0` and `tri1` | supported | 1 |  |
| 7.13.2 | `trireg` | supported | 1 |  |
| 7.13.3 | Supplies | supported | 1 |  |
| 7.14 | Delays of gates and nets | supported | 1 |  |
| 7.14.1 | Smallest, typical and largest delays | supported | 1 | The typical value is used |
| 7.14.2 | Decay of charges | supported | 1 |  |
| 8.1 | Declarations of primitives | supported | 1 |  |
| 8.1.1 | Their head | supported | 1 |  |
| 8.1.2 | Their ports | supported | 1 |  |
| 8.1.3 | Their first state | supported | 1 |  |
| 8.1.4 | Their tables | supported | 2 |  |
| 8.1.5 | `z` at inputs | supported | 1 |  |
| 8.1.6 | Signs in tables | supported | 1 |  |
| 8.2 | Primitives without a state | supported | 1 |  |
| 8.3 | Primitives with levels | supported | 1 |  |
| 8.4 | Primitives with edges | supported | 1 |  |
| 8.5 | First states | supported | 1 |  |
| 8.6 | Instances of primitives | supported | 1 |  |
| 8.7 | Levels and edges in one table | supported | 1 |  |
| 8.8 | Levels win against edges | supported | 1 |  |
| 9.1 | Procedures | supported | 1 |  |
| 9.2 | Assignments in procedures | supported | 1 |  |
| 9.2.1 | Blocking assignments | supported | 1 |  |
| 9.2.2 | Non-blocking assignments | supported | 1 |  |
| 9.3 | Procedural continuous assignments | supported | 1 |  |
| 9.3.1 | `assign` and `deassign` | supported | 1 |  |
| 9.3.2 | `force` and `release` | supported | 1 |  |
| 9.4 | `if` | supported | 1 |  |
| 9.4.1 | `else if` | supported | 1 |  |
| 9.5 | `case` | supported | 1 |  |
| 9.5.1 | `casez` and `casex` | supported | 1 |  |
| 9.5.2 | Constants after `case` | supported | 1 |  |
| 9.6 | Loops | supported | 1 |  |
| 9.7 | Control of time | supported | 1 |  |
| 9.7.1 | Delays | supported | 1 |  |
| 9.7.2 | Events | supported | 1 |  |
| 9.7.3 | Named events | partly | 2 | There are no arrays of events |
| 9.7.4 | Several events | supported | 1 |  |
| 9.7.5 | `@*` | supported | 1 |  |
| 9.7.6 | `wait` | supported | 1 |  |
| 9.7.7 | Delays within an assignment | supported | 1 |  |
| 9.8 | Blocks | supported | 1 |  |
| 9.8.1 | `begin` and `end` | supported | 1 |  |
| 9.8.2 | `fork` and `join` | supported | 1 |  |
| 9.8.3 | Names of blocks | supported | 1 |  |
| 9.8.4 | Times of blocks | supported | 1 |  |
| 9.9 | Kinds of procedures | supported | 1 |  |
| 9.9.1 | `initial` | supported | 1 |  |
| 9.9.2 | `always` | supported | 1 |  |
| 10.1 | Tasks and functions | supported | 1 |  |
| 10.2 | Tasks | supported | 1 |  |
| 10.2.1 | Their declarations | supported | 1 |  |
| 10.2.2 | Their arguments | supported | 1 |  |
| 10.2.3 | Their memory and concurrent calls | supported | 1 |  |
| 10.3 | `disable` | supported | 1 |  |
| 10.4 | Functions | supported | 1 |  |
| 10.4.1 | Their declarations | supported | 1 |  |
| 10.4.2 | Their results | supported | 1 |  |
| 10.4.3 | Their calls | supported | 1 |  |
| 10.4.4 | Their rules | supported | 2 |  |
| 10.4.5 | Constant functions | supported | 1 |  |
| 11.1 | How a model runs | supported | 1 |  |
| 11.2 | Simulation of events | supported | 1 |  |
| 11.3 | Regions of a moment | supported | 1 |  |
| 11.4 | The order of regions | supported | 1 |  |
| 11.4.1 | What is determined |  |  | The tests of the engine show it |
| 11.4.2 | What is not determined |  |  | rustscape chooses; see the rules above |
| 11.5 | Races |  |  | rustscape chooses; see the rules above |
| 11.6.1 | Continuous assignments as events | supported | 1 |  |
| 12.1 | Modules | supported | 1 |  |
| 12.1.1 | Uppermost modules | supported | 1 |  |
| 12.1.2 | Instances | supported | 1 |  |
| 12.2 | Changing parameters | supported | 1 |  |
| 12.2.1 | `defparam` | supported | 1 |  |
| 12.2.2 | Values with an instance | supported | 1 |  |
| 12.2.3 | Parameters that depend on others | supported | 1 |  |
| 12.3 | Ports | supported | 1 |  |
| 12.3.1 | Their definition | supported | 1 |  |
| 12.3.2 | Their list | supported | 1 |  |
| 12.3.3 | Their declarations | supported | 1 |  |
| 12.3.4 | Declarations in the list | supported | 1 |  |
| 12.3.5 | Connections by order | supported | 1 |  |
| 12.3.6 | Connections by name | supported | 1 |  |
| 12.3.7 | Real numbers | supported | 1 |  |
| 12.3.8 | Ports that differ from their nets | supported | 1 |  |
| 12.3.9 | Rules for connections | supported | 1 |  |
| 12.3.10 | Kinds of connected nets | supported | 1 |  |
| 12.3.11 | Signs | supported | 1 |  |
| 12.4 | `generate` | supported | 1 |  |
| 12.4.1 | Loops | supported | 1 |  |
| 12.4.2 | Conditions | supported | 1 |  |
| 12.4.3 | Blocks without a name | supported | 1 |  |
| 12.5 | Hierarchical names | supported | 1 |  |
| 12.6 | Names found upwards | supported | 1 |  |
| 12.7 | Scopes | supported | 1 |  |
| 12.8 | Elaboration | supported | 1 |  |
| 13 | Configurations | an error | 1 | A module is found by its name |
| 14 | `specify` and delays of paths | an error | 2 | Delays belong to gates, nets and assignments here |
| 15 | Timing checks | an error | 1 | They stand in `specify` |
| 16 | Annotation of delays (SDF) | an error | 1 | There are no delays of paths |
| 17.1 | Tasks that display | supported | 1 |  |
| 17.1.1 | `$display` and `$write` | supported | 1 |  |
| 17.1.1.1 | Special characters | supported | 1 |  |
| 17.1.1.2 | Formats | supported | 1 |  |
| 17.1.1.3 | Widths | supported | 1 |  |
| 17.1.1.4 | `x` and `z` | supported | 1 |  |
| 17.1.1.5 | Strengths | supported | 1 |  |
| 17.1.1.6 | Hierarchical names | supported | 1 |  |
| 17.1.1.7 | Texts | supported | 1 |  |
| 17.1.2 | `$strobe` | supported | 1 |  |
| 17.1.3 | `$monitor` | supported | 1 |  |
| 17.2 | Files | an error | 1 | A program cannot open files; see 17.2.9 for memories |
| 17.2.3 | `$swrite` and `$sformat` | partly | 2 | The format of `$sformat` must be a text in quotes |
| 17.2.9 | `$readmemb` and `$readmemh` | supported | 1 |  |
| 17.2.10 | `$sdf_annotate` | an error | 1 | See 16 |
| 17.3 | Tasks for scales of time | supported | 1 |  |
| 17.3.1 | `$printtimescale` | supported | 1 |  |
| 17.3.2 | `$timeformat` | supported | 1 |  |
| 17.4 | Tasks that end a run | supported | 1 |  |
| 17.4.1 | `$finish` | supported | 1 | The number has no effect |
| 17.4.2 | `$stop` | supported | 1 | The command line ends the run; an engine can go on |
| 17.5 | Arrays of logic | an error | 1 | Memories and loops can do the same |
| 17.6 | Queues for stochastic models | an error | 1 | Memories can do the same |
| 17.7 | Time | supported | 1 |  |
| 17.8 | Conversions | supported | 2 |  |
| 17.9 | Random numbers | supported | 1 |  |
| 17.9.1 | `$random` | supported | 1 |  |
| 17.9.2 | Distributions | supported | 1 |  |
| 17.10 | Arguments of the command | an error | 1 | Change a parameter with `--set` instead |
| 17.11 | Mathematical functions | supported | 1 |  |
| 18.1 | Tasks for waveforms | supported | 1 |  |
| 18.1.1 | `$dumpfile` | supported | 1 | The command line writes only below the current directory |
| 18.1.2 | `$dumpvars` | supported | 1 |  |
| 18.1.3 | `$dumpoff` and `$dumpon` | supported | 1 |  |
| 18.1.4 | `$dumpall` | supported | 1 |  |
| 18.1.5 | `$dumplimit` | supported | 1 | Only for VCD |
| 18.1.6 | `$dumpflush` | supported | 1 | It has no effect |
| 18.2 | The format VCD | supported | 1 | The tests of the engine read the files again |
| 18.3 | Waveforms of ports | an error | 1 | VCD and FST have the nets of ports, too |
| 18.4 | The format of waveforms of ports | an error | 1 | See 18.3 |
| 19.1 | `` `celldefine `` | supported | 1 | It has no effect |
| 19.2 | `` `default_nettype `` | supported | 2 |  |
| 19.3 | `` `define `` | supported | 1 |  |
| 19.4 | `` `ifdef `` | supported | 1 |  |
| 19.5 | `` `include `` | supported | 1 |  |
| 19.6 | `` `resetall `` | supported | 1 |  |
| 19.7 | `` `line `` | supported | 1 |  |
| 19.8 | `` `timescale `` | supported | 1 | Without it, the unit is 1 ns |
| 19.9 | `` `unconnected_drive `` | supported | 1 |  |
| 19.10 | `` `pragma `` | supported | 1 | It has no effect |
| 19.11 | `` `begin_keywords `` | supported | 1 |  |
| 20 | Functions in C (also clauses 21 to 27) | an error | 1 | A program cannot call code of the host |
<!-- coverage: end -->
