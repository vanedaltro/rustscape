<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# energy.hydrogen

## `electrolyser`

Electrolyser
Cells with a membrane that split water into hydrogen and oxygen. Current that enters at p, the positive terminal, makes gas.

**Assumptions:** all cells are alike and have one temperature and one pressure of each gas. The voltage follows the
current at once. The gases are dry in the equation of the voltage, and the water arrives as a liquid of 25 degC.

**Equations:** with the current c = i/area, a = R T/(alpha F) and v\_c as the loss near j\_lim, the voltage of a cell is
v/cells = E + a asinh(c/(2 j\_0)) + r c + v\_c with
E = E\_0 + dE\_dT (T - 298.15 K) + R T/(2 F) log(p\_H2 sqrt(p\_O2)) for pressures in bar, p\_O2 = x\_O2 p(O2) and
c = j\_lim (1 - exp(-v\_c/B)). The losses are those of activation, resistance and concentration.
By the law of Faraday the cells make cells (i - j\_leak area)/(2 F) moles of hydrogen each second and half as many of oxygen,
where j\_leak stands for gas that passes the membrane and becomes water again.
Heat: the electric power, less 285.83 kJ for each mole of hydrogen and the warmth of the gases. It is negative below
1.48 V for each cell, where the cells cool down.
Energy: takes electric power, which leaves with the gases and as heat. With thermal\_port = true, the heat flows out of H, whose
temperature the cells have; otherwise their temperature is T\_fixed.
Limits: no voltage belongs to a current of j\_lim area or more; a run stops there, and one that begins above it finds no start. Below the reversible voltage it takes gas back and gives current, as real cells do for a while; put a diode in front of it
if this must not happen. The pumps and the drying of the gas need power that is not in it.
The default values are typical of a stack of 4 kW. energy.data\_sheets.electrolyser finds alpha, j\_0 and r from three
points of the curve.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H2` | `foundation.gas.gas` | H2 |
| `O2` | `foundation.gas.gas` | O2 |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that arises in the cells, heat |
| `hydrogen` | `g/s` | Hydrogen that the cells make, mH |
| `oxygen` | `g/s` | Oxygen that they make, mO |
| `water` | `g/s` | Water that they use, mW |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `cells` | `20` |  | Number of cells in series |
| `area` | `100` | `cm^2` | Active area of a cell |
| `alpha` | `1` |  | Transfer coefficient of the slower electrode |
| `j_0` | `1e-7` | `A/cm^2` | Exchange current for each area |
| `r` | `0.18` | `Ohm*cm^2` | Resistance of a cell times its area |
| `j_lim` | `4` | `A/cm^2` | Largest current for each area |
| `B` | `40` | `mV` | Size of the loss near j\_lim |
| `j_leak` | `5` | `mA/cm^2` | Current for each area that stands for the gas that passes the membrane |
| `E_0` | `1.229` | `V` | Reversible voltage at 25 degC and 1 bar |
| `dE_dT` | `-0.846` | `mV/K` | Its change with temperature |
| `x_O2` | `1` |  | Share of oxygen in the volume of the gas at O2 |
| `p_hydrogen` | `1` | `bar` | Pressure of the hydrogen, without gas ports |
| `p_oxygen` | `1` | `bar` | Pressure of the gas with oxygen, without gas ports |
| `T_fixed` | `333.15` | `K` | Temperature of the cells, without a thermal port |
| `gas_ports` | `false` | `true or false` | Take and give the gases at ports H2 and O2? |
| `thermal_port` | `false` | `true or false` | Take the temperature from a thermal port H? |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `T` | `T_fixed` | `K` | Temperature of the cells |
| `E` | `1.2` | `V` | Reversible voltage of a cell |
| `made` | `0` | `mol/s` | Hydrogen that the cells make, negative if they use it |
| `flow_H2` | `0` |  | Mass flow out of H2 |
| `flow_O2` | `0` |  | Mass flow out of O2 |
| `Phi_H2` | `0` |  | Energy flow out of H2 |
| `Phi_O2` | `0` |  | Energy flow out of O2 |
| `Q_out` | `0` | `W` | Heat flow out of H |
| `v_c` | `0` | `V` | Loss near the largest current |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `dried` |  |  | The membrane is dry and conducts badly |
| `dried.factor` | `3` |  | Resistance relative to that before |

Equations from `foundation.electrical.branch`:

```scape
branches
  i : p.i -> n.i;
