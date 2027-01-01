# States that repeat

An amplifier with a signal, a mixer with two and an oscillator end in a state that repeats. A run over time reaches it after many periods, and for two frequencies that are close to each other it needs very many. Harmonic balance looks for the state directly: every variable is a mean and some harmonics, and the equations must hold for each of them.

The solver is that of [Ohmic](https://github.com/CyberdyneCorp/ohmic), a circuit simulator under MIT or Apache-2.0. The equations, the operating point and the names come from rustscape, so any model can be used that fits the method: components in Scape, netlists of SPICE, and Verilog-A.

`rustscape periodic` does it [on the command line](command-line.md#states-that-repeat), and [every language](bindings.md#states-that-repeat) has it. [Designing radio circuits](radio-design.md) finds the compression and the intercept of an amplifier and the loss of a mixer with it. The [model editor](model-editor.md#radio-circuits) shows the spectra of such states, also in a browser; oscillators, gains, powers and waveforms are for the command line and the languages.

In Rust, it is in the crate `rustscape` behind the feature `periodic`, which is off by default:

```toml
[dependencies]
rustscape = { version = "0.1.0", features = ["periodic"] }
```

```rust
use rustscape::periodic::Request;
use rustscape::session::{CompileOptions, Netlist, NetlistOptions, Options};

let netlist = Netlist::from_text("clipper.cir", text, &NetlistOptions::default())?;
let model = netlist.model(&netlist.analyses()[0])?.compile(&CompileOptions::default())?;
let run = model.simulate(&Options::until(1e-3))?;

let state = run.periodic_state(&Request::one_tone(1e3).with_harmonics(60))?;
let third = state.amplitude("out.v", [3, 0]);      // in V, with its phase
let moves = run.follow_periodic(&state, 5)?;       // does a run over time stay there?
```

## What to ask for

| Request | For |
|---|---|
| `Request::one_tone(f)` | A circuit whose sources all repeat with `f`. 20 harmonics are kept |
| `Request::two_tones(f1, f2)` | A mixer, or an amplifier with two signals. Products `a f1 + b f2` are kept up to the seventh order |
| `Request::oscillator(near, "x")` | A model without a changing source that oscillates by itself. `x` shows the oscillation, and `near` is a guess of its frequency |

`with_harmonics(n)` keeps other harmonics, and products up to the same order. `with_drive` lets an input of the model follow a wave, and adds several waves for the same input. `tolerance`, `iterations` and `points` rarely need a change.

## What comes back

| Method | Gives |
|---|---|
| `spectrum(name)`, `amplitude(name, [a, b])`, `mean(name)` | Peak amplitudes in SI units. A signal is the sum of `Re(X exp(j 2 pi f t))`, so a cosine has the phase zero |
| `waveform(name, points)`, `value(name, time)` | The signal over a period |
| `power(across, through)` | The mean power at each frequency, such as that of a load |
| `gain(output, input)` | The ratio of two amplitudes, also at two frequencies: the gain of an amplifier or of a conversion |
| `unit(name)` | The unit of a variable |
| `accuracy`, `warnings` | How far to trust it, as described below |

## How exact it is

The solution is put into the equations of the model once more before it is returned, so a state that comes back satisfies them for the harmonics that were kept. What was left out is another question. The warning `few-harmonics` appears if it matters by more than about 1 %, and `accuracy` has the numbers. Ask for more harmonics until the result stays. For a rectifier whose diode conducts for a short time, a run over time moved away from the state by:

| Harmonics | 30 | 60 | 120 | 240 | 480 |
|---|---|---|---|---|---|
| Share of the amplitude | 0.12 | 0.032 | 8.3e-3 | 4.1e-4 | 1.9e-6 |

Beside a jump, such as the current of a capacitor at a steep edge, a sum of waves is off by 9 % of the jump, however many there are. Its amplitudes are right all the same.

Very small products, such as those of third order for a signal of microvolts, drown in the rounding of the values beside them, at about 1e-16 of these. No warning tells of it.

The solver of Ohmic uses the sine and cosine of the system, so the last digits can differ between systems, unlike those of runs over time.

## What it refuses

The method needs equations that are the same at all times. The search ends with the code `no-periodic-form` and names the part if a model has

- events that change equations or keep something in memory, such as switches with hysteresis, counters, or an ideal diode with two modes;
- delays, and other functions of the past;
- a digital part, random numbers, or a part outside of the equations;
- a source whose frequency is no harmonic of the tones, one that dies out slowly, or a value that grows with the time;
- integrals that begin anew, or tables that follow the time, also if they repeat.

A source that changes only once, such as a step, a ramp with an end or a sine with a delay, counts with what it does in the end. What a model sets at the start of a run keeps that value.

A model that ends a run at an event, such as with `$finish`, has a state all the same, with the warning `unchecked-condition`.

The code `no-periodic-state` says that the solver found none. There may be one all the same.

## What it cannot know

- **Other states.** A circuit with hysteresis, or an oscillator that also has a point of rest, has several. The method finds one of them, and does not know of the others.
- **Whether a real system stays there.** A state can satisfy the equations and still be left at the smallest push, as a pencil on its tip. `follow_periodic` of the simulation, or `--follow` on the command line, starts a run over time in the state: `first` and `last` say how far it has moved in the first and in the last period. If it grows, the state is unstable. If it does not, the run may have been too short.
- **Other periods.** A circuit that answers with half the frequency of its source is found only if a tone has that half.

## How it was checked

- An amplifier with a cubic curve: gain, 1 dB compression and intercept of third order agree with their formulas, and with a run over time.
- A mixer with a diode agrees with a run over time over the common period of both signals.
- Oscillators: the frequency and amplitude of van der Pol's equation agree with the series for a small parameter, and with runs over time.
- 18 circuits as SPICE netlists and 3 in Verilog-A were computed in Ohmic too, which read the same models itself. Operating points agree to 1e-7, frequency responses to 4e-6, and periodic states to 3e-8. The exception is a MOS transistor with 1.3e-5, because Ohmic takes another model for the charge of its channel here. Where currents jump on and off, the harmonics that were left out differ from a run over time by up to 2e-5.
- About 400 states of circuits put together by chance agree with runs over time to 1e-4. The rest of 1,600 such circuits was refused, or had no solution that was found: volts across a junction without any resistance.

`second_opinion` and `second_response` let Ohmic compute the operating point and the frequency response of any model whose equations fit. Both engines may find different answers where there are several, such as an engine that runs or stands still.
