# rustscape

**Describe a machine as connected parts. Simulate it from Rust, C, C++, Python, Lua or the command line.**

[Website](https://vanedaltro.github.io/rustscape/) with the documentation, a gallery of machines, a page that [runs models](https://vanedaltro.github.io/rustscape/run/), and a [model editor](https://vanedaltro.github.io/rustscape/editor/) with text and block diagram

[![CI](https://github.com/vanedaltro/rustscape/actions/workflows/ci.yml/badge.svg)](https://github.com/vanedaltro/rustscape/actions/workflows/ci.yml)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue.svg)](LICENSE)

rustscape is an open simulation engine for systems that cross the borders between electrical, magnetic, mechanical and thermal engineering. You connect parts as you would on a bench: a battery to a winding, a rotor to a fan. rustscape finds the equations, checks their units, and solves them.

```mermaid
flowchart LR
  subgraph write ["Describe"]
    scape["Scape text<br/>components and equations"]
    library["Library<br/>ready-made parts"]
    builders["Builders<br/>in Rust and Python"]
  end
  engine(["rustscape<br/>checks units, simplifies<br/>and solves the equations"])
  subgraph use ["Use"]
    run["Simulate<br/>switching, friction, impacts"]
    study["Study<br/>sweeps, linear models, fits"]
    deploy["Run on time<br/>fixed steps and C code"]
  end
  scape --> engine
  library --> engine
  builders --> engine
  engine --> run
  engine --> study
  engine --> deploy
```

> **Status: early.** What this page shows works and is tested. Interfaces may still change. Version 0.1.0 is being prepared: nothing is on crates.io, PyPI or LuaRocks yet, so you build it from source. The [release notes](docs/release-notes.md) name the known mistakes, and [what comes next](#what-comes-next) lists what is missing.

## One model, several kinds of physics

A DC motor on a battery drives a fan. Current makes torque, and speed makes a voltage that opposes the battery:

```mermaid
flowchart LR
  subgraph electrical ["Electrical: voltage and current"]
    battery["Battery<br/>12 V"] --- winding["Winding<br/>0.5 Ohm"] --- coil["Coil<br/>1 mH"]
  end
  machine{{"Motor<br/>0.05 V*s/rad"}}
  subgraph rotational ["Mechanical: speed and torque"]
    rotor["Rotor<br/>inertia"] --- fan["Fan<br/>drag"]
  end
  coil --- machine --- rotor
```

The model says the same in text. This is [docs/examples/motor.scape](docs/examples/motor.scape):

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;
import foundation.mechanical.rotational.*;

component motor
    % A DC motor on a battery that drives a fan
    parameters
        supply = {12, 'V'};           % Voltage of the battery
        R = {0.5, 'Ohm'};             % Resistance of the winding
        K = {0.05, 'V*s/rad'};        % Voltage by speed, and torque by current
        J = {2e-4, 'kg*m^2'};         % Inertia of the rotor and the fan
        drag = {1e-4, 'N*m*s/rad'};   % Torque of the fan by speed
    end
    components
        battery = dc_voltage(v0 = supply);
        winding = resistor(R = R);
        coil = inductor(l = {1, 'mH'});
        machine = rotational_converter(K = K);
        rotor = inertia(inertia = J);
        fan = damper(D = drag);
        ground = foundation.electrical.elements.reference;
        frame = foundation.mechanical.rotational.reference;
    end
    connections
        connect(battery.p, winding.p);
        connect(winding.n, coil.p);
        connect(coil.n, machine.p);
        connect(machine.n, battery.n, ground.V);
        connect(machine.R, rotor.I);
        connect(rotor.J, fan.R);
        connect(machine.C, fan.C, frame.W);
    end
end
```

No equation is solved for anything by hand, and `{12, 'V'}` is a voltage, not only a number. Connecting a shaft to a wire, or adding volts to amperes, is an error with the line where it happens.

### Run it

There is no release to download yet. With [Rust](https://rustup.rs), in a copy of this repository:

```sh
cargo install --locked --path crates/rustscape-cli
```

[Installing](docs/install.md) has the other parts and what they need. Then:

```console
$ rustscape run docs/examples/motor.scape --stop "0.5 s" --interval "0.1 s" --record rotor.w
time [s],rotor.w [rad/s]
0.0,0.0
0.1,218.398
0.2,234.150
0.3,235.217
0.4,235.289
0.5,235.294
```

The theory agrees: the speed settles at `supply*K / (K^2 + R*drag)`, which is 235.294 rad/s.

Add `--energy` to see where the energy went, or `--set "supply=24 V"` to change a parameter.

Or draw it: the [model editor](docs/model-editor.md) shows this model as text and as a block diagram, changes both and runs it, [in your browser](https://vanedaltro.github.io/rustscape/editor/) or on the desktop.

## Use it from your language

All examples load the same file. Run them at the root of this repository.

### Python

Sweep the voltage of the battery. Results are NumPy arrays:

```python
import rustscape
from rustscape import Design

project = rustscape.Project("docs/examples/motor.scape")
motor = project.model().compile(adjustable=["supply"])

run = motor.simulate(stop=0.5, record=["rotor.w", "coil.i"])
run.run()
print(f"{run.value('rotor.w', 'rpm'):.0f} rpm, {run.results['coil.i'].max():.1f} A at most")

for sample in motor.simulate(stop=0.5).sweep(Design.grid({"supply": [6, 12, 24]}), ["rotor.w"]):
    print(f"{sample.values['supply']:.0f} V: {sample.outputs['rotor.w']:.1f} rad/s")
```

```text
2247 rpm, 21.4 A at most
6 V: 117.6 rad/s
12 V: 235.3 rad/s
24 V: 470.6 rad/s
```

Until there is a release, build and install the package with [maturin](https://www.maturin.rs), then read the [Python guide](docs/bindings/python.md):

```sh
maturin build --release --manifest-path crates/rustscape-python/Cargo.toml --out dist
pip install --find-links dist rustscape
```

### Rust

Add `rustscape = { git = "https://github.com/vanedaltro/rustscape" }` to your dependencies. Here, `cargo run -p rustscape --example motor` runs this program:

```rust
use rustscape::session::{CompileOptions, Error, Options, Project};

fn main() -> Result<(), Error> {
    let project = Project::open("docs/examples/motor.scape")?;
    let model = project.model(None, &[("supply", "24 V")])?;
    let motor = model.compile(&CompileOptions::default())?;

    let mut run = motor.simulate(&Options::until(0.5))?;
    run.run()?;

    let speed = run.value("rotor.w", Some("rad/s"))?;
    println!("{speed:.1} rad/s");
    assert!((speed - 470.6).abs() < 0.05);
    Ok(())
}
```

### C++

`rustscape.hpp` needs C++17. Objects release themselves, and failures are exceptions:

```cpp
#include <cstdio>

#include <rustscape.hpp>

int main() {
  const auto project = rustscape::Project::open("docs/examples/motor.scape");
  const auto motor = project.model("motor", {{"supply", "24 V"}}).compile();

  rustscape::Options options;
  options.stop = 0.5;
  auto run = motor.simulate(options);
  run.run();
  std::printf("%.1f rad/s\n", run.value("rotor.w", "rad/s"));
}
```

```text
470.6 rad/s
```

### C

The C interface needs C11, and other languages can build on it. The function `must` ends the program if something fails:

```c
#include <stdio.h>
#include <stdlib.h>

#include <rustscape.h>

static void must(rustscape_status status) {
  if (status != RUSTSCAPE_STATUS_OK) {
    fprintf(stderr, "%s\n", rustscape_last_error_text());
    exit(1);
  }
}

int main(void) {
  rustscape_project *project = NULL;
  rustscape_model *model = NULL;
  rustscape_compiled *motor = NULL;
  rustscape_simulation *run = NULL;
  rustscape_options options;
  double speed = 0.0;

  must(rustscape_project_open("docs/examples/motor.scape", &project));
  must(rustscape_project_model(project, "motor", NULL, NULL, 0, &model));
  must(rustscape_model_compile(model, NULL, &motor));

  must(rustscape_options_init(&options, sizeof options));
  options.stop = 0.5;
  must(rustscape_compiled_simulate(motor, &options, &run));
  must(rustscape_simulation_run(run, NULL));
  must(rustscape_simulation_value(run, "rotor.w", "rad/s", &speed));
  printf("%.1f rad/s\n", speed);

  must(rustscape_simulation_release(run));
  must(rustscape_compiled_release(motor));
  must(rustscape_model_release(model));
  must(rustscape_project_release(project));
  return 0;
}
```

```text
235.3 rad/s
```

`just c-install DIRECTORY` builds the library with a CMake package and a `pkg-config` file for both languages. The [C guide](docs/bindings/c.md) and the [C++ guide](docs/bindings/cpp.md) have the details.

[Lua 5.4 and LuaJIT](docs/bindings/lua.md) work the same way. A shared test model gives the same results, bit for bit, in all these languages.

## What it does

| | |
|---|---|
| **Physics** | Electrical circuits, also with three phases; magnetic circuits; things that slide and turn; heat; and control signals. Each part has a [reference page](docs/library/README.md) with a runnable example |
| **Your own parts** | Write components, and whole new domains, as equations in the [Scape language](docs/language/reference.md) |
| **Events** | Switches, diodes, dry friction, hard stops and sampled controllers, found at the moment they happen |
| **Stiff systems** | Steps adapt to what happens: short after a switch, long when little changes |
| **Units** | Checked everywhere and converted for you |
| **Energy** | An account for each part of what it supplied, stored and lost, which shows errors in a model |
| **Analyses** | Operating points, linear models with poles and frequency responses, sweeps on all cores, sensitivities, and [fits to measurements](docs/command-line.md#parameters-from-measurements), also without a program |
| **Real time** | Steps with a fixed cost, and C code without dynamic memory |

## Where it fits in engineering

| Field | A question to answer |
|---|---|
| **Motor drives and robotics** | Is the motor strong enough, and does the speed controller stay stable with a real load? |
| **Power electronics** | What are the ripple, the peak currents and the losses of a rectifier or converter? |
| **Thermal design** | How hot does the chip or the winding get, and how large must the heat sink be? |
| **Mechanical design** | What happens when the brake slips, the gear reverses or the slide hits its stop? |
| **Control engineering** | Which linear model describes the plant around its operating point, and which gains suit it? |
| **Test benches** | Can a simulated machine replace the real one while the controller is tested? |
| **Test and measurement** | Which resistance and inertia explain the curves that were measured? |
| **Teaching and research** | What do the equations of this system look like, and what if one is changed? |

Check results against measurements or a second method before a decision depends on them, above all where people could be hurt.

## From a model to a controller board

The same model can run against a deadline. rustscape compares fixed steps with an accurate run, recommends the longest that is good enough, and writes C for it:

```mermaid
flowchart LR
  model["Model"] --> accurate["Accurate run<br/>variable steps"]
  model --> advise["rustscape realtime<br/>recommends a step"]
  accurate -. compared with .-> advise
  advise --> generate["rustscape generate<br/>writes C99"]
  generate --> board["Your board or program<br/>no allocation, no system calls"]
```

```sh
rustscape realtime docs/examples/motor.scape --stop "0.5 s" --accuracy 1%
rustscape generate docs/examples/motor.scape --step "50 us" --tunable drag -o build
```

[Simulation against a deadline](docs/realtime.md) explains the choices and what cannot run this way. Step times on an ESP32 are in [steps on boards](docs/realtime-boards.md).

## How it works

```mermaid
flowchart TD
  text["Text of a model"] --> read["Read it and check the units"]
  read --> flat["Expand parts and connections<br/>into one set of equations"]
  flat --> simplify["Simplify, sort, and reduce<br/>equations that limit states"]
  simplify --> solve["Solve step by step"]
  solve --> event{"Did something<br/>switch or hit?"}
  event -- "yes" --> restart["Find the moment<br/>and start again from there"]
  restart --> solve
  event -- "no" --> record["Record the step"]
  record -- "until the end" --> solve
  record --> results["Results and energy accounts"]
```

The [architecture](docs/architecture.md) has the full picture, and the [conformance suite](conformance/README.md) compares results with closed forms and published reference solutions.

## What comes next

[Verilog-A](docs/language/verilog-a.md) works now: compact models of transistors, noise, and modules mixed with Scape in one circuit. The [tutorial](docs/tutorial/verilog-a.md) shows how.

Fluids work too: liquids, gases, moist air, and fluids that boil and condense, from a hydraulic actuator to a refrigeration cycle. The [library](docs/library/README.md) lists the parts.

[Three-dimensional mechanics](docs/multibody.md) joins them: robots with motors on their joints, written as text or built in Rust, closed loops, lead screws, belts and cables, beams that bend, and wheels on the ground, also from URDF files and with shapes from STL, OBJ and glTF. A run can write one HTML file that shows the motion in a browser, and you can [watch it while it goes on](docs/live-view.md).

Models travel, too. [FMI units](docs/fmi.md) take a model to other simulation tools, and bring theirs into yours: export for FMI 3.0, import of 2.0 and 3.0. [SPICE netlists](docs/spice.md) run with their own analyses, and their subcircuits are parts for your models. [Compact models](docs/osdi.md) that a Verilog-A compiler wrote with the interface OSDI are components.

[Digital Verilog](docs/language/verilog.md) runs too, with waveforms as VCD and FST. [Editors](docs/editors.md) can show mistakes while you type, complete names and rename them; an extension for Visual Studio Code is in this repository.

[Model packages](docs/packages.md) for applications lie in `packs/`: [electrical](packs/electrical/reference/README.md) with converters, machines and networks, [driveline](packs/driveline/docs/start.md) with gears, clutches, couplings, bearings, loads such as winches and propellers, and vehicles, [mechanics](packs/mechanics/docs/start.md) with springs, dampers, linkages, cams, ropes and guides, [battery](packs/battery/docs/start.md) with cells and packs, [electronics](packs/electronics/docs/start.md) with transistors, circuits, converters, small motors and sensors up to a robot, [fluid power](packs/fluid_power/docs/start.md) with hydraulic and pneumatic valves, machines and cylinders, [piping](packs/piping/docs/start.md) with pumps, valves, pipes, tanks, heating and ventilation, [energy](packs/energy/docs/start.md) with solar cells, hydrogen, wind and a house over a day, [marine](packs/marine/docs/start.md) with generators, hydraulics and control for power from waves, as in the [tutorial from the wave to the grid](docs/tutorial/wave-energy.md), [rf](packs/rf/docs/start.md) with ports and lines for [radio circuits](docs/radio.md), [propulsion](packs/propulsion/docs/start.md) with batteries, controllers, motors, propellers and whole drives over a flight for electric aircraft, as in the [tutorial from data sheets to the flight time](docs/tutorial/quadcopter.md), and [vehicle](packs/vehicle/docs/start.md) with an electric car on a drive cycle, built from electrical, driveline and battery.

[Both parts of Verilog-AMS](docs/language/mixed-signal.md) run together, with converters between analog and digital nets, and digital Verilog can control a model in Scape.

The [roadmap](ROADMAP.md) has the order and what each release must show.

## Documentation

- **Start here:** [install](docs/install.md) it, then the [tutorial](docs/tutorial/README.md) goes from a circuit to a domain of your own
- **Look it up:** [command line](docs/command-line.md), [model editor](docs/model-editor.md), [language](docs/language/reference.md), [library](docs/library/README.md), [mechanisms and robots](docs/multibody.md), [looking at a run](docs/live-view.md), [large networks](docs/large-networks.md), [parts from CAD files](docs/cad.md), [SPICE](docs/spice.md), [FMI](docs/fmi.md), [compiled compact models](docs/osdi.md), [editors](docs/editors.md), [packages](docs/packages.md), [debugging](docs/debugging.md), [why a run did what it did](docs/why.md), [amplitudes of alternating networks](docs/phasors.md), [states that repeat](docs/periodic.md), [radio circuits](docs/radio.md) and [their design](docs/radio-design.md), [faults](docs/faults.md) and [two studies of them](docs/fault-studies.md), [tests of models](docs/model-tests.md), and [what all languages share](docs/bindings.md)
- **Before you depend on it:** [release notes](docs/release-notes.md) with the known mistakes, [stability of the interface](docs/api-stability.md), [compatibility](docs/compatibility.md) with the Simscape language and Verilog-AMS, a [comparison with Simscape](docs/compared-with-simscape.md), and [references](docs/references.md)
- **Take part:** [contributing](CONTRIBUTING.md) has the setup, checks and independence rules; `openspec/specs/` has the requirements that are met, and `openspec/changes/` the design and tasks of the steps that are not finished

## Licence

[MIT](LICENSE).

rustscape is independent of, and not endorsed by, MathWorks or Accellera. Simscape, Simulink and MATLAB are MathWorks trademarks.
