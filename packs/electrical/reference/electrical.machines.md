<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electrical.machines

## `dc_permanent_magnet`

Direct-current machine with permanent magnets
Current that enters at p drives R forward, and forward motion makes p
positive. It works as a motor and as a generator.

**Assumptions:** the flux of the magnets is constant, and the brushes have no
voltage of their own. There are no losses in iron. Resistance does not depend
on temperature.

**Equations:** v = R\_a i + L\_a di/dt + K w, t\_e = K i and
J dw/dt = t\_e - D w - t, where w is the speed of R relative to C and t the
torque of the shaft. In steady state at the voltage v the torque is
K (v - K w)/R\_a - D w.
Energy: stores L\_a i^2/2 + J w^2/2; R\_a i^2 + D w^2 becomes heat.
The default values are typical of a motor for 24 V and 100 W.

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |
| `H` | `foundation.thermal.thermal` | H |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `J` | `0.01` | `kg*m^2` | Moment of inertia of the rotor |
| `D` | `0` | `N*m*s/rad` | Friction for each radian per second |
| `heat_port` | `false` | `true or false` | Give the losses to a port H? |
| `R_a` | `0.5` | `Ohm` | Resistance of the armature |
| `L_a` | `0.5` | `mH` | Inductance of the armature |
| `K` | `0.07` | `V*s/rad` | Volts for each radian per second, or newton metres for each ampere |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w_rotor` | `0` | `rad/s` | Speed of the rotor |
| `w` | `0` | `rad/s` | Speed of the rotor relative to the case |
| `t_e` | `0` | `N*m` | Torque of the field on the rotor |
| `t` | `0` | `N*m` | Torque that the shaft gives to what is connected to R |
| `t_case` | `0` | `N*m` | Torque that the case gives to what is connected to C |
| `loss` | `0` | `W` | Losses that become heat |
| `Q` | `0` | `W` | Heat flow out of H |
| `i` | `0` | `A` | Current from p to n |
| `v` | `0` | `V` | Voltage of p above n |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | The bearings are dry and brake in proportion to the speed |
| `worn.drag` | `1e-3` | `N*m*s/rad` | Friction besides D |
| `seized` |  |  | The bearings jam and brake with a constant torque until the rotor rests. Near rest it creeps. The heat of the bearings counts as a loss of the machine. |
| `seized.torque` | `10` | `N*m` | Friction besides D |
| `seized.slow` | `0.1` | `rad/s` | Speed at which it has 76 % of this |
| `weakened` |  |  | The magnets lost a part of their field |
| `weakened.share` | `0.8` |  | Field that is left, as a share |
| `shorted` |  |  | Some turns of the armature touch each other. Their own current is neglected. |
| `shorted.share` | `0.1` |  | Share of the turns that is bridged |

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
branches
    i : p.i -> n.i;
end

intermediates(Access = private, Energy = stored)
    field = L_a * i^2 / 2;
end

equations
    assert(R_a > {0, 'Ohm'}, 'R_a must be greater than 0 Ohm');
    assert(L_a > {0, 'H'}, 'L_a must be greater than 0 H');
    assert(K > {0, 'V*s/rad'}, 'K must be greater than 0 V*s/rad');
    v == p.v - n.v;
    v == R_a * i + L_a * der(i) + K * w;
    t_e == K * i;
    P_copper == R_a * i^2;
end

faults
    fault weakened
        % The magnets lost a part of their field
        parameters
            share = 0.8;  % Field that is left, as a share
        end
        changes
            K = K * (1 - (1 - share) * severity);
        end
        equations
            assert(share > 0 && share <= 1, 'share must be greater than 0 and at most 1');
        end
    end
    fault shorted
        % Some turns of the armature touch each other. Their own current is neglected.
        parameters
            share = 0.1;  % Share of the turns that is bridged
        end
        changes
            R_a = R_a * (1 - share);
            L_a = L_a * (1 - share)^2;
            K = K * (1 - share);
        end
        equations
            assert(share >= 0 && share < 1, 'share must be at least 0 and below 1');
        end
    end
end
```

## `dc_wound`

Direct-current machine with a field winding
The armature lies between p and n and the field winding between f and g. They
can have supplies of their own, or be connected in parallel or in series. If
both currents enter at p and f, they drive R forward.

