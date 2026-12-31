# Design

## Context

`fit` finds parameters with Levenberg-Marquardt from exact derivatives, for several trials together. It gives deviations, intervals and residuals, and warns about parameters that the measurements do not determine. It takes numbers in SI units, and has progress and an early end.

## Goals / Non-Goals

**Goals:**

- From a CSV file to a fitted model without a program.
- A user sees when a fit means nothing: too little data, parameters that hide each other, or a model that cannot follow the measurement.

**Non-Goals:**

- Cleaning of measurements, such as filters and removing outliers. The measurement stays as it is, except that spans can be left out.
- Choosing the structure of a model.
- Formats of single instruments. A table as text is the common form of all.

## Decisions

- **One search.** The panel and the command use the existing `fit`, so all give the same numbers.
- **Columns are matched by the user.** Names and units in the first line are a proposal, never a silent decision. A column can also be an input of the model, which is then played as it was measured.
- **A file for the question.** The panel writes the same file that `rustscape fit` reads, like the one for the search for a design. A fit in the editor can be repeated on a server.
- **Honest about certainty.** Intervals stand beside the values. Parameters that hide each other are named as a pair, and a residual that is not random is shown as a curve. The test for that needs at least 16 values.
- **Some data stays out.** The user can keep a trial or a span for checking, and the answer tells the error there separately.
- **Measurements stay on the computer** of the user, as all models do in the editor. The browser does not keep them either, so a table is opened again after the page was loaded again.
- **An engine of its own in the page.** Fits had no room in the larger engine or in the one for explanations, so `run/fit.wasm` is loaded only for them.
- **Much larger** means for data that only checks: more than twice the error of the fitted data, and more than chance explains by the ratio of variances.
- **Limits of the editor:** 16 MB of tables, 40 columns shown, 100,000 measured values, and always 95 percent for the intervals. The command has more room.

## Risks / Trade-offs

- Files differ in separators, decimal commas and times. A preview shows what was understood before anything is computed.
- Measured inputs are samples. They are joined by straight lines, and the documentation says what this does to fast inputs.
- Long measurements are slow in a browser. The editor shows the progress and a limit, and names the command for more.
