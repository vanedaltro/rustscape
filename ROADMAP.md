# Roadmap

Each step is an OpenSpec change in `openspec/changes/`, holding its requirements, design and tasks. Finished changes are in `openspec/changes/archive/`, and what they require is in `openspec/specs/`. This page gives the order and the conditions for each release. There are no dates: team size is unknown, so sizes below are relative (S, M, L, XL).

## Releases

| Release | Outcome | Changes | Size |
|---|---|---|---|
| **0.1 First light** | A circuit written in Scape simulates correctly from Rust and the command line | `bootstrap-workspace` (S), `add-equation-model` (M), `add-dae-compiler` (L), `add-simulation-kernel` (L), `add-scape-language` (L) | XL |
| **0.2 Useful models** | Switching, friction and the base library | `add-hybrid-events` (M), `add-foundation-library` (L) | L |
| **0.3 Everywhere** | C, C++, Python and Lua, plus design analyses | `add-language-bindings` (L), `add-analysis-suite` (M) | L |
| **0.4 Circuits** | Verilog-A models and noise, mixed with Scape | `add-verilog-a` | XL |
| **0.5 Real time** | Fixed-cost stepping, JIT and C generation | `add-realtime-codegen` | L |
| **0.6 Exchange** | FMI, SPICE and OSDI | `add-interoperability` | L |
| **0.7 Mixed signal** | Digital engine and Verilog-AMS | `add-verilog-ams` | XL |
| **0.8 Fluids** | Liquid, gas, two-phase and moist air | `add-fluid-library` | XL |
| **0.9 Tooling** | Editor support, packages, documentation, debugging | `add-developer-tooling` | L |
| **1.0 Stable** | Frozen APIs, C ABI and language edition | No new scope | M |
| **After 1.0** | Application packs and 3-D mechanics. The [mechanics](docs/multibody.md), [phasors](docs/phasors.md) and the first packs in `packs/` are built early | `add-domain-packs` (XL), `add-multibody` (XL), `extend-multibody` (XL), `add-part-packs` (XL), `add-part-faults` (L), `add-website` (M), `add-model-editor` (XL), `add-cad-import` (L) | |

**The first version that people can install is 0.1.0,** with everything that is built by then: `release-first-version`. The table shows the order in which the parts were planned.

The motion of mechanisms while a model runs, `add-live-view`, and large networks in pieces, `split-large-networks`, are built. Only the setting for pieces in the model editor is missing.

**The search for the best design is built,** `add-design-optimiser` (L), and so is the view of models, results and runs in notebooks, `add-notebook-view` (M). Only a trial in Google Colab is missing.

**More common parts are built, too,** `add-common-parts` (XL): mechanics, piping and electronic circuits.

**Then come three features that help with a model that exists already,** before the rest of the parts and the mechanics. They do not need each other, and all are built:

- `explain-results` (L) says why a value, a spike or a slow stretch happened, by parts, equations and events, on the command line, in all languages and at the curves of the model editor.
- `add-measurement-fitting` (M) fits a model to a table of measurements, with intervals for what it finds and a check with other data, in the model editor and with the command `rustscape fit`.
- `add-model-tests` (M) keeps what must hold for a model beside it, checks it with the command `rustscape test`, in the model editor and in editors for code, and shows what changed between two versions.

