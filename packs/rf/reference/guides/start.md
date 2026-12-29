# Radio circuits

This package has the ports of radio circuits, a matched attenuator, and parts that stand for Touchstone files. Coils, capacitors, resistors and lines are those of the library.

```toml
[dependencies]
rf = { version = "0.1", path = "../rf" }
```

## Ports

```sh
rustscape run packs/rf/examples/attenuator_between_ports.scape --stop "1 ms"
```

A [`port`](../rf.md#port) is a source with a resistance over time, so a model with ports runs like any other. In the analysis of S-parameters, it is the place where waves enter and leave. That analysis is a part of the Rust interface; the guide on radio circuits (`docs/radio.md`) shows it, with noise figures, stability and files.

| Example | Shows |
|---|---|
| `attenuator_between_ports` | A wave behind an attenuator of 10 dB |
| `matching_network` | A coil and a capacitor that match 200 ohms to 50 ohms at 100 MHz |

## The parts

| Part | Does |
|---|---|
| [`port`](../rf.md#port) | Place number `port_number` where waves enter and leave, with the reference impedance `R` + j`X` |
| [`attenuator`](../rf.md#attenuator) | Loses the same share of each wave at all frequencies, with the thermal noise that belongs to it |
| [`one_port`](../rf.md#one_port), [`two_port`](../rf.md#two_port), [`three_port`](../rf.md#three_port), [`four_port`](../rf.md#four_port) | Stand for a Touchstone file in the analysis of S-parameters |

The parts for files do not run over time, and say so. The guide shows how to make a component from a file that does.

For lines, use `foundation.electrical.couplers.wave_line`.

## Tests

The tests are in `crates/rustscape/tests/pack_rf`.
