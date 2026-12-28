# Add common parts for mechanics, piping and circuits

## Why

The packages have parts for drives, hydraulics, pneumatics, energy and small motors. Everyday parts between these fields are still missing: a gas spring or a crank, a pump with its curve or a mixing valve, a transistor or an optocoupler. Users notice such gaps first, because these parts are in almost every machine.

## What Changes

- A package `mechanics` with springs, dampers, linkages, cams, ropes and mounts.
- A package `piping` with pumps, fans, valves, pipes, tanks and heating circuits.
- The package `electronics` gets semiconductors, analog and digital circuits, real passive parts and converters.
- Each part can be filled from the numbers of a data sheet where data sheets have them.

## Capabilities

### New Capabilities

- `mechanics-pack`: parts that turn, guide, store and damp motion
- `piping-pack`: parts for the transport of liquids, gases and heat in buildings and plants
- `circuit-parts`: parts for electronic circuits at the level of a circuit board

### Modified Capabilities

None.

## Impact

- New packages in `packs/`, their tests, reference pages and the list of parts in the model editor
- The program of the model editor carries all packages and is close to its limit of size, so they may have to become files that are loaded when needed