**Then come wave energy converters,** `add-wave-energy` (XL): waves, floating bodies, moorings, and converters with their power take-off, as in WEC-Sim but without MATLAB. A [trial with a sphere](openspec/changes/archive/2026-12-30-add-wave-energy/design.md#result-of-the-trial) agrees with the exact linear answer within 1 percent. Waves, files with coefficients, the memory of the water, and added mass, buoyancy, the forces of waves, drag and currents for mechanisms are built, and the converter RM3 moves up and down as in WEC-Sim. The package `marine` has a generator and hydraulics that take the power, with damping, reactive control and latching. Moorings hold bodies as matrices, as tables, or as lines that move and touch the seabed. The energy of a year for a site and the best setting for it are computed on the command line, and a [tutorial](docs/tutorial/wave-energy.md) goes from the wave to the grid. The views of motions show the sea and the mooring lines.

**Radio circuits,** `add-rf-analysis` (XL), bring S-parameters, Touchstone files, transmission lines and harmonic balance. A [trial](openspec/changes/add-rf-analysis/design.md#result-of-the-trial) with the methods in [Ohmic](https://github.com/CyberdyneCorp/ohmic), a circuit simulator in Rust, gave a filter and a mixer the same answers as this engine and as published ones, so the rest builds on it. S-parameters, noise figures, Touchstone files, lines, microstrips and harmonic balance with Ohmic are there on the command line and in all languages, with [three designs](docs/radio-design.md) as a guide, and the model editor shows S-parameters on a Smith chart and spectra. All of this is a part of 0.1.0. Only a comparison with the original papers on microstrips is still open.

**Electric drives for aircraft,** `add-electric-propulsion` (L), are built: the parts, whole drives, flights from a table, faults, tables and simple parameters for other simulators, and a [tutorial](docs/tutorial/quadcopter.md) from data sheets to the flight time. They cover motors, speed controllers, batteries and propellers of quadcopters, electric aeroplanes and VTOL drones, with their losses, temperatures and flight time. rustscape does not become a flight simulator: [rustaerial](https://github.com/vanedaltro/rustaerial) flies whole aircraft, and gets curves and simple parameters from here. One flight was [compared in both](packs/propulsion/docs/simple-models.md). No whole drive was compared with a measurement yet. The drives are not a part of 0.1.

## Dependencies

```mermaid
graph TD
  boot[bootstrap-workspace] --> eq[add-equation-model]
  eq --> dae[add-dae-compiler]
  dae --> kern[add-simulation-kernel]
  kern --> lang[add-scape-language]
  lang --> ev[add-hybrid-events]
  ev --> lib[add-foundation-library]
  lib --> bind[add-language-bindings]
  bind --> ana[add-analysis-suite]
  ana --> va[add-verilog-a]
  ev --> rt[add-realtime-codegen]
  va --> ams[add-verilog-ams]
  ev --> ams
  va --> io[add-interoperability]
  rt --> io
  lib --> fluid[add-fluid-library]
  ana --> fluid
  va --> tool[add-developer-tooling]
  tool --> packs[add-domain-packs]
  lib --> packs
  tool --> mb[add-multibody]
  packs --> parts[add-part-packs]
  mb --> mb2[extend-multibody]
  parts --> faults[add-part-faults]
  tool --> web[add-website]
  web --> edit[add-model-editor]
  mb2 --> cad[add-cad-import]
  edit --> cad
  bind --> first[release-first-version]
  edit --> first
  edit --> live[add-live-view]
  mb2 --> live
  packs --> split[split-large-networks]
  rt --> split
  ana --> best[add-design-optimiser]
  edit --> best
  ana --> note[add-notebook-view]
  live --> note
  best --> note
  parts --> common[add-common-parts]
  best --> why[explain-results]
  best --> meas[add-measurement-fitting]
  best --> tests[add-model-tests]
  va --> rf[add-rf-analysis]
  ana --> rf
  mb2 --> wave[add-wave-energy]
  packs --> wave
  best --> wave
  parts --> prop[add-electric-propulsion]
  meas --> prop
```

Bindings come before Verilog-A by decision, so every host language is served early.

Circuits, real-time and fluids do not need the bindings and can be developed in parallel. Releases keep their order.

## Exit criteria

A release ships when all its scenarios have passing tests, `openspec validate --all --strict` passes, the changes that are finished are archived, the notes name what is not, and the following hold.

| Release | Must be demonstrated |
|---|---|
| 0.1 | RC, RLC and mass-spring-damper match closed forms on Linux, macOS and Windows; published stiff test problems match reference solutions |
| 0.2 | Every library component passes the energy audit; a controlled motor drive runs across four domains |
| 0.3 | One scenario gives bit-identical results from all five languages on each platform; wheels install without a compiler |
| 0.4 | Diode, BJT, BSIM4 and PSP results within 0.1 percent of ngspice |
| 0.5 | Generated C matches the fixed-step engine; step times published for one embedded board |
| 0.6 | Exported units pass the FMI checker and run in at least two other tools |
| 0.7 | A digitally controlled buck converter and a SAR converter run end to end |
| 0.8 | Mass and energy close for a hydraulic, a cooling, a pneumatic and a refrigeration system |
| 0.9 | Median editor feedback under 100 ms on 1,000 files |
| After 0.1 | The account of a flight closes for an electric drive, and its simple parameters state their error; published design problems reach their known optimum with the same answer in every language; a saved notebook shows diagram, curves and motion without a network; an explanation adds up to the change that it explains; a fit in the editor and with the command gives the same values; a model test that must fail does so in a workflow |
| 1.0 | Two consecutive minor releases without a breaking change; compatibility report published |

## Largest risks

1. **Solver robustness.** Most of the difficulty is in initialisation and events, not integration. The conformance suite therefore comes first and grows with each change.
2. **Scope.** Full parity with Simscape and its add-ons is many person-years of work. Each release is useful alone, so the project can stop or redirect at any of them.
3. **Compatibility claims.** Most Simscape language behaviour is documented, but some numerical details are not. The matrix marks those unverified until evidence exists.
4. **Fluids and mixed signal** are the two hardest areas. Both follow the solver and bindings on purpose.

## Backlog without a change yet

Circuit envelope for modulated signals, adjoint sensitivities, FPGA output, generated Rust, VPI, functions for harmonic distortion, a package registry, WebAssembly, Julia and JavaScript bindings.

## Starting work

`openspec list` shows the changes that are not finished; `/openspec-apply-change NAME` continues one. Archive each change once its tasks are done; that moves its requirements into `openspec/specs/`.
