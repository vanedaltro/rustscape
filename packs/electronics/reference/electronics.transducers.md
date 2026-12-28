<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.transducers

## `loudspeaker`

Loudspeaker
A coil in a magnet that moves a cone, from the numbers that data sheets give for small signals.

**Assumptions:** the cone moves as a whole, and the driver sits in a large wall. Suspension, magnet and coil are linear. The air loads the cone only as far as M\_ms and Q\_ms contain it.

**Equations:** v = R\_e i + L\_e di/dt + Bl u and M\_ms du/dt = Bl i - R\_ms u - x/C\_ms, with w = 2 pi f\_s, C\_ms = 1/(w^2 M\_ms), R\_ms = w M\_ms/Q\_ms and Bl = sqrt(w M\_ms R\_e/Q\_es), after A. N. Thiele and
R. H. Small. The pressure of the sound at the distance r before the wall is p\_s = rho S\_d du/dt/(2 pi r), without its delay.
Energy: stores L\_e i^2/2, M\_ms u^2/2 and x^2/(2 C\_ms); R\_e and R\_ms make heat.
Limits: the pressure holds while the wavelength is longer than the circumference of the cone. The sound takes no power of its own, which is below 1 % to 2 % of the electrical power.
The default values are typical of a driver of 16 cm.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Output | Unit | Meaning |
| --- | --- | --- |
| `p_s` | `Pa` | Pressure of the sound, ps |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R_e` | `6` | `Ohm` | Resistance of the coil |
| `L_e` | `0.5` | `mH` | Inductance of the coil |
| `f_s` | `50` | `Hz` | Resonance of the cone |
| `Q_ms` | `4` |  | Quality of the resonance by mechanical losses |
| `Q_es` | `0.5` |  | Quality of the resonance by the coil with R\_e |
| `M_ms` | `12` | `g` | Mass that moves, with the air |
| `S_d` | `130` | `cm^2` | Area of the cone |
| `r` | `1` | `m` | Distance at which p\_s is measured |
| `rho` | `1.2` | `kg/m^3` | Density of the air |
| `x_most` | `4` | `mm` | Way of the cone in each direction beyond which there is a warning |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `i_L` | `0` | `A` | Current of the coil |
| `x` | `0` | `m` | Way of the cone |
| `u` | `0` | `m/s` | Speed of the cone |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `burnt` |  |  | The wire of the coil is interrupted |
| `burnt.resistance` | `1e6` | `Ohm` | What is left of the way through it |

Equations from `foundation.electrical.branch`:

```scape
branches
  i : p.i -> n.i;
end

equations
  v == p.v - n.v;
end
```

Equations:

```scape
intermediates(Access = private, Energy = stored)
    held = L_e * i_L^2 / 2 + M_ms * u^2 / 2 + x^2 / (2 * C_ms);
end

intermediates(Access = private, Energy = lost)
    warmth = R_e * i_L^2 + R_ms * u^2;
end

equations
    assert(R_e > {0, 'Ohm'} && L_e > {0, 'H'} && f_s > {0, 'Hz'}, 'R_e, L_e and f_s must be greater than 0');
    assert(Q_ms > 0 && Q_es > 0 && M_ms > {0, 'kg'}, 'Q_ms, Q_es and M_ms must be greater than 0');
    assert(S_d > {0, 'm^2'} && r > {0, 'm'} && rho > {0, 'kg/m^3'}, 'S_d, r and rho must be greater than 0');
    assert(abs(x) <= x_most, 'the cone moves farther than x_most', Action = simscape.enum.assert.action.warn);
    i == i_L;
    v == R_e * i_L + L_e * der(i_L) + value(Bl, 'V*s/m') * {1, 'V*s/m'} * u;
    der(x) == u;
    M_ms * der(u) == Bl * i_L - R_ms * u - x / C_ms;
    p_s == rho * S_d * der(u) / (2 * pi * r);
end

faults
    fault burnt
        % The wire of the coil is interrupted
        parameters
            resistance = {1e6, 'Ohm'};  % What is left of the way through it
        end
        changes
            R_e = resistance;
            Bl = {0, 'N/A'};
        end
        equations
            assert(resistance > {0, 'Ohm'}, 'resistance must be greater than 0 Ohm');
        end
    end
