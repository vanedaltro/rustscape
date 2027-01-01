# Electric drives for aircraft

## Why

Whoever designs a quadcopter, an electric aeroplane or a VTOL drone asks how long the battery lasts, how hot motor and speed controller get, and whether the motor keeps its thrust when the battery is almost empty. Flight simulators answer this with simple motors and batteries, because they have to be fast. rustscape has the parts for detailed answers: a brushless motor, a bridge with six steps, a propeller and cells with heat and wear. What joins them into a drive, and the losses that decide the flight time, are missing.

## What Changes

- A package `propulsion` with motors that have losses in iron and heat, speed controllers with throttle and limits, cells for high currents, and propellers in thin air.
- Whole drives from battery to thrust for a quadcopter, an aeroplane and a VTOL aircraft, run over a flight given as a table.
- A way to the simple models of flight simulators: curves of a detailed drive as tables, and the few numbers of a simple motor and battery that follow them best.

## Capabilities

### New Capabilities

- `propulsion-pack`: electric drives for aircraft from the battery to the thrust
- `drive-reference`: curves and simple parameters of a detailed drive for use in other simulators

### Modified Capabilities

None.

## Impact

- A new package in `packs/`, its tests, reference pages, examples and a tutorial
- No flight simulator: no motion of a whole aircraft, wings, flight control, files of JSBSim or MuJoCo, and no link to PX4 or ArduPilot. The project [rustaerial](https://github.com/vanedaltro/rustaerial) does that
- The engine changes only where a fault is found
