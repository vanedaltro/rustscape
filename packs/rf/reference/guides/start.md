# Radio circuits

This package has the ports of radio circuits, lines, a matched attenuator, and parts that stand for Touchstone files. Coils, capacitors and resistors are those of the library.

```toml
[dependencies]
rf = { version = "0.1", path = "../rf" }
```

## Ports

```sh
rustscape run packs/rf/examples/attenuator_between_ports.scape --stop "1 ms"
```

A [`port`](../rf.md#port) is a source with a resistance over time, so a model with ports runs like any other. In the analysis of S-parameters, it is the place where waves enter and leave. That analysis is `rustscape radio` on the command line and `s_parameters` in programs. The guide on radio circuits (`docs/radio.md`) describes it, with noise figures, stability and files, and `docs/radio-design.md` designs an amplifier with it.

| Example | Shows |
|---|---|
| `attenuator_between_ports` | A wave behind an attenuator of 10 dB |
| `crosstalk_of_two_lines` | What a step on one conductor does to its neighbour |
| `echoes_on_a_line` | A step that travels to and fro on a line that does not match |
| `matching_network` | A coil and a capacitor that match 200 ohms to 50 ohms at 100 MHz |
| `mixer_with_a_diode` | The difference of two frequencies at a diode, for the spectrum of a state that repeats |
| `quarter_wave_strip` | A strip on a board that matches 100 ohms to 50 ohms at 5 GHz |

## The parts

| Part | Does |
|---|---|
| [`port`](../rf.md#port) | Place number `port_number` where waves enter and leave, with the reference impedance `R` + j`X` |
| [`attenuator`](../rf.md#attenuator) | Loses the same share of each wave at all frequencies, with the thermal noise that belongs to it |
| [`line`](../rf.md#line) | Lets waves travel with an impedance `Z`, a delay `travel` and a loss that is the same at all frequencies |
| [`coupled_lines`](../rf.md#coupled_lines) | Two equal conductors, from impedance, delay and loss of their even and odd mode |
| [`microstrip`](../rf.md#microstrip) | A strip on a board, from its dimensions |
| [`one_port`](../rf.md#one_port), [`two_port`](../rf.md#two_port), [`three_port`](../rf.md#three_port), [`four_port`](../rf.md#four_port) | Stand for a Touchstone file in the analysis of S-parameters |

The parts for files do not run over time, and say so. The guide shows how to make a component from a file that does.

## Lines

The three lines return their currents through nodes of their own. They work over time, in the analysis of S-parameters, and with the thermal noise of their losses. In all three, impedance, speed and loss are the same at all frequencies. For a skin effect, a dielectric whose loss grows with the frequency, or more than two conductors, `rustscape line` computes the line and writes a component for it with `--component`.

A step of the solver is never longer than the delay. A line of 1 ns therefore needs at least a thousand steps for each microsecond: name a short `--stop`, and leave short lines out of models of slow things.

A jump that enters a line comes back as an echo until it is smaller than the tolerances. The run stops at each arrival, so its results are exact there. Two conductors whose modes have different speeds have an arrival for every sum of both delays: a network without losses, with ends that reflect nearly everything, therefore takes many small steps until its echoes have died out.

`foundation.electrical.couplers.wave_line` of the library is a line above the ground. It also divides a large network into parts with steps of their own.

## Tests

The tests are in `crates/rustscape/tests/pack_rf`.
