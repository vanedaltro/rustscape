<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# piping.data\_sheets

## `bend_loss`

Loss coefficient of a smooth round bend
ratio is the radius of the bend, to the middle of the pipe, over the inner diameter. The friction along the bend is not in K.

**Equations:** K = f(angle) g(ratio), with f = 0.9 sin(angle) up to 70 degrees, 0.7 + 0.35 angle/90 degrees from 100 on and 1 at 90, and
g = 0.21 ratio^-2.5 below a ratio of 1 and 0.21/sqrt(ratio) above it (I. E. Idelchik, Handbook of Hydraulic Resistance). Between 70, 90 and 100
degrees f is a straight line.
Angles above 180 degrees, and ratios below 0.5, are refused.

```scape
K = bend_loss(angle, ratio)
```

## `expansion_vessel`

Size of an expansion vessel
contents is the volume of the water in the circuit, rho\_cold and rho\_hot are its densities when cold and at the highest temperature. p\_gas is the pressure of the gas without water and p\_end the
highest pressure wanted, both above that of the air p\_environment. reserve is the volume of water that the cold vessel holds, often 0.5 % of contents and at least 3 l.

**Equations:** with constant temperature of the gas, volume = (contents (rho\_cold/rho\_hot - 1) + reserve) (p\_end + p\_environment)/(p\_end - p\_gas), as in EN 12828.

```scape
volume = expansion_vessel(contents, rho_cold, rho_hot, p_gas, p_end, p_environment, reserve)
```

## `floor_resistance`

Resistance between pipe and screed of a heated floor from its data sheet
q is the heat flow to the room for each area, dT\_water the mean temperature of the water above that of the room, and R\_cover the resistance of the
covering for which both hold.

**Equations:** dT\_water = q (R\_pipe + R\_cover) + (q/8.92 W/m^2)^(1/1.1) K, with the curve of EN 1264-2 for the surface.

```scape
R_pipe = floor_resistance(q, dT_water, R_cover)
```

## `kv_from_flow`

Flow coefficient of a valve from one flow
flow is the volume flow at the pressure difference dp with a liquid of the density rho. The result is a number without a unit, the flow in m^3/h of water at 1 bar.

**Equations:** Kv = flow sqrt(1 bar/dp rho/1000 kg/m^3).

```scape
Kv = kv_from_flow(flow, dp, rho)
```

## `power_curve`

Power of a pump or fan from points
Finds the straight line power = zero + slope flow that is nearest to two or more points of the power at the shaft at the
nominal speed.

**Equations:** least squares.
Numbers are refused if the line misses a point by more than 10 % of the largest power, or if the power at zero flow is not positive.
The power of axial machines falls with the flow, and then slope is negative.

```scape
[zero, slope] = power_curve(flow, power)
```

## `pump_curve`

Curve of a pump or fan from points
Finds the parabola rise = zero + slope flow - bend flow^2 that is nearest to three or more points of the curve at the
nominal speed. flow has volume flows and rise the heads in m of a pump or the pressures of a fan.

**Equations:** the normal equations of least squares, solved with Cramer's rule. Three points are met exactly.
Numbers are refused if the parabola misses a point by more than 5 % of the largest rise, if it bends upwards, or if it gives
nothing at zero flow. Such curves, as of side channel pumps or of fans that stall, need another part.

```scape
[zero, slope, bend] = pump_curve(flow, rise)
```

## `radiator`

Heat flow and exponent of a radiator from two points
Q\_1 and Q\_2 are the heat flows at two mean temperature differences between water and room, such as 50 K and 30 K in a data sheet. dT\_n is that for which piping.heating.radiator takes Q\_n.

**Equations:** exponent = ln(Q\_1/Q\_2)/ln(dT\_1/dT\_2) and Q\_n = Q\_1 (dT\_n/dT\_1)^exponent.
The numbers contradict each other if the exponent is not between 1 and 2.

```scape
[Q_n, exponent] = radiator(Q_1, dT_1, Q_2, dT_2, dT_n)
```

## `wave_speed`

Speed of pressure waves in a pipe
diameter is that inside the pipe, wall the thickness of its wall and E\_wall the modulus of elasticity of its material, about {210, 'GPa'} for steel and {1, 'GPa'} for
polyethylene in short waves. bulk is the bulk modulus of the liquid, {2.18, 'GPa'} for water at 20 degC, and rho its density.

**Equations:** c = sqrt(bulk/rho/(1 + bulk diameter/(E\_wall wall))), for a thin wall that can stretch freely (D. J. Korteweg).

```scape
c = wave_speed(diameter, wall, E_wall, bulk, rho)
```