end
```

## `peltier_element`

Peltier element
Pumps heat from the cold side C to the hot side H while a current flows from p to n, or gives electrical power if the sides have different temperatures.

**Assumptions:** S, R and K do not depend on the temperature, so there is no effect of Thomson. The element stores no heat; put a thermal mass on each side.

**Equations:** v = S (T\_H - T\_C) + R i. The heat from the cold side is Q\_c = S i T\_C - R i^2/2 - K (T\_H - T\_C), and the hot side gives Q\_h = S i T\_H + R i^2/2 - K (T\_H - T\_C). So Q\_h - Q\_c = v i.
Energy: stores none. The electrical power leaves as heat, Q\_h - Q\_c.
Limits: the current of the largest difference is near S T\_C/R; more of it warms both sides.
The default values are typical of a module of 40 mm by 40 mm for 12 V. electronics.data\_sheets.peltier\_element finds S, R and K from a data sheet.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `C` | `foundation.thermal.thermal` | C |
| `H` | `foundation.thermal.thermal` | H |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `S` | `0.05` | `V/K` | Voltage for each kelvin, of the whole module |
| `R` | `2` | `Ohm` | Electrical resistance |
| `K` | `0.5` | `W/K` | Thermal conductance from side to side |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `Q_c` | `0` | `W` | Heat taken from the cold side |
| `Q_h` | `0` | `W` | Heat given to the hot side |

Equations from `foundation.electrical.branch`:

```scape
branches
  i : p.i -> n.i;
end

equations
  v == p.v - n.v;
end
```

Equations:

```scape
branches
    Q_c : C.Q -> *;
    Q_h : * -> H.Q;
end

intermediates(Access = private)
    dT = H.T - C.T;
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = v * i;
end

equations
    assert(S > {0, 'V/K'} && R > {0, 'Ohm'} && K > {0, 'W/K'}, 'S, R and K must be greater than 0');
    v == S * dT + R * i;
    Q_c == S * i * C.T - R * i^2 / 2 - K * dT;
    Q_h == S * i * H.T + R * i^2 / 2 - K * dT;
end
```

## `piezo_element`

Piezo element
A piece of ceramic that becomes longer under a voltage, and gives a charge under a force. It is an actuator and a sensor. The force that lengthens it acts from C to R.

**Assumptions:** linear, without hysteresis, creep and mass. Its length changes little.

**Equations:** with the stiffness k = F\_block/x\_free, the coupling g = F\_block/V\_most and the capacitance C\_s = C\_free - g^2/k of the held element, the force that R and C feel is f = k x + c\_d dx/dt - g v,
where x is the growth and v the voltage of p above n, and i = g dx/dt + C\_s dv/dt + v/R\_leak.
Energy: stores k x^2/2 + C\_s v^2/2; damping and leakage make heat. What one side gives through the coupling the other one takes.
Limits: real elements have a hysteresis of 10 % to 15 % and lose their polarisation above V\_most.
The default values are typical of a stack of 10 mm for 150 V.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `R` | `foundation.mechanical.translational.translational` | R |
| `C` | `foundation.mechanical.translational.translational` | C |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_most` | `150` | `V` | Voltage for which x\_free and F\_block hold |
| `x_free` | `10` | `um` | Growth at V\_most without a load |
| `F_block` | `900` | `N` | Force at V\_most if the length cannot change |
| `C_free` | `1.5` | `uF` | Capacitance of the element without a load |
| `c_d` | `100` | `N*s/m` | Damping |
| `R_leak` | `100` | `MOhm` | Resistance of the leakage |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `0` | `A` | Current from p to n |
| `f` | `0` | `N` | Force from R to C, positive if it is stretched |
| `v_c` | `0` | `V` | Voltage of p above n |
| `x` | `0` | `m` | Growth |

Equations:

```scape
branches
    i : p.i -> n.i;
    f : R.f -> C.f;
end

intermediates(Access = private, Energy = stored)
    held = k * x^2 / 2 + C_s * v_c^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = c_d * der(x)^2 + v_c^2 / R_leak;
end

equations
    assert(V_most > {0, 'V'} && x_free > {0, 'm'} && F_block > {0, 'N'}, 'V_most, x_free and F_block must be greater than 0');
    assert(C_free * V_most^2 > F_block * x_free, 'C_free must be greater than F_block*x_free/V_most^2, or it would give more energy than it takes');
    assert(c_d >= {0, 'N*s/m'} && R_leak > {0, 'Ohm'}, 'c_d must be 0 N*s/m or more and R_leak greater than 0 Ohm');
    v_c == p.v - n.v;
    der(x) == R.v - C.v;
    f == k * x + c_d * der(x) - g * v_c;
    i == g * der(x) + C_s * der(v_c) + v_c / R_leak;
end
```