**Assumptions:** the flux is proportional to the current of the field winding,
without saturation. The current of the armature does not weaken it. The brushes
have no voltage of their own, and there are no losses in iron.

**Equations:** v = R\_a i + L\_a di/dt + L\_af i\_f w,
v\_f = R\_f i\_f + L\_f di\_f/dt, t\_e = L\_af i\_f i and J dw/dt = t\_e - D w - t, where
w is the speed of R relative to C and t the torque of the shaft.
Energy: stores L\_a i^2/2 + L\_f i\_f^2/2 + J w^2/2; R\_a i^2 + R\_f i\_f^2 + D w^2
becomes heat.
The default values are typical of a motor for 220 V and 4 kW.

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |
| `H` | `foundation.thermal.thermal` | H |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `f` | `foundation.electrical.electrical` | f+ |
| `g` | `foundation.electrical.electrical` | f- |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `J` | `0.01` | `kg*m^2` | Moment of inertia of the rotor |
| `D` | `0` | `N*m*s/rad` | Friction for each radian per second |
| `heat_port` | `false` | `true or false` | Give the losses to a port H? |
| `R_a` | `1` | `Ohm` | Resistance of the armature |
| `L_a` | `10` | `mH` | Inductance of the armature |
| `R_f` | `220` | `Ohm` | Resistance of the field winding |
| `L_f` | `40` | `H` | Inductance of the field winding |
| `L_af` | `1.2` | `H` | Voltage of the armature for each ampere of the field and radian per second |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w_rotor` | `0` | `rad/s` | Speed of the rotor |
| `w` | `0` | `rad/s` | Speed of the rotor relative to the case |
| `t_e` | `0` | `N*m` | Torque of the field on the rotor |
| `t` | `0` | `N*m` | Torque that the shaft gives to what is connected to R |
| `t_case` | `0` | `N*m` | Torque that the case gives to what is connected to C |
| `loss` | `0` | `W` | Losses that become heat |
| `Q` | `0` | `W` | Heat flow out of H |
| `i` | `0` | `A` | Current from p to n |
| `v` | `0` | `V` | Voltage of p above n |
| `i_f` | `0` | `A` | Current from f to g |
| `v_f` | `0` | `V` | Voltage of f above g |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | The bearings are dry and brake in proportion to the speed |
| `worn.drag` | `1e-3` | `N*m*s/rad` | Friction besides D |
| `seized` |  |  | The bearings jam and brake with a constant torque until the rotor rests. Near rest it creeps. The heat of the bearings counts as a loss of the machine. |
| `seized.torque` | `10` | `N*m` | Friction besides D |
| `seized.slow` | `0.1` | `rad/s` | Speed at which it has 76 % of this |
| `shorted` |  |  | Some turns of the armature touch each other. Their own current is neglected. |
| `shorted.share` | `0.1` |  | Share of the turns that is bridged |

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
branches
    i : p.i -> n.i;
    i_f : f.i -> g.i;
end

intermediates(Access = private, Energy = stored)
    field = (L_a * i^2 + L_f * i_f^2) / 2;
end

equations
    assert(R_a > {0, 'Ohm'} && R_f > {0, 'Ohm'}, 'R_a and R_f must be greater than 0 Ohm');
    assert(L_a > {0, 'H'} && L_f > {0, 'H'}, 'L_a and L_f must be greater than 0 H');
    assert(L_af > {0, 'H'}, 'L_af must be greater than 0 H');
    v == p.v - n.v;
    v_f == f.v - g.v;
    v == R_a * i + L_a * der(i) + L_af * i_f * w;
    v_f == R_f * i_f + L_f * der(i_f);
    t_e == L_af * i_f * i;
    P_copper == R_a * i^2 + R_f * i_f^2;
end

faults
    fault shorted
        % Some turns of the armature touch each other. Their own current is neglected.
        parameters
            share = 0.1;  % Share of the turns that is bridged
        end
        changes
            R_a = R_a * (1 - share);
            L_a = L_a * (1 - share)^2;
            L_af = L_af * (1 - share);
        end
        equations
            assert(share >= 0 && share < 1, 'share must be at least 0 and below 1');
        end
    end
end
```

## `induction`

Induction machine
Three stator windings and a cage in the rotor, given by the equivalent circuit
of a phase in star connection. It works as a motor below synchronous speed and
as a generator above it. If the phases follow each other in the order 1, 2, 3,
R turns forward.