end

equations
  v == p.v - n.v;
end
```

Equations from `energy.hydrogen.stack`:

```scape
intermediates(Access = protected)
    d = i / area;  % Current for each area, positive if it splits water
    v_t = {8.314462618, 'J/(mol*K)'} * T / {96485.33212, 'C/mol'};
    b = v_t / alpha;  % Slope of the voltage over the logarithm of the current
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

equations
    assert(cells >= 1 && cells == round(cells), 'cells must be a whole number of 1 or more');
    assert(area > {0, 'cm^2'} && alpha > 0 && j_0 > {0, 'A/cm^2'}, 'area, alpha and j_0 must be greater than 0');
    assert(r >= {0, 'Ohm*cm^2'} && B > {0, 'V'}, 'r must be 0 Ohm*cm^2 or more and B greater than 0 V');
    assert(j_leak >= {0, 'A/cm^2'} && j_lim > j_leak, 'j_leak must be 0 A/cm^2 or more and less than j_lim');
    assert(x_O2 > 0 && x_O2 <= 1, 'x_O2 must be above 0 and at most 1');
    assert(T_fixed > {0, 'K'} && p_hydrogen > {0, 'Pa'} && p_oxygen > {0, 'Pa'}, 'T_fixed, p_hydrogen and p_oxygen must be greater than 0');
    E == E_0 + dE_dT * (T - {298.15, 'K'}) + v_t / 2 * log(p_H / {1, 'bar'} * sqrt(p_O / {1, 'bar'}));
    made == cells * (i - j_leak * area) / (2 * {96485.33212, 'C/mol'});
    % 285.83 kJ/mol join hydrogen and oxygen to liquid water at 25 degC. Water that is made leaves with T.
    heat == v * i - made * {285.83e3, 'J/mol'} - carried + min(made, {0, 'mol/s'}) * {75.3, 'J/(mol*K)'} * (T - {298.15, 'K'});
end

if gas_ports
    nodes
        H2 = foundation.gas.gas;  % H2:left
        O2 = foundation.gas.gas;  % O2:left
    end
    variables
        flow_H2 = {value = {0, 'kg/s'}, nominal = {1e-5, 'kg/s'}};  % Mass flow out of H2
        flow_O2 = {value = {0, 'kg/s'}, nominal = {1e-4, 'kg/s'}};  % Mass flow out of O2
        Phi_H2 = {value = {0, 'W'}, nominal = {30, 'W'}};           % Energy flow out of H2
        Phi_O2 = {value = {0, 'W'}, nominal = {30, 'W'}};           % Energy flow out of O2
    end
    intermediates(Access = private, Energy = lost)
        taken = v * i - Phi_H2 - Phi_O2;  % Heat, and what splits the water
    end
    branches
        flow_H2 : * -> H2.mdot;
        flow_O2 : * -> O2.mdot;
        Phi_H2 : * -> H2.Phi;
        Phi_O2 : * -> O2.Phi;
    end
    equations
        p_H == H2.p;
        p_O == x_O2 * O2.p;
        flow_H2 == made * {2.01588e-3, 'kg/mol'};
        flow_O2 == made / 2 * {31.9988e-3, 'kg/mol'};
        % Gas that is used comes with the temperature of its port, gas that is made leaves with T.
        Phi_H2 == flow_H2 * (if made > {0, 'mol/s'}, H2.h + H2.cp * (T - H2.T) else H2.h end);
        Phi_O2 == flow_O2 * (if made > {0, 'mol/s'}, O2.h + O2.cp * (T - O2.T) else O2.h end);
        carried == flow_H2 * H2.cp * ((if made > {0, 'mol/s'}, T else H2.T end) - {298.15, 'K'}) ...
            + flow_O2 * O2.cp * ((if made > {0, 'mol/s'}, T else O2.T end) - {298.15, 'K'});
    end
