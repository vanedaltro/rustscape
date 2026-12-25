<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# energy.data\_sheets

## `converter_losses`

Losses of a converter from three points of its efficiency
Finds the coefficients of loss for energy.converters.solar\_converter and inverter from the
efficiencies at three outputs, given as shares of the nominal power, as in \[0.1, 0.5, 1\] and \[0.92, 0.965, 0.96\].

**Equations:** x (1/efficiency - 1) = k\_0 + k\_1 x + k\_2 x^2 for each share x, three linear equations.
The numbers contradict each other if this needs a coefficient below 0.

```scape
[k_0, k_1, k_2] = converter_losses(shares, efficiencies)
```

## `electrolyser`

Electrolyser from three points of its curve
Finds transfer coefficient, exchange current and resistance for energy.hydrogen.electrolyser from the voltages V of the stack
at three rising currents I, as in {\[10, 100, 200\], 'A'}, all at the temperature T and with the pressures p\_hydrogen and p\_oxygen of the gases.
The part must keep its values for E\_0, dE\_dT and B = 40 mV, and get the same j\_lim.

**Equations:** with c = I/area, a = R T/(alpha F) and the known reversible voltage E and loss -B log(1 - c/j\_lim) of the concentration,
V/cells = E + a log(c/j\_0) + r c - B log(1 - c/j\_lim), three linear equations for a, a log(j\_0) and r.
The logarithm stands for asinh(c/(2 j\_0)), which is right for currents far above j\_0.
The numbers contradict each other if this needs a negative resistance or slope.

```scape
[alpha, j_0, r] = electrolyser(cells, area, I, V, T, p_hydrogen, p_oxygen, j_lim)
```

## `fuel_cell`

Fuel cell from three points of its curve
Finds transfer coefficient, exchange current and resistance for energy.hydrogen.fuel\_cell from the voltages V of the stack
at three rising currents I, as in {\[5, 40, 80\], 'A'}, all at the temperature T and with the pressure p\_hydrogen of the hydrogen and
p\_oxygen of the oxygen alone, which is 0.21 times that of dry air. The part must keep its values for E\_0, dE\_dT and
B = 40 mV, get the same j\_lim, and have j\_leak = 0 A/cm^2.

**Equations:** with c = I/area, a = R T/(alpha F) and the known reversible voltage E and loss B log(1 - c/j\_lim) of the concentration,
V/cells = E - a log(c/j\_0) - r c + B log(1 - c/j\_lim), three linear equations for a, a log(j\_0) and r.
The logarithm stands for asinh(c/(2 j\_0)), which is right for currents far above j\_0.
The numbers contradict each other if this needs a negative resistance or slope.

```scape
[alpha, j_0, r] = fuel_cell(cells, area, I, V, T, p_hydrogen, p_oxygen, j_lim)
```

## `solar_module`

Solar module with one diode from the numbers of its data sheet
Finds the values of one cell for energy.solar.cell, module and array from open voltage V\_oc, short
current I\_sc, voltage V\_mp and current I\_mp at the point of most power, all at 1000 W/m^2 and 25 degC, and
the coefficients alpha of I\_sc and beta of V\_oc for each kelvin, as in {-120, 'mV/K'}. cells is the
number of cells in series. The module then meets all six numbers.

**Equations:** the curve of energy.solar.cell passes through the three points, dP/dV is 0 at the point of most
power, and dV\_oc/dT is beta (De Soto, Klein and Beckman, Solar Energy 80, 2006). For a given n\_1 and
R\_s, the points are three linear equations for I\_ph, I\_01 and 1/R\_sh. R\_s follows from dP/dV by halving an
interval, and n\_1 from beta by the method of Newton. The gap of the energy is that of silicon.
The numbers contradict each other if this needs a negative resistance, or an n\_1 outside 0.3 and 2.5.

```scape
[I_ph, I_01, n_1, R_s, R_sh] = solar_module(V_oc, I_sc, V_mp, I_mp, alpha, beta, cells)
```

## `solar_module_two_diodes`

Solar module with two diodes from the numbers of its data sheet
Finds the values of one cell for energy.solar.cell, module and array with n\_1 = 1 and n\_2 = 2 from open
voltage V\_oc, short current I\_sc, voltage V\_mp and current I\_mp at the point of most power, all at
1000 W/m^2 and 25 degC. cells is the number of cells in series. R\_parallel is the parallel resistance of the
module, which data sheets rarely tell; some hundred ohms are typical. Give the part R\_sh = R\_parallel/cells.

**Equations:** the curve of energy.solar.cell passes through the three points, and dP/dV is 0 at the point of
most power. For a given R\_s, the points are three linear equations for I\_ph, I\_01 and I\_02. R\_s follows
from dP/dV by halving an interval.
The numbers contradict each other if this needs a negative current or resistance.

```scape
[I_ph, I_01, I_02, R_s] = solar_module_two_diodes(V_oc, I_sc, V_mp, I_mp, R_parallel, cells)
```

## `straight_and_log`

Curve y = a log(x) + b + r x through three points
Used by energy.data\_sheets.fuel\_cell and energy.data\_sheets.electrolyser.

**Equations:** the differences between neighbours are two linear equations for a and r.

```scape
[a, b, r] = straight_and_log(x, y)
```

## `supercapacitor`

Supercapacitor from the numbers of its data sheet
Finds the values of a cell for energy.storage.supercapacitor. V\_rated, C\_rated and the energy W\_rated belong together;
R\_dc is the resistance for direct current and I\_leak the leakage at V\_rated after some days. C\_rated is measured in seconds, while
the voltage falls from V\_rated to half of it at a constant current. Data sheets rarely tell the
other three: rising is the share of C\_rated that comes from the voltage, slow the slow capacitance as a share of C\_rated, and
t\_slow the time constant of the slow branch. 0.2, 0.1 and {240, 's'} are typical.

**Equations:** C\_v = rising C\_rated/(3/4 V\_rated), because 3/4 V\_rated is the mean voltage of the measurement,
C\_0 = (1 - rising) C\_rated, C\_2 = slow C\_rated, R\_2 = t\_slow/C\_2, R\_1 = R\_dc and R\_leak = V\_rated/I\_leak.
The numbers contradict each other if W\_rated differs from C\_rated V\_rated^2/2 by more than 5 %.

```scape
[C_0, C_v, R_1, C_2, R_2, R_leak] = supercapacitor(V_rated, C_rated, W_rated, R_dc, I_leak, rising, slow, t_slow)
```

## `wind_turbine`

Wind rotor from the numbers of a data sheet
Finds the largest power coefficient and the best ratio of speeds for energy.wind.turbine from the electric power P\_rated, the
speed of the wind at which it is reached, the diameter and the speed of the rotor there. efficiency is that of gear and
generator, and rho the density of the air, usually {1.225, 'kg/m^3'}.

**Equations:** C\_p\_max = P\_rated/(efficiency rho/2 pi/4 diameter^2 wind\_rated^3) and
lambda\_opt = w\_rated diameter/(2 wind\_rated), which take for granted that the turbine reaches its rated power at its best point.
The numbers contradict each other if C\_p\_max is above the limit of Betz, 16/27.

```scape
[C_p_max, lambda_opt] = wind_turbine(P_rated, wind_rated, diameter, w_rated, efficiency, rho)
```