Reference frame: that of the rotor, with the power-invariant transform of
electrical.frames.rotor\_from\_phases. The q axis is a quarter of an electrical
turn ahead of d. Powers and torques have no factor of 3/2, and balanced phases
with the peak X have the length sqrt(3/2) X. In this frame, currents in steady
state change with the frequency of slip.

**Assumptions:** sine-shaped distribution of the flux, without saturation, without
losses in iron and without displacement of the currents in the cage.
Resistances do not depend on temperature. For a machine in delta connection use
a third of the impedances of its windings.

**Equations:** v\_d = R\_s i\_d + d(psi\_d)/dt - w\_e psi\_q,
v\_q = R\_s i\_q + d(psi\_q)/dt + w\_e psi\_d, v\_0 = R\_s i\_0 + L\_ls di\_0/dt,
0 = R\_r i\_r + d(psi\_r)/dt for both axes of the rotor,
psi = (L\_ls + L\_m) i + L\_m i\_r, psi\_r = L\_m i + (L\_lr + L\_m) i\_r,
t\_e = pole\_pairs (psi\_d i\_q - psi\_q i\_d) and d(theta)/dt = w\_e = pole\_pairs w,
with L = X/(2 pi frequency). The rotor obeys J dw/dt = t\_e - D w - t.
In steady state, t\_e = 3 pole\_pairs I\_r^2 R\_r/(slip 2 pi f), where I\_r is the
effective current of the rotor in the circuit of a phase.
Energy: stores the field of all windings and J w^2/2; R\_s and R\_r times the
squares of their currents and D w^2 become heat.
The default values are typical of a motor for 400 V, 50 Hz and 4 kW.

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |
| `H` | `foundation.thermal.thermal` | H |
| `s` | `foundation.electrical.three_phase` | ~ |
| `n` | `foundation.electrical.electrical` | n |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `J` | `0.01` | `kg*m^2` | Moment of inertia of the rotor |
| `D` | `0` | `N*m*s/rad` | Friction for each radian per second |
| `heat_port` | `false` | `true or false` | Give the losses to a port H? |
| `pole_pairs` | `2` |  | Number of pairs of poles |
| `frequency` | `50` | `Hz` | Nominal frequency, for which the reactances are given |
| `R_s` | `1.4` | `Ohm` | Resistance of the stator |
| `X_ls` | `1.8` | `Ohm` | Leakage reactance of the stator |
| `X_m` | `54` | `Ohm` | Magnetising reactance |
| `X_lr` | `1.8` | `Ohm` | Leakage reactance of the rotor, referred to the stator |
| `R_r` | `1.4` | `Ohm` | Resistance of the rotor, referred to the stator |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w_rotor` | `0` | `rad/s` | Speed of the rotor |
| `w` | `0` | `rad/s` | Speed of the rotor relative to the case |
| `t_e` | `0` | `N*m` | Torque of the field on the rotor |
| `t` | `0` | `N*m` | Torque that the shaft gives to what is connected to R |
| `t_case` | `0` | `N*m` | Torque that the case gives to what is connected to C |
| `loss` | `0` | `W` | Losses that become heat |
| `Q` | `0` | `W` | Heat flow out of H |
| `theta` | `0` | `rad` | Electrical angle of the d axis of the rotor ahead of phase 1 |
| `I` | `[0, 0, 0]` | `1 by 3 array A` | Currents into the phases |
| `i_n` | `0` | `A` | Current into n |
| `v_dq0` | `[0, 0, 0]` | `1 by 3 array V` | Voltages above n along d, along q, and in common |
| `i_dq0` | `[0, 0, 0]` | `1 by 3 array A` | Currents along d, along q, and in common |
| `psi_r` | `[0, 0]` | `1 by 2 array Wb` | Flux through the rotor along d and q |
| `i_r` | `[0, 0]` | `1 by 2 array A` | Currents of the rotor along d and q |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | The bearings are dry and brake in proportion to the speed |
| `worn.drag` | `1e-3` | `N*m*s/rad` | Friction besides D |
| `seized` |  |  | The bearings jam and brake with a constant torque until the rotor rests. Near rest it creeps. The heat of the bearings counts as a loss of the machine. |
| `seized.torque` | `10` | `N*m` | Friction besides D |
| `seized.slow` | `0.1` | `rad/s` | Speed at which it has 76 % of this |
| `lost_phase` |  |  | The way through one phase is interrupted. Its last current ends in the interruption, without an arc, and what remains there counts as a loss of the machine. |
| `lost_phase.phase` | `1` |  | Number of the phase, 1, 2 or 3 |
| `lost_phase.resistance` | `1e6` | `Ohm` | What is left of this way |
| `broken_bars` |  |  | Some bars of the rotor are broken. This is spread over the whole rotor, so the torque does not pulsate. |
| `broken_bars.factor` | `1.5` |  | Resistance of the rotor relative to that before |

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

Equations from `electrical.machines.rotor_frame_machine`:

```scape
intermediates(Access = protected)
    w_e = pole_pairs * w;  % Electrical speed