else
    intermediates(Access = private, Energy = lost)
        taken = v * i;  % Leaves with the gases and as heat
    end
    equations
        p_H == p_hydrogen;
        p_O == x_O2 * p_oxygen;
        carried == max(made, {0, 'mol/s'}) * {43.5, 'J/(mol*K)'} * (T - {298.15, 'K'});
    end
end

if thermal_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    variables
        Q_out = {0, 'W'};  % Heat flow out of H
    end
    branches
        Q_out : * -> H.Q;
    end
    equations
        T == H.T;
        Q_out == heat;
    end
else
    equations
        T == T_fixed;
    end
end

faults
    fault dried
        % The membrane is dry and conducts badly
        parameters
            factor = 3;  % Resistance relative to that before
        end
        changes
            r = r * (1 + (factor - 1) * severity);
        end
        equations
            assert(factor > 0, 'factor must be greater than 0');
        end
    end
end
```

Equations:

```scape
equations
    v / cells == E + b * asinh(d / (2 * j_0)) + r * d + v_c;
    assert(d <= 0.999999 * j_lim, 'the current must stay below j_lim*area');
    d == j_lim * energy.hydrogen.limited(v_c / B);
    hydrogen == made * {2.01588e-3, 'kg/mol'};
    oxygen == made / 2 * {31.9988e-3, 'kg/mol'};
    water == made * {18.01528e-3, 'kg/mol'};
end
```

## `fuel_cell`

Fuel cell
Cells with a membrane that make electric power, water and heat from hydrogen and oxygen. p is the positive terminal,
so the current i, which counts from p to n, is negative while the cells give away power.

**Assumptions:** all cells are alike and have one temperature and one pressure of each gas. The voltage follows the
current at once. The gases are dry in the equation of the voltage, and the water leaves as a liquid.

**Equations:** with the current c = -i/area out of the cells, a = R T/(alpha F) and v\_c as the loss near j\_lim, the voltage of a cell is
v/cells = E - a asinh((c + j\_leak)/(2 j\_0)) - r c - v\_c with
E = E\_0 + dE\_dT (T - 298.15 K) + R T/(2 F) log(p\_H2 sqrt(p\_O2)) for pressures in bar, p\_O2 = x\_O2 p(O2) and
c + j\_leak = j\_lim (1 - exp(-v\_c/B)). The first loss is the activation (J. Tafel; Butler and Volmer), the second
the resistance and the third the concentration of the gases.
By the law of Faraday the cells use cells (\|i\| + j\_leak area)/(2 F) moles of hydrogen each second, half as many of oxygen, and
make as much water.
Heat: 285.83 kJ for each mole of hydrogen, less the electric power, and what the gases and the water carry.
Energy: gives away electric power that comes from the gases. With thermal\_port = true, the heat flows out of H, whose
temperature the cells have; otherwise their temperature is T\_fixed.
Limits: no voltage belongs to a current of (j\_lim - j\_leak) area or more; a run stops there, and one that begins above it finds no start.
Only what is used flows in, so a real cell with an excess of air needs a stream that passes by O2. From air, only
the oxygen is taken, and x\_O2 does not change. A current from outside into p makes a poor electrolyser of it, which
destroys real cells. Water that floods or dries the cells, and the charge of their surfaces, are left out.
The default values are typical of a cooled stack of 2 kW with air. energy.data\_sheets.fuel\_cell finds alpha, j\_0 and r from three points
of the curve.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H2` | `foundation.gas.gas` | H2 |
| `O2` | `foundation.gas.gas` | O2 |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that arises in the cells, heat |
| `power` | `W` | Electric power that the cells give away, P |
| `hydrogen` | `g/s` | Hydrogen that the cells use, mH |
| `oxygen` | `g/s` | Oxygen that they use, mO |
| `water` | `g/s` | Water that they make, mW |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `cells` | `50` |  | Number of cells in series |
| `area` | `100` | `cm^2` | Active area of a cell |
| `alpha` | `1` |  | Transfer coefficient of the slower electrode |
| `j_0` | `1e-7` | `A/cm^2` | Exchange current for each area |
| `r` | `0.15` | `Ohm*cm^2` | Resistance of a cell times its area |
| `j_lim` | `1.5` | `A/cm^2` | Largest current for each area |
| `B` | `40` | `mV` | Size of the loss near j\_lim |
| `j_leak` | `2` | `mA/cm^2` | Current for each area that stands for the gas that passes the membrane |
| `E_0` | `1.229` | `V` | Reversible voltage at 25 degC and 1 bar |
| `dE_dT` | `-0.846` | `mV/K` | Its change with temperature |
| `x_O2` | `0.21` |  | Share of oxygen in the volume of the gas at O2 |
| `p_hydrogen` | `1` | `bar` | Pressure of the hydrogen, without gas ports |
| `p_oxygen` | `1` | `bar` | Pressure of the gas with oxygen, without gas ports |
| `T_fixed` | `333.15` | `K` | Temperature of the cells, without a thermal port |
| `gas_ports` | `false` | `true or false` | Take and give the gases at ports H2 and O2? |
| `thermal_port` | `false` | `true or false` | Take the temperature from a thermal port H? |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `T` | `T_fixed` | `K` | Temperature of the cells |
| `E` | `1.2` | `V` | Reversible voltage of a cell |
| `made` | `0` | `mol/s` | Hydrogen that the cells make, negative if they use it |
| `flow_H2` | `0` |  | Mass flow out of H2 |
| `flow_O2` | `0` |  | Mass flow out of O2 |
| `Phi_H2` | `0` |  | Energy flow out of H2 |
| `Phi_O2` | `0` |  | Energy flow out of O2 |
| `Q_out` | `0` | `W` | Heat flow out of H |
| `v_c` | `0` | `V` | Loss near the largest current |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `dried` |  |  | The membrane is dry and conducts badly |
| `dried.factor` | `3` |  | Resistance relative to that before |

