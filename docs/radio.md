# Radio circuits

At high frequencies, circuits are described by waves that enter and leave at ports. rustscape computes these S-parameters for any model with electrical ports, with noise figures, and reads and writes Touchstone files. All of this is the module `rf` of the crate `rustscape` and the method `s_parameters` of a simulation. The command line and the other languages do not have it yet.

## A matching network

A port is the component `rf.port` of the package [rf](../packs/rf/docs/start.md). It has a number and a reference impedance. Here, a coil and a capacitor match 200 ohms to 50 ohms at 100 MHz:

```rust
use rustscape::rf::{Touchstone, WriteOptions};
use rustscape::session::{CompileOptions, Options, Project, RadioOptions};

const MATCHING: &str = "
component matching
    components
        input = rf.port(port_number = 1);
        output = rf.port(port_number = 2, R = {200, 'Ohm'});
        coil = foundation.electrical.elements.inductor(l = {137.83222, 'nH'});
        capacitor = foundation.electrical.elements.capacitor(c = {13.783222, 'pF'});
    end
    connections
        connect(input.p, coil.p);
        connect(coil.n, capacitor.p, output.p);
        connect(input.n, capacitor.n, output.n, *);
    end
end";

fn analyse() -> Result<(), Box<dyn std::error::Error>> {
    let mut project = Project::from_text("matching.scape", MATCHING);
    project.add_library("packs/rf/models")?;
    let model = project.model(Some("matching"), &[])?.compile(&CompileOptions::default())?;
    let rest = model.simulate(&Options::until(1e-9))?.operating_point()?.simulation;

    let options = RadioOptions { noise: true, group_delay: true, ..RadioOptions::default() };
    let found = rest.s_parameters(&[50e6, 100e6, 200e6], &options)?;
    println!("comes back: {:?} dB", found.network.decibels(1, 1));
    println!("arrives: {:?} dB, after {:?} s", found.network.decibels(2, 1), found.group_delay(2, 1));
    println!("noise figure at 100 MHz: {} dB", found.noise()?[1].figure());

    // A file of version 1 has one reference for all ports.
    let same = found.network.renormalised(&[50.0.into(), 50.0.into()])?;
    Touchstone::new(same).save("matching.s2p", &WriteOptions::default())?;
    Ok(())
}
```

At 100 MHz, less than a millionth of the power comes back, all of it arrives, and the noise figure is 0 dB, because nothing here has losses.

The analysis is for small changes around the values that the simulation has at that moment. So the operating point of an amplifier comes first, and the S-parameters belong to it.

A component of your own is a port too if it has the parameters `port_number` and `R`, a voltage `v` and a current `i` that enters at its positive node. Ports have the numbers 1, 2 and so on, without gaps.

## Which waves

S-parameters have more than one definition once references are complex. rustscape uses the power waves of Kurokawa, with `Z` = `R` + j`X` of the port:

```text
a = (v + Z i) / (2 sqrt(Re Z))          comes in
b = (v - conj(Z) i) / (2 sqrt(Re Z))    goes out
```

`|a|^2 - |b|^2` is the power into the port, and a load of `conj(Z)` gets the most. For real references this is what all programs use. Some use other waves for complex references, and then have other numbers.

## What follows from a network

| Of `rf::Network` | Gives |
|---|---|
| `s(to, from)`, `decibels(to, from)` | One S-parameter over frequency |
| `impedances()`, `admittances()`, `chains()` | The matrices Z, Y and ABCD, and the way back with `from_impedances` and so on. A network that has no such matrix gives an error with the frequency |
| `renormalised(references)` | The same circuit for other references |
| `then(next)` | Two two-ports in a chain |
| `stability()` | K and Delta of Rollett, mu for load and source, the maximum available and the maximum stable gain |
| `group_delay(to, from)` | From the phase between neighbouring frequencies |
| `largest_gains()` | Above 1, the network gives out power |

`group_delay` of the result of `s_parameters` is better than that of a network: it solves the circuit twice close to each frequency, so the distance of your frequencies does not matter. Ask for it with `group_delay: true`.

## Noise

With `noise: true`, the result has the noise waves of all ports, and `noise()` gives the four noise parameters from port 1 to port 2: the lowest noise factor `minimum`, the reflection `best_source` that gives it, the `resistance()`, and `figure()` for a source with the reference of the port. The source has 290 K, as the definition demands. `noise_between(to, from)` does it for other ports; then all others end in their references, whose own noise is not counted.

What makes noise:

