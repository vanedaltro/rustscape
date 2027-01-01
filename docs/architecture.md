# Architecture

## Flow

```mermaid
graph LR
  S[Scape and .ssc] --> E[Equation model]
  V[Verilog-A and AMS] --> E
  G[Digital Verilog] --> D
  B[Rust builder] --> E
  M[Mechanisms and URDF] --> E
  P[SPICE] --> E
  E --> C[Compiler]
  C --> X[Bytecode, JIT or C]
  X --> K[Solver and event loop]
  D[Digital engine] <--> K
  K --> R[Results and analyses]
  R --> A[Rust, C, C++, Python, Lua, CLI]
```

Every language meets at the equation model. Components from different languages can therefore share one network, and a solver improvement benefits all of them.

## Crates

| Crate | Role | May depend on |
|---|---|---|
| `rustscape-units` | Dimensions and conversion | none |
| `rustscape-ir` | Equation model, networks, builder | units |
| `rustscape-compile` | Structural analysis and simplification | ir |
| `rustscape-solve` | Initialisation, integration, events | compile |
| `rustscape-lang` | Scape and `.ssc`; `model::Project` turns files into models; the foundation library with its tables of fluid properties | ir, units |
| `rustscape-vams` | Verilog-A, Verilog-AMS and digital Verilog | units, ir, digital |
| `rustscape-digital` | Digital event engine, waveform files | ir |
| `rustscape-jit` | Native output | compile |
| `rustscape-results` | Recorded results, export, run summary, accounts of energy and of fluids | units, ir, compile, solve |
| `rustscape-analysis` | Operating points, sweeps, linearisation, noise, sensitivities, fitting, measures of runs, the best design | units, ir, compile, solve |
| `rustscape-periodic` | [States that repeat](periodic.md) by harmonic balance: brings equations into the form that the solver of Ohmic takes. Only with the feature `periodic` of the facade, which the command line and the bindings have by default, and in the pages only in [the engine for radio circuits](#the-engines-of-the-pages) | units, ir, compile, solve, analysis |
| `rustscape-realtime` | Steps with a fixed cost as plain data, splitting into parts, recommended settings | ir, compile, solve |
| `rustscape-codegen-c` | C source for these steps | ir, compile, realtime |
| `rustscape-multibody` | [Three-dimensional mechanics](multibody.md) of rigid bodies and beams, robots in URDF, motions as glTF | units, ir, waves |
| `rustscape-step` | [Parts from CAD files](cad.md): solids of STEP files with mass, triangles and frames, assemblies as mechanisms in Scape, and the words of mechanisms with parts of STEP files | ir, lang, multibody |
| `rustscape-waves` | [Bodies in water waves](water.md): coefficients from files of other programs and their checks, the memory of the water as equations, waves | ir |
| `rustscape-rf` | [Radio circuits](radio.md): networks with waves at their ports, noise parameters, Touchstone files, passive models of them | ir, solve, analysis |
| `rustscape-fmi` | FMI units: export, what the library in a unit does, and import with the feature `import`; with isolation, each imported unit runs in a process of its own | units, ir, compile, solve, analysis, lang |
| `rustscape-fmu` | The C functions of that library (not published) | fmi |
| `rustscape-spice` | [SPICE netlists](spice.md) as components; `session` runs them, and gives their subcircuits to `rustscape-lang` through its trait `Supplier` | ir |
| `rustscape-osdi` | [Compiled compact models](osdi.md) with the interface OSDI as components; the only crate besides `rustscape-fmi` that loads native libraries into the engine | units, ir, solve |
| `rustscape-pkg` | Manifest, versions, lock file and sources of packages; starts `git` and `curl` | ir |
| `rustscape-diagram` | Block diagrams of components as pictures, and changes of models through them | ir, lang |
| `rustscape-docs` | Reference pages of packages and the catalogue of components | ir, lang, diagram, compile, solve |
| `rustscape` | Public facade; `session` is the interface with few types that the command line and all bindings use | all engine crates |
| `rustscape-conformance` | Reference cases and compatibility report (not published) | facade |
| `rustscape-reference` | Reference pages and examples of the library (not published) | facade |
| `rustscape-web` | The engine for the browser, which runs models in the pages of `site` and answers an editor (not published) | facade, `rustscape-lsp` as a library |
| `rustscape-functions` | The mathematical functions of the engine for C, to check generated code (not published) | ir |
| `xtask` | Development checks and the build of the site (not published) | none |
| `rustscape-capi`, `-python`, `-lua`, `-cli`, `-lsp` | Interfaces and tools | facade |
| `rustscape-editor` | The [window](../CONTRIBUTING.md#the-model-editor) with text and diagram, in the workspace `editor` (not published) | web |

Front ends never depend on the solver, and the solver never depends on a language. The front end for Verilog uses the digital engine to calculate constant functions, so both follow the same rules. The engine knows neither the solver nor a language; what couples it to a solver stands above both, in `session` of the facade. There, the solver leads and goes back if a digital event within a step changes something for it.

Before the structural analysis, `rustscape-compile` can rewrite a model [around one frequency](phasors.md), so that everything after it sees slowly changing amplitudes as ordinary variables.

[The digital engine](language/verilog.md#the-engine) has its interface, and [mixed signals](language/mixed-signal.md#time-and-synchronisation) the rules for both.

## Main decisions

| Decision | Choice | Reason |
|---|---|---|
| Language strategy | Native Scape is a superset of Simscape-style syntax. Verilog-AMS has its own front end. | One grammar cannot serve both: Simscape-style equations are symmetric, Verilog-A is procedural. |
| Canonical form | Fully implicit residual `F(t, y, y', z, p) = 0` | Both languages allow derivatives anywhere. |
| High-index systems | Pantelides with dummy derivatives and run-time state selection | Keeps the original constraints, so there is no drift. |
| Solver | Own BDF, trapezoidal and backward Euler, tested against closed forms and published reference solutions | Needs control over restarts, initialisation and fixed-cost steps. BDF lets an oscillation about as small as the tolerance die out if it alone keeps the steps short, and varies steps longer than a part of a period of a sine, so that they do not miss it. In such steps, more places are searched for events. |
| Digital events | Own engine with the regions of IEEE Std 1364, whole ticks as time, and a state that can be copied | Mixed-signal steps go back in time, which needs snapshots of all queues. |
| Linear algebra | Own sparse LU behind a trait; `amd` crate for ordering | Measured against `faer` and KLU, see below. |
| Execution | Bytecode always, Cranelift JIT as an option of a run | Bytecode works everywhere, and gives the JIT a reference. |
| Foreign interfaces | C ABI for C and C++; PyO3 for Python; `mlua` for Lua | Stable where needed, idiomatic elsewhere. |
| FMI export | One finished library for all models, which reads the equations from the unit | Nobody needs a compiler, and one computer can export for all platforms. Generated C has a fixed step and cannot hold every model. |
| FMI import | A generated component that calls host functions; a companion of the run holds the state of the unit | The solver needs no special case, and units work in every study. |
| Compiled compact models | As for FMI import: host functions with the derivatives of the model. Loaded only by the name of the file | Uses the solver, the analyses and noise as they are |
| Library | Written in Scape | Users can read, copy and change it. |
| OpenVAF | Optional external program only | Its GPL-3.0 licence conflicts with permissive linking. |

Detailed reasoning and alternatives are in each change's `design.md`.

### Choice of sparse solver

A simulation factorises matrices with one pattern thousands of times, so the time to repeat a factorisation with new values matters most. Measured on 20 circuit and power-network matrices from the SuiteSparse collection (430 to 105,676 unknowns), one thread, Apple silicon, December 2026:

| Matrix | Unknowns | `faer` 0.24 | KLU repeat | Own repeat |
|---|---|---|---|---|
| `add32` | 4,960 | 0.60 ms | 0.15 ms | 0.14 ms |
| `circuit_3` | 12,127 | 590 ms | 0.43 ms | 0.42 ms |
| `memplus` | 17,758 | 2,563 ms | 1.09 ms | 1.05 ms |
| `mult_dcop_03` | 25,187 | 124,545 ms | 1.19 ms | 1.14 ms |
| `bcircuit` | 68,902 | 79 ms | 7.78 ms | 8.90 ms |
| `circuit_4` | 80,209 | over 60 s | 4.20 ms | 5.07 ms |
| `ASIC_100ks` | 99,190 | not finished | 689 ms | 666 ms |

Over all 20 the own solver repeats as fast as KLU (geometric mean within 1 percent). Its backward errors stay below 1e-12, because it corrects inaccurate solutions; KLU without such a correction reaches 4e-6 on `rajat27`. In return a solve takes about twice as long, and a first factorisation up to five times on matrices that fill in much.

`faer` has no cheaper repeat and fills in heavily on these patterns. The own solver uses the approach published for KLU (block triangular form, minimum-degree ordering of each block, left-looking factorisation, reuse of pivots), written from the literature. KLU itself is LGPL and stays out of the repository.

### The engines of the pages

Whoever runs a model in a browser loads the engine, so its size is a cost for everybody. There are five builds of `rustscape-web`, and a page chooses between them by itself:

| File | Has | Loaded | With gzip | Without |
|---|---|---|---|---|
| `run/engine.wasm` | What most models need, and CAD files | For the first run or question | 2.4 MB | 7.4 MB |
| `run/analyses.wasm` | The same, bodies in water, and analyses such as the search for the best design | For a model or a question that needs it | 2.6 MB | 8.1 MB |
| `run/radio.wasm` | What most models need, bodies in water, S-parameters and states that repeat with the solver of Ohmic | For a question about a radio circuit in the model editor, and by nothing else | 2.9 MB | 8.8 MB |
| `run/why.wasm` | What most models need, bodies in water, why a run did what it did, and tests of models | For a question about a curve or for tests in the model editor, and by nothing else | 2.7 MB | 8.3 MB |
| `run/fit.wasm` | What most models need, bodies in water, tables with measurements and fits | For a question about measurements in the model editor, and by nothing else | 2.6 MB | 8.1 MB |

The limits in `xtask/src/site/mod.rs` count bytes with gzip, because that is what a visitor loads. A tool that makes the file smaller but harder to compress does not help: `wasm-opt` was tried and did that. If a limit is reached, move code; do not raise the limit. Where new code goes:

| The code | Put it | How |
|---|---|---|
| Works on files of others or loads libraries, which a page never has: Verilog, netlists of SPICE, compiled models, simulation units | In neither engine | Let its data hold a `Foreign` of `crates/rustscape/src/session/foreign.rs`. Without the feature `foreign` there is no such value, and the compiler leaves out all code that needs one |
| Is needed by few models and begins with an entry in a list of a mechanism, as water does | In the larger engine | Keep the list in a `Kept` of `crates/rustscape-multibody/src/kept.rs`, which has room only with the feature `water`. Code that makes something for the list, before it is in there, begins with a look at `HAS_ROOM`; no other code needs a condition |
| Runs a model very often or for hours, as the energy of a year does | In neither engine | A feature of the facade that `rustscape-web` does not name, as `site` |
| Answers a question that somebody asks on purpose | In the larger engine | A request of its own in `rustscape-web` behind the feature `analyses` |
| Says why a run did what it did | In the engine for that | An action of the request `why` in `crates/rustscape-web/src/why.rs`, behind the feature `why` |
| Runs or shows tests of models | In the engine for reasons | An action of the request `tests` in `crates/rustscape-web/src/model_tests.rs`, behind the feature `tests` |
| Reads measurements or fits a model to them | In the engine for that | An action of the request `fit` in `crates/rustscape-web/src/fit.rs`, behind the feature `fit` |
| Answers a question about radio circuits | In the engine for them | An action of the request `radio` in `crates/rustscape-web/src/radio`, behind the feature `radio` |
| Is a text or a table that only the page shows | In a file beside the page | As `catalogue.json` and the packages |
| Everything else | In both | |

With `Kept`, the usual engine still knows the words, so completion and descriptions work. When a mechanism is built with one of them, the answer has the field `lacks`. The worker then loads the larger engine, gives it the same packages and CAD files, and asks again, so a page never sees that answer; it hears only a message to show while it waits. This covers runs, checks, questions of the model editor and models from links, without any list of words in JavaScript.

An engine that lacked something once says so in every later answer, because it keeps what it read of a text. So the worker goes on with a new usual engine if the larger one cannot be loaded, and models without water still run. Results are asked from the engine that made them, also after another one took its place for a new text.

S-parameters have no room in the larger engine: with them it had 2,719,706 bytes of the 2,700,000 that it may have. So everything about radio circuits is in a file of its own, with a limit of its own. The model editor starts a worker with the name `radio` for it at the first such question, and the worker chooses the file by that name. It has no search for the best design, and the other engines know nothing of these questions. Opening the editor or running a model over time never asks for the file; every check in `editor/check/page.py` fails if one does.

Explanations of runs did not fit into the larger engine either: with them it had 2,730,835 bytes, after everything that made them smaller. So `run/why.wasm` is made in the same way, for a worker with the name `why`. Most of that code is in `rustscape-solve`, which is compiled for speed. Its functions in `why` and those in `profile.rs` that only answer questions have `#[inline]`: the compiler then makes them in the crate that calls them, which is compiled for size. This halves them and leaves the code of a run as it was. Keep to it for new functions there, and sort with `largest_first`, since each list that is sorted in another way adds several kilobytes.

Fits to measurements are the third of this kind. With them the larger engine had 2,720,465 bytes and that for explanations 2,703,471, both above the 2,700,000 that they may have, so `run/fit.wasm` belongs to a worker with the name `fit`. A fit goes on in steps, each a request of its own with one computation of all runs, because a worker hears nothing before it has answered. The answers of both kinds have the texts of the command line, so the editor needs no second copy of them.

Tests of models are the exception: they have no file of their own. With them the larger engine had 2,714,879 bytes and that for fits 2,702,753, but that for explanations 2,693,034, so they are there. There are about 7,000 bytes left in it. The next larger addition there needs a file of its own for the tests, which is one more line in `xtask/src/site/mod.rs` and in the names of `site/run/worker.js`. The worker already has a name of its own, `tests`, so that a long test does not hold up a question about a curve. The first measurement was 45 kB larger, because a file with tests can belong to a package: `HAS_DISK` in `crates/rustscape/src/session/model_tests/source.rs` keeps the code for packages out where there is no disk.

The features `foreign` and `water` are on by default. Crates of this repository that need them name them, because the workspace turns default features off. `cargo xtask site compare` runs a model of each kind and fails if the usual engine lacks something for a model without water.

To see what the bytes are, build with `CARGO_PROFILE_WEB_STRIP=debuginfo`, which keeps the names of functions, and add up their sizes, for example with `twiggy`. The model editor in `editor` has a limit of its own. For it, `editor/zones` takes the place of a crate that would put the time zones of the world into the page, `editor/pictures` that of a decoder for JPEG pictures, which the editor never shows, and `editor/canvas`, which fills the pictures of motions point by point, is compiled for speed like the solver.

## Rules that hold everywhere

- Public functions do not panic on user input.
- Diagnostics name components and source locations, never matrix rows.
- The same input gives the same result on the same platform, whatever the thread count.
- Compiled models are immutable and shareable; simulations are independent.
- No telemetry, and no network access except when a user asks to install packages. Nothing in a package is run.
- Internal values are SI; units are checked at every boundary.

## Mapping Verilog disciplines to domains

| Discipline | Domain | Handling |
|---|---|---|
| `electrical` | Electrical | Direct |
| `magnetic` | Magnetic | Direct |
| `thermal` | Thermal | Direct |
| `kinematic_v` | Translational | Direct (velocity and force) |
| `rotational_omega` | Rotational | Direct (angular velocity and torque) |
| `kinematic`, `rotational` | Position- or angle-based mechanical | Position-based domain, or a converter |
