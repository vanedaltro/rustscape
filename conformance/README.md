# Conformance suite

Each case compares a simulation with a reference that rustscape did not produce. The results decide what the compatibility report may claim.

```sh
cargo xtask conformance
```

The report is written to `target/conformance/` as Markdown and JSON. Features without a case stay unverified.

## Adding a case

Until the modelling language exists, a model is a `model.rs` written with the Rust API. Such a case must also be listed in `crates/rustscape-conformance/src/engine.rs`.

Create `cases/<name>/` with the model and a `case.toml`:

```toml
description = "Capacitor charging through a resistor"
features = ["equations-let-intermediates-conditionals"] # ids from features.toml
model = "model.scape"

[stimulus]
stop_time = 5.0                    # seconds, starting at zero
parameters = { V = 5.0, tau = 1.0 } # SI values
# inputs = "inputs.csv"            # optional input signals

[tolerance]
absolute = 1e-6
relative = 1e-5

[reference]
kind = "closed-form"
samples = 101                      # equally spaced times
signals = { "c.v" = "V * (1 - exp(-t/tau))" }
origin = { method = "closed-form", derivation = "First-order linear equation, solved by hand" }
```

A sample passes when `|actual - expected| <= absolute + relative * |expected|`.

Formulas may use `t`, `pi`, the parameters, `+ - * / ^`, and `sin cos tan sinh cosh tanh exp ln sqrt abs`.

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
| partial | some cases pass |
| unsupported | cases ran and none pass |
| unverified | no case has run |

Features are listed in `features.toml`.
