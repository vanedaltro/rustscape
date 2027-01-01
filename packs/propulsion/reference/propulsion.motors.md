<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# propulsion.motors

## `averaged_machine`

Brushless machine without commutation
The machine electronics.motors.brushless, averaged over the steps of its driver, with a resistance that
rises with the temperature of the port H. All voltages and currents are constant while torque and speed
are, so steps of the solver can be much longer than a turn.

**Assumptions:** those of the machine with three windings, and a driver that always uses the two windings
whose voltage is flat. They appear as windings 1 and 2, whichever they are, and winding 3 stands for the
open one. Its voltage is nearly zero on average, but a driver has to see from it how fast the motor turns, as the
drivers without sensors do. So it shows a hundredth of the flat voltage, which has no influence on the rest. The machine does not know what the change from one winding to the
next costs: propulsion.controllers.averaged\_bridge and speed\_controller take it into account.

**Equations:** V\_k - v\_star = R\_w I\_k + L\_s dI\_k/dt + K w f\_k with f = \[1, -1, 0.01\], I\_1 + I\_2 + I\_3 = 0 and
R\_w = R\_s (1 + alpha (H.T - T\_ref)). The torque is t\_e = K (f\_1 I\_1 + f\_2 I\_2 + f\_3 I\_3), which is 2 K i with i = (I\_1 - I\_2)/2. The rotor
obeys J dw/dt = t\_e - D w - t.
Sensors: h = \[1, 0, 1\], with which a bridge with six steps uses windings 1 and 2.
Energy: stores L\_s (I\_1^2 + I\_2^2 + I\_3^2)/2 + J w^2/2; R\_w times the squares of the currents
and D w^2 become heat.
Limits: the heat from the ripple of the current is left out. At a bridge that leaves out the change of the
windings too, such as electronics.drivers.six\_step\_bridge, a motor of 60 g is up to 10 % too fast at full load.
propulsion.controllers.averaged\_bridge says how far both agree with three windings.
It was not compared with a measurement, but with the machine with three windings.
The default values are typical of a motor of 60 g with 900 rpm/V.

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |
| `H` | `foundation.thermal.thermal` | H |
| `s` | `foundation.electrical.three_phase` | ~ |

| Output | Unit | Meaning |
| --- | --- | --- |
| `h` | `1 by 3 array` | h |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `J` | `0.01` | `kg*m^2` | Moment of inertia of the rotor |
| `D` | `0` | `N*m*s/rad` | Friction for each radian per second |
| `heat_port` | `true` | `true or false` | Give the losses to a port H? |
| `R_s` | `50` | `mOhm` | Resistance of one winding at T\_ref, half of that between two terminals |
| `alpha` | `3.93e-3` | `1/K` | Rise of the resistance for each kelvin, as a share of R\_s |
| `T_ref` | `293.15` | `K` | Temperature at which a winding has R\_s |
| `L_s` | `12.5` | `uH` | Inductance of one winding, half of that between two terminals |
| `K` | `5.24e-3` | `V*s/rad` | Flat voltage of one winding for each radian per second |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w_rotor` | `0` | `rad/s` | Speed of the rotor |
| `w` | `0` | `rad/s` | Speed of the rotor relative to the case |
| `t_e` | `0` | `N*m` | Torque of the field on the rotor |
| `t` | `0` | `N*m` | Torque that the shaft gives to what is connected to R |
| `t_case` | `0` | `N*m` | Torque that the case gives to what is connected to C |
| `loss` | `0` | `W` | Losses that become heat |
| `Q` | `0` | `W` | Heat flow out of H |
| `I` | `[0, 0, 0]` | `1 by 3 array A` | Currents into the windings |
| `i_1` | `0` | `A` | Current into winding 1 |
| `i_2` | `0` | `A` | Current into winding 2 |
| `v_star` | `0` | `V` | Potential of the point in which the windings meet |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | The bearings are dry and brake in proportion to the speed |
| `worn.drag` | `1e-3` | `N*m*s/rad` | Friction besides D |
| `seized` |  |  | The bearings jam and brake with a constant torque until the rotor rests. Near rest it creeps. The heat of the bearings counts as a loss of the machine. |
| `seized.torque` | `10` | `N*m` | Friction besides D |
| `seized.slow` | `0.1` | `rad/s` | Speed at which it has 76 % of this |

Equations from `electrical.machines.machine`:

```scape
intermediates(Access = private, Energy = stored)
    motion = J * w_rotor^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = loss;
