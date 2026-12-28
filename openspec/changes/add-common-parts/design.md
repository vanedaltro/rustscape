# Design

## Context

The packages of `add-part-packs` set the form: models with accounts of energy, functions for data sheets, examples, one program of tests, and reference pages. The machines, converters, heat exchangers and mixtures of its second round stay there.

## Goals / Non-Goals

**Goals:**

- Somebody who builds a common machine, heating circuit or circuit board finds most of its parts.
- Each part says what it neglects and in which range it holds.

**Non-Goals:**

- A catalogue of products. The rule of `add-part-packs` holds: no names or data of manufacturers.
- Parts that repeat one of the library with another name.
- Compact models of transistors. Verilog-A and SPICE netlists have them.

## Decisions

- **Two new packages.** Springs and linkages do not belong to drives, and a heating circuit does not belong to hydraulics. Gears and transmissions still go to `driveline`.
- **Circuit parts are behavioural.** A comparator or regulator has its data-sheet behaviour and its limits, and not its inner circuit. Detail costs time in every run, so parts with an average and a switching form offer both.
- **Equations come from textbooks, papers and open standards** that `docs/references.md` names, and never from the help pages of other products.
- **Piping uses the thermal liquid and gas domains,** so that parts connect to the library without converters.
- **One system in each package** uses most of its parts and closes its accounts.

## Risks / Trade-offs

- Many small parts can hide a wrong one. Every part has a test of its own with a closed form, a published value or a second calculation.
- Geometry of linkages has dead points. Parts say what happens there, and tests go through them.