end

branches
    I : s.I -> *;
    i_n : n.i -> *;
end

equations
    assert(pole_pairs >= 1, 'pole_pairs must be 1 or more');
    assert(pole_pairs == round(pole_pairs), 'pole_pairs must be a whole number');
    i_n == -sum(I);
    der(theta) == w_e;
    terminals : v_dq0 == electrical.frames.rotor_from_phases(s.V - n.v, theta);
    I == electrical.frames.phases_from_rotor(i_dq0, theta);
    v_dq0(1) == R_1 * i_dq0(1) + der(psi_d) - w_e * psi_q;
    v_dq0(2) == R_1 * i_dq0(2) + der(psi_q) + w_e * psi_d;
    v_dq0(3) == R_1 * i_dq0(3) + der(psi_0);
    t_e == pole_pairs * (psi_d * i_dq0(2) - psi_q * i_dq0(1));
end

faults
    fault lost_phase
        % The way through one phase is interrupted. Its last current ends in the interruption,
        % without an arc, and what remains there counts as a loss of the machine.
        parameters
            phase = 1;                  % Number of the phase, 1, 2 or 3
            resistance = {1e6, 'Ohm'};  % What is left of this way
        end
        equations
            assert(phase == 1 || phase == 2 || phase == 3, 'phase must be 1, 2 or 3');
            assert(resistance >= {0, 'Ohm'}, 'resistance must be 0 Ohm or more');
            terminals : v_dq0 == electrical.frames.rotor_from_phases(s.V - n.v - resistance * double([1, 2, 3] == phase) .* I, theta);
            losses : loss == P_copper + D * w^2 + resistance * sum(double([1, 2, 3] == phase) .* I.^2);
        end
    end
end
```

Equations:

```scape
intermediates(Access = private, Energy = stored)
    field = (psi_d * i_dq0(1) + psi_q * i_dq0(2) + psi_0 * i_dq0(3) + sum(psi_r .* i_r)) / 2;
end

equations
    assert(frequency > {0, 'Hz'}, 'frequency must be greater than 0 Hz');
    assert(R_s > {0, 'Ohm'} && R_r > {0, 'Ohm'}, 'R_s and R_r must be greater than 0 Ohm');
    assert(X_ls > {0, 'Ohm'} && X_lr > {0, 'Ohm'} && X_m > {0, 'Ohm'}, 'X_ls, X_lr and X_m must be greater than 0 Ohm');
    R_1 == R_s;
    psi_d == (L_ls + L_m) * i_dq0(1) + L_m * i_r(1);
    psi_q == (L_ls + L_m) * i_dq0(2) + L_m * i_r(2);
    psi_0 == L_ls * i_dq0(3);
    psi_r == L_m * i_dq0(1:2) + (L_lr + L_m) * i_r;
    der(psi_r) == -R_r * i_r;
    P_copper == R_s * sum(i_dq0.^2) + R_r * sum(i_r.^2);
end

faults
    fault broken_bars
        % Some bars of the rotor are broken. This is spread over the whole rotor, so the torque does not pulsate.
        parameters
            factor = 1.5;  % Resistance of the rotor relative to that before
        end
        changes
            R_r = R_r * (1 + (factor - 1) * severity);
        end
        equations
            assert(factor > 0, 'factor must be greater than 0');
        end
    end