end

branches
    t : * -> R.t;
    t_case : * -> C.t;
end

equations
    assert(J > {0, 'kg*m^2'}, 'J must be greater than 0 kg*m^2');
    assert(D >= {0, 'N*m*s/rad'}, 'D must be 0 N*m*s/rad or more');
    w_rotor == R.w;
    w == R.w - C.w;
    turning : J * der(w_rotor) == t_e - D * w - t;
    holding : t_case == D * w - t_e;
    losses : loss == P_copper + D * w^2;
end

if heat_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    variables
        Q = {0, 'W'};  % Heat flow out of H
    end
    branches
        Q : * -> H.Q;
    end
    equations
        Q == loss;
    end
end

faults
    fault worn
        % The bearings are dry and brake in proportion to the speed
        parameters
            drag = {1e-3, 'N*m*s/rad'};  % Friction besides D
        end
        changes
            D = D + drag * severity;
        end
        equations
            assert(drag >= {0, 'N*m*s/rad'}, 'drag must be 0 N*m*s/rad or more');
        end
    end
    fault seized
        % The bearings jam and brake with a constant torque until the rotor rests. Near rest it
        % creeps. The heat of the bearings counts as a loss of the machine.
        parameters
            torque = {10, 'N*m'};   % Friction besides D
            slow = {0.1, 'rad/s'};  % Speed at which it has 76 % of this
        end
        equations
            assert(torque >= {0, 'N*m'}, 'torque must be 0 N*m or more');
            assert(slow > {0, 'rad/s'}, 'slow must be greater than 0 rad/s');
            turning : J * der(w_rotor) == t_e - D * w - torque * tanh(w / slow) - t;
            holding : t_case == D * w + torque * tanh(w / slow) - t_e;
            losses : loss == P_copper + D * w^2 + torque * tanh(w / slow) * w;
        end
    end
end
```

Equations:

```scape
intermediates(Access = private)
    R_w = R_s * (1 + alpha * (H.T - T_ref));
    shape = [1, -1, 0.01];  % Voltage of each winding relative to the flat one
end

intermediates(Access = private, Energy = stored)
    field = L_s * sum(I.^2) / 2;
end

branches
    I : s.I -> *;
end

equations
    assert(R_s > {0, 'Ohm'}, 'R_s must be greater than 0 Ohm');
    assert(L_s > {0, 'H'}, 'L_s must be greater than 0 H');
    assert(K > {0, 'V*s/rad'}, 'K must be greater than 0 V*s/rad');
    h == [1, 0, 1];
    I == [i_1, i_2, -i_1 - i_2];
    3 * v_star == sum(s.V) - K * w * sum(shape);
    s.V(1) - v_star == R_w * i_1 + L_s * der(i_1) + K * w;
    s.V(2) - v_star == R_w * i_2 + L_s * der(i_2) - K * w;
    t_e == K * sum(shape .* I);
    P_copper == R_w * sum(I.^2);
