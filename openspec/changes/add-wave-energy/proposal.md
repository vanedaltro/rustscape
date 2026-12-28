# Wave energy converters

## Why

A wave energy converter joins waves, floating bodies, moorings, hydraulics or a generator, and control. [WEC-Sim](https://github.com/WEC-Sim/WEC-Sim) simulates this, but needs MATLAB, Simulink and Simscape. This engine has the mechanics, the hydraulics, the machines, and the search for the best design already. What is missing is the water.

## What Changes

- Regular and irregular waves, from known spectra or from measurements.
- Coefficients of floating bodies are read from the files of WEC-Sim, Capytaine, NEMOH, WAMIT and Aqwa, and are checked for values that no body can have.
- Bodies in water have buoyancy, wave forces, added mass, the memory of the water, forces between bodies, and drag.
- A package `marine` has converters with their power take-off, control and moorings.
- Studies give the power for each sea state and the energy of a year at a site.

## Capabilities

### New Capabilities

- `wave-energy`: waves, forces of water on bodies, moorings, and converters with their power take-off

### Modified Capabilities

None.

## Impact

- Affected code: the crate for mechanisms, a new crate for coefficients of bodies in water, the command line, the languages, the view of motions, and a new package of parts
- Examples and coefficients of WEC-Sim are used under Apache-2.0 with their notices. Its program is not translated: equations come from the published papers
- The copy of MoorDyn that WEC-Sim names is under the GPL and is not used. The original, under BSD-3-Clause, can serve for comparison
