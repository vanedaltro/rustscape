# Fit a model to a measurement

## Why

A model is trusted when it agrees with a measurement. The engine can fit parameters already, but only for people who write a program: they read the file, convert units, name the columns and draw the comparison themselves.

## What Changes

- A user gives a table of measurements, says which column is which variable, and chooses the uncertain parameters.
- The model editor shows measured and simulated curves together, fits, and says how certain each parameter is.
- A new command `rustscape fit` does the same from files, so that a fit can be repeated.
- The values that were found are written into the text of the model when the user wants it.

## Capabilities

### New Capabilities

- `measurement-fitting`: compares runs with measured tables and fits parameters to them, in the model editor and on the command line

### Modified Capabilities

None.

## Impact

- Affected code: the module `session`, the command line, the browser engine and the model editor
- Languages keep their `fit`. Reading tables is in Rust, the command and the editor; other languages use their own means for it
