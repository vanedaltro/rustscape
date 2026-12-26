<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Magnetic parts

Networks of magnetic potentials and fluxes, with windings that join them to electrical circuits and air gaps that turn flux into force.

- The flux is positive if it enters at the first port, `N`. The potential is that of `N` relative to `S`.
- A flux source drives its flux from `N` to `S` *through itself*, so the flux enters the rest of the network at `S`.
- A value that makes no physical sense is an error. The message has the name of the parameter and the valid range.
- Every separate network needs a reference.
- Magnetic potential times flux is an energy and not a power. What enters a part is its potential times the rate of its flux, and energy accounts count that: a winding passes on all that enters, a reluctance stores it in its field, and an actuator turns some of it into work.
- A signal that changes a gap does work on the field. A signal carries no energy, so in energy accounts this work appears as a loss or a gain of the part.

## `foundation.magnetic`

### `magnetic`

**Magnetic.** Magnetomotive force drives flux. Connected poles share one magnetic potential, and the fluxes into a junction add up to zero. Potential times flux is an energy and not a power: a part takes up energy at the rate of its magnetomotive force times the change of its flux.

| Variable | Kind | Unit |
|---|---|---|
| `mmf` | potential | `A` |
| `phi` | flow |  |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `mu0` | `4*pi*1e-7` | `Wb/(m*A)` | Permeability of vacuum |

## `foundation.magnetic.elements`

### `elements.electromagnetic_converter`

**Electromagnetic converter.** The ideal core of a winding: current gives magnetomotive force, and a changing flux gives voltage. A positive current from p to n raises N above S, so that flux leaves the winding at N.

**Assumptions:** every turn holds the whole flux. No resistance, no stray field and no eddy currents. The converter stores nothing; what enters electrically leaves magnetically. The flux at the start is zero unless another value is given or the circuit does not allow it.

