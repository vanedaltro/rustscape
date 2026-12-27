# Models and results in notebooks

## Why

Many engineers and students work in Jupyter. There a model is only a line of text today, and its motion is a file to be opened elsewhere. A notebook that shows the diagram, the curves and the machine in motion can be read, taught with and shared.

## What Changes

- Models show their diagram, results their curves and mechanisms their motion in the output of a cell, without other packages.
- An extra of the Python package shows a run while it goes on, with sliders for its inputs.
- Fits and searches for a design show their progress.

## Capabilities

### New Capabilities

- `notebook-view`: shows models, results and runs in notebooks

### Modified Capabilities

None.

## Impact

- Affected code: the Python package, and the page that shows motion
- The live view needs `anywidget` as an extra; the package itself still needs only NumPy
