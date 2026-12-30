# Radio circuits

At high frequencies, circuits are described by waves that enter and leave at ports. rustscape computes these S-parameters for any model with electrical ports, with noise figures, and reads and writes Touchstone files. In Rust, all of this is the module `rf` of the crate `rustscape` and the method `s_parameters` of a simulation, and the examples here use them. The [command line](command-line.md#radio-circuits) and [the other languages](bindings.md#radio-circuits) give the same numbers, and the [model editor](model-editor.md#radio-circuits) shows them as curves and on a Smith chart.

[Designing radio circuits](radio-design.md) goes from the model to the result, on the command line and in Python: a matching network, an amplifier and a mixer.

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

## Lines

A `rf::Line` is the same everywhere along its length. It has one or more conductors above a common return, and is given by its values for each metre: inductance and capacitance, and, if you want, a resistance, a skin effect that grows with the root of the frequency, a conductance, and a dielectric whose loss grows with the frequency.

| To make one | Use |
|---|---|
| One conductor | `Line::single(impedance, permittivity)`, where the root of the effective permittivity says how much slower than light it is |
| Two equal conductors | `Line::pair(even, odd)`, with both numbers for the even and the odd mode |
| Any number up to 32 | `Line::new(inductance, capacitance)`, with matrices row by row |
| With losses | `with_resistance`, `with_skin`, `with_conductance`, `with_loss_tangent` or `with_loss` |

`network(length, frequencies, references)` gives its S-parameters, exact but for rounding. Ports 1 and 2 are the near and the far end of the first conductor, 3 and 4 those of the second.

A dielectric with losses has a capacitance that falls slowly with the frequency, because an answer would come before its cause otherwise. The one here is the model of Djordjevic and others, whose loss tangent hardly changes from 10 kHz to 1 THz.

### A line over time

`over_time` makes a model with delays, and `text` a component of it:

```rust
use rustscape::rf::{Line, LineOptions};

fn cable() -> Result<(), rustscape::Diagnostic> {
    // 0.3 m of 50 ohms on a usual board, with 1 dB by the skin effect at 5 GHz.
    let skin = 2.0 * 50.0 * (1.0 / 8.686) / 5e9_f64.sqrt() / 0.3;
    let line = Line::single(50.0, 3.0)?.with_skin(&[skin])?.with_loss_tangent(0.02, 1e9)?;
    let model = line.over_time(0.3, &LineOptions::up_to(10e9))?;
    println!("{} states, off by {} at most", model.states(), model.error);
    println!("{}", model.text("trace", "a trace on a board")?);
    Ok(())
}
```

Over time and over frequency it is the same line: every S-parameter of the model is within `error` of the exact one, by default 0.001, up to the highest frequency that you name. It is causal and gives out no energy at any frequency. Without losses it is exact, and has no states.

It is refused if up to 30 poles for each mode are not enough, as with a skin effect whose resistance at the highest frequency is as large as the impedance and more, or if the losses of several conductors differ so much that they mix the modes. Lines with one conductor, and pairs of equal ones, have no such mix.

## Lines on boards

These find a line from its dimensions in metres:

| Type | For | Formulas | Holds |
|---|---|---|---|
| `Microstrip` | A strip above a plane, its open end, and the width for an impedance | Hammerstad and Jensen; Kirschning and Jansen | Widths from 0.1 to 10 heights, or from 0.01 to 100 without dispersion; permittivities up to 18; heights up to a tenth of a wavelength |
| `CoupledMicrostrip` | Two equal strips above a plane, and the strips for two impedances | Kirschning and Jansen | Widths and gaps from 0.1 to 10 heights, permittivities up to 18, up to 20 GHz mm |
| `Stripline` | A strip in the middle between two planes | Cohn for thin strips, Wheeler for others | Widths up to 10 distances of the planes for strips with a thickness, and up to 100 for thin ones |
| `CoupledStripline` | Two equal, very thin strips there | Cohn | Exact, without losses of the metal |
| `Coplanar` | A very thin strip between two planes on the same side, with air or a plane below | Ghione and Naldi | Lines much smaller than a wavelength, without losses of the metal |

`at(frequency)` gives impedance, effective permittivity and both losses, `network` the S-parameters with dispersion, and `line(frequency)` a `Line` with the values at one frequency, for a run over time. `warnings` says where a formula is used outside of its range. Nothing fails there, so look at it.

The losses of the metal of microstrips are an estimate. For strips from one to ten heights wide and from 0.003 to 0.03 heights thick, they are within 15 % of what the rule of Wheeler gives with the impedances above; for a narrow, thick strip, 0.2 heights wide and 0.03 thick, they are a third higher. They need metal of three skin depths. Below, and at 0 Hz, the resistance is higher than they say, and a warning tells you.

There are no steps of the width, bends, gaps, vias or junctions: we found no formulas for them whose accuracy is stated for the usual range. Radiation is left out too. Simulate the field for a design that depends on them.

### A filter

Three resonators between four pairs of coupled strips let 4 % around 5 GHz pass:

```rust
use rustscape::rf::{
    Complex, CoupledMicrostrip, Matrix, Microstrip, Network, Substrate, Touchstone, WriteOptions,
};

fn filter() -> Result<(), Box<dyn std::error::Error>> {
    let board = Substrate {
        thickness: 17e-6,
        conductivity: 5.8e7,
        loss_tangent: 0.0021,
        ..Substrate::new(3.55, 0.508e-3)
    };
    let frequencies: Vec<f64> = (0..=300).map(|k| 3.5e9 + 1e7 * f64::from(k)).collect();
    let fifty = Complex::new(50.0, 0.0);

    // The low-pass filter behind it has 0.1 dB of ripple.
    let g: [f64; 5] = [1.0, 1.0316, 1.1474, 1.0316, 1.0];
    let part = 0.02 * std::f64::consts::PI;
    let mut whole: Option<Network> = None;
    for k in 0..4 {
        let size = if k == 0 || k == 3 { part.sqrt() } else { part };
        let j = size / (g[k] * g[k + 1]).sqrt();
        let (even, odd) = (50.0 * (1.0 + j + j * j), 50.0 * (1.0 - j + j * j));
        let strips = CoupledMicrostrip::with_impedances(board.clone(), (even, odd), 5e9)?;
        for warning in strips.warnings(3.5e9, 6.5e9) {
            println!("{warning}");
        }
        // A quarter of a wave at the mean speed of both modes. The strips themselves are
        // shorter, because their open ends seem longer than they are.
        let (even, odd) = strips.at(5e9);
        let length = 0.125 * (even.wavelength(5e9) + odd.wavelength(5e9));
        let open = Microstrip::new(board.clone(), strips.width)?.open_end();
        println!(
            "{:.3} mm wide, {:.3} mm apart, {:.3} mm long",
            1e3 * strips.width, 1e3 * strips.gap, 1e3 * (length - open)
        );

        // The way leads from the near end of one strip to the far end of the other. No
        // current leaves the open ends, so their rows and columns drop out.
        let pair = strips.network(length, &frequencies, [fifty; 4])?;
        let mut list = Vec::new();
        for z in pair.impedances()? {
            let two = vec![z[(0, 0)], z[(0, 3)], z[(3, 0)], z[(3, 3)]];
            list.push(Matrix::from_rows(2, 2, two).ok_or("not two by two")?);
        }
        let next = Network::from_impedances(frequencies.clone(), vec![fifty; 2], list)?;
        whole = Some(match whole {
            Some(before) => before.then(&next)?,
            None => next,
        });
    }
    if let Some(network) = whole {
        println!("{:?}", network.decibels(2, 1));
        Touchstone::new(network).save("filter.s2p", &WriteOptions::default())?;
    }
    Ok(())
}
```

It loses 2.0 dB at 5 GHz, 39 dB at 4.5 GHz and 37 dB at 5.5 GHz. Its middle is about half a percent too low, because both modes have different speeds, and the design knows only their mean. A test runs the same filter, compares it with an analysis of four parts for files, and reads its file again.

## Touchstone files

`Touchstone::open` reads versions 1.0, 1.1 and 2.0: S, Y, Z, H and G, in all formats and units, with matrices of any size, both orders for two ports, triangles, a reference for each port, and noise data. `save` and `text` write all of these too, with `WriteOptions`. A file of version 1 has one reference, so ports that differ need version 2 or `renormalised`.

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
- if no model with up to `poles` poles, 40 by default, is close enough. This happens with noisy measurements, and with long lines, whose delay needs many poles. Allow a larger `error`, or use a [line](#lines) instead of its file.

Complex references are replaced by their real parts first. The model is the same circuit, and `error` counts for the new references.

Below the lowest frequency of a file and above the highest one, nothing is known, and the model has whatever follows from its fractions. If the operating point matters, the file should begin at 0 Hz.

A search takes milliseconds for a few poles. A device with four ports and hundreds of frequencies that needs many poles can take half a minute, also if nothing is found in the end.

## How it was checked

The tests in `crates/rustscape/tests/pack_rf` and `crates/rustscape-rf/tests` compare with formulas: attenuators, matching networks, lines between other impedances, complex references, a transistor stage from its small-signal elements, circuits with many ports, attenuators at other temperatures, the formula of Friis, an amplifier with known sources, and the noise of many passive circuits against the noise that their S-parameters demand. Random passive circuits became models, and all were passive. By hand, 159 files of the project scikit-rf were read, and 148 compared with a second reading. The simulator Ohmic 0.1.0 has the same S-, Y- and Z-parameters and the same noise parameters for a transistor stage of 14 parts from 100 MHz to 20 GHz, within 3e-14 of their size.

Lines are compared with the lattice diagram of their echoes, with the closed forms of a matched pair and of three conductors in one medium, and with exact waves on a fine grid for a pair whose modes have two speeds. Lines with every loss, over time, are compared with an integral of their exact S-parameters over frequency: with a pulse of 1 V, 0.17 ns long at half its height, they differ by less than 0.001 V on 2 ns of a board.

The formulas for boards come from open documents that repeat them, because the original papers were not at hand; [the references](references.md#radio-circuits) name both. To find mistakes in copying, impedances and speeds without dispersion were compared with a solution of the field that we wrote for this, for 20 single strips and 80 pairs. Single strips agree within 0.14 %, pairs within 0.8 %, except for the odd mode of strips ten heights wide with a gap of a tenth, where 1.6 % are missing. Dispersion of single strips agrees with scikit-rf. For the dispersion of pairs, there was nothing to compare with but its limit for wide gaps, which it meets within 3 %.