Equations from `foundation.electrical.branch`:

```scape
branches
  i : p.i -> n.i;
end

equations
  v == p.v - n.v;
end
```

Equations from `energy.hydrogen.stack`:

```scape
intermediates(Access = protected)
    d = i / area;  % Current for each area, positive if it splits water
    v_t = {8.314462618, 'J/(mol*K)'} * T / {96485.33212, 'C/mol'};
    b = v_t / alpha;  % Slope of the voltage over the logarithm of the current
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

equations
    assert(cells >= 1 && cells == round(cells), 'cells must be a whole number of 1 or more');
    assert(area > {0, 'cm^2'} && alpha > 0 && j_0 > {0, 'A/cm^2'}, 'area, alpha and j_0 must be greater than 0');
    assert(r >= {0, 'Ohm*cm^2'} && B > {0, 'V'}, 'r must be 0 Ohm*cm^2 or more and B greater than 0 V');
    assert(j_leak >= {0, 'A/cm^2'} && j_lim > j_leak, 'j_leak must be 0 A/cm^2 or more and less than j_lim');
    assert(x_O2 > 0 && x_O2 <= 1, 'x_O2 must be above 0 and at most 1');
    assert(T_fixed > {0, 'K'} && p_hydrogen > {0, 'Pa'} && p_oxygen > {0, 'Pa'}, 'T_fixed, p_hydrogen and p_oxygen must be greater than 0');
    E == E_0 + dE_dT * (T - {298.15, 'K'}) + v_t / 2 * log(p_H / {1, 'bar'} * sqrt(p_O / {1, 'bar'}));
    made == cells * (i - j_leak * area) / (2 * {96485.33212, 'C/mol'});
    % 285.83 kJ/mol join hydrogen and oxygen to liquid water at 25 degC. Water that is made leaves with T.
    heat == v * i - made * {285.83e3, 'J/mol'} - carried + min(made, {0, 'mol/s'}) * {75.3, 'J/(mol*K)'} * (T - {298.15, 'K'});
end

if gas_ports
    nodes
        H2 = foundation.gas.gas;  % H2:left
        O2 = foundation.gas.gas;  % O2:left
    end
    variables
        flow_H2 = {value = {0, 'kg/s'}, nominal = {1e-5, 'kg/s'}};  % Mass flow out of H2
        flow_O2 = {value = {0, 'kg/s'}, nominal = {1e-4, 'kg/s'}};  % Mass flow out of O2
        Phi_H2 = {value = {0, 'W'}, nominal = {30, 'W'}};           % Energy flow out of H2
        Phi_O2 = {value = {0, 'W'}, nominal = {30, 'W'}};           % Energy flow out of O2
    end
    intermediates(Access = private, Energy = lost)
        taken = v * i - Phi_H2 - Phi_O2;  % Heat, and what splits the water
    end
    branches
        flow_H2 : * -> H2.mdot;
        flow_O2 : * -> O2.mdot;
        Phi_H2 : * -> H2.Phi;
        Phi_O2 : * -> O2.Phi;
    end
    equations
        p_H == H2.p;
        p_O == x_O2 * O2.p;
        flow_H2 == made * {2.01588e-3, 'kg/mol'};
        flow_O2 == made / 2 * {31.9988e-3, 'kg/mol'};
        % Gas that is used comes with the temperature of its port, gas that is made leaves with T.
        Phi_H2 == flow_H2 * (if made > {0, 'mol/s'}, H2.h + H2.cp * (T - H2.T) else H2.h end);
        Phi_O2 == flow_O2 * (if made > {0, 'mol/s'}, O2.h + O2.cp * (T - O2.T) else O2.h end);
        carried == flow_H2 * H2.cp * ((if made > {0, 'mol/s'}, T else H2.T end) - {298.15, 'K'}) ...
            + flow_O2 * O2.cp * ((if made > {0, 'mol/s'}, T else O2.T end) - {298.15, 'K'});
    end
else
    intermediates(Access = private, Energy = lost)
        taken = v * i;  % Leaves with the gases and as heat
    end
    equations
        p_H == p_hydrogen;
        p_O == x_O2 * p_oxygen;
        carried == max(made, {0, 'mol/s'}) * {43.5, 'J/(mol*K)'} * (T - {298.15, 'K'});
    end
end

if thermal_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    variables
        Q_out = {0, 'W'};  % Heat flow out of H
    end
    branches
        Q_out : * -> H.Q;
    end
    equations
        T == H.T;
        Q_out == heat;
    end
else
    equations
        T == T_fixed;
    end
end

faults
    fault dried
        % The membrane is dry and conducts badly
        parameters
            factor = 3;  % Resistance relative to that before
        end
        changes
            r = r * (1 + (factor - 1) * severity);
        end
        equations
            assert(factor > 0, 'factor must be greater than 0');
        end
    end
end
```

