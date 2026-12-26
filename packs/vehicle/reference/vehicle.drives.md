<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# vehicle.drives

## `averaged_inverter`

Three-phase inverter, averaged over a turn of the field
Two levels between a direct voltage and the frame of a rotor. There are neither
pulses nor sine waves, so steps of the solver can be much longer than a period of the output.
The losses come from the same tables as those of electrical.converters.two\_level.

**Assumptions:** the currents and voltages of the three phases are sine waves that
change little within a turn. All devices have the temperature of H. Energies of
switching grow in proportion to the direct voltage. There is no dead time.

**Equations:** v = u v\_dc/2 - R\_loss i for both axes, where u is the voltage of a phase
as a share of half the direct voltage, seen from the rotor. R\_loss is chosen so that R\_loss \|i\|^2 is what
the devices of the three phases lose while they conduct, on average over a turn: for a phase with the
peak current I at the angle x, the switch carries I cos(x) for the share
(1 + m cos(x))/2 of the time and the diode for the rest, where m is the part of u in
phase with the current. The current from p to n is u i/2 + i\_sw, where i\_sw v\_dc are the
losses of switching at the same currents. The averages are sums over points values of x.
Energy: R\_loss \|i\|^2 + i\_sw v\_dc leaves as heat at H.
Limits: the length of u must not exceed sqrt(3/2), which belongs to sine waves
between -1 and 1. The switches differ from the diodes, which gives a small voltage across
the current; it is left out because it carries no power.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |
| `s` | [`vehicle.drives.two_axis`](vehicle.drives.md#two_axis) | dq |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` | `1 by 2 array` | u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `i_dq` | `1 by 2 array A` | Currents to the machine, i |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_sw` | `10` | `kHz` | Frequency of the carrier |
| `shift` | `0` |  | Position of the carrier at the start, as a share of its period |
| `I_data` | `[0, 10, 50, 100, 200, 400]` | `1 by 6 array A` | Currents of the tables, from 0 on |
| `T_data` | `[25, 150]` | `1 by 2 array degC` | Temperatures of the tables |
| `V_switch` | `[0, 0; 0.85, 0.75; 1.15, 1.15; 1.35, 1.45; 1.7, 2; 2.3, 3]` | `6 by 2 array V` | Voltage of a conducting switch; a row for each current, a column for each temperature |
| `V_diode` | `[0, 0; 0.85, 0.65; 1.2, 1.05; 1.45, 1.35; 1.8, 1.8; 2.35, 2.5]` | `6 by 2 array V` | Voltage of a conducting diode |
| `E_on` | `[0, 0; 1e-3, 1.5e-3; 3e-3, 4.5e-3; 6e-3, 9e-3; 13e-3, 19e-3; 32e-3, 45e-3]` | `6 by 2 array J` | Energy lost in turning on a switch, at V\_data |
| `E_off` | `[0, 0; 1e-3, 1.5e-3; 4e-3, 6e-3; 8e-3, 12e-3; 16e-3, 23e-3; 31e-3, 44e-3]` | `6 by 2 array J` | Energy lost in turning off a switch, at V\_data |
| `E_rec` | `[0, 0; 1.5e-3, 3e-3; 4e-3, 8e-3; 6.5e-3, 13e-3; 10e-3, 20e-3; 14e-3, 28e-3]` | `6 by 2 array J` | Recovery energy of a diode, at V\_data |
| `V_data` | `600` | `V` | Voltage at which the energies were measured |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i` | `[0, 0]` | `1 by 2 array A` | Currents out of s |
| `i_p` | `0` | `A` | Current from p to n |
| `R_loss` | `0` | `Ohm` | Resistance with the losses of conduction |
| `i_sw` | `0` | `A` | Current for the losses of switching |
| `loss` | `0` | `W` | Heat flow out of H |
| `v_dc` | `0` | `V` | Direct voltage |

Equations from `electrical.converters.loss_data`:

```scape
equations
    assert(f_sw > {0, 'Hz'}, 'f_sw must be greater than 0 Hz');
    assert(shift >= 0 && shift < 1, 'shift must be 0 or more and less than 1');
    assert(V_data > {0, 'V'}, 'V_data must be greater than 0 V');
    assert(I_data(1) == {0, 'A'} && V_switch(1, 1) == {0, 'V'} && V_diode(1, 1) == {0, 'V'}, 'the first point of the tables must be 0 A with 0 V');
end
```

Equations:

```scape
intermediates(Access = private)
    size_i = sqrt(i(1)^2 + i(2)^2 + tiny^2);
    now = sqrt(2 / 3) * size_i * c;  % Current of a phase at each point
    m = sqrt(2 / 3) * (u(1) * i(1) + u(2) * i(2)) / size_i;
    V_s = tablelookup(I_data, T_data, V_switch, now, repmat(H.T, 1, points));
    V_d = tablelookup(I_data, T_data, V_diode, now, repmat(H.T, 1, points));
    E = tablelookup(I_data, T_data, E_all, now, repmat(H.T, 1, points));
end

branches
    i : * -> s.i;
    i_p : p.i -> n.i;
    loss : * -> H.Q;
end

equations
    assert(v_dc > -0.01 * V_data, 'the voltage of p above n must not be negative');
    assert(u(1)^2 + u(2)^2 < 1.5 * 1.001, 'the inverter cannot give this voltage', Action = simscape.enum.assert.action.warn);
    v_dc == p.v - n.v;
    R_loss * size_i^2 == 3 / points * sum(now .* ((1 + m * c) / 2 .* V_s + (1 - m * c) / 2 .* V_d));
    i_sw == 3 / points * f_sw * sum(E) / V_data;
    s.v == u * v_dc / 2 - R_loss * i;
    i_p == (u(1) * i(1) + u(2) * i(2)) / 2 + i_sw;
    loss == R_loss * (i(1)^2 + i(2)^2) + i_sw * v_dc;
    i_dq == i;
end
```

## `detail`

How closely the inverter and the machine are modelled

| Choice | Value | Meaning |
| --- | --- | --- |
| `turns` | `1` | Averages over a turn of the field, for whole journeys |
| `phases` | `2` | Three sine waves without pulses, for some seconds |
| `pulses` | `3` | Every pulse of the inverter, for some milliseconds |

## `magnet_machine`

Permanent-magnet machine without sine waves
The machine electrical.machines.permanent\_magnet\_synchronous, connected in the
frame of its rotor. All voltages and currents are constant while torque and
speed are, so steps of the solver can be much longer than a period.

Reference frame: that of the rotor, with the power-invariant transform of
electrical.frames.rotor\_from\_phases. The d axis points along the flux of the magnets,
and the q axis is a quarter of an electrical turn ahead of it.

**Assumptions:** those of the machine with three phases, and a neutral point that
carries no current.

**Equations:** v\_d = R\_s i\_d + L\_d di\_d/dt - w\_e L\_q i\_q,
v\_q = R\_s i\_q + L\_q di\_q/dt + w\_e (L\_d i\_d + psi),
t\_e = pole\_pairs (psi + (L\_d - L\_q) i\_d) i\_q with psi = sqrt(3/2) psi\_m and
w\_e = pole\_pairs w. The rotor obeys J dw/dt = t\_e - D w - t.
Energy: stores (L\_d i\_d^2 + L\_q i\_q^2)/2 + J w^2/2; R\_s times the squares of
the currents and D w^2 become heat.
The default values are typical of a car with 80 kW.

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |
| `H` | `foundation.thermal.thermal` | H |
| `s` | [`vehicle.drives.two_axis`](vehicle.drives.md#two_axis) | dq |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `J` | `0.01` | `kg*m^2` | Moment of inertia of the rotor |
| `D` | `0` | `N*m*s/rad` | Friction for each radian per second |
| `heat_port` | `false` | `true or false` | Give the losses to a port H? |
| `pole_pairs` | `4` |  | Number of pairs of poles |
| `R_s` | `10` | `mOhm` | Resistance of a phase |
| `L_d` | `0.15` | `mH` | Inductance along the magnets |
| `L_q` | `0.35` | `mH` | Inductance across the magnets |
| `psi_m` | `0.075` | `Wb` | Peak flux of the magnets through a phase |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w_rotor` | `0` | `rad/s` | Speed of the rotor |
| `w` | `0` | `rad/s` | Speed of the rotor relative to the case |
| `t_e` | `0` | `N*m` | Torque of the field on the rotor |
| `t` | `0` | `N*m` | Torque that the shaft gives to what is connected to R |
| `t_case` | `0` | `N*m` | Torque that the case gives to what is connected to C |
| `loss` | `0` | `W` | Losses that become heat |
| `Q` | `0` | `W` | Heat flow out of H |
| `i` | `[0, 0]` | `1 by 2 array A` | Currents along d and along q |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | The bearings are dry and brake in proportion to the speed |
| `worn.drag` | `1e-3` | `N*m*s/rad` | Friction besides D |
| `seized` |  |  | The bearings jam and brake with a constant torque until the rotor rests. Near rest it creeps. The heat of the bearings counts as a loss of the machine. |
| `seized.torque` | `10` | `N*m` | Friction besides D |
| `seized.slow` | `0.1` | `rad/s` | Speed at which it has 76 % of this |
| `weakened` |  |  | The magnets lost a part of their field |
| `weakened.share` | `0.8` |  | Field that is left, as a share |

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
    w_e = pole_pairs * w;
    psi_d = L_d * i(1) + sqrt(3 / 2) * psi_m;
    psi_q = L_q * i(2);
end

intermediates(Access = private, Energy = stored)
    field = (L_d * i(1)^2 + L_q * i(2)^2) / 2;
end

branches
    i : s.i -> *;
end

equations
    assert(pole_pairs >= 1, 'pole_pairs must be 1 or more');
    assert(pole_pairs == round(pole_pairs), 'pole_pairs must be a whole number');
    assert(R_s > {0, 'Ohm'}, 'R_s must be greater than 0 Ohm');
    assert(L_d > {0, 'H'} && L_q > {0, 'H'}, 'L_d and L_q must be greater than 0 H');
    assert(psi_m >= {0, 'Wb'}, 'psi_m must be 0 Wb or more');
    s.v(1) == R_s * i(1) + L_d * der(i(1)) - w_e * psi_q;
    s.v(2) == R_s * i(2) + L_q * der(i(2)) + w_e * psi_d;
    t_e == pole_pairs * (psi_d * i(2) - psi_q * i(1));
    P_copper == R_s * (i(1)^2 + i(2)^2);
end

faults
    fault weakened
        % The magnets lost a part of their field
        parameters
            share = 0.8;  % Field that is left, as a share
        end
        changes
            psi_m = psi_m * (1 - (1 - share) * severity);
        end
        equations
            assert(share > 0 && share <= 1, 'share must be greater than 0 and at most 1');
        end
    end
end
```

## `traction_drive`

Electric drive for a car
An inverter, a permanent-magnet machine and the control of its currents in the frame of
the rotor. The signal torque is what the machine shall give.

**Assumptions:** with model = turns there are only averages over a turn of the field; with
phases, the three phases carry sine waves; with pulses, every pulse of the
inverter is computed. All three have the same ports, parameters and control. The inverter and
the machine have one temperature each. There are no losses in the iron.

**Equations:** those of the parts. The inverter and the machine warm up by
capacity der(T) = loss - (T - H.T)/resistance. The capacitor C\_dc supports the
direct voltage and is charged at the start. The search for that voltage begins at 350 V, so a heavy load
beside the drive starts at the higher of its two possible voltages. The control does not know the voltage that the switches lose, about 1 V;
its integral parts make up for it within about L\_q/R\_s.
Energy: stores that of the machine and the capacitor; all losses leave as heat at H.
Limits: control and machine have the same parameters. t\_most and P\_most must be
possible with the direct voltage.

![Parts and connections of `traction_drive`](diagrams/vehicle.drives.traction_drive.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `torque` | `N*m` | t |

| Output | Unit | Meaning |
| --- | --- | --- |
| `w` | `rad/s` | Speed, w |
| `most` | `N*m` | Largest torque at this speed, max |
| `T_inverter` | `K` | Temperature of the inverter, Ti |
| `T_machine` | `K` | Temperature of the machine, Tm |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `vehicle.drives.detail.turns` | [`vehicle.drives.detail`](vehicle.drives.md#detail): `turns`, `phases`, `pulses` | Averages over a turn, sine waves, or pulses |
| `t_most` | `220` | `N*m` | Largest torque |
| `P_most` | `80` | `kW` | Largest power at the shaft |
| `t_c` | `2` | `ms` | Time constant of the currents |
| `pole_pairs` | `4` |  | Number of pairs of poles |
| `R_s` | `10` | `mOhm` | Resistance of a phase |
| `L_d` | `0.15` | `mH` | Inductance along the magnets |
| `L_q` | `0.35` | `mH` | Inductance across the magnets |
| `psi_m` | `0.075` | `Wb` | Peak flux of the magnets through a phase |
| `J` | `0.03` | `kg*m^2` | Moment of inertia of the rotor |
| `D` | `1e-3` | `N*m*s/rad` | Friction of the rotor for each radian per second |
| `w_start` | `0` | `rad/s` | Speed at the start |
| `C_dc` | `0.5` | `mF` | Capacitor at the direct voltage |
| `f_sw` | `10` | `kHz` | Frequency of the pulses |
| `T_start` | `298.15` | `K` | Temperature at the start |
| `inverter_capacity` | `3` | `kJ/K` | Heat capacity of the inverter |
| `inverter_resistance` | `0.02` | `K/W` | From the inverter to the coolant |
| `machine_capacity` | `20` | `kJ/K` | Heat capacity of the machine |
| `machine_resistance` | `0.03` | `K/W` | From the machine to the coolant |

| Part | Component | Meaning |
| --- | --- | --- |
| `link` | `foundation.electrical.elements.capacitor` | at(1, 3) |
| `voltage` | `foundation.electrical.sensors.voltage` | at(1, 1) |
| `speed` | `foundation.mechanical.sensors.rotational_motion` | at(5, 1) |
| `reference` | [`vehicle.control.current_reference`](vehicle.control.md#current_reference) | at(1, 2) |
| `controller` | [`vehicle.control.current_controller`](vehicle.control.md#current_controller) | at(2, 2) |
| `case_i` | `foundation.thermal.elements.mass` | at(3, 4) |
| `case_m` | `foundation.thermal.elements.mass` | at(4, 4) |
| `wall_i` | `foundation.thermal.elements.resistance` | at(3, 5) |
| `wall_m` | `foundation.thermal.elements.resistance` | at(4, 5) |
| `inverter` | [`vehicle.drives.averaged_inverter`](vehicle.drives.md#averaged_inverter) | at(3, 3) |
| `machine` | [`vehicle.drives.magnet_machine`](vehicle.drives.md#magnet_machine) | at(4, 3) |
| `inverter` | [`vehicle.drives.averaged_inverter`](vehicle.drives.md#averaged_inverter) | at(3, 3) |
| `machine` | [`vehicle.drives.magnet_machine`](vehicle.drives.md#magnet_machine) | at(5, 3) |
| `currents` |  | at(4, 3) |
| `frame` |  | at(3, 2) |

Equations:

```scape
if model == vehicle.drives.detail.turns
    components
        inverter = vehicle.drives.averaged_inverter(f_sw = f_sw);  % at(3, 3)
        machine = vehicle.drives.magnet_machine(heat_port = true, pole_pairs = pole_pairs, R_s = R_s, L_d = L_d, L_q = L_q, ...
            psi_m = psi_m, J = J, D = D, w_rotor.value = w_start);  % at(4, 3)
    end
    connections
        connect(controller.u, inverter.u);
        connect(inverter.s, machine.s);
        connect(inverter.i_dq, controller.i);
    end
else
    components
        inverter = electrical.converters.two_level(f_sw = f_sw, ...
            model = electrical.converters.fidelity(double(model) - 1));  % at(3, 3)
        machine = electrical.machines.permanent_magnet_synchronous(heat_port = true, pole_pairs = pole_pairs, ...
            R_s = R_s, L_d = L_d, L_q = L_q, psi_m = psi_m, J = J, D = D, w_rotor.value = w_start);  % at(5, 3)
        currents = foundation.electrical.sensors.three_phase;                                        % at(4, 3)
        frame = vehicle.drives.frame_change(pole_pairs = pole_pairs);                                % at(3, 2)
    end
    connections
        connect(controller.u, frame.u_dq);
        connect(frame.u, inverter.u);
        connect(inverter.a, currents.p);
        connect(currents.n, machine.s);
        connect(currents.I, frame.i);
        connect(speed.A, frame.angle);
        connect(frame.i_dq, controller.i);
    end
end

connections
    connect(p, link.p, voltage.p, inverter.p);
    connect(n, link.n, voltage.n, inverter.n);
    connect(torque, reference.torque);
    connect(speed.W, reference.w, controller.w, w);
    connect(voltage.V, reference.v_dc, controller.v_dc);
    connect(reference.i, controller.i_ref);
    connect(reference.most, most);
    connect(machine.R, speed.R, R);
    connect(machine.C, speed.C, C);
    connect(inverter.H, case_i.M, wall_i.A);
    connect(machine.H, case_m.M, wall_m.A);
    connect(wall_i.B, wall_m.B, H);
end

equations
    T_inverter == case_i.T;
    T_machine == case_m.T;
end

equations(Initial = true)
    link.i == {0, 'A'};  % The capacitor is charged at the start
end
```

## `two_axis`

Three phases seen from a rotor
One connection carries what flows between an inverter and a machine, as values
along the d and the q axis of the rotor. The transform is the power-invariant one
of the package electrical, so the voltages times the currents are the power of
all three phases. There is no part that all phases have in common.

| Potential | Unit | Meaning |
| --- | --- | --- |
| `v` | `V` | Voltages above the neutral point, along d and along q |

| Flow | Unit | Meaning |
| --- | --- | --- |
| `i` | `A` | Currents along d and along q |
