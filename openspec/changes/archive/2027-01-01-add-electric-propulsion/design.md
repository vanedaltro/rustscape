# Design

## Context

These parts exist and are used, not written again:

| Part | Where | What it lacks for a drive in the air |
|---|---|---|
| Brushless motor with a voltage like a trapezoid | `electronics.motors.brushless` | Losses in iron, a temperature, a rotor whose position is found without sensors |
| Bridge with six steps, averaged and with pulses | `electronics.drivers.six_step_bridge` | Throttle, limits of current and voltage, losses of switching, a temperature |
| Machine with sine waves and its control | `vehicle.drives.traction_drive` | Its size and defaults are those of a car |
| Propeller with curves over the advance ratio | `driveline.loads.propeller` | Air that changes with height, a dependence on the speed of the tips |
| Cell with heat and wear | `battery.cells.cell` | Values for lithium polymer cells at high currents |
| Fit to measurements | `rustscape fit` | Nothing |

rustaerial, a flight simulator in Rust, takes for a motor its speed for each volt, resistance, current without load and largest current; for a battery the number of cells, capacity and resistance; and for a propeller its diameter and coefficients over the advance ratio. Its cells have a straight line from 4.2 V to 3.2 V, and its speed controller has no losses. It steps thousands of copies in under a microsecond each, so it cannot use this engine while it flies.

## Goals / Non-Goals

**Goals:**

- Flight time, temperatures and thrust at the end of a flight, with the share of each loss.
- The error of a simple model of the same drive as a number, so that others know when it is good enough.

**Non-Goals:**

- A second flight simulator. Speed, height and thrust over time come from a table, or from another program.
- Flow around blades and wings. A propeller has measured or given curves.
- Names or data of products, as in all packages. Defaults are typical values of our own.
- A link to rustaerial while it runs. It gets files.

## Decisions

- **A package of its own.** The parts need `electronics`, `driveline`, `battery` and `electrical` at once, and none of these should need the others for it.
- **Three depths with the same ports,** as in `vehicle.drives`: averages for a whole flight, commutation for ripple and currents, and pulses for losses and the voltage at the capacitor. Tests say how far they agree.
- **Losses are parts of their own:** winding, iron, bearings, conduction, switching and battery. Each has its own output, so that a flight ends with an account.
- **The control of a speed controller is a model of what is usual,** with six steps or sine waves, a limit of current, a lowest voltage and a ramp of the throttle. It does not copy the program of any product.
- **A flight is a table** of time, thrust or throttle, air speed and height. The air follows from the height by the International Standard Atmosphere.
- **Simple values are found with the existing fit.** The simple motor and battery are models in Scape with the same equations as those of rustaerial, so `rustscape fit` finds their numbers and says how certain they are. The rest of the error stays visible.
- **Tables as text.** They use CSV with units in the first line and the columns `J`, `CT` and `CP` for propellers, which rustaerial reads today. A better curve for its cells needs a change there first.

## Risks / Trade-offs

- Public measurements of whole drives with a licence that allows their use are rare. If none is found, the parts are checked one by one, and the page says that no whole drive was compared with a measurement.
- Loss in iron from two numbers of a data sheet is a rough model. The page gives the range in which it was compared.
- Pulses over a whole flight take far too long. The tutorial shows how a few short runs give the values for the averaged model.
- The form of rustaerial's files can still change. Only one test and one page depend on it.