end
```

## `permanent_magnet_synchronous`

Permanent-magnet synchronous machine
Three stator windings and a rotor with magnets, for magnets on the surface
(L\_d = L\_q) or inside the rotor (L\_d \< L\_q). It works as a motor and as a
generator. The d axis points along the flux of the magnets.

Reference frame: that of the rotor, with the power-invariant transform of
electrical.frames.rotor\_from\_phases. The q axis is a quarter of an electrical
turn ahead of d. Powers and torques have no factor of 3/2, and balanced phases
with the peak X have the length sqrt(3/2) X.

**Assumptions:** sine-shaped distribution of the flux, without saturation and
without losses in iron. Resistance and magnets do not depend on temperature.

**Equations:** v\_d = R\_s i\_d + d(psi\_d)/dt - w\_e psi\_q,
v\_q = R\_s i\_q + d(psi\_q)/dt + w\_e psi\_d, v\_0 = R\_s i\_0 + L\_0 di\_0/dt,
psi\_d = L\_d i\_d + sqrt(3/2) psi\_m, psi\_q = L\_q i\_q,
t\_e = pole\_pairs (psi\_d i\_q - psi\_q i\_d) and d(theta)/dt = w\_e = pole\_pairs w.
The rotor obeys J dw/dt = t\_e - D w - t. Without current the peak voltage of a
phase is w\_e psi\_m.
Energy: stores (L\_d i\_d^2 + L\_q i\_q^2 + L\_0 i\_0^2)/2 + J w^2/2; R\_s times the
squares of the currents and D w^2 become heat.
The default values are typical of a servo motor of 1 kW.

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |
| `H` | `foundation.thermal.thermal` | H |
| `s` | `foundation.electrical.three_phase` | ~ |
| `n` | `foundation.electrical.electrical` | n |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `J` | `0.01` | `kg*m^2` | Moment of inertia of the rotor |
| `D` | `0` | `N*m*s/rad` | Friction for each radian per second |
| `heat_port` | `false` | `true or false` | Give the losses to a port H? |
| `pole_pairs` | `2` |  | Number of pairs of poles |
| `R_s` | `0.5` | `Ohm` | Resistance of a phase |
| `L_d` | `4` | `mH` | Inductance along the magnets |
| `L_q` | `4` | `mH` | Inductance across the magnets |
| `L_0` | `1` | `mH` | Inductance for a current that all phases have in common |
| `psi_m` | `0.1` | `Wb` | Peak flux of the magnets through a phase |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w_rotor` | `0` | `rad/s` | Speed of the rotor |
| `w` | `0` | `rad/s` | Speed of the rotor relative to the case |
| `t_e` | `0` | `N*m` | Torque of the field on the rotor |
| `t` | `0` | `N*m` | Torque that the shaft gives to what is connected to R |
| `t_case` | `0` | `N*m` | Torque that the case gives to what is connected to C |
| `loss` | `0` | `W` | Losses that become heat |
| `Q` | `0` | `W` | Heat flow out of H |
| `theta` | `0` | `rad` | Electrical angle of the d axis of the rotor ahead of phase 1 |
| `I` | `[0, 0, 0]` | `1 by 3 array A` | Currents into the phases |
| `i_n` | `0` | `A` | Current into n |
| `v_dq0` | `[0, 0, 0]` | `1 by 3 array V` | Voltages above n along d, along q, and in common |
| `i_dq0` | `[0, 0, 0]` | `1 by 3 array A` | Currents along d, along q, and in common |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | The bearings are dry and brake in proportion to the speed |
| `worn.drag` | `1e-3` | `N*m*s/rad` | Friction besides D |
| `seized` |  |  | The bearings jam and brake with a constant torque until the rotor rests. Near rest it creeps. The heat of the bearings counts as a loss of the machine. |
| `seized.torque` | `10` | `N*m` | Friction besides D |
| `seized.slow` | `0.1` | `rad/s` | Speed at which it has 76 % of this |
| `lost_phase` |  |  | The way through one phase is interrupted. Its last current ends in the interruption, without an arc, and what remains there counts as a loss of the machine. |
| `lost_phase.phase` | `1` |  | Number of the phase, 1, 2 or 3 |
| `lost_phase.resistance` | `1e6` | `Ohm` | What is left of this way |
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

Equations from `electrical.machines.rotor_frame_machine`:

```scape
intermediates(Access = protected)
    w_e = pole_pairs * w;  % Electrical speed
end

branches
    I : s.I -> *;
    i_n : n.i -> *;
end

equations
    assert(pole_pairs >= 1, 'pole_pairs must be 1 or more');
    assert(pole_pairs == round(pole_pairs), 'pole_pairs must be a whole number');
    i_n == -sum(I);
    der(theta) == w_e;
    terminals : v_dq0 == electrical.frames.rotor_from_phases(s.V - n.v, theta);
    I == electrical.frames.phases_from_rotor(i_dq0, theta);
    v_dq0(1) == R_1 * i_dq0(1) + der(psi_d) - w_e * psi_q;
    v_dq0(2) == R_1 * i_dq0(2) + der(psi_q) + w_e * psi_d;
    v_dq0(3) == R_1 * i_dq0(3) + der(psi_0);
    t_e == pole_pairs * (psi_d * i_dq0(2) - psi_q * i_dq0(1));
end

faults
    fault lost_phase
        % The way through one phase is interrupted. Its last current ends in the interruption,
        % without an arc, and what remains there counts as a loss of the machine.
        parameters
            phase = 1;                  % Number of the phase, 1, 2 or 3
            resistance = {1e6, 'Ohm'};  % What is left of this way
        end
        equations
            assert(phase == 1 || phase == 2 || phase == 3, 'phase must be 1, 2 or 3');
            assert(resistance >= {0, 'Ohm'}, 'resistance must be 0 Ohm or more');
            terminals : v_dq0 == electrical.frames.rotor_from_phases(s.V - n.v - resistance * double([1, 2, 3] == phase) .* I, theta);
            losses : loss == P_copper + D * w^2 + resistance * sum(double([1, 2, 3] == phase) .* I.^2);
        end
    end
end
```

Equations:

