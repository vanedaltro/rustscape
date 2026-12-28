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

## Decisions

- **A trial comes first.** A filter and a diode mixer, written as parts of this engine, are solved by Ohmic and compared with known answers. If this fails, the reasons are written here before anything else is built.
- **Reuse, not a copy.** The crates of Ohmic are a dependency with a fixed version. Corrections go there.
- **Small signals stay here.** S-parameters and noise figures follow from the frequency response and noise that the engine has, so they work for every model that can be linearised. Ohmic is a second opinion in the tests.
- **Refuse what does not fit.** Equations that cannot be written as `f(x) + dq(x)/dt`, events, delays and digital parts are refused for periodic steady states, and the message names the part.
- **Optional.** Periodic steady states are a feature that is off by default until Ohmic is on crates.io, because a package there cannot depend on a repository. This is asked for in [an issue there](https://github.com/CyberdyneCorp/ohmic/issues/53).
- **In the browser** the methods are a file of their own that is loaded when they are first used, as the present editor is close to its size limit.

## Risks / Trade-offs

- Ohmic changes quickly. The version is fixed, and an update must pass the comparison with known answers.
- Two engines may disagree about one model. Tests compare operating point and frequency response of both.
- Measured S-parameters are not always causal or passive. In runs over time a file that is not is refused with the reason, never silently changed.