Equations:

```scape
equations
    v / cells == E - b * asinh((j_leak - d) / (2 * j_0)) + r * d - v_c;
    assert(j_leak - d <= 0.999999 * j_lim, 'the current out of the cells must stay below (j_lim - j_leak)*area');
    j_leak - d == j_lim * energy.hydrogen.limited(v_c / B);
    power == -v * i;
    hydrogen == -made * {2.01588e-3, 'kg/mol'};
    oxygen == -made / 2 * {31.9988e-3, 'kg/mol'};
    water == -made * {18.01528e-3, 'kg/mol'};
end
```

## `hydrogen_gas`

Hydrogen
Makes the gas of the network that it is connected to hydrogen. Without it, a network contains air.

**Assumptions:** a perfect gas with constant specific heat.

**Equations:** those of foundation.gas.utilities.properties.
Energy: none passes through it.
Limits: at 30 bar and 25 degC real hydrogen needs 2 % more volume, and at 700 bar 1.4 to 1.5 times as much. p\_max is the
highest pressure at which a run goes on.
The values hold at 20 degC and 101325 Pa.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.gas.gas` | A |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `gas_spec` | `foundation.enum.gas_spec.perfect_gas` | `foundation.enum.gas_spec`: `perfect_gas`, `semiperfect_gas`, `real_gas` | Kind of gas |
| `R_gas` | `4124.5` | `J/(kg*K)` | Specific gas constant |
| `T_ref` | `293.15` | `K` | Temperature at which the values hold (perfect gas) |
| `h_ref` | `4200e3` | `J/kg` | Specific enthalpy at T\_ref (perfect gas) |
| `cp_ref` | `14290` | `J/(kg*K)` | Specific heat at constant pressure (perfect gas) |
| `mu_ref` | `8.80e-6` | `Pa*s` | Dynamic viscosity (perfect gas) |
| `k_ref` | `0.183` | `W/(m*K)` | Thermal conductivity (perfect gas) |
| `T_TLU` | `air_T` | `1 by 17 array K` | Temperatures of the tables, a row |
| `h_T` | `air_h_T` | `1 by 17 array J/kg` | Specific enthalpy over T\_TLU (semiperfect gas) |
| `s_T` | `foundation.gas.table_entropy(T_TLU, used_h_T)` | `1 by 17 array m^2*s^-2*K^-1` | Specific entropy at 1 atm over T\_TLU (semiperfect gas) |
| `cp_T` | `air_cp_T` | `1 by 17 array J/(kg*K)` | Specific heat over T\_TLU (semiperfect gas) |
| `mu_T` | `air_mu_T` | `1 by 17 array Pa*s` | Dynamic viscosity over T\_TLU (semiperfect gas) |
| `k_T` | `air_k_T` | `1 by 17 array W/(m*K)` | Thermal conductivity over T\_TLU (semiperfect gas) |
| `p_TLU` | `air_p` | `10 by 1 array Pa` | Pressures of the tables, a column (real gas) |
| `rho_pT` | `air_P./(air_Z_pT.*air_RT)` | `10 by 17 array kg*m^-3` | Density, a row for each pressure (real gas) |
| `h_pT` | `air_h_pT` | `10 by 17 array J/kg` | Specific enthalpy (real gas) |
| `s_pT` | `air_sigma_pT - {287.1171, 'J/(kg*K)'}*log(air_P/{101325, 'Pa'})` | `10 by 17 array J/(kg*K)` | Specific entropy (real gas) |
| `cp_pT` | `air_cp_pT` | `10 by 17 array J/(kg*K)` | Specific heat (real gas) |
| `a_pT` | `sqrt(air_kappa_pT.*air_Z_pT.*air_RT)` | `10 by 17 array m*s^-1` | Speed of sound (real gas) |
| `mu_pT` | `air_mu_pT` | `10 by 17 array Pa*s` | Dynamic viscosity (real gas) |
| `k_pT` | `air_k_pT` | `10 by 17 array W/(m*K)` | Thermal conductivity (real gas) |
| `T_min` | `200` | `K` | Lowest temperature of the range |
| `T_max` | `1000` | `K` | Highest temperature of the range |
| `p_min` | `1e3` | `Pa` | Lowest pressure of the range |
| `p_max` | `50` | `bar` | Highest pressure of the range |
| `range_check` | `foundation.enum.range_check.error` | `foundation.enum.range_check`: `error`, `warn`, `limit` | What happens outside the range |

Equations from `foundation.gas.utilities.properties`:

```scape
equations
  assert(R_gas > {0, 'J/(kg*K)'}, 'R_gas must be greater than 0 J/(kg*K)');
  assert(T_ref > {0, 'K'}, 'T_ref must be greater than 0 K');
  assert(cp_ref > R_gas, 'cp_ref must be greater than R_gas');
  assert(mu_ref > {0, 'Pa*s'}, 'mu_ref must be greater than 0 Pa*s');
  assert(k_ref > {0, 'W/(m*K)'}, 'k_ref must be greater than 0 W/(m*K)');
  assert(T_min > {0, 'K'} && T_min < T_max, 'T_min must be above 0 K and below T_max');
  assert(p_min > {0, 'Pa'} && p_min < p_max, 'p_min must be above 0 Pa and below p_max');
  assert(gas_spec ~= semiperfect || all(cp_T > R_gas), 'cp_T must be greater than R_gas');
  assert(gas_spec ~= semiperfect || all(mu_T > {0, 'Pa*s'}) && all(k_T > {0, 'W/(m*K)'}), 'mu_T and k_T must be positive');
  assert(gas_spec == perfect || T_min >= T_TLU(1) && T_max <= T_TLU(last), 'T_TLU must cover T_min to T_max');
  assert(gas_spec ~= real || all(rho_pT > {0, 'kg/m^3'}, 'all'), 'rho_pT must be positive');
  assert(gas_spec ~= real || all(cp_pT > {0, 'J/(kg*K)'}, 'all'), 'cp_pT must be positive');
  assert(gas_spec ~= real || all(mu_pT > {0, 'Pa*s'}, 'all') && all(k_pT > {0, 'W/(m*K)'}, 'all'), ...
      'mu_pT and k_pT must be positive');
  assert(gas_spec ~= real || all(kappa_pT > 1, 'all'), 'a_pT must be greater than sqrt(p_TLU/rho_pT)');
  assert(gas_spec ~= real || p_min >= p_TLU(1) && p_max <= p_TLU(numel(p_TLU)), 'p_TLU must cover p_min to p_max');
  % A table with these numbers as its coordinate shows the entry that is out of order.
  assert(tablelookup(used_h_T, T_TLU, used_h_T(1)) > {0, 'K'}, 'h_T must rise with the temperature');
  assert(tablelookup(rising, 1:numel(rising), rising(1)) > 0, 'rho_pT must rise with the pressure');
