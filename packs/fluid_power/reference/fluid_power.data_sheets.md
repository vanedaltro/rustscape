<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# fluid\_power.data\_sheets

## `accumulator_size`

Size of an accumulator from what it has to give
Finds the volume of the gas for fluid\_power.storage.accumulator that gives the volume V\_use of liquid
between the absolute pressures p\_high and p\_low, if it is charged to the absolute pressure p\_gas without liquid.
exponent is 1 if it is filled and emptied slowly, and 1.4 if both happen quickly.

**Equations:** V\_gas = V\_use/((p\_gas/p\_low)^(1/exponent) - (p\_gas/p\_high)^(1/exponent)).
The numbers contradict each other if p\_gas is above p\_low, because the accumulator is empty before then.

```scape
V_gas = accumulator_size(V_use, p_gas, p_low, p_high, exponent)
```

## `area_from_cv`

Area of an opening from its flow coefficient Cv
Cv is the flow of water in US gallons for each minute at a pressure difference of 1 psi, a number
without a unit in data sheets. It is 1.156 times Kv.

**Equations:** those of fluid\_power.data\_sheets.area\_from\_flow, with water of 1000 kg/m^3.

```scape
area = area_from_cv(Cv, Cd, port_area)
```

## `area_from_flow`

Area of an opening from one point of its curve
Finds the area for the valves of this package from a volume flow q at the pressure difference dp and
the density rho. If the curve of a directional valve holds for the way there and back, dp is half of it.

**Equations:** with K = q/sqrt(2 dp/rho), area = K/sqrt(Cd^2 + (K/port\_area)^2), which turns the
equation of foundation.fluid.liquid\_orifice round, for a flow that is not laminar.

```scape
area = area_from_flow(q, dp, rho, Cd, port_area)
```

## `area_from_kv`

Area of an opening from its flow coefficient Kv
Kv is the flow of water in m^3/h at a pressure difference of 1 bar, a number without a unit
in data sheets.

**Equations:** those of fluid\_power.data\_sheets.area\_from\_flow, with water of 1000 kg/m^3.

```scape
area = area_from_kv(Kv, Cd, port_area)
```

## `motor_losses`

Losses of a hydraulic motor from the numbers of its data sheet
Finds the coefficients of leak and friction for the motors of this package, so that a motor with
full displacement has both efficiencies at the pressure difference dp, the speed w, the kinematic
viscosity nu and the density rho. viscous\_share is the part of the friction that comes from the viscosity,
which data sheets rarely tell; 0.3 is typical.

**Equations:** efficiency\_mechanical = efficiency\_total/efficiency\_volumetric,
leakage = (1/efficiency\_volumetric - 1) mu w/dp, and with loss = 1 - efficiency\_mechanical,
drag = viscous\_share loss dp/(mu w) and friction = (1 - viscous\_share) loss.
The numbers contradict each other if the total efficiency is above the volumetric one.

```scape
[leakage, drag, friction] = motor_losses(displacement, dp, w, nu, rho, efficiency_volumetric, efficiency_total, viscous_share)
```

## `oil_viscosity`

Viscosity of an oil at any temperature from those at 40 degC and 100 degC
Data sheets of oils give the kinematic viscosity at these two temperatures.

**Equations:** log10(log10(nu + 0.7)) = a - b log10(T), with nu in mm^2/s and T in kelvin, after C. Walther and
ASTM D341. a and b follow from the two points. T can be an array.
The formula holds for mineral oils above 2 mm^2/s. Numbers that rise with the temperature are refused.

```scape
nu = oil_viscosity(nu_40, nu_100, T)
```

## `pneumatic_flow`

Sonic conductance and critical pressure ratio from two flows
Finds the values for the pneumatic valves of this package from two points of a data sheet: q\_free, the
largest flow at the absolute pressure p\_free if the air leaves freely, and q at the absolute pressures
p\_1 before and p\_2 behind the valve, such as the nominal flow from 7 bar to 6 bar. Both flows are volumes of
air at 1 bar and 20 degC, as data sheets give them, and the air is at 20 degC.

**Equations:** C = q\_free/p\_free. With w = sqrt(1 - (q/(C p\_1))^2) and r = p\_2/p\_1, b = (r - w)/(1 - w).
The numbers contradict each other if q is more than C allows at p\_1, or if b is not between 0 and 1.

```scape
[C, b] = pneumatic_flow(q_free, p_free, q, p_1, p_2)
```

## `pump_losses`

Losses of a pump from the numbers of its data sheet
Finds the coefficients of leak and friction for the pumps of this package, so that a pump with full
displacement has both efficiencies at the pressure difference dp, the speed w, the kinematic
viscosity nu and the density rho. viscous\_share is the part of the friction that comes from the viscosity,
which data sheets rarely tell; 0.3 is typical.

**Equations:** efficiency\_mechanical = efficiency\_total/efficiency\_volumetric,
leakage = (1 - efficiency\_volumetric) mu w/dp, and with loss = 1/efficiency\_mechanical - 1,
drag = viscous\_share loss dp/(mu w) and friction = (1 - viscous\_share) loss.
The numbers contradict each other if the total efficiency is above the volumetric one.

```scape
[leakage, drag, friction] = pump_losses(displacement, dp, w, nu, rho, efficiency_volumetric, efficiency_total, viscous_share)
```

## `solenoid_coil`

Coil of a solenoid from the numbers of its data sheet
Finds the values for fluid\_power.control.solenoid\_coil. V is the rated voltage and P the power that the
coil then takes. F\_start is the force at the start of the stroke and F\_end the one at its end, both with
the rated current.

**Equations:** R\_coil = V^2/P and the current i = P/V. The force falls with the square of the gap, so g\_rest =
stroke/(sqrt(F\_end/F\_start) - 1), and L\_closed = 2 F\_end g\_rest/i^2.
The numbers contradict each other if the force does not grow along the stroke.

```scape
[R_coil, L_closed, g_rest] = solenoid_coil(V, P, F_start, F_end, stroke)
```

## `spool_dynamics`

Dynamics of a spool from its frequency response
Finds natural frequency and damping ratio for fluid\_power.control.spool. f\_amplitude is the frequency at which the
amplitude has fallen to 0.707 of that of slow commands (-3 dB), and f\_phase the one at which the
position lags by 90 degrees.

**Equations:** a system of second order lags by 90 degrees at its natural frequency, so f\_n = f\_phase. With
r = f\_amplitude/f\_phase, damping = sqrt(2 - (1 - r^2)^2)/(2 r).
The numbers contradict each other if r is above 1.55, which no damping gives.

```scape
[f_n, damping] = spool_dynamics(f_amplitude, f_phase)
```
