# Compatibility plan

The Simscape language rows are implemented, except where a note says otherwise. Each has cases in the conformance suite, which tracks these rows in `conformance/features.toml` and reports their status. The analog part of Verilog-AMS is implemented; [its page](language/verilog-a.md#coverage-by-clause) has the status of each clause. Digital Verilog runs on its own; [its page](language/verilog.md) has what is supported. Models that mix both parts run too; [mixed signals](language/mixed-signal.md) has what is supported and what is refused. The electrical, three-phase, magnetic, mechanical, thermal and fluid parts of the foundation library exist, with signal blocks; [the library](library/README.md) lists them. The two guides do not list every name in it, so most names of parts, ports and parameters are unconfirmed, and models may need them changed.

"Unverified" means the documentation we read does not settle the behaviour. We will document our own rule and will not claim it matches. Everything else below is based on the R2026b guides.

## Simscape language

| Feature | Change | Notes |
|---|---|---|
| Component and domain files, namespaces, imports | `add-scape-language` | `import a.b as c` is an addition for `.scape` files. A name that `import a.*` supplies and that also exists at the root is an error |
| Bundled (composite) domains | `add-equation-model` | |
| Domain parameters set by a source component | `add-equation-model` | |
| Parameters, variables, inputs, outputs, nodes | `add-scape-language` | An input without a unit takes the number of any signal, with a warning if only the scale of the units differs |
| Member attributes and access control | `add-scape-language` | Compile-reuse and evaluation hints accepted without effect, with a note |
| Units on values, automatic conversion | `add-equation-model` | Angles are dimensionless; temperature conversion defaults to absolute; offset units not allowed in compound units |
| Branches and connections | `add-scape-language` | |
| Equations, `let`, intermediates, conditionals | `add-scape-language` | Intermediates are not yet recorded as results |
| Initial equations | `add-simulation-kernel` | |
| Priorities, nominal values, initial bounds | `add-simulation-kernel` | Default nominal table will be our own |
| Element-wise conditionals | `add-scape-language` | Only values in the branches, no equations |
| Run-time assertions | `add-scape-language` | Error, warning or ignore |
| Table lookup, 1-D to 4-D | `add-scape-language` | Smooth method may differ slightly between data points; ours never overshoots monotonic 1-D data |
| Scattered lookup, 2-D and 3-D | `add-scape-language` | Triangulation may differ where points are ambiguous or nearly so. "Nearest" outside the data gives the value at the closest point of the hull; unverified |
| Composite components, arrays, loops, conditional sections | `add-scape-language` | |
| Inheritance with overrides, enumerations | `add-scape-language` | |
| Main and local functions | `add-scape-language` | No time-dependent operators inside |
| Arrays of nodes | `add-scape-language` | |
| Domain equations | `add-equation-model` | |
| Events, event variables, start event | `add-hybrid-events` | |
| Mode charts, entry actions | `add-hybrid-events` | First declared transition wins; transitions also tested at initialisation |
| State resets through a pass-through mode | `add-hybrid-events` | |
| Impulse propagation | `add-hybrid-events` | Results for redundant topologies unverified |
| Event iteration limit | `add-hybrid-events` | Our limit and its default are unverified |
| Delays | `add-hybrid-events` | A delay of zero is refused. A history that depends on time is read at the present time |
| Running integrals | `add-hybrid-events` | Optional fixed trailing window |
| Zero-crossing suppression | `add-simulation-kernel` | Has no effect in event conditions |
| Block annotations | `add-scape-language` | Preserved, no effect on simulation |
| Fault annotations | `add-scape-language` | Component equations run, and the annotation produces a notice. Scape has [its own faults](faults.md), an addition that files with the ending `.ssc` refuse |
| MATLAB declaration functions | none | Not planned; only an allow-list of functions is evaluated, see `docs/language/functions.md`. Complex results and singular matrices are errors. Adding or scaling temperatures in degrees converts to kelvin with a warning |
| `setup` section | none | Obsolete; error suggests a replacement |
| `.slx` models and protected files | none | Not planned |

Constructs with no change produce an error, never a silent difference.

## Foundation domains

| Domain | Across | Through | Change |
|---|---|---|---|
| Electrical | voltage | current | `add-foundation-library` |
| Three-phase electrical | three voltages | three currents | `add-foundation-library` |
| Translational | velocity | force | `add-foundation-library` |
| Rotational | angular velocity | torque | `add-foundation-library` |
| Position-based translational | position, velocity | force | `add-foundation-library` |
| Angle-based rotational | angle, angular velocity | torque | `add-foundation-library` |
| Magnetic | magnetomotive force | flux | `add-foundation-library` |
| Thermal | temperature | heat flow | `add-foundation-library` |
| Isothermal liquid | pressure | mass flow | `add-fluid-library` |
| Thermal liquid | pressure, temperature | mass flow, energy flow | `add-fluid-library` |
| Gas | pressure, temperature | mass flow, energy flow | `add-fluid-library` |
| Two-phase fluid | pressure, specific internal energy | mass flow, energy flow | `add-fluid-library` |
| Moist air | pressure, temperature, moisture, trace gas, droplets | matching flows | `add-fluid-library` |
| Moist air source | temperature, moisture, trace gas | matching flows | Not a domain of its own: sources of moisture and trace gas connect to port A of a volume |
| Pneumatic (legacy) | | | Not planned; use gas |

## Verilog-AMS 2023

| Clause | Subject | Change |
|---|---|---|
| 2, 10 | Lexical rules, compiler directives | `add-verilog-a` |
| 3 | Data types, natures, disciplines | `add-verilog-a`; [real nets](language/mixed-signal.md) in `add-verilog-ams` |
| 4 | Expressions, analog operators, noise sources | `add-verilog-a` |
| 5 | Analog behaviour | `add-verilog-a` |
| 6 | Hierarchy, paramsets, generate | `add-verilog-a` |
| 7 | Mixed signal, connect modules | `add-verilog-ams`; see [mixed signals](language/mixed-signal.md) for what is refused, such as `absdelta` and the driver access functions |
| 8 | Scheduling | Analog part in `add-verilog-a`; the rest in `add-verilog-ams`, see [mixed signals](language/mixed-signal.md) |
| 9 | System tasks | Analog in `add-verilog-a`; digital subset in `add-verilog-ams`, see [digital Verilog](language/verilog.md) |
| 11, 12 | VPI | Not planned |
| Annex C | Analog subset | `add-verilog-a` |
| Annex E | SPICE compatibility | `add-interoperability`; Verilog can use subcircuits, models and primitives of [netlists](spice.md) |

From IEEE 1364, the target is behavioural code, hierarchy, gates and user-defined primitives. Switch-level primitives and timing checks are not planned.

## Solver features

| Capability | Change |
|---|---|
| Variable-step implicit solving, steady-state start, operating points | `add-simulation-kernel` |
| Index reduction with a projection fallback | `add-dae-compiler` |
| Run-time adjustable parameters | `add-dae-compiler` |
| Scaling by nominal value, input derivatives and filtering | `add-simulation-kernel` |
| Trimming, linearisation, logging | `add-analysis-suite` |
| Energy accounting | `add-analysis-suite`; components can [state what they store and lose](language/reference.md#energy), and domains can state how their flows carry energy. Both are additions to the language and refused in `.ssc` files |
| Fixed-cost local solvers, partitioning | `add-realtime-codegen` |
| Tunable parameters in generated code | `add-realtime-codegen` |
| Functions that refuse their arguments with `checked`, units `lm` and `lx` | `add-part-packs`; additions to the language, `checked` only in `.scape` files |
| Mechanisms in space, written with `mechanism` | `extend-multibody`; an addition to the language, only in `.scape` files; see [mechanisms](language/mechanisms.md) |
| Nominal-frequency simulation | `add-domain-packs`; available in every language; see [phasors](phasors.md) for what is neglected, with or without a warning |
| Splitting a network across processors | `split-large-networks` |