end
```

## `limited`

The function 1 - exp(-x), which goes on as a straight line above 25
It never reaches 1 in theory. The line gives a current that is too large a solution, so that a message can name it.

```scape
y = limited(x)
```

## `oxygen_gas`

Oxygen
Makes the gas of the network that it is connected to oxygen. Without it, a network contains air.

**Assumptions:** a perfect gas with constant specific heat.

**Equations:** those of foundation.gas.utilities.properties.
Energy: none passes through it.
Limits: p\_max is the highest pressure at which a run goes on.
The values hold at 20 degC and 101325 Pa.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.gas.gas` | A |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `gas_spec` | `foundation.enum.gas_spec.perfect_gas` | `foundation.enum.gas_spec`: `perfect_gas`, `semiperfect_gas`, `real_gas` | Kind of gas |
| `R_gas` | `259.84` | `J/(kg*K)` | Specific gas constant |
| `T_ref` | `293.15` | `K` | Temperature at which the values hold (perfect gas) |
| `h_ref` | `270e3` | `J/kg` | Specific enthalpy at T\_ref (perfect gas) |
| `cp_ref` | `919` | `J/(kg*K)` | Specific heat at constant pressure (perfect gas) |
| `mu_ref` | `20.3e-6` | `Pa*s` | Dynamic viscosity (perfect gas) |
| `k_ref` | `0.0259` | `W/(m*K)` | Thermal conductivity (perfect gas) |
| `T_TLU` | `air_T` | `1 by 17 array K` | Temperatures of the tables, a row |
| `h_T` | `air_h_T` | `1 by 17 array J/kg` | Specific enthalpy over T\_TLU (semiperfect gas) |
| `s_T` | `foundation.gas.table_entropy(T_TLU, used_h_T)` | `1 by 17 array m^2*s^-2*K^-1` | Specific entropy at 1 atm over T\_TLU (semiperfect gas) |
| `cp_T` | `air_cp_T` | `1 by 17 array J/(kg*K)` | Specific heat over T\_TLU (semiperfect gas) |
| `mu_T` | `air_mu_T` | `1 by 17 array Pa*s` | Dynamic viscosity over T\_TLU (semiperfect gas) |
| `k_T` | `air_k_T` | `1 by 17 array W/(m*K)` | Thermal conductivity over T\_TLU (semiperfect gas) |
| `p_TLU` | `air_p` | `10 by 1 array Pa` | Pressures of the tables, a column (real gas) |
| `rho_pT` | `air_P./(air_Z_pT.*air_RT)` | `10 by 17 array kg*m^-3` | Density, a row for each pressure (real gas) |
| `h_pT` | `air_h_pT` | `10 by 17 array J/kg` | Specific enthalpy (real gas) |
| `s_pT` | `air_sigma_pT - {287.1171, 'J/(kg*K)'}*log(air_P/{101325, 'Pa'})` | `10 by 17 array J/(kg*K)` | Specific entropy (real gas) |
| `cp_pT` | `air_cp_pT` | `10 by 17 array J/(kg*K)` | Specific heat (real gas) |
| `a_pT` | `sqrt(air_kappa_pT.*air_Z_pT.*air_RT)` | `10 by 17 array m*s^-1` | Speed of sound (real gas) |
| `mu_pT` | `air_mu_pT` | `10 by 17 array Pa*s` | Dynamic viscosity (real gas) |
| `k_pT` | `air_k_pT` | `10 by 17 array W/(m*K)` | Thermal conductivity (real gas) |
| `T_min` | `200` | `K` | Lowest temperature of the range |
| `T_max` | `1000` | `K` | Highest temperature of the range |
| `p_min` | `1e3` | `Pa` | Lowest pressure of the range |
| `p_max` | `50` | `bar` | Highest pressure of the range |
| `range_check` | `foundation.enum.range_check.error` | `foundation.enum.range_check`: `error`, `warn`, `limit` | What happens outside the range |

