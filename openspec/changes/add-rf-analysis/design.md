# Design

## Context

The engine linearises a model at an operating point and gives its frequency response and noise. It solves general equations with derivatives, events, delays and digital parts.

Ohmic solves `f(x) + dq(x)/dt = 0`, where a part gives its currents `f`, its charges `q` and their derivatives. It takes parts from other programs through a public interface. Its crate for periodic steady states has shooting, harmonic balance with one or two tones, noise and load-pull. It is young: by its own comparison with ngspice, 161 of 261 netlists agree within 1 percent and 74 differ, and not every difference is explained.

## Goals / Non-Goals

**Goals:**

- Filters, matching networks, small amplifiers and mixers, described in Scape, SPICE or Verilog-A, can be analysed as radio circuits.
- Nobody who does not need this gets a larger program or a further dependency.

**Non-Goals:**

- Fields of antennas and boards. They need another kind of solver; its results come in as Touchstone files.
- Circuit envelope for modulated signals. It is considered after harmonic balance.
- Replacing the digital engine, Verilog-A or Verilog-AMS of this project.

## Result of the trial

A program outside this repository gave the equations of compiled models to Ohmic (commit `b168c82`) as one device: every variable is an unknown, `f` and its slopes come from the equations, and `q` from the terms with derivatives.

| Circuit | Compared with | Difference |
|---|---|---|
| Butterworth filter of order 5, 41 frequencies from 1 to 100 MHz | Formula, and the frequency response of this engine | 9e-14 |
| Diode mixer, 100 MHz and 90.7 MHz to 9.3 MHz, harmonic balance with 40 and 7 harmonics | 11 us over time in this engine, at 9.3, 90.7 and 100 MHz | None in 5 digits: 8.2218, 3.6142 and 103.6131 mV |
| The same with 16 and 3 harmonics | The same | 0.01 percent |
| The same | The example of Ohmic for this circuit, which names 8.22 mV for itself and for ngspice | None in the digits given |

An optimised build on a laptop took 0.11 to 0.15 s with 16 and 3 harmonics, about 2 s with 40 and 7, and 1.4 to 2.2 s over time. So harmonic balance saves time only while few harmonics are enough, or where a common period is much longer than here. The crate for periodic steady states, with all it needs, has 1.24 MB as WebAssembly and 0.44 MB with gzip.

What it teaches:

- **Sizes matter.** Ohmic knows tolerances for volts and amperes only. An unknown such as a charge of 1e-12 C, and its equation, both have to be scaled, or strict tolerances never end. This is [asked for there](https://github.com/CyberdyneCorp/ohmic/issues/54) and done here meanwhile.
- **All equations can be given as they are.** Removing the simple ones first was not better, and one mixer did not converge that way.
- **Derivatives with a factor that changes,** as in `c(v)*der(v)`, fit too: the derivative becomes an unknown of its own. The answer was the same, and it took up to twice as long.
- **Exponentials** converge in fewer iterations with the limit that SPICE uses. The compiled equations show where they are.
- **What does not fit.** Of 82 examples of six packages, 40 have variables that change at events. The electrical parts concerned are those that switch: the ideal diode, thyristors, relays, drivers and digital pins. By their source, transistors, the exponential diode, Zener and Schottky diodes have no events.
- **Operating points.** 16 of these examples have one in both engines, and 11 are the same. The other 5 are a generator, two drives, a lift and an arm of a drone; why they differ was not examined.

## Decisions

- **Go on with Ohmic** for harmonic balance, with an adapter that scales unknowns and equations by the sizes the engine knows. Operating points are found here, not there.
- **Reuse, not a copy.** The crates of Ohmic are a dependency with a fixed version. Corrections go there.
- **Small signals stay here.** S-parameters and noise figures follow from the frequency response and noise that the engine has, so they work for every model that can be linearised. Ohmic is a second opinion in the tests.
- **Refuse what does not fit.** Equations that cannot be written as `f(x) + dq(x)/dt`, events, delays and digital parts are refused for periodic steady states, and the message names the part.
- **Optional.** Periodic steady states are a feature that is off by default until Ohmic is on crates.io, because a package there cannot depend on a repository. This is asked for in [an issue there](https://github.com/CyberdyneCorp/ohmic/issues/53).
- **In the browser** the methods are a file of their own that is loaded when they are first used, as the present editor is close to its size limit.

## Risks / Trade-offs

- Ohmic changes quickly. The version is fixed, and an update must pass the comparison with known answers.
- Two engines may disagree about one model. Tests compare operating point and frequency response of both.
- Measured S-parameters are not always causal or passive. In runs over time a file that is not is refused with the reason, never silently changed.
