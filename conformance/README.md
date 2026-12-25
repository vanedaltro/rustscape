# Conformance suite

Each case compares a simulation with a reference that rustscape did not produce. The results decide what the compatibility report may claim.

```sh
cargo xtask conformance
```

The report is written to `target/conformance/` as Markdown and JSON, with a status and the number of cases for each feature. The command fails if any case fails.

## Adding a case

Create `cases/<name>/` with the files of the model and a `case.toml`:

```toml
description = "Capacitor charging through a resistor"
features = ["equations-let-intermediates-conditionals"] # ids from features.toml
component = "bench.charger"        # defined in bench/charger.ssc or .scape

[stimulus]
stop_time = 5.0                    # seconds, starting at zero
overrides = { stages = "3", C = "2 uF" } # the model is built with these
parameters = { V = 5.0, tau = 1.0 } # SI values, set in the finished model

[tolerance]
absolute = 1e-6
relative = 1e-5

[reference]
kind = "closed-form"
samples = 101                      # equally spaced times
signals = { "c.v" = "V * (1 - exp(-t/tau))" }
origin = { method = "closed-form", derivation = "First-order linear equation, solved by hand" }
```

A sample passes when `|actual - expected| <= absolute + relative * |expected|`. All values are in SI units.

Formulas may use `t`, `pi`, the `parameters`, `+ - * / ^`, `min(a, b)`, `max(a, b)`, and `sin cos tan atan sinh cosh tanh exp ln sqrt abs floor step`. `step(x)` is 0 for negative `x` and 1 otherwise.

The directory of the case is the root of the model, so directories in it are namespaces. A case defines all domains and components that it needs, except those of the built-in library. A model can also be written with the Rust API: such a case has `model = "model.rs"` in place of `component`, and must be listed in `crates/rustscape-conformance/src/engine.rs`.

Rules for a case:

- Derive the reference by hand and say how. Never copy a value from the output of rustscape.
- Choose sample times that do not fall on a jump, which the simulation can place a little earlier or later.
- If the accuracy of the solver is not enough, set it in `[solver]`; do not widen the tolerance.
- Write every model, value and sentence yourself. See the independence rules in `CONTRIBUTING.md`.

Settings of the solver, all optional:

```toml
[solver]
relative_tolerance = 1e-8
absolute_tolerance = 1e-11
max_step = 0.01
micro_step_limit = 40      # rounds of events at one moment
conserve_impulses = true
steady_start = true        # start from rest
```

## Messages

A case fails if the compiler or the run gives a message that it does not list, or one more often than it is listed. Each entry needs a code or a text:

```toml
[[messages]]
severity = "warning"       # or "note", "error"
code = "no-effect"         # messages of a run have none
place = "parts/pump.ssc:7" # file and line
contains = ["pump"]
```

If the right result is an error, the reference says so. Without `time`, the model must not build, and the case needs neither `[stimulus]` nor `[tolerance]`:

```toml
[reference]
kind = "error"
origin = { method = "documented", rule = "docs/language/reference.md: a definition has the name of its file" }
```

With `time`, the run must stop there within the tolerance. This is the last time with results. For errors other than failed assertions it can be up to one step early, so limit the step.

A model may need a file that must not be in this repository, such as a protected one. `stand_ins = ["pump.sscp"]` acts as if there were such a file, without content.

## Verilog-A

`verilog` lists the files of a program; `component` is then a module, the run starts from rest, and everything the program displays is a message, which the case must list as a `note`.

```toml
component = "top"
verilog = ["top.va"]
clauses = ["4.5.3"]        # of the Verilog-AMS manual, from verilog-a.toml
```

With `both_languages = true`, the modules belong to a project with the `.scape` files of the case and the library, and `disciplines = { water = "pumps.fluid" }` names domains.

`verilog-a.toml` says how much of each clause is supported. A clause that is supported needs a case that works, one that is refused a case with its error, and one that is partly supported both. A test checks this and the table in `docs/language/verilog-a.md`, which `just coverage` writes.

Small-signal analyses compare values at frequencies instead of times. The samples have equal ratios, formulas use `f`, and signals are `abs(x)` and `arg(x)`, or `density(x)` for noise:

```toml
[stimulus]
stop_time = 1.0                 # not used, but needed
spectrum = { analysis = "ac", from = 1.0, to = 1e6 } # or "noise"
```

## Rules of our own

Where the public guides leave the behaviour open, a case can only show what we do. It then says so:

```toml
own_rule = "What the guides leave open, and what we do"
```

Such a case is no evidence of compatibility. A feature with no other cases stays unverified, and the report shows the rule.

## Sampled references

When there is no formula, store the values as CSV with a `time` column followed by signals:

```toml
[reference]
kind = "csv"
file = "reference.csv"

[reference.origin]
method = "software"
settings = "Relative tolerance 1e-10; script in generate.py"
tools = [
    { name = "ngspice", version = "44.2" },
    { name = "OpenModelica", version = "1.25.0" },
]
```

- Software references need two independent tools that agree, with exact versions.
- Output from MATLAB, Simulink or Simscape is not accepted.
- A manufactured solution uses `method = "manufactured"` with a `derivation`.
- Repeat a time to record a jump: first the value before it, then the value after.
- Simulation results are interpolated linearly, so record them densely enough for the tolerance.

## Feature status

| Status | Meaning |
|---|---|
| supported | every case passes |
| partial | some cases pass, or `features.toml` says what is `missing` |
| unsupported | cases ran and none pass that count as evidence, or the feature is refused on purpose |
| unverified | no case has run, or the cases only show rules of our own |

Features are listed in `features.toml`. With `refused = true`, a feature is not planned, and its passing cases prove that an error says so.

## Digital Verilog

Each program in `digital/` is a case for the event engine. Its comments say what the standard gives for it:

```verilog
// clauses: 9.2.2, 11.3
module t; reg a = 0; initial begin a <= #5 1; #6 $display("%b", a); end endmodule
//= 1
//@ t.a 0=0 5=1
```

| Comment | Says |
|---|---|
| `// clauses:` | The clauses of IEEE Std 1364-2005 that the program shows |
| `// own rule:` | The standard leaves the result open, and this is what rustscape does |
| `//=` | A line that the program displays |
| `//@ path time=value` | All values of a net or variable, with their times in ticks |
| `//@ dump` | Only what the program itself records counts for these values |
| `//! code line` | The error that the program gives; for `unsupported`, it must name one of the clauses |

Work the expected values out by hand from the rules. `verilog.toml` lists the clauses, and `just coverage` writes the table in `docs/language/verilog.md`.

## Mixed signals

Each program in `mixed/` is a case for both engines together. The clauses are those of the Verilog-AMS manual, which `verilog-ams.toml` lists. The table is in `docs/language/mixed-signal.md`. Besides `// clauses:`, `// own rule:`, `//=` and `//! code line` as above, comments can say:

| Comment | Says |
|---|---|
| `//~ variable time value tolerance` | A value of an analog variable, such as `//~ x.V 1e-7 2.5 1e-6` |
| `//# net module nets` | A converter: the upper net, the `connectmodule` and the lower nets. If there is one such line, all converters need one |
| `//? text` | A part of the message with which the run fails |
| `// stop: seconds` | The end of the run, instead of 1 us |
| `// detailed` | Disciplines are resolved in the detailed way |