Equations from `foundation.gas.utilities.properties`:

```scape
equations
  assert(R_gas > {0, 'J/(kg*K)'}, 'R_gas must be greater than 0 J/(kg*K)');
  assert(T_ref > {0, 'K'}, 'T_ref must be greater than 0 K');
  assert(cp_ref > R_gas, 'cp_ref must be greater than R_gas');
  assert(mu_ref > {0, 'Pa*s'}, 'mu_ref must be greater than 0 Pa*s');
  assert(k_ref > {0, 'W/(m*K)'}, 'k_ref must be greater than 0 W/(m*K)');
  assert(T_min > {0, 'K'} && T_min < T_max, 'T_min must be above 0 K and below T_max');
  assert(p_min > {0, 'Pa'} && p_min < p_max, 'p_min must be above 0 Pa and below p_max');
  assert(gas_spec ~= semiperfect || all(cp_T > R_gas), 'cp_T must be greater than R_gas');
  assert(gas_spec ~= semiperfect || all(mu_T > {0, 'Pa*s'}) && all(k_T > {0, 'W/(m*K)'}), 'mu_T and k_T must be positive');
  assert(gas_spec == perfect || T_min >= T_TLU(1) && T_max <= T_TLU(last), 'T_TLU must cover T_min to T_max');
  assert(gas_spec ~= real || all(rho_pT > {0, 'kg/m^3'}, 'all'), 'rho_pT must be positive');
  assert(gas_spec ~= real || all(cp_pT > {0, 'J/(kg*K)'}, 'all'), 'cp_pT must be positive');
  assert(gas_spec ~= real || all(mu_pT > {0, 'Pa*s'}, 'all') && all(k_pT > {0, 'W/(m*K)'}, 'all'), ...
      'mu_pT and k_pT must be positive');
  assert(gas_spec ~= real || all(kappa_pT > 1, 'all'), 'a_pT must be greater than sqrt(p_TLU/rho_pT)');
  assert(gas_spec ~= real || p_min >= p_TLU(1) && p_max <= p_TLU(numel(p_TLU)), 'p_TLU must cover p_min to p_max');
  % A table with these numbers as its coordinate shows the entry that is out of order.
  assert(tablelookup(used_h_T, T_TLU, used_h_T(1)) > {0, 'K'}, 'h_T must rise with the temperature');
  assert(tablelookup(rising, 1:numel(rising), rising(1)) > 0, 'rho_pT must rise with the pressure');
end
```