end
```

## `brushless`

Brushless motor for a propeller
A motor with losses in the winding, the iron and the bearings, which warms up. A driver with
six steps, such as electronics.drivers.six\_step\_bridge, feeds it at s and reads its sensors h.
propulsion.motors.data\_sheet finds the parameters from the numbers of a data sheet.

**Assumptions:** with model = turns there are only averages over a turn of the field, as in
propulsion.motors.averaged\_machine; with windings, the three windings of
electronics.motors.brushless carry their currents one after the other. Both have the same
ports, parameters, losses and heat, and propulsion.controllers.averaged\_bridge, which has to
feed the averages, says how far they agree. The winding has one temperature, and the iron, the housing and the bearings together have
another, that of the case.

**Equations:** those of the parts. The resistance of a winding is R\_s (1 + alpha (T\_winding - T\_ref)).
Losses are copper = the resistance times the squares of the currents, iron = t\_hysteresis \|w\| + k\_eddy w^2
and bearings = t\_bearing \|w\|. Heat flows by
C\_winding dT\_winding/dt = copper - (T\_winding - T\_case)/R\_winding and
C\_case dT\_case/dt = iron + bearings + (T\_winding - T\_case)/R\_winding - (T\_case - H.T)/R\_case.
Energy: stores that of the currents, the rotor and the two bodies; all losses leave as heat at H, the air.
Limits: the field of the magnets does not fall as they warm up, the inductance does not saturate, and the
losses in the iron do not grow with the current. The current has no extra loss at the surface of thick wires.
R\_case is that of one flow of air. With strong heating and a constant current there may be no steady
temperature: then R\_s alpha times the sum of the squared currents and R\_winding + R\_case reaches 1.
The run warns if the winding becomes hotter than T\_most.
It was not compared with a measurement.
The default values are our own, typical of a motor of 60 g with 900 rpm/V, 0.1 Ohm between two terminals, 0.6 A
without load at 10 V and 18 A at most.

![Parts and connections of `brushless`](diagrams/propulsion.motors.brushless.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `s` | `foundation.electrical.three_phase` | ~ |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `h` | `1 by 3 array` | Sensors of the position, h |
| `w` | `rad/s` | Speed, w |
| `current` | `A` | Current in two windings that makes the torque, i |
| `copper` | `W` | Losses in the winding, Pc |
| `iron` | `W` | Losses in the iron, Pi |
| `bearings` | `W` | Losses in the bearings, Pb |
| `T_winding` | `K` | Temperature of the winding, Tw |
| `T_case` | `K` | Temperature of the case, Tc |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `propulsion.motors.detail.turns` | [`propulsion.motors.detail`](propulsion.motors.md#detail): `turns`, `windings` | Averages over a turn, or three windings |
| `pole_pairs` | `7` |  | Number of pairs of poles |
| `R_s` | `50` | `mOhm` | Resistance of one winding at T\_ref, half of that between two terminals |
| `L_s` | `12.5` | `uH` | Inductance of one winding, half of that between two terminals |
| `K` | `5.24e-3` | `V*s/rad` | Flat voltage of one winding for each radian per second |
| `t_hysteresis` | `2.4` | `mN*m` | Torque of the hysteresis in the iron |
| `k_eddy` | `3.4e-6` | `N*m*s/rad` | Torque of the eddy currents for each radian per second |
| `t_bearing` | `0.8` | `mN*m` | Torque of the bearings |
| `J` | `3.5e-6` | `kg*m^2` | Moment of inertia of the rotor |
| `w_start` | `0` | `rad/s` | Speed at the start |
| `alpha` | `3.93e-3` | `1/K` | Rise of the resistance for each kelvin, as a share of R\_s |
| `T_ref` | `293.15` | `K` | Temperature at which the winding has R\_s |
| `C_winding` | `4.6` | `J/K` | Heat capacity of the winding |
| `C_case` | `24` | `J/K` | Heat capacity of iron, housing and magnets |
| `R_winding` | `0.40` | `K/W` | Thermal resistance from the winding to the case |
| `R_case` | `1.1` | `K/W` | Thermal resistance from the case to the air at H |
| `T_start` | `298.15` | `K` | Temperature at the start |
| `T_most` | `423.15` | `K` | Temperature of the winding above which the run warns |

| Part | Component | Meaning |
| --- | --- | --- |
| `running` | [`propulsion.motors.running_losses`](propulsion.motors.md#running_losses) | at(3, 1) |
| `winding` | `foundation.thermal.elements.mass` | at(1, 2) |
| `housing` | `foundation.thermal.elements.mass` | at(3, 2) |
| `inside` | `foundation.thermal.elements.resistance` | at(2, 2) |
| `outside` | `foundation.thermal.elements.resistance` | at(3, 3) |
| `machine` | [`propulsion.motors.averaged_machine`](propulsion.motors.md#averaged_machine) | at(2, 1) |
| `wires` |  | at(1, 1) |
| `machine` | [`propulsion.motors.averaged_machine`](propulsion.motors.md#averaged_machine) | at(2, 1) |

Equations:

```scape
if model == propulsion.motors.detail.turns
    components
        machine = propulsion.motors.averaged_machine(R_s = R_s, alpha = alpha, T_ref = T_ref, L_s = L_s, K = K, J = J, ...
            w_rotor.value = w_start);  % at(2, 1)
    end
    connections
        connect(s, machine.s);
    end
    equations
        copper == machine.loss;
    end
else
    components
        wires = propulsion.motors.warm_wires(R_s = R_s, alpha = alpha, T_cold = T_cold);  % at(1, 1)
        machine = electronics.motors.brushless(heat_port = true, pole_pairs = pole_pairs, R_s = R_cold, L_s = L_s, K = K, ...
            J = J, w_rotor.value = w_start);  % at(2, 1)
    end
    connections
        connect(s, wires.p);
        connect(wires.n, machine.s);
        connect(wires.H, machine.H);
    end
    equations
        copper == machine.loss + wires.heat;
    end
