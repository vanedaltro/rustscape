# rustscape

An open simulation engine for systems that cross the borders between electrical, magnetic, mechanical, thermal and fluid engineering. Describe parts and how they are connected; rustscape finds the equations, checks their units and solves them.

```rust
use rustscape::session::{CompileOptions, Options, Project};

let text = "
component charger
    parameters
        R = {2, 'kOhm'};
        supply = {9, 'V'};
    end
    components
        battery = foundation.electrical.sources.dc_voltage(v0 = supply);
        series = foundation.electrical.elements.resistor(R = R);
        store = foundation.electrical.elements.capacitor(c = {1, 'uF'});
        ground = foundation.electrical.elements.reference;
    end
    connections
        connect(battery.p, series.p);
        connect(series.n, store.p);
        connect(store.n, battery.n, ground.V);
    end
end";

let project = Project::from_text("charger.scape", text);
let model = project.model(None, &[("supply", "5 V")])?;
let compiled = model.compile(&CompileOptions::default())?;

let mut run = compiled.simulate(&Options::until(2e-3))?;
run.run()?;

// After one time constant, 2 kOhm times 1 uF.
let voltage = run.value("store.vc", Some("V"))?;
assert!((voltage - 5.0 * (1.0 - (-1.0_f64).exp())).abs() < 1e-3);
# Ok::<(), rustscape::session::Error>(())
```

The module `session` is all that most programs need. The library of parts is inside the crate, so there is nothing else to install.

| Feature | Does |
|---|---|
| `arrow` (default) | Reads and writes results as Parquet and Arrow files |
| `jit` | Translates models into machine code at run time |
| `periodic` | Finds [states that repeat](https://github.com/vanedaltro/rustscape/blob/main/docs/periodic.md) by harmonic balance, with the solver of Ohmic |

The [documentation](https://vanedaltro.github.io/rustscape/) has a tutorial, the language, the library and a gallery. The [release notes](https://github.com/vanedaltro/rustscape/blob/main/docs/release-notes.md) say what is known not to work, and the [rules for changes](https://github.com/vanedaltro/rustscape/blob/main/docs/api-stability.md) what a later release may change. It needs Rust 1.98 or later.

Each version has its [release notes](https://github.com/vanedaltro/rustscape/blob/main/docs/release-notes.md).

rustscape is independent of, and not endorsed by, MathWorks or Accellera. Simscape, Simulink and MATLAB are MathWorks trademarks.