- **Passive parts of the library**: resistors, coils, capacitors with losses, coupled coils, potentiometers and lines have the thermal noise of their losses, at 290 K or the `temperature` of the options. `temperatures` sets that of single parts. A part with a parameter `noise_temperature`, such as `rf.attenuator`, has its own.
- **Parts in Verilog-A** and compiled compact models have the noise that they state, with correlated sources.
- **Files**: see below.

Any other part with losses adds none, and a warning names it. If it is passive, a temperature in `temperatures` gives it the noise of its losses. This includes the resistors of a SPICE netlist. A part that amplifies and states no noise, such as a controlled source or a transistor without noise sources, is named too: the noise figure is then lower than that of a real circuit. Only an ideal operational amplifier, whose gain has no limit, is not named. At 0 Hz, a coil without resistance makes the noise impossible to compute, as a resistor of 0 ohms does at all frequencies, and the message says so.

## Touchstone files

`Touchstone::open` reads versions 1.0, 1.1 and 2.0: S, Y, Z, H and G, in all formats and units, with matrices of any size, both orders for two ports, triangles, a reference for each port, and noise data. `save` and `text` write them. A file of version 1 has one reference, so ports that differ need version 2 or `renormalised`. H and G are read, but not written.

A mistake names its line and column. What was read with a doubt is in `warnings`. Two things to look at:

- Some programs write impedances of the ports in comments. They belong to no standard and are **not** used. A warning tells you.
- Files with mixed modes (`[Mixed-Mode Order]`) are refused.

### A file as a part

`rf.one_port` to `rf.four_port` stand for a file. `RadioFile` connects both:

```rust
use rustscape::rf::Touchstone;
use rustscape::session::{RadioFile, RadioOptions};

fn with_filter() -> Result<RadioOptions, rustscape::Diagnostic> {
    let mut options = RadioOptions::default();
    options.files.push(RadioFile::new("filter", Touchstone::open("filter.s2p")?));
    Ok(options)
}
```

The frequencies of an analysis are best those of the file. Between them, real and imaginary parts lie on straight lines, and a warning counts how often. Beyond them the analysis ends with an error, unless `beyond` is `Beyond::Hold`: then the nearest end counts, also with a warning.

A file without noise data that gives out no power has the thermal noise of its losses, at 290 K or its own `temperature`. One that amplifies and has no noise data adds none, with a warning.

### A file over time

A table over frequency has no equations over time. `Rational::new` finds some, or says why not:

```rust
use rustscape::rf::{Rational, RationalOptions, Touchstone};

fn over_time() -> Result<(), Box<dyn std::error::Error>> {
    let file = Touchstone::open("filter.s2p")?;
    let model = Rational::new(&file.network, &RationalOptions::default())?;
    std::fs::write("models/filter.scape", model.text("filter", "filter.s2p")?)?;
    Ok(())
}
```

The result is a component with the nodes `p1`, `p2` and so on and the common node `n`. It is causal, and it never gives out more energy than it got: a test of all frequencies, not only those of the file, makes sure of that. `error` and `worst` say how far it is from the data at most, and where. By default, 0.005 in every S-parameter is allowed.

It is refused

- if the file itself gives out power. The message names the worst frequency. `gain` says how much is taken for rounding or errors of measurement, by default 0.001 above 1;
- if no model with up to `poles` poles, 40 by default, is close enough. This happens with noisy measurements, and with long lines, whose delay needs many poles. Allow a larger `error`, or use `wave_line` of the library for the line.

Complex references are replaced by their real parts first. The model is the same circuit, and `error` counts for the new references.

Below the lowest frequency of a file and above the highest one, nothing is known, and the model has whatever follows from its fractions. If the operating point matters, the file should begin at 0 Hz.

A search takes milliseconds for a few poles. A device with four ports and hundreds of frequencies that needs many poles can take half a minute, also if nothing is found in the end.

## How it was checked

The tests in `crates/rustscape/tests/pack_rf` and `crates/rustscape-rf/tests` compare with formulas: attenuators, matching networks, a line between other impedances, complex references, a transistor stage from its small-signal elements, circuits with many ports, attenuators at other temperatures, the formula of Friis, an amplifier with known sources, and the noise of many passive circuits against the noise that their S-parameters demand. Random passive circuits became models, and all were passive. By hand, 159 files of the project scikit-rf were read, and 148 compared with a second reading. The simulator Ohmic 0.1.0 has the same S-, Y- and Z-parameters and the same noise parameters for a transistor stage of 14 parts from 100 MHz to 20 GHz, within 3e-14 of their size.
