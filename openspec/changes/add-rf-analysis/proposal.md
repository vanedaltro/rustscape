# Radio-frequency analysis

## Why

Radio circuits are described by waves at ports, and their carriers are far faster than what they carry. Runs over time are too slow for them, and the frequency response gives no S-parameters. The engine has neither lines with losses nor steady states of circuits that are driven periodically.

[Ohmic](https://github.com/CyberdyneCorp/ohmic), a circuit simulator in Rust, has these methods. Its licence, MIT or Apache-2.0, permits their use here. Using them saves writing them a second time.

## What Changes

- A trial shows whether electrical models of this engine can be solved by the periodic methods of Ohmic. Its result decides how the rest is built.
- Models have ports with a reference impedance. S-parameters and noise figures are computed for them.
- Touchstone files are written, and are read as parts of a model.
- Transmission lines with losses and microstrip lines become parts.
- Harmonic balance gives the steady state of amplifiers, mixers and oscillators.

## Capabilities

### New Capabilities

- `rf-analysis`: S-parameters, noise figures, Touchstone files, transmission lines and periodic steady states of electrical models

### Modified Capabilities

None.

## Impact

- Affected code: a new optional crate, the module `session`, the command line, the languages and a new package of parts
- New optional dependency: the crates of Ohmic for periodic steady states, without its reader for SPICE and without its BSIM models, which have a further notice
- Version 0.1 does not change