**Equations:** mmf = n\_turns i and v = -n\_turns dphi/dt, where phi is the flux from N through the winding to S (Faraday's law).

| Port | Kind | Domain or unit |
|---|---|---|
| `p` | node | `foundation.electrical.electrical` |
| `n` | node | `foundation.electrical.electrical` |
| `N` | node | `foundation.magnetic.magnetic` |
| `S` | node | `foundation.magnetic.magnetic` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `n_turns` | `100` |  | Number of turns |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `shorted` | | | Some turns touch each other. Their own current is neglected. |
| `shorted.share` | `0.1` |  | Share of the turns that is bridged |

Example: [Winding on a core with an air gap](#winding-on-a-core-with-an-air-gap)

### `elements.fundamental_reluctance`

**Reluctance with a given value.** The magnetomotive force is proportional to the flux. The field stores energy.

**Assumptions:** no saturation, no hysteresis and no eddy currents.

**Equations:** mmf = R phi. The energy is R phi^2 / 2.

| Port | Kind | Domain or unit |
|---|---|---|
| `N` | node | `foundation.magnetic.magnetic` |
| `S` | node | `foundation.magnetic.magnetic` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `R` | `1e6` | `A/Wb` | Reluctance |

Example: [Sources of potential and flux](#sources-of-potential-and-flux)

### `elements.reference`

**Magnetic reference.** Holds its pole at the magnetic potential zero. Every magnetic circuit needs one at any place, because only differences of the potential matter.

**Assumptions:** takes any flux.

**Equations:** mmf = 0

| Port | Kind | Domain or unit |
|---|---|---|
| `N` | node | `foundation.magnetic.magnetic` |

Example: [Force of a lifting magnet](#force-of-a-lifting-magnet)

### `elements.reluctance`

**Reluctance of a piece of material or an air gap.** The magnetomotive force is proportional to the flux. The field stores energy.

**Assumptions:** the flux is spread evenly over the area. No saturation, no hysteresis, no eddy currents and no stray field.

**Equations:** mmf = R phi with R = len/(mu0 mu\_r area). The energy is R phi^2 / 2.

| Port | Kind | Domain or unit |
|---|---|---|
| `N` | node | `foundation.magnetic.magnetic` |
| `S` | node | `foundation.magnetic.magnetic` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `len` | `10` | `mm` | Length of the path along the flux |
| `area` | `100` | `mm^2` | Area across the flux |
| `mu_r` | `1` |  | Permeability relative to vacuum |

Example: [Winding on a core with an air gap](#winding-on-a-core-with-an-air-gap)

### `elements.reluctance_force_actuator`

**Reluctance force actuator.** An air gap between a fixed part C and a moving part R. The field pulls the parts together. The gap opens when R moves forward against C.

**Assumptions:** the flux is spread evenly over the area and there is no stray field. The actuator has neither mass nor an end stop, which other parts can add. A gap below x\_min counts as x\_min and gives no force.

**Equations:** dx/dt = v, mmf = x/(mu0 mu\_r area) phi and f = phi^2/(2 mu0 mu\_r area), where v is the velocity of R relative to C and f the force from R to C. The field stores mmf phi/2.

| Port | Kind | Domain or unit |
|---|---|---|
| `N` | node | `foundation.magnetic.magnetic` |
| `S` | node | `foundation.magnetic.magnetic` |
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `area` | `100` | `mm^2` | Area across the flux |
| `mu_r` | `1` |  | Permeability in the gap relative to vacuum |
| `x_min` | `1` | `um` | Smallest gap |

Example: [Force of a lifting magnet](#force-of-a-lifting-magnet)

### `elements.saturating_reluctance`

**Reluctance of a saturating material.** The flux density follows a table over the field strength. Between its points it changes linearly, and beyond them the last line goes on.

**Assumptions:** the flux is spread evenly over the area. The material behaves alike in both directions, without hysteresis and eddy currents.

**Equations:** mmf = H len, phi = B(H) area and B(-H) = -B(H). The energy is len area times the integral of H dB.

| Port | Kind | Domain or unit |
|---|---|---|
| `N` | node | `foundation.magnetic.magnetic` |
| `S` | node | `foundation.magnetic.magnetic` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `len` | `100` | `mm` | Length of the path along the flux |
| `area` | `100` | `mm^2` | Area across the flux |
| `H_table` | `[0, 100, 200, 400, 1000, 4000, 20000]` | `A/m` | Field strengths, from 0 upwards |
| `B_table` | `[0, 0.6, 1, 1.3, 1.5, 1.7, 2]` | `T` | Flux densities at them |

Example: [Force of a lifting magnet](#force-of-a-lifting-magnet)

### `elements.smooth_reluctance_force_actuator`

**Reluctance force actuator, smooth.** Like reluctance\_force\_actuator, but the force fades out gradually where the gap closes. There are no events, which suits fixed steps.

**Assumptions:** as for reluctance\_force\_actuator. The effective gap g stays above x\_min and approaches x far from it, within a few widths.

**Equations:** dx/dt = v, mmf = g/(mu0 mu\_r area) phi and f = phi^2/(2 mu0 mu\_r area) dg/dx, where g = x\_min + w ln(1 + exp(u)) and u = (x - x\_min)/w. The field stores mmf phi/2.

| Port | Kind | Domain or unit |
|---|---|---|
| `N` | node | `foundation.magnetic.magnetic` |
| `S` | node | `foundation.magnetic.magnetic` |
| `R` | node | `foundation.mechanical.translational.translational` |
| `C` | node | `foundation.mechanical.translational.translational` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `area` | `100` | `mm^2` | Area across the flux |
| `mu_r` | `1` |  | Permeability in the gap relative to vacuum |
| `x_min` | `1` | `um` | Smallest gap |
| `w` | `10` | `um` | Width of the change |

Example: [Force of a lifting magnet](#force-of-a-lifting-magnet)

### `elements.variable_reluctance`

**Variable reluctance.** An air gap whose length is given by the signal x.

**Assumptions:** as for reluctance. Whoever changes the gap does the work that this needs, which is phi^2/2 dR/dt; use reluctance\_force\_actuator if the motion belongs to the model. In energy accounts this work appears as a loss or gain, because the signal carries no energy. Below len\_min the length stays at len\_min.

**Equations:** mmf = R phi with R = max(x, len\_min)/(mu0 mu\_r area). The energy is R phi^2 / 2.

| Port | Kind | Domain or unit |
|---|---|---|
| `N` | node | `foundation.magnetic.magnetic` |
| `S` | node | `foundation.magnetic.magnetic` |
| `x` | input | `mm` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `len_min` | `1` | `um` | Smallest length |
| `area` | `100` | `mm^2` | Area across the flux |
| `mu_r` | `1` |  | Permeability relative to vacuum |

Example: [Sources of potential and flux](#sources-of-potential-and-flux)

## `foundation.magnetic.sensors`

### `sensors.flux`

**Flux sensor.** The signal PHI is the flux that passes the sensor from N to S.

**Assumptions:** there is no magnetomotive force across the sensor.

**Equations:** mmf = 0 and PHI = phi

| Port | Kind | Domain or unit |
|---|---|---|
| `N` | node | `foundation.magnetic.magnetic` |
| `S` | node | `foundation.magnetic.magnetic` |
| `PHI` | output | `Wb` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `Wb` | Added to it |

Example: [Winding on a core with an air gap](#winding-on-a-core-with-an-air-gap)

### `sensors.mmf`

**Sensor of magnetomotive force.** The signal MMF is the magnetic potential of N above S.

**Assumptions:** no flux passes the sensor.

**Equations:** phi = 0 and MMF = mmf

| Port | Kind | Domain or unit |
|---|---|---|
| `N` | node | `foundation.magnetic.magnetic` |
| `S` | node | `foundation.magnetic.magnetic` |
| `MMF` | output | `A` |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `no_signal` | | | The signal is zero, as with a broken wire |
| `stuck` | | | The signal is as before, whatever happens |
| `biased` | | | The signal has a wrong scale and a wrong zero |
| `biased.gain` | `1.1` |  | Factor for the signal |
| `biased.offset` | `0` | `A` | Added to it |

Example: [Winding on a core with an air gap](#winding-on-a-core-with-an-air-gap)

## `foundation.magnetic.sources`

### `sources.controlled_flux`

**Flux source controlled by a signal.** Drives the flux that the signal phiT gives from N to S through itself. The flux enters the rest of the circuit at S.

**Assumptions:** no leakage.

**Equations:** phi = phiT

| Port | Kind | Domain or unit |
|---|---|---|
| `N` | node | `foundation.magnetic.magnetic` |
| `S` | node | `foundation.magnetic.magnetic` |
| `phiT` | input | `Wb` |

Example: [Sources of potential and flux](#sources-of-potential-and-flux)

### `sources.controlled_mmf`

**Magnetomotive force source controlled by a signal.** Holds N above S by the magnetomotive force that the signal mmfT gives.

**Assumptions:** no inner reluctance.

**Equations:** mmf = mmfT

| Port | Kind | Domain or unit |
|---|---|---|
| `N` | node | `foundation.magnetic.magnetic` |
| `S` | node | `foundation.magnetic.magnetic` |
| `mmfT` | input | `A` |

Example: [Sources of potential and flux](#sources-of-potential-and-flux)

### `sources.flux`

**Constant flux source.** Drives a fixed flux from N to S through itself. The flux enters the rest of the circuit at S.

**Assumptions:** no leakage. The flux may be negative.

**Equations:** phi = phi0

| Port | Kind | Domain or unit |
|---|---|---|
| `N` | node | `foundation.magnetic.magnetic` |
| `S` | node | `foundation.magnetic.magnetic` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `phi0` | `0.1` | `mWb` | Flux |

Example: [Sources of potential and flux](#sources-of-potential-and-flux)

### `sources.mmf`

**Constant magnetomotive force source.** Holds N above S by a fixed magnetomotive force at any flux, as a permanent magnet does together with a reluctance.

**Assumptions:** no inner reluctance.

**Equations:** mmf = mmf0

| Port | Kind | Domain or unit |
|---|---|---|
| `N` | node | `foundation.magnetic.magnetic` |
| `S` | node | `foundation.magnetic.magnetic` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `mmf0` | `100` | `A` | Magnetomotive force |

| Fault | Default | Unit | Meaning |
|---|---|---|---|
| `weakened` | | | The magnet lost a part of its strength |
| `weakened.share` | `0.8` |  | Strength that is left, as a share |

Example: [Force of a lifting magnet](#force-of-a-lifting-magnet)

## Examples

### Winding on a core with an air gap

```scape
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;
import foundation.magnetic.elements.electromagnetic_converter;
import foundation.magnetic.elements.reference as pole;
import foundation.magnetic.elements.reluctance;
import foundation.magnetic.sensors.*;

component core_with_gap
% Winding on a core with an air gap
% Most of the 100 A turns are needed for the gap, although it is much shorter
% than the way through the iron.
  components
    supply = dc_voltage(v0 = {10, 'V'});
    wire = resistor(R = {50, 'Ohm'});
    winding = electromagnetic_converter(n_turns = 500);
    iron = reluctance(len = {200, 'mm'}, mu_r = 1000);
    gap = reluctance(len = {1, 'mm'});
    core_flux = flux;
    over_gap = mmf;
    ground = reference;
    zero = pole;
  end
  connections
    connect(supply.p, wire.p);
    connect(wire.n, winding.p);
    connect(winding.n, supply.n, ground.V);
    connect(winding.N, core_flux.N);
    connect(core_flux.S, iron.N);
    connect(iron.S, gap.N, over_gap.N);
    connect(gap.S, over_gap.S, winding.S, zero.N);
  end
end
```

After 10 ms, `core_flux.PHI` is 0.01047 mWb and `over_gap.MMF` is 83.3 A.

### Force of a lifting magnet

```scape
import foundation.magnetic.elements.*;
import foundation.magnetic.sources.mmf;

component lifting_magnet
% Force of a lifting magnet
% An iron core that begins to saturate, and an air gap of 1 mm that is held
% open. The force follows from the flux density of 0.98 T. The form without
% events gives the same as long as the gap is open.
  components
    drive1 = mmf(mmf0 = {800, 'A'});
    iron1 = saturating_reluctance;
    event_form = reluctance_force_actuator;
    drive2 = mmf(mmf0 = {800, 'A'});
    iron2 = saturating_reluctance;
    smooth_form = smooth_reluctance_force_actuator;
    zero = reference;
  end
  connections
    connect(drive1.N, iron1.N);
    connect(iron1.S, event_form.N);
    connect(event_form.S, drive1.S, zero.N);
    connect(drive2.N, iron2.N);
    connect(iron2.S, smooth_form.N);
    connect(smooth_form.S, drive2.S, zero.N);
    connect(event_form.R, event_form.C, smooth_form.R, smooth_form.C, *);
  end
end
```

After 1 ms, `event_form.f` is 38.27 N and `smooth_form.f` is 38.27 N.

### Sources of potential and flux

```scape
import foundation.magnetic.elements.*;
import foundation.magnetic.sensors.flux as flux_meter;
import foundation.magnetic.sensors.mmf as mmf_meter;
import foundation.magnetic.sources.*;
import foundation.signal.sources.constant;

component magnetic_sources
% Sources of potential and flux
% Two potentials in a row drive a flux through a reluctance, and two fluxes
% side by side cross an air gap whose length is a signal.
  components
    steady = mmf(mmf0 = {100, 'A'});
    order = constant(c = {50, 'A'});
    driven = controlled_mmf;
    path = fundamental_reluctance(R = {1e6, 'A/Wb'});
    through = flux_meter;
    fixed = flux(phi0 = {0.1, 'mWb'});
    wanted = constant(c = {0.1, 'mWb'});
    pushed = controlled_flux;
    length = constant(c = {1, 'mm'});
    gap = variable_reluctance;
    across = mmf_meter;
    zero = reference;
  end
  connections
    connect(order.y, driven.mmfT);
    connect(steady.N, driven.S);
    connect(driven.N, path.N);
    connect(path.S, through.N);
    connect(through.S, steady.S, zero.N);
    connect(wanted.y, pushed.phiT);
    connect(length.y, gap.x);
    connect(fixed.S, pushed.S, gap.N, across.N);
    connect(fixed.N, pushed.N, gap.S, across.S, zero.N);
  end
end
```

After 1 ms, `through.PHI` is 0.150 mWb and `across.MMF` is 1592 A.