```scape
intermediates(Access = private, Energy = stored)
    field = (L_d * i_dq0(1)^2 + L_q * i_dq0(2)^2 + L_0 * i_dq0(3)^2) / 2;
end

equations
    assert(R_s > {0, 'Ohm'}, 'R_s must be greater than 0 Ohm');
    assert(L_d > {0, 'H'} && L_q > {0, 'H'} && L_0 > {0, 'H'}, 'L_d, L_q and L_0 must be greater than 0 H');
    assert(psi_m >= {0, 'Wb'}, 'psi_m must be 0 Wb or more');
    R_1 == R_s;
    psi_d == L_d * i_dq0(1) + sqrt(3 / 2) * psi_m;
    psi_q == L_q * i_dq0(2);
    psi_0 == L_0 * i_dq0(3);
    P_copper == R_s * sum(i_dq0.^2);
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

## `synchronous`

Synchronous machine with field winding and dampers
Three stator windings, a field winding between f and g and a damper winding in
each axis of the rotor. Its values are the reactances and time constants of a
datasheet. The d axis points along the flux of a positive field current. As a
generator, it gives away power and its currents are negative.

Reference frame: that of the rotor, with the power-invariant transform of
electrical.frames.rotor\_from\_phases. The q axis is a quarter of an electrical
turn ahead of d. Powers and torques have no factor of 3/2, and balanced phases
with the peak X have the length sqrt(3/2) X.

**Assumptions:** sine-shaped distribution of the flux, without saturation and
without losses in iron. Stator, field and damper of the d axis share one flux,
and each has a leakage of its own. The usual relations between reactances, time
constants and windings are used, which neglect resistances against reactances.
Resistances do not depend on temperature.

**Equations:** v\_d = R i\_d + d(psi\_d)/dt - w\_e psi\_q,
v\_q = R i\_q + d(psi\_q)/dt + w\_e psi\_d, v\_0 = R i\_0 + L\_l di\_0/dt,
v\_F = R\_F i\_F + d(psi\_F)/dt, 0 = R\_D i\_D + d(psi\_D)/dt, 0 = R\_Q i\_Q + d(psi\_Q)/dt,
psi\_d = L\_l i\_d + psi\_ad and psi\_ad = L\_ad (i\_d + i\_F + i\_D) in the d axis,
psi\_q = L\_l i\_q + psi\_aq and psi\_aq = L\_aq (i\_q + i\_Q) in the q axis, where
the flux of each winding of the rotor adds its own leakage,
t\_e = pole\_pairs (psi\_d i\_q - psi\_q i\_d) and d(theta)/dt = w\_e = pole\_pairs w.
The field winding has i\_F = k i\_f and v\_F = v\_f/k, where k makes the current
i\_f0 give the nominal voltage without load at nominal speed. The rotor obeys
J dw/dt = t\_e - D w - t.
In steady state with the voltage V between phases, the angle delta of the q
axis ahead of the voltage, the voltage E without load and no resistance, the
generator gives
P = E V sin(delta)/X\_d + V^2 (1/X\_q - 1/X\_d) sin(2 delta)/2.
Energy: stores the field of all windings and J w^2/2; the resistances times the
squares of their currents and D w^2 become heat.
The default values are typical of a generator for 400 V and 1000 kV A with
salient poles.

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |
| `H` | `foundation.thermal.thermal` | H |
| `s` | `foundation.electrical.three_phase` | ~ |
| `n` | `foundation.electrical.electrical` | n |
| `f` | `foundation.electrical.electrical` | f+ |
| `g` | `foundation.electrical.electrical` | f- |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `J` | `0.01` | `kg*m^2` | Moment of inertia of the rotor |
| `D` | `0` | `N*m*s/rad` | Friction for each radian per second |
| `heat_port` | `false` | `true or false` | Give the losses to a port H? |
| `pole_pairs` | `2` |  | Number of pairs of poles |
| `S_n` | `1000` | `kVA` | Nominal apparent power |
| `V_n` | `400` | `V` | Nominal voltage between phases, effective value |
| `frequency` | `50` | `Hz` | Nominal frequency |
| `r_a` | `0.01` |  | Resistance of the stator, as a share of V\_n^2/S\_n |
| `x_l` | `0.08` |  | Leakage reactance of the stator, as a share |
| `x_d` | `2.4` |  | Reactance of the d axis |
| `x_d1` | `0.2` |  | Transient reactance of the d axis |
| `x_d2` | `0.14` |  | Subtransient reactance of the d axis |
| `x_q` | `1.4` |  | Reactance of the q axis |
| `x_q2` | `0.16` |  | Subtransient reactance of the q axis |
| `T_d01` | `2` | `s` | Transient time constant of the d axis with open stator |
| `T_d02` | `0.02` | `s` | Subtransient time constant of the d axis with open stator |
| `T_q02` | `0.08` | `s` | Subtransient time constant of the q axis with open stator |
| `i_f0` | `20` | `A` | Field current that gives V\_n without load at nominal speed |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w_rotor` | `0` | `rad/s` | Speed of the rotor |
| `w` | `0` | `rad/s` | Speed of the rotor relative to the case |
| `t_e` | `0` | `N*m` | Torque of the field on the rotor |
| `t` | `0` | `N*m` | Torque that the shaft gives to what is connected to R |
| `t_case` | `0` | `N*m` | Torque that the case gives to what is connected to C |
| `loss` | `0` | `W` | Losses that become heat |
| `Q` | `0` | `W` | Heat flow out of H |
| `theta` | `0` | `rad` | Electrical angle of the d axis of the rotor ahead of phase 1 |
| `I` | `[0, 0, 0]` | `1 by 3 array A` | Currents into the phases |
| `i_n` | `0` | `A` | Current into n |
| `v_dq0` | `[0, 0, 0]` | `1 by 3 array V` | Voltages above n along d, along q, and in common |
| `i_dq0` | `[0, 0, 0]` | `1 by 3 array A` | Currents along d, along q, and in common |
| `i_f` | `0` | `A` | Current of the field winding from f to g |
| `v_f` | `0` | `V` | Voltage of f above g |
| `psi_F` | `0` | `Wb` | Flux through the field winding, referred to the stator |
| `psi_D` | `0` | `Wb` | Flux through the damper along d |
| `psi_Q` | `0` | `Wb` | Flux through the damper along q |
| `i_D` | `0` | `A` | Current of the damper along d |
| `i_Q` | `0` | `A` | Current of the damper along q |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | The bearings are dry and brake in proportion to the speed |
| `worn.drag` | `1e-3` | `N*m*s/rad` | Friction besides D |
| `seized` |  |  | The bearings jam and brake with a constant torque until the rotor rests. Near rest it creeps. The heat of the bearings counts as a loss of the machine. |
| `seized.torque` | `10` | `N*m` | Friction besides D |
| `seized.slow` | `0.1` | `rad/s` | Speed at which it has 76 % of this |
| `lost_phase` |  |  | The way through one phase is interrupted. Its last current ends in the interruption, without an arc, and what remains there counts as a loss of the machine. |
| `lost_phase.phase` | `1` |  | Number of the phase, 1, 2 or 3 |
| `lost_phase.resistance` | `1e6` | `Ohm` | What is left of this way |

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