end

connections
    connect(machine.h, h);
    connect(machine.R, running.R, R);
    connect(machine.C, running.C, C);
    connect(machine.H, winding.M, inside.A);
    connect(inside.B, running.H, housing.M, outside.A);
    connect(outside.B, H);
    connect(running.iron, iron);
    connect(running.bearings, bearings);
end

equations
    assert(pole_pairs >= 1 && pole_pairs == round(pole_pairs), 'pole_pairs must be a whole number of 1 or more');
    assert(R_s > {0, 'Ohm'}, 'R_s must be greater than 0 Ohm');
    assert(alpha >= {0, '1/K'}, 'alpha must be 0 1/K or more');
    assert(R_cold > {0, 'Ohm'}, 'alpha is too large: the resistance would be negative at 213 K');
    assert(C_winding > {0, 'J/K'} && C_case > {0, 'J/K'}, 'C_winding and C_case must be greater than 0 J/K');
    assert(T_start >= T_cold, 'T_start must be 213.15 K or more');
    assert(T_winding <= T_most, 'the winding is hotter than T_most', Action = simscape.enum.assert.action.warn);
    w == machine.w;
    current == machine.t_e / (2 * K);
    T_winding == winding.T;
    T_case == housing.T;
end
```

## `commutation`

What the change of the windings means for the averages of a brushless motor
A bridge with six steps moves the current from one winding to the next six times in each turn of the
field. The old winding keeps a current for a while, which takes a diode. This function gives the averages that follow
for a motor at the speed w, if the current i makes its torque, t\_e = 2 K i. e = 2 K w is the voltage of two windings by
the rotation, v\_m the average voltage that the switches give them, v that of the supply, R the resistance of a winding
with its switch, and L\_s its inductance. i, w, e and v\_m have signs; with i w \< 0 the motor brakes.

Results: lost is the voltage that i sees less than v\_m, so v\_m = e + 2 R i + lost. Its power is not heat: it goes
back to the supply. tail is the average current in the diodes. The winding in the middle of a change carries
\|i\| + late on average. squares is what the squares of the three currents have more than 2 i^2.

**Equations:** in a step of the length T = pi/(3 pole\_pairs \|w\|), let I be the current before the change. That of the old
winding, x, ends by L\_s dx/dt = -(A + \|e\| s (1 - 2 t/T))/3 - R x, where s is 1 for a motor that drives and -1 for one that
brakes, because the voltage of this winding changes its sign within the step. Changes of the upper and the lower side take
turns, with A = \|v\_m\| + 2 V\_diode and A = 2 v - \|v\_m\| + 2 V\_diode. While a motor brakes, the
first of them can last for most of the step. With x known, the currents follow without further assumptions: the
current of the winding that stays, less x/2, goes from I/2 to I as an exponential with the time constant L\_s/R. So
\|i\| = mean I + tail/2 - late with mean = 1 + 1/(2 (e^y - 1)) - 1/(2 y) for y = T R/L\_s, where late is the
average of x t/T, and \|lost\| = L\_s I/T - R tail + 2 R late.
Limits: x must end within a step. R x is taken as 0.6 R I. A winding that is open conducts again if the voltage of the
motor is above that of the supply, or if it brakes near v\_m = 0; this is left out.
It was compared with electronics.motors.brushless, as propulsion.controllers.averaged\_bridge says, and not with a
measurement.

```scape
[lost, tail, late, squares] = commutation(pole_pairs, L_s, R, w, i, e, v_m, v, V_diode)
```

## `data_sheet`

Motor for a propeller from the numbers of its data sheet
Finds the parameters of propulsion.motors.brushless. K\_v is the speed without load at the voltage V\_0,
divided by it, and R\_line the resistance between two terminals at 20 degC. I\_0 is the current without load
at V\_0. Both can have two values, such as {\[8, 16\], 'V'} and {\[0.5, 0.7\], 'A'}; K\_v then belongs to the
first. I\_most is the largest current from the supply that the motor carries for long in the air of its
propeller, poles the number of magnets, and mass that of the motor.

**Equations:** R\_s = R\_line/2 and 2 K = (V\_0 - R\_line i - lost)/(K\_v V\_0), where lost is the small voltage that the change of the
windings takes, by propulsion.motors.commutation, and i = (I\_0 V\_0 - losses of the diodes)/(V\_0 - lost). Without load, the torque 2 K i is all that
iron and bearings take. With two voltages, a straight line over the speed gives its constant part and k\_eddy.
What a data sheet does not say is set to typical values of our own, which can be wrong by a factor of two.
Replace them where you know better: with one voltage, half of the torque without load comes from eddy
currents; a quarter of the constant part comes from the bearings; L\_s/R\_s = 0.25 ms; the winding is a
fifth of the mass, with 385 J/(kg K), and the rest has 500 J/(kg K); the diameter is
28 mm (mass/55 g)^(1/3), and J = 0.07 mass diameter^2. At I\_most and the speed K\_v V\_0, the winding is steady at 120 degC
in air of 25 degC, and a quarter of this rise lies between the winding and the case.

```scape
[pole_pairs, R_s, L_s, K, t_hysteresis, k_eddy, t_bearing, J, C_winding, C_case, R_winding, R_case] = data_sheet(K_v, R_line, V_0, I_0, I_most, poles, mass)
```

## `detail`

How closely a motor is modelled

| Choice | Value | Meaning |
| --- | --- | --- |
| `turns` | `1` | Averages over a turn of the field, for whole flights |
| `windings` | `2` | Three windings with their commutation, for some seconds |

## `ending`

Current of a winding that is switched off
A helper of propulsion.motors.commutation. In the share z of a step, from 0 to 1, the current is x = I - b z - c z^2 until it is zero, with
b = k (A + q) + 0.6 y I and c = -k q. tail is the average of x over the step, late that of x z, and squares
that of x^2.

```scape
[tail, late, squares] = ending(I, A, q, y, k)
```

## `running_losses`

Losses of a motor that turns
The torque with which iron and bearings brake the rotor R against the case C. Each makes its own heat.

**Assumptions:** the field in the iron is that of the magnets, so the losses do not depend on the current.
Turning the field in the iron once costs a fixed energy by hysteresis, and eddy currents grow with the
speed. The bearings brake with a constant torque.

**Equations:** iron = t\_hysteresis \|w\| + k\_eddy w^2 and bearings = t\_bearing \|w\|. The constant torques turn
their direction as tanh(w/slow).
Energy: stores none; the torque times the speed is heat.
Limits: near rest, below slow, the constant torques fade, so a stopped rotor is not held. The drag of the
air on the rotor is not a part of its own; a filler that uses the current without load counts it with the
iron and the bearings.
It was not compared with a measurement.
The default values are typical of a motor of 60 g with 900 rpm/V.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |
| `iron` | `W` | Losses in the iron, Pi |
| `bearings` | `W` | Losses in the bearings, Pb |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `true` | `true or false` | Give the heat to a thermal port H? |
| `t_hysteresis` | `2.4` | `mN*m` | Torque of the hysteresis in the iron |
| `k_eddy` | `3.4e-6` | `N*m*s/rad` | Torque of the eddy currents for each radian per second |
| `t_bearing` | `0.8` | `mN*m` | Torque of the bearings |
| `slow` | `1` | `rad/s` | Speed at which the constant torques have 76 % of their size |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |

Equations from `driveline.heated`:

```scape
if heat_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    variables
        Q = {0, 'W'};  % Heat flow from the port H into the part
    end
    branches
        Q : H.Q -> *;
    end
    equations
        Q == -heat;
    end
end
```

Equations:

```scape
intermediates(Access = private)
    way = tanh(w / slow);
end

branches
    t : R.t -> C.t;
end

equations
    assert(t_hysteresis >= {0, 'N*m'}, 't_hysteresis must be 0 N*m or more');
    assert(k_eddy >= {0, 'N*m*s/rad'}, 'k_eddy must be 0 N*m*s/rad or more');
    assert(t_bearing >= {0, 'N*m'}, 't_bearing must be 0 N*m or more');
    assert(slow > {0, 'rad/s'}, 'slow must be greater than 0 rad/s');
    w == R.w - C.w;
    t == (t_hysteresis + t_bearing) * way + k_eddy * w;
    iron == (t_hysteresis * way + k_eddy * w) * w;
    bearings == t_bearing * way * w;
    heat == iron + bearings;
end
```
