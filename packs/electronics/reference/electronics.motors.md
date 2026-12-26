<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.motors

## `brushless`

Brushless motor with Hall sensors
Three windings in star and magnets whose voltage has the shape of a trapezoid, as in fans,
drones and tools. Three switches in the motor tell the position of the magnets, so that a
driver such as electronics.drivers.six\_step\_bridge can choose the two windings that carry
current. It works as a motor and as a generator.

**Assumptions:** the voltage of a winding is flat for 120 degrees, with straight lines of 60 degrees
between. The windings are equal, and their inductance does not depend on the
position. There is no saturation, no cogging and no loss in iron.

**Equations:** V\_k - v\_star = R\_s I\_k + L\_s dI\_k/dt + K w f\_k with I\_1 + I\_2 + I\_3 = 0,
f\_k = trapezoid(theta - (k - 1) 120 deg) and t\_e = K (f\_1 I\_1 + f\_2 I\_2 + f\_3 I\_3), where
d(theta)/dt = pole\_pairs w. The rotor obeys J dw/dt = t\_e - D w - t. With a current I
through the two right windings, t\_e = 2 K I.
Sensors: h(k) is 1 from 30 to 210 degrees after the point where the voltage of winding k rises
through zero, moved by hall\_error.
Energy: stores L\_s (I\_1^2 + I\_2^2 + I\_3^2)/2 + J w^2/2; R\_s times the squares of the currents
and D w^2 become heat.
The default values are typical of a motor of 100 W for 24 V with 230 rpm/V.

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
| `heat_port` | `false` | `true or false` | Give the losses to a port H? |
| `pole_pairs` | `4` |  | Number of pairs of poles |
| `R_s` | `0.3` | `Ohm` | Resistance of one winding, half of that between two terminals |
| `L_s` | `0.3` | `mH` | Inductance of one winding, half of that between two terminals |
| `K` | `0.0208` | `V*s/rad` | Flat voltage of one winding for each radian per second |
| `hall_error` | `0` | `deg` | Electrical angle by which the sensors switch too late |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w_rotor` | `0` | `rad/s` | Speed of the rotor |
| `w` | `0` | `rad/s` | Speed of the rotor relative to the case |
| `t_e` | `0` | `N*m` | Torque of the field on the rotor |
| `t` | `0` | `N*m` | Torque that the shaft gives to what is connected to R |
| `t_case` | `0` | `N*m` | Torque that the case gives to what is connected to C |
| `loss` | `0` | `W` | Losses that become heat |
| `Q` | `0` | `W` | Heat flow out of H |
| `theta` | `0` | `rad` | Electrical angle of the rotor |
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
| `weakened` |  |  | The magnets lost a part of their field |
| `weakened.share` | `0.8` |  | Field that is left, as a share |
| `lost_phase` |  |  | The way through one winding is interrupted. Its last current ends in the interruption, without an arc. |
| `lost_phase.phase` | `1` |  | Number of the winding, 1, 2 or 3 |
| `lost_phase.resistance` | `1e5` | `Ohm` | What is left of this way |
| `lost_sensor` |  |  | One of the Hall sensors shows zero all the time |
| `lost_sensor.sensor` | `1` |  | Number of the sensor, 1, 2 or 3 |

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
    works = [1, 1, 1];  % 0 for a sensor without a signal
    shape = [electronics.motors.trapezoid(theta), electronics.motors.trapezoid(theta - 2 * pi / 3), electronics.motors.trapezoid(theta + 2 * pi / 3)];
end

intermediates(Access = private, Energy = stored)
    field = L_s * sum(I.^2) / 2;
end

branches
    I : s.I -> *;
end

equations
    assert(pole_pairs >= 1 && pole_pairs == round(pole_pairs), 'pole_pairs must be a whole number of 1 or more');
    assert(R_s > {0, 'Ohm'}, 'R_s must be greater than 0 Ohm');
    assert(L_s > {0, 'H'}, 'L_s must be greater than 0 H');
    assert(K > {0, 'V*s/rad'}, 'K must be greater than 0 V*s/rad');
    der(theta) == pole_pairs * w;
    I == [i_1, i_2, -i_1 - i_2];
    star : 3 * v_star == sum(s.V) - K * w * sum(shape);
    winding_1 : s.V(1) - v_star == R_s * i_1 + L_s * der(i_1) + K * w * shape(1);
    winding_2 : s.V(2) - v_star == R_s * i_2 + L_s * der(i_2) + K * w * shape(2);
    t_e == K * sum(shape .* I);
    copper : P_copper == R_s * sum(I.^2);
    let
        seen = theta - hall_error - pi / 6;
    in
        h(1) == works(1) * (if sin(seen) > 0, 1 else 0 end);
        h(2) == works(2) * (if sin(seen - 2 * pi / 3) > 0, 1 else 0 end);
        h(3) == works(3) * (if sin(seen + 2 * pi / 3) > 0, 1 else 0 end);
    end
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
    fault lost_phase
        % The way through one winding is interrupted. Its last current ends in the interruption,
        % without an arc.
        parameters
            phase = 1;                  % Number of the winding, 1, 2 or 3
            resistance = {1e5, 'Ohm'};  % What is left of this way
        end
        equations
            assert(phase == 1 || phase == 2 || phase == 3, 'phase must be 1, 2 or 3');
            assert(resistance >= {0, 'Ohm'}, 'resistance must be 0 Ohm or more');
            star : 3 * v_star == sum(s.V) - K * w * sum(shape) - resistance * sum(double([1, 2, 3] == phase) .* I);
            winding_1 : s.V(1) - v_star == (R_s + resistance * double(phase == 1)) * i_1 + L_s * der(i_1) + K * w * shape(1);
            winding_2 : s.V(2) - v_star == (R_s + resistance * double(phase == 2)) * i_2 + L_s * der(i_2) + K * w * shape(2);
            copper : P_copper == R_s * sum(I.^2) + resistance * sum(double([1, 2, 3] == phase) .* I.^2);
        end
    end
    fault lost_sensor
        % One of the Hall sensors shows zero all the time
        parameters
            sensor = 1;  % Number of the sensor, 1, 2 or 3
        end
        changes
            works = double([1, 2, 3] ~= sensor);
        end
        equations
            assert(sensor == 1 || sensor == 2 || sensor == 3, 'sensor must be 1, 2 or 3');
        end
    end
end
```