Equations from `electrical.machines.rotor_frame_machine`:

```scape
intermediates(Access = protected)
    w_e = pole_pairs * w;  % Electrical speed
end

branches
    I : s.I -> *;
    i_n : n.i -> *;
end

equations
    assert(pole_pairs >= 1, 'pole_pairs must be 1 or more');
    assert(pole_pairs == round(pole_pairs), 'pole_pairs must be a whole number');
    i_n == -sum(I);
    der(theta) == w_e;
    terminals : v_dq0 == electrical.frames.rotor_from_phases(s.V - n.v, theta);
    I == electrical.frames.phases_from_rotor(i_dq0, theta);
    v_dq0(1) == R_1 * i_dq0(1) + der(psi_d) - w_e * psi_q;
    v_dq0(2) == R_1 * i_dq0(2) + der(psi_q) + w_e * psi_d;
    v_dq0(3) == R_1 * i_dq0(3) + der(psi_0);
    t_e == pole_pairs * (psi_d * i_dq0(2) - psi_q * i_dq0(1));
end

faults
    fault lost_phase
        % The way through one phase is interrupted. Its last current ends in the interruption,
        % without an arc, and what remains there counts as a loss of the machine.
        parameters
            phase = 1;                  % Number of the phase, 1, 2 or 3
            resistance = {1e6, 'Ohm'};  % What is left of this way
        end
        equations
            assert(phase == 1 || phase == 2 || phase == 3, 'phase must be 1, 2 or 3');
            assert(resistance >= {0, 'Ohm'}, 'resistance must be 0 Ohm or more');
            terminals : v_dq0 == electrical.frames.rotor_from_phases(s.V - n.v - resistance * double([1, 2, 3] == phase) .* I, theta);
            losses : loss == P_copper + D * w^2 + resistance * sum(double([1, 2, 3] == phase) .* I.^2);
        end
    end
end
```

Equations:

```scape
intermediates(Access = protected)
    i_F = k * i_f;
    psi_ad = L_ad * (i_dq0(1) + i_F + i_D);
    psi_aq = L_aq * (i_dq0(2) + i_Q);
end

branches
    i_f : f.i -> g.i;
end

intermediates(Access = private, Energy = stored)
    field = (psi_d * i_dq0(1) + psi_q * i_dq0(2) + psi_0 * i_dq0(3) + psi_F * i_F + psi_D * i_D + psi_Q * i_Q) / 2;
end

equations
    assert(S_n > {0, 'VA'} && V_n > {0, 'V'} && frequency > {0, 'Hz'}, 'S_n, V_n and frequency must be greater than 0');
    assert(r_a > 0, 'r_a must be greater than 0');
    assert(x_l > 0 && x_d2 > x_l && x_d1 > x_d2 && x_d > x_d1, 'reactances must rise in the order x_l, x_d2, x_d1, x_d, from more than 0');
    assert(x_q2 > x_l && x_q > x_q2, 'reactances must rise in the order x_l, x_q2, x_q');
    assert(T_d01 > {0, 's'} && T_d02 > {0, 's'} && T_q02 > {0, 's'}, 'the time constants must be greater than 0 s');
    assert(i_f0 > {0, 'A'}, 'i_f0 must be greater than 0 A');
    R_1 == R_a;
    v_f == f.v - g.v;
    psi_d == L_l * i_dq0(1) + psi_ad;
    psi_q == L_l * i_dq0(2) + psi_aq;
    psi_0 == L_l * i_dq0(3);
    psi_F == L_F * i_F + psi_ad;
    psi_D == L_D * i_D + psi_ad;
    psi_Q == L_Q * i_Q + psi_aq;
    v_f / k == R_F * i_F + der(psi_F);
    der(psi_D) == -R_D * i_D;
    der(psi_Q) == -R_Q * i_Q;
    P_copper == R_a * sum(i_dq0.^2) + R_F * i_F^2 + R_D * i_D^2 + R_Q * i_Q^2;
end
```
