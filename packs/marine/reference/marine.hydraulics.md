<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# marine.hydraulics

## `take_off`

Hydraulic power take-off
A cylinder between R and C pumps oil through four check valves into an accumulator with a high pressure. From
there a motor with a generator takes an even flow, and the oil returns to an accumulator with a low pressure. The generator gives its power at p and n.

**Assumptions:** the oil keeps its temperature. The pipes are short: each side of the cylinder has one, which is a volume V\_line without friction. The cylinder has a rod on one
side, so both strokes push with different forces. The volume that the rod takes comes from the low accumulator.

**Equations:** those of its parts. Once the pressures are even, the force on the body has almost the same size at any speed, about
(p\_high - p\_low) times the area of the piston, as dry friction does. The mean flow into the motor is the mean
speed times the mean area, less the leaks.
Energy: the body gives absorbed. The accumulators, the shaft and the oil store some of it, and delivered leaves at p and n. heat is the
power of all losses, without those of the stops of the cylinder and with the heat that the gas gives to its surroundings.
Limits: the check valves open little by little and make no events. If the sea becomes too strong, the relief valve opens
and its flow is lost. A small sea does not overcome the pressure, and the body then hardly moves the cylinder.
The run warns when the piston meets an end of the cylinder.
The low accumulator needs enough oil at the start to fill the high one. The run warns when it is empty. If the pressure then falls
further, or if the cylinder moves faster than the check valves can fill it, the run stops because the pressure is below the range of the oil.
The pressures at the start follow from p\_high\_start and p\_low\_start, and nothing else has to be guessed. x\_start must be the position
of the body.
The default values are round numbers for marine.bodies.round\_float in waves with a height of 2 m, not those of a product.

![Parts and connections of `take_off`](diagrams/marine.hydraulics.take_off.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.translational.translational` | R |
| `C` | `foundation.mechanical.translational.translational` | C |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | Share of the displacement of the motor, u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `x` | `m` | Position of the rod, zero in the middle, x |
| `p_high` | `Pa` | Pressure in front of the motor, absolute, ph |
| `p_low` | `Pa` | Pressure behind it, absolute, pl |
| `w` | `rad/s` | Speed of the motor, w |
| `absorbed` | `W` | Power that the body gives to the rod, Pm |
| `delivered` | `W` | Power that leaves at p and n, Pe |
| `heat` | `W` | Power of the losses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `bore` | `200` | `mm` | Diameter of the piston |
| `rod` | `90` | `mm` | Diameter of the rod |
| `stroke` | `4` | `m` | Distance between the ends of the cylinder |
| `friction` | `3` | `kN` | Friction of the seals of the cylinder |
| `leak` | `0.5` | `ml/(s*bar)` | Flow past the piston for each pressure difference |
| `area_valve` | `2000` | `mm^2` | Area of each check valve |
| `V_line` | `5` | `l` | Volume of the pipe between each side of the cylinder and its valves |
| `V_high` | `300` | `l` | Volume of the gas in the high accumulator without oil |
| `p_gas_high` | `50` | `bar` | Absolute pressure of the gas then |
| `V_low` | `300` | `l` | Volume of the gas in the low accumulator without oil |
| `p_gas_low` | `5` | `bar` | Absolute pressure of the gas then |
| `p_high_start` | `80` | `bar` | Pressure in the high accumulator at the start |
| `p_low_start` | `10` | `bar` | Pressure in the low accumulator at the start |
| `p_relief` | `200` | `bar` | Pressure difference at which the relief valve begins to open |
| `displacement` | `400` | `cm^3/rev` | Displacement of the motor |
| `inertia` | `5` | `kg*m^2` | Inertia of motor and generator |
| `w_start` | `1000` | `rpm` | Speed of the shaft at the start |
| `K` | `3` | `V*s/rad` | Volts of the generator for each radian per second |
| `R_winding` | `0.1` | `Ohm` | Resistance of its winding |
| `L` | `5` | `mH` | Inductance of its winding |
| `drag` | `0.02` | `N*m*s/rad` | Friction of its bearings and the air |
| `x_start` | `0` | `m` | Position at the start |

| Part | Component | Meaning |
| --- | --- | --- |
| `oil` | `fluid_power.liquids.oil` | at(1, 5) |
| `cylinder` | `fluid_power.cylinders.cylinder` | at(1, 3) |
| `push` | `foundation.mechanical.sensors.force` | at(0, 3) |
| `way` | `foundation.mechanical.sensors.translational_motion` | at(0, 1) |
| `line_A` | `foundation.isothermal_liquid.elements.constant_volume_chamber` | at(2, 2) |
| `line_B` | `foundation.isothermal_liquid.elements.constant_volume_chamber` | at(2, 4) |
| `suck_A` | `fluid_power.valves.check_valve` | at(3, 4) |
| `suck_B` | `fluid_power.valves.check_valve` | at(4, 4) |
| `press_A` | `fluid_power.valves.check_valve` | at(3, 2) |
| `press_B` | `fluid_power.valves.check_valve` | at(4, 2) |
| `high` | `fluid_power.storage.accumulator` | at(5, 1) |
| `low` | `fluid_power.storage.accumulator` | at(5, 5) |
| `relief` | `fluid_power.valves.relief_valve` | at(5, 3) turn(90) |
| `motor` | `fluid_power.machines.variable_motor` | at(6, 3) |
| `generator` | `electrical.machines.dc_permanent_magnet` | at(7, 3) |

Equations:

```scape
connections
    connect(R, push.R, way.R);
    connect(push.C, cylinder.R);
    connect(C, cylinder.C, way.C);
    connect(cylinder.A, line_A.A, suck_A.B, press_A.A);
    connect(cylinder.B, line_B.A, suck_B.B, press_B.A);
    connect(press_A.B, press_B.B, high.A, relief.A, motor.A);
    connect(oil.A, suck_A.A, suck_B.A, low.A, relief.B, motor.B);
    connect(u, motor.u);
    connect(motor.R, generator.R);
    connect(motor.C, generator.C, *);
    connect(generator.p, p);
    connect(generator.n, n);
end

equations
    assert(p_high_start > p_gas_high && p_gas_high > {0, 'Pa'}, 'p_high_start must be greater than p_gas_high, and this greater than 0 Pa');
    assert(p_low_start > p_gas_low && p_gas_low > {0, 'Pa'}, 'p_low_start must be greater than p_gas_low, and this greater than 0 Pa');
    assert(p_high_start >= p_low_start, 'p_high_start must not be less than p_low_start');
    assert(friction >= {0, 'N'}, 'friction must be 0 N or more');
    assert(abs(way.P) <= stroke / 2, 'the piston meets an end of the cylinder', Action = simscape.enum.assert.action.warn);
    assert(low.V_liquid > {0, 'l'}, 'the low accumulator is empty, so the cylinder fills with bubbles; begin with more oil', Action = simscape.enum.assert.action.warn);
    x == way.P;
    p_high == high.p;
    p_low == low.p;
    w == generator.w;
    absorbed == push.F * way.V;
    delivered == -generator.v * generator.i;
    heat == cylinder.heat + suck_A.heat + suck_B.heat + press_A.heat + press_B.heat + high.heat + low.heat + relief.heat + motor.heat + generator.loss;
end
```