## `gear_motor`

Brushed motor with a gear, from data-sheet numbers
A small direct-current motor with magnets and a gear box on its shaft, as robots and toys have.
Its parameters are the numbers that a data sheet lists, for the output shaft. Current that
enters at p turns the output forward.

**Assumptions:** the housing is fixed. Friction without load grows with the speed, and the gear passes on
the same share of the torque at all loads, so torque and current are straight lines
over the speed. The gear has no play.

**Equations:** electronics.data\_sheets.gear\_motor finds the values of the motor,
electrical.machines.dc\_permanent\_magnet, and of the gear, driveline.gears.simple\_gear.
At the voltage V, the output turns with w\_free without load and takes I\_free; at rest
the current is I\_stall, and just before rest the torque is t\_stall.
Energy: that of the motor, which stores L\_a i^2/2 and the motion of its rotor, and of the
gear, which only makes heat.
Limits: with the smooth friction, the losses of the gear fade out below 0.1 % of the free speed, so at perfect rest the
output has t\_stall divided by the efficiency, and a load creeps. With friction =
foundation.enum.friction\_model.modechart, the teeth of a gear at rest hold every load between efficiency and 1/efficiency times what the
motor gives; nothing rigid may then hold the output. If the numbers contradict each other, the model
is refused.
The default values are typical of a motor of 25 mm with a gear of 47 to 1 for 6 V.

![Parts and connections of `gear_motor`](diagrams/electronics.motors.gear_motor.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `R` | `foundation.mechanical.rotational.rotational` | R |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V` | `6` | `V` | Voltage for which the following values hold |
| `w_free` | `200` | `rpm` | Speed of the output without load |
| `I_free` | `0.1` | `A` | Current without load |
| `t_stall` | `0.5` | `N*m` | Torque of the output at rest |
| `I_stall` | `2.4` | `A` | Current at rest |
| `ratio` | `47` |  | Turns of the motor for one turn of the output |
| `J` | `2e-7` | `kg*m^2` | Moment of inertia of the rotor, at the motor |
| `L_a` | `1` | `mH` | Inductance of the winding |
| `friction` | `foundation.enum.friction_model.smooth` | `foundation.enum.friction_model`: `smooth`, `modechart` | Behaviour of the teeth at rest |

| Part | Component | Meaning |
| --- | --- | --- |
| `motor` | `electrical.machines.dc_permanent_magnet` | at(1, 1) |
| `gear` | `driveline.gears.simple_gear` | at(2, 1) |

Equations:

```scape
connections
    connect(p, motor.p);
    connect(n, motor.n);
    connect(motor.R, gear.S);
    connect(motor.C, *);
    connect(gear.O, R);
end
```

## `hobby_servo`

Hobby servo with pulse input
A gear motor, a bridge and a control that turn the output to the angle that the width of a pulse
asks for. The pulses come about every 20 ms. A pulse of the width middle means 0 degrees, and
one that is longer by span means the angle travel.

**Assumptions:** those of electronics.motors.gear\_motor and electronics.drivers.motor\_bridge. The
angle is measured without error, but differences below dead\_band are ignored. The
control is proportional; a load therefore moves the output by up to full\_error. There are no end stops: pulses beyond the
range are limited to it.

**Equations:** wanted = travel (width - middle)/span, between -travel and travel. With the difference
e = wanted - angle, the bridge gets no voltage while \|e\| is below dead\_band, and otherwise the
share (\|e\| - dead\_band)/(full\_error - dead\_band), at most 1, in the direction of e. Pulses with
impossible widths, below middle - 2 span or above middle + 2 span, change nothing, and without a
pulse for the time t\_lost the motor is switched off.
Energy: that of its parts, the motor, the gear and the bridge.
Limits: a servo that is pushed can give energy back to its supply.
The default values are typical of a standard servo: 0.17 s for 60 degrees and 0.4 N\*m at 5 V.

![Parts and connections of `hobby_servo`](diagrams/electronics.motors.hobby_servo.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `R` | `foundation.mechanical.rotational.rotational` | R |

| Input | Unit | Meaning |
| --- | --- | --- |
| `pulse` |  | pulse |

| Output | Unit | Meaning |
| --- | --- | --- |
| `angle` | `rad` | angle |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V` | `5` | `V` | Voltage for which the following values hold |
| `w_free` | `60 / 0.17` | `deg/s` | Speed of the output without load |
| `I_free` | `0.12` | `A` | Current while it turns without load |
| `t_stall` | `0.4` | `N*m` | Torque of the output at rest |
| `I_stall` | `1` | `A` | Current at rest |
| `ratio` | `250` |  | Turns of the motor for one turn of the output |
| `J` | `2e-8` | `kg*m^2` | Moment of inertia of the rotor, at the motor |
| `L_a` | `0.5` | `mH` | Inductance of the winding |
| `R_on` | `0.1` | `Ohm` | Resistance of each switch of the bridge |
| `middle` | `1.5` | `ms` | Width of the pulse for 0 degrees |
| `span` | `0.5` | `ms` | Additional width for the angle travel |
| `travel` | `45` | `deg` | Largest angle to both sides |
| `dead_band` | `0.3` | `deg` | Difference of the angles that the control ignores |
| `full_error` | `5` | `deg` | Difference of the angles at which the full voltage is on |
| `t_lost` | `0.1` | `s` | Time without pulses after which the motor is switched off |
| `friction` | `foundation.enum.friction_model.modechart` | `foundation.enum.friction_model`: `smooth`, `modechart` | Behaviour of the teeth at rest |

| Part | Component | Meaning |
| --- | --- | --- |
| `logic` | `electronics.motors.servo_logic` | at(1, 1) |
| `bridge` | [`electronics.drivers.motor_bridge`](electronics.drivers.md#motor_bridge) | at(2, 1) |
| `drive` | [`electronics.motors.gear_motor`](electronics.motors.md#gear_motor) | at(3, 1) |
| `feeler` | `foundation.mechanical.sensors.rotational_motion` | at(3, 2) |

Equations:

```scape
connections
    connect(p, bridge.p);
    connect(n, bridge.n);
    connect(bridge.a, drive.p);
    connect(bridge.b, drive.n);
    connect(drive.R, feeler.R, R);
    connect(feeler.C, *);
    connect(pulse, logic.pulse);
    connect(feeler.A, logic.angle, angle);
    connect(logic.u, bridge.u);
    connect(logic.enable, bridge.enable);
end
```

## `stepper`

Stepper motor with two windings
A hybrid stepper motor for a bipolar driver. Each full step turns it by 90 degrees divided by
the number of teeth. If the load asks for more torque than the currents can hold, the rotor
falls behind by four steps or a multiple of it: steps are lost, and nothing in the motor
notices.

**Assumptions:** voltage and torque of a winding are sine functions of the angle, without
saturation, and the windings do not influence each other. Losses in iron are left out.

**Equations:** with x = teeth angle,
v\_a = R\_s i\_a + L\_s di\_a/dt - K w sin(x), v\_b = R\_s i\_b + L\_s di\_b/dt + K w cos(x) and
t\_e = K (i\_b cos(x) - i\_a sin(x)) - t\_detent sin(4 x). The rotor obeys
J dw/dt = t\_e - D w - t. Currents i\_a = I cos(y) and i\_b = I sin(y) therefore pull the rotor to
x = y, with the torque K I sin(y - x).
Energy: stores L\_s (i\_a^2 + i\_b^2)/2 + J w^2/2 and, in its magnets,
t\_detent (1 - cos(4 x))/(4 teeth); R\_s times the squares of the currents and D w^2 become
heat.
The default values are typical of a motor of 42 mm with 200 steps, 1.5 A and 0.4 N\*m.

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |
| `H` | `foundation.thermal.thermal` | H |
| `a_p` | `foundation.electrical.electrical` | a+ |
| `a_n` | `foundation.electrical.electrical` | a- |
| `b_p` | `foundation.electrical.electrical` | b+ |
| `b_n` | `foundation.electrical.electrical` | b- |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `J` | `0.01` | `kg*m^2` | Moment of inertia of the rotor |
| `D` | `0` | `N*m*s/rad` | Friction for each radian per second |
| `heat_port` | `false` | `true or false` | Give the losses to a port H? |
| `teeth` | `50` |  | Teeth of the rotor; a full step is 90 deg/teeth |
| `R_s` | `2` | `Ohm` | Resistance of a winding |
| `L_s` | `3` | `mH` | Inductance of a winding |
| `K` | `0.19` | `N*m/A` | Torque for each ampere in one winding, or volts for each radian per second |
| `t_detent` | `0.015` | `N*m` | Torque of the magnets without current |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w_rotor` | `0` | `rad/s` | Speed of the rotor |
| `w` | `0` | `rad/s` | Speed of the rotor relative to the case |
| `t_e` | `0` | `N*m` | Torque of the field on the rotor |
| `t` | `0` | `N*m` | Torque that the shaft gives to what is connected to R |
| `t_case` | `0` | `N*m` | Torque that the case gives to what is connected to C |
| `loss` | `0` | `W` | Losses that become heat |
| `Q` | `0` | `W` | Heat flow out of H |
| `angle` | `0` | `rad` | Angle of the rotor relative to the case |
| `i_a` | `0` | `A` | Current from a\_p to a\_n |
| `i_b` | `0` | `A` | Current from b\_p to b\_n |
| `v_a` | `0` | `V` | Voltage of a\_p above a\_n |
| `v_b` | `0` | `V` | Voltage of b\_p above b\_n |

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
    x = teeth * angle;
end

intermediates(Access = private, Energy = stored)
    field = L_s * (i_a^2 + i_b^2) / 2;
    magnets = t_detent * (1 - cos(4 * x)) / (4 * teeth);
end

branches
    i_a : a_p.i -> a_n.i;
    i_b : b_p.i -> b_n.i;
end

equations
    assert(teeth >= 1 && teeth == round(teeth), 'teeth must be a whole number of 1 or more');
    assert(R_s > {0, 'Ohm'}, 'R_s must be greater than 0 Ohm');
    assert(L_s > {0, 'H'}, 'L_s must be greater than 0 H');
    assert(K > {0, 'N*m/A'}, 'K must be greater than 0 N*m/A');
    assert(t_detent >= {0, 'N*m'}, 't_detent must be 0 N*m or more');
    der(angle) == w;
    v_a == a_p.v - a_n.v;
    v_b == b_p.v - b_n.v;
    v_a == R_s * i_a + L_s * der(i_a) - K * w * sin(x);
    v_b == R_s * i_b + L_s * der(i_b) + K * w * cos(x);
    t_e == K * (i_b * cos(x) - i_a * sin(x)) - t_detent * sin(4 * x);
    P_copper == R_s * (i_a^2 + i_b^2);
end

faults
    fault weakened
        % The magnets lost a part of their field
        parameters
            share = 0.8;  % Field that is left, as a share
        end
        changes
            K = K * share;
            t_detent = t_detent * share^2;
        end
        equations
            assert(share > 0 && share <= 1, 'share must be greater than 0 and at most 1');
        end
    end
end
```

## `trapezoid`

Shape of the voltage of a brushless motor
1 for 120 degrees around theta = 90 degrees, -1 around 270 degrees, and straight lines of 60
degrees between, which pass through 0 at theta = 0.

```scape
f = trapezoid(theta)
```
