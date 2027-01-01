<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# propulsion.controllers

## `averaged_bridge`

Bridge with six steps for a motor with averages
The bridge electronics.drivers.six\_step\_bridge with averages, together with what the change from one winding to the next
costs. Use it with propulsion.motors.brushless and model = turns where no speed controller is wanted.

**Assumptions:** those of electronics.drivers.six\_step\_bridge and of propulsion.motors.commutation. The
bridge knows pole\_pairs, K\_v, R\_line and L\_line of its motor, which must be propulsion.motors.brushless with averages.

**Equations:** those of the parts. The voltage between two windings is u v, less R\_on for both switches and less what the
change takes. The losses are heat = R\_on times the squares of the currents and the voltage of the diodes times their current.
Energy: stores none. The losses are the signal heat.
Limits: compared with the three windings of the same motor at a bridge without pulses, at the default values, 14.8 V and
constant speeds, the mean torque and the current of the supply differ by less than 1 % when the motor drives with 14 A to 44 A, and by
less than 1.5 % when it brakes with 3 A to 20 A. A motor of 220 g with 24 poles agrees within 1.5 % and 2 %. The heat of the ripple in
the winding is left out: the copper loss of the motor differs by up to 1.5 % when it drives, and is up to 6 % too small when it
brakes. The losses of the bridge differ by up to 1.5 % and 7 %. Without a voltage at the motor, as at u = 0, the small
current that goes back to the supply can be wrong by a seventh.
It was not compared with a measurement.
The default values are typical of a controller of 30 A with a motor of 60 g and 900 rpm/V.

![Parts and connections of `averaged_bridge`](diagrams/propulsion.controllers.averaged_bridge.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `a` | `foundation.electrical.three_phase` | ~ |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | Voltage as a share of the supply, from -1 to 1, u |
| `h` | `1 by 3 array` | Sensors of the motor, h |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Losses of switches and diodes, heat |
| `current` | `A` | Mean current of the motor, i |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `pole_pairs` | `7` |  | Number of pairs of poles |
| `K_v` | `900` | `rpm/V` | Speed of the motor for each volt without load |
| `R_line` | `0.1` | `Ohm` | Resistance between two terminals of the motor |
| `L_line` | `25` | `uH` | Inductance between two terminals of the motor |
| `R_on` | `3` | `mOhm` | Resistance of a closed switch and of a conducting diode |
| `V_diode` | `0.8` | `V` | Voltage at which the diode of a switch conducts |

| Part | Component | Meaning |
| --- | --- | --- |
| `bridge` | `electronics.drivers.six_step_bridge` | at(1, 1) |
| `change` | `propulsion.controllers.change_of_windings` | at(2, 1) |

Equations:

```scape
connections
    connect(p, bridge.p, change.p);
    connect(n, bridge.n, change.n);
    connect(u, bridge.u);
    connect(h, bridge.h);
    connect(bridge.a, change.a);
    connect(change.s, a);
    connect(change.winding, current);
end

equations
    assert(R_line > {0, 'Ohm'} && L_line > {0, 'H'} && R_on > {0, 'Ohm'}, 'R_line, L_line and R_on must be greater than 0');
    assert(sum(abs(h - [1, 0, 1])) < 0.5, 'the motor has commutation, but its bridge only averages: choose model = turns for the motor, or another model for the controller');
    heat == bridge.heat + change.heat;
end
```

## `detail`

How closely a speed controller is modelled

| Choice | Value | Meaning |
| --- | --- | --- |
| `averages` | `1` | Averages over the steps and the pulses, for whole flights |
| `commutation` | `2` | The currents of each winding without pulses, for some seconds |
| `pulses` | `3` | Every pulse, for some tenths of a second |

## `edge_loss`

Losses of switching of a bridge with pulses
Takes from the supply what the edges of the pulses and the dead time cost on average. It stands beside
a bridge whose switches change without losses, such as electronics.drivers.six\_step\_bridge.

**Assumptions:** one half bridge is chopped at a time, and its switches conduct in turn. During an edge, the
voltage and the current change in straight lines. All is spread evenly over the period.

**Equations:** each period costs \|i\| (v t\_edge + 2 t\_dead V\_diode). Without pulses, at a share \|u\| of 0 or 1,
there are no edges; the losses fade in a straight line where the pulse or the pause is shorter
than t\_edge + 2 t\_dead. The current from p to n is the loss divided by the voltage.
Energy: stores none; all is lost and given as the signal heat.
Limits: the charge of the gates, the recovery of the diodes and the capacitance of the switches are not counted, nor
is the supply of the electronics. Dead time really lowers the voltage at the motor; here it takes current
from the supply, which costs the same power.
It was not compared with a measurement.
The default values are our own, typical of small transistors for 30 V.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | u |
| `i` | `A` | i |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Losses of switching, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_pwm` | `24` | `kHz` | Frequency of the pulses |
| `t_edge` | `0.1` | `us` | Mean time of an edge: half of the time in which the voltage rises and falls |
| `t_dead` | `0.5` | `us` | Dead time, twice in each period |
| `V_diode` | `0.8` | `V` | Voltage of the diode that conducts in it |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_p` | `0` | `A` | Current from p to n |

Equations:

```scape
branches
    i_p : p.i -> n.i;
end

intermediates(Access = private)
    v = p.v - n.v;
    pause = f_pwm * (t_edge + 2 * t_dead);
    edges = min(max(min(abs(u), 1 - abs(u)), 0) / pause, 1);
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = v * i_p;
end

equations
    assert(f_pwm > {0, 'Hz'}, 'f_pwm must be greater than 0 Hz');
    assert(t_edge > {0, 's'} && t_dead >= {0, 's'}, 't_edge must be greater than 0 s, and t_dead 0 s or more');
    assert(V_diode >= {0, 'V'}, 'V_diode must be 0 V or more');
    assert(pause < 0.5, 'the edges and the dead time take more than half of a period');
    % Near 0 V the current goes to zero, so that there is no division by zero.
    i_p == edges * f_pwm * abs(i) * (v * t_edge + 2 * t_dead * V_diode) * v / (v^2 + {10, 'mV'}^2);
    heat == v * i_p;
end
```

## `reason`

Why a speed controller gives something else than the throttle asks for

| Choice | Value | Meaning |
| --- | --- | --- |
| `none` | `0` | It follows the throttle |
| `current` | `1` | The current of the motor is at its limit |
| `voltage` | `2` | The voltage of the battery is too low |
| `temperature` | `3` | The controller is hot, so the limit of the current is lower |
| `braking` | `4` | The motor turns faster than the throttle asks for, and braking is off or at its limit |
| `off` | `5` | It has failed and gives no current |

## `sine_drive`

Speed controller with sine waves, and its motor
A bridge, a motor with magnets and their control in the frame of the rotor. It has the throttle, limits, losses and
outputs of propulsion.controllers.speed\_controller, but feeds sine waves to a motor whose own voltage is a
sine wave. The motor is a part of it, because with averages the two are joined in the frame of the rotor, as in
vehicle.drives.traction\_drive, and not by three phases. It has the losses, the two temperatures, the parameters and the outputs of
propulsion.motors.brushless.

**Assumptions:** model chooses between averages over a turn of the field, sine waves without pulses (commutation),
and every pulse. All have the same ports, parameters and control. The position of the rotor is known at any
time; a start without sensors is not modelled. The motor is the same along and across the magnets.

**Equations:** those of the parts. The throttle sets the length of the voltage as a share of the longest sine
waves, whose peak in a phase is half of the supply. The current along the magnets is held at zero. I\_most and I\_brake are
peaks of the current in a phase. The motor has psi\_m = 1/(sqrt(3) pole\_pairs K\_v), so K\_v is its speed for each
volt of the peak between two terminals, and R\_line/2 and L\_line/2 in each phase. With the same throttle it turns
slower than one with six steps, by sqrt(3)/2 without load, and has 0.87 times the torque at the same limit.
Losses are conduction = R\_on times the squares of the currents, switching = the average of f\_pwm \|i\| (v
t\_edge + 2 t\_dead V\_diode v/V\_low) for the three phases, and buffer = R\_dc times the square of the current of
the capacitor. Those of the motor are copper = the resistance times the squares of the currents, with R\_line/2 (1 + alpha
(T\_winding - T\_ref)) in each phase, and iron and bearings as in propulsion.motors.running\_losses. They warm up the winding
and the case. The control knows the resistance of the warm winding. The limits at a low voltage and a high temperature are those of speed\_controller.
Energy: stores that of the capacitor, the field, the rotor and the heat of its bodies; losses of the controller leave at H
and those of the motor at M, the air around it.
Limits: no third harmonic is added to the waves, which would give up to 15 % more voltage. I\_brake and braking = false hold
as long as the motor turns slower than sqrt(3)/2 K\_v v; driven faster, as by wind, it gives a current that nothing holds back,
and the run warns. R\_on does not change with the temperature, so give that of a warm switch. The limits of
propulsion.motors.brushless hold for the motor.
At throttles of 0.3 and 0.7, at the default values and 14.8 V, the three depths agree within 0.2 % in the
thrust of a propeller and within 1 % in the power of the battery. At full throttle, pulses give up to 2 %
less thrust and take up to 2.5 % less power, because the shortest pauses between them are lost.
It was not compared with a measurement.
The default values are our own, typical of a controller of 30 A for four cells in series and a motor of 60 g with 900
rpm/V.

![Parts and connections of `sine_drive`](diagrams/propulsion.controllers.sine_drive.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |
| `M` | `foundation.thermal.thermal` | M |

| Input | Unit | Meaning |
| --- | --- | --- |
| `throttle` |  | throttle |

| Output | Unit | Meaning |
| --- | --- | --- |
| `conduction` | `W` | Losses of the switches while they conduct, Pc |
| `switching` | `W` | Losses of the edges and the dead time, Ps |
| `buffer` | `W` | Losses in the capacitor, Pb |
| `T` | `K` | Temperature, T |
| `current` | `A` | Current of the motor that is compared with its limits, i |
| `limit` |  | Why it does not follow the throttle, a number of propulsion.controllers.reason, limit |
| `w` | `rad/s` | Speed, w |
| `copper` | `W` | Losses in the winding, Pw |
| `iron` | `W` | Losses in the iron, Pi |
| `bearings` | `W` | Losses in the bearings, Pr |
| `T_winding` | `K` | Temperature of the winding, Tw |
| `T_case` | `K` | Temperature of the case of the motor, Tc |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `propulsion.controllers.detail.averages` | [`propulsion.controllers.detail`](propulsion.controllers.md#detail): `averages`, `commutation`, `pulses` | Averages, the currents of each winding, or every pulse |
| `t_ramp` | `0.2` | `s` | Shortest time from no throttle to all of it |
| `throttle_start` | `0` |  | Throttle at the start, for a run that begins while the motor turns |
| `I_most` | `30` | `A` | Largest current of the motor |
| `braking` | `true` | `true or false` | May the motor be braked, with its energy going to the battery? |
| `I_brake` | `20` | `A` | Largest current of the motor while it is braked |
| `t_c` | `0.5` | `ms` | Time constant of the current at its limit |
| `V_low` | `13.2` | `V` | Voltage of the battery below which the power is reduced |
| `V_band` | `1` | `V` | Voltage below V\_low at which nothing is left |
| `t_voltage` | `20` | `ms` | Time constant of the measured voltage |
| `pole_pairs` | `7` |  | Pairs of poles of the motor |
| `K_v` | `900` | `rpm/V` | Speed of the motor for each volt without load |
| `R_line` | `0.1` | `Ohm` | Resistance between two terminals of the motor |
| `L_line` | `25` | `uH` | Inductance between two terminals of the motor |
| `f_pwm` | `24` | `kHz` | Frequency of the pulses |
| `R_on` | `3` | `mOhm` | Resistance of a closed switch, when it is warm |
| `V_diode` | `0.8` | `V` | Voltage at which the diode of a switch conducts |
| `t_edge` | `0.1` | `us` | Half of the time in which the voltage rises and falls in a period |
| `t_dead` | `0.5` | `us` | Dead time, twice in each period |
| `C_dc` | `470` | `uF` | Capacitor at the battery |
| `R_dc` | `20` | `mOhm` | Its resistance in series |
| `v_start` | `15` | `V` | Voltage of the capacitor at the start, used if the wires to the battery have inductance |
| `T_start` | `298.15` | `K` | Temperature at the start |
| `T_most` | `373.15` | `K` | Temperature above which the limit of the current falls |
| `C_body` | `20` | `J/K` | Heat capacity of the controller |
| `R_body` | `6` | `K/W` | Thermal resistance from the controller to the air at H |
| `T_band` | `20` | `K` | Temperature above T\_most at which no current is left |
| `J` | `3.5e-6` | `kg*m^2` | Moment of inertia of the rotor |
| `w_start` | `0` | `rad/s` | Speed at the start |
| `t_hysteresis` | `2.4` | `mN*m` | Torque of the hysteresis in the iron |
| `k_eddy` | `3.4e-6` | `N*m*s/rad` | Torque of the eddy currents for each radian per second |
| `t_bearing` | `0.8` | `mN*m` | Torque of the bearings |
| `alpha` | `3.93e-3` | `1/K` | Rise of the resistance of the winding for each kelvin, as a share of R\_line |
| `T_ref` | `293.15` | `K` | Temperature at which the winding has R\_line |
| `C_winding` | `4.6` | `J/K` | Heat capacity of the winding |
| `C_case` | `24` | `J/K` | Heat capacity of iron, housing and magnets of the motor |
| `R_winding` | `0.40` | `K/W` | Thermal resistance from the winding to the case of the motor |
| `R_case` | `1.1` | `K/W` | Thermal resistance from the case of the motor to the air at M |
| `T_winding_most` | `423.15` | `K` | Temperature of the winding above which the run warns |

| Part | Component | Meaning |
| --- | --- | --- |
| `link` | `propulsion.controllers.buffer_capacitor` | at(1, 3) |
| `voltage` | `foundation.electrical.sensors.voltage` | at(1, 2) |
| `command` | `propulsion.controllers.throttle_command` | at(1, 1) |
| `warmth` | `propulsion.controllers.losses` | at(2, 4) |
| `body` | `foundation.thermal.elements.mass` | at(3, 4) |
| `wall` | `foundation.thermal.elements.resistance` | at(3, 5) |
| `reference` | `propulsion.controllers.sine_reference` | at(2, 1) |
| `controller` | `vehicle.control.current_controller` | at(3, 1) |
| `speed` | `foundation.mechanical.sensors.rotational_motion` | at(6, 1) |
| `warm` | `foundation.thermal.sensors.heat_flow` | at(4, 4) |
| `running` | [`propulsion.motors.running_losses`](propulsion.motors.md#running_losses) |  |
| `winding` | `foundation.thermal.elements.mass` |  |
| `housing` | `foundation.thermal.elements.mass` |  |
| `inside` | `foundation.thermal.elements.resistance` |  |
| `outside` | `foundation.thermal.elements.resistance` |  |
| `bridge` | `vehicle.drives.averaged_inverter` | at(4, 3) |
| `motor` | `vehicle.drives.magnet_machine` | at(5, 3) |
| `wires` | `propulsion.motors.warm_axes` |  |
| `split` | `propulsion.controllers.bridge_losses` | at(5, 4) |
| `bridge` | `vehicle.drives.averaged_inverter` | at(4, 3) |
| `motor` | `vehicle.drives.magnet_machine` | at(6, 3) |
| `wires` | `propulsion.motors.warm_axes` |  |
| `currents` |  | at(5, 3) |
| `frame` |  | at(4, 2) |
| `split` | `propulsion.controllers.bridge_losses` | at(5, 4) |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | It no longer follows the throttle and keeps one of its own, which it reaches within t\_ramp. The limits of current, voltage and temperature still work. |
| `stuck.at` | `0.5` |  | Throttle that it keeps |
| `off` |  |  | It gives no current any more, and the motor turns on until the air has stopped it. That the diodes brake a motor whose voltage is above that of the battery is as without the fault. |

Equations from `propulsion.controllers.controller_base`:

```scape
connections
    connect(p, link.p, voltage.p);
    connect(n, link.n, voltage.n);
    connect(throttle, command.throttle);
    connect(voltage.V, command.v);
    connect(warmth.T, command.T, T);
    connect(link.heat, buffer, warmth.buffer);
    connect(warmth.H, body.M, wall.A);
    connect(wall.B, H);
end

equations
    assert(pole_pairs >= 1 && pole_pairs == round(pole_pairs), 'pole_pairs must be a whole number of 1 or more');
    assert(K_v > {0, 'rpm/V'}, 'K_v must be greater than 0 rpm/V');
    assert(R_line > {0, 'Ohm'} && L_line > {0, 'H'}, 'R_line and L_line must be greater than 0');
    assert(R_on > {0, 'Ohm'} && R_dc > {0, 'Ohm'}, 'R_on and R_dc must be greater than 0 Ohm');
    assert(C_body > {0, 'J/K'} && R_body > {0, 'K/W'}, 'C_body and R_body must be greater than 0');
    {5, 'ms'} * der(i_slow) == current - i_slow;
    assert(i_slow <= 1.05 * I_most && i_slow >= -1.05 * (if braking, I_brake else {0, 'A'} end) - 0.05 * I_most, ...
        'the current of the motor is beyond its limit: it turns faster than the voltage of the supply can hold back', Action = simscape.enum.assert.action.warn);
    reported : limit == (if abs(side) > 0.5 && command.hot > 0.5, double(propulsion.controllers.reason.temperature) ...
        elseif side > 0.5, double(propulsion.controllers.reason.current) ...
        elseif side < -0.5, double(propulsion.controllers.reason.braking) ...
        elseif command.low > 0.5, double(propulsion.controllers.reason.voltage) ...
        else double(propulsion.controllers.reason.none) end);
end

equations(Initial = true)
    link.i == {0, 'A'};  % The capacitor is charged at the start
    i_slow == current;
end

faults
    fault stuck
        % It no longer follows the throttle and keeps one of its own, which it reaches within t_ramp. The limits of current,
        % voltage and temperature still work.
        parameters
            at = 0.5;  % Throttle that it keeps
        end
        changes
            lowest = at;
            highest = at;
        end
        equations
            assert(at >= 0 && at <= 1, 'at must be between 0 and 1');
        end
    end
    fault off
        % It gives no current any more, and the motor turns on until the air has stopped it. That the diodes brake a motor
        % whose voltage is above that of the battery is as without the fault.
        changes
            give = 1e-9;
        end
        equations
            reported : limit == double(propulsion.controllers.reason.off);
        end
    end
end
```

Equations:

```scape
if model == propulsion.controllers.detail.averages
    components
        bridge = vehicle.drives.averaged_inverter(f_sw = f_pwm, I_data = I_data, V_switch = V_switch, V_diode = V_switch, ...
            E_on = E_edge, E_off = E_edge, E_rec = 0 * E_edge, V_data = V_low);  % at(4, 3)
        motor = vehicle.drives.magnet_machine(heat_port = true, pole_pairs = pole_pairs, R_s = R_cold, L_d = L_s, L_q = L_s, ...
            psi_m = psi_m, J = J, w_rotor.value = w_start);  % at(5, 3)
        wires = propulsion.motors.warm_axes(R_s = R_s, alpha = alpha, T_cold = T_cold);
        split = propulsion.controllers.bridge_losses(R_on = R_on, count = 2);  % at(5, 4)
    end
    connections
        connect(controller.u, bridge.u);
        connect(bridge.s, wires.p);
        connect(wires.n, motor.s);
        connect(bridge.i_dq, controller.i, reference.i, split.i);
    end
    equations
        current == sqrt(2 / 3) * bridge.i(2);
    end
else
    components
        bridge = electrical.converters.two_level(f_sw = f_pwm, I_data = I_data, V_switch = V_switch, V_diode = V_switch, ...
            E_on = E_edge, E_off = E_edge, E_rec = 0 * E_edge, V_data = V_low, ...
            model = if model == propulsion.controllers.detail.pulses, electrical.converters.fidelity.switching ...
            else electrical.converters.fidelity.averaged end);  % at(4, 3)
        motor = electrical.machines.permanent_magnet_synchronous(heat_port = true, pole_pairs = pole_pairs, R_s = R_cold, ...
            L_d = L_s, L_q = L_s, L_0 = L_s, psi_m = psi_m, J = J, w_rotor.value = w_start);  % at(6, 3)
        wires = propulsion.motors.warm_wires(R_s = R_s, alpha = alpha, T_cold = T_cold);
        currents = foundation.electrical.sensors.three_phase;                  % at(5, 3)
        frame = vehicle.drives.frame_change(pole_pairs = pole_pairs);          % at(4, 2)
        split = propulsion.controllers.bridge_losses(R_on = R_on, count = 3);  % at(5, 4)
    end
    connections
        connect(controller.u, frame.u_dq);
        connect(frame.u, bridge.u);
        connect(bridge.a, currents.p);
        connect(currents.n, wires.p);
        connect(wires.n, motor.s);
        connect(currents.I, frame.i, split.i);
        connect(speed.A, frame.angle);
        connect(frame.i_dq, controller.i, reference.i);
    end
    equations
        current == sqrt(2 / 3) * frame.i_dq(2);
    end
end

connections
    connect(p, bridge.p);
    connect(n, bridge.n);
    connect(bridge.H, warm.A);
    connect(warm.B, body.M);
    connect(warm.H, split.heat);
    connect(split.conduction, conduction);
    connect(split.switching, switching);
    connect(wires.T, reference.T, T_winding);
    connect(command.share, reference.share);
    connect(command.most, reference.most);
    connect(command.least, reference.least);
    connect(voltage.V, reference.v_dc);
    connect(reference.v_seen, controller.v_dc);
    connect(speed.W, reference.w, controller.w, w);
    connect(reference.i_ref, controller.i_ref);
    connect(motor.R, speed.R, running.R, R);
    connect(motor.C, speed.C, running.C, C);
    connect(motor.H, wires.H, winding.M, inside.A);
    connect(inside.B, running.H, housing.M, outside.A);
    connect(outside.B, M);
    connect(running.iron, iron);
    connect(running.bearings, bearings);
end

equations
    assert(R_cold > {0, 'Ohm'} && alpha >= {0, '1/K'}, 'alpha must be 0 1/K or more, and so small that the winding has a resistance at 213 K');
    assert(C_winding > {0, 'J/K'} && C_case > {0, 'J/K'}, 'C_winding and C_case must be greater than 0 J/K');
    assert(R_winding > {0, 'K/W'} && R_case > {0, 'K/W'}, 'R_winding and R_case must be greater than 0 K/W');
    assert(T_winding <= T_winding_most, 'the winding is hotter than T_winding_most', Action = simscape.enum.assert.action.warn);
    side == reference.side;
    copper == motor.loss + wires.heat;
    T_case == housing.T;
end
```

## `speed_controller`

Speed controller with six steps
Feeds a brushless motor from a battery and follows a throttle from 0 to 1, which sets the average voltage
between two windings as a share of the supply. It limits the current of the motor, gives less power when the
voltage of the battery is low, and can brake. The output limit says why it does not follow the throttle, as a
number of propulsion.controllers.reason. It is a model of what is usual, not of a product.

**Assumptions:** model chooses between averages over the steps for whole flights, commutation with the currents
of each winding but without pulses, and every pulse. All have the same ports, parameters and control. With
averages, the motor must be one with averages too, such as propulsion.motors.brushless with model = turns, and
otherwise one with windings, such as the same with model = windings. The sensors h of the motor tell the
position; a start without sensors is not modelled, and the windings are never changed early.
A motor of the wrong kind stops the run with averages, and gives a warning at the start otherwise.
The switches conduct in turn, so the motor is braked when the throttle asks for less than its speed, and its
energy goes to the battery. With braking = false, the control holds the current at zero instead, and
the motor turns on by itself.

**Equations:** those of the parts. The voltage of the motor is throttle times v, as long as the current stays
between -I\_brake and I\_most. At a limit it goes there with the time constant t\_c, as
propulsion.controllers.current\_limit describes. Below V\_low, the share falls in a straight line to zero at
V\_low - V\_band, and above T\_most the limits of the current do the same over T\_band.
Losses are conduction = R\_on times the squares of the currents and the voltage of the diodes when a winding
is opened, switching = f\_pwm \|i\| (v t\_edge + 2 t\_dead V\_diode), and buffer = R\_dc times the square of the
current of the capacitor. They warm up the controller by C\_body dT/dt = losses - (T - H.T)/R\_body.
Energy: stores that of the capacitor and the heat of its body; all losses leave as heat at H.
Limits: the limit holds for the average of the current over 5 ms. When the windings change, the current swings around it. After
a jump of the throttle with the default values, the largest average over any 5 ms was 1 % below the limit, over any 2 ms 1 % above it, over
1 ms 3 % above it, and the peaks 20 % above it. I\_brake is passed by up to 5 % for some milliseconds after a sudden drop of the
throttle, with peaks up to 15 % higher. At full speed the change must end within a step.
If the motor turns backward, as a propeller in the wind can do, the limits hold as well: any throttle then brakes it with up to I\_most, also
with braking = false. If it turns faster than K\_v v, its own voltage is above that of the supply, and nothing holds back a current of
about (w/K\_v - v)/R\_line. The run warns if the current is beyond its limits.
The control knows K\_v, R\_line and L\_line of the motor; with wrong values, the limit is reached faster or slower, and with averages
the change of the windings has a wrong size. R\_on does not change with the temperature, so give that of a warm switch. The
charge of the gates, the supply of the electronics and the inductance of the wires to the battery are left out. Without this
inductance, pulses drive current back into the battery, and a full one warns that it is above its highest voltage: put
some tenths of a microhenry between both, as the example drive\_at\_constant\_throttle does.
The inductance then leaves the start of the capacitor open: v\_start sets its voltage, if the inductor gives way with
i\_L.priority = priority.none. Otherwise it starts empty, and a large current fills it.
The depths, at the default values and with a propeller: from a throttle of 0.4 to 1, commutation differs from averages by less than 0.3 %
in the thrust and in the power of the battery. Pulses differ by less than 2.5 % in the thrust and 2 % in the power at throttles of 0.3 to 0.7; at 0.6
in the example, they give 2.2 % less thrust and take 1.7 % less power. With four times the frequency of the pulses, the motor loses
less than half as much speed: only about five pulses fit into a step. Only pulses show the losses in the capacitor, there 0.9 W. When the motor
brakes at a limit, averages and commutation agree within 1 % in the torque and 1.5 % in the power that goes back, apart from speeds below about a fifth of
that without load, where this power is small and its error up to 0.3 W.
It was not compared with a measurement.
The default values are our own, typical of a controller of 30 A for four cells in series.

![Parts and connections of `speed_controller`](diagrams/propulsion.controllers.speed_controller.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |
| `s` | `foundation.electrical.three_phase` | ~ |

| Input | Unit | Meaning |
| --- | --- | --- |
| `throttle` |  | throttle |
| `h` | `1 by 3 array` | h |

| Output | Unit | Meaning |
| --- | --- | --- |
| `conduction` | `W` | Losses of the switches while they conduct, Pc |
| `switching` | `W` | Losses of the edges and the dead time, Ps |
| `buffer` | `W` | Losses in the capacitor, Pb |
| `T` | `K` | Temperature, T |
| `current` | `A` | Current of the motor that is compared with its limits, i |
| `limit` |  | Why it does not follow the throttle, a number of propulsion.controllers.reason, limit |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `propulsion.controllers.detail.averages` | [`propulsion.controllers.detail`](propulsion.controllers.md#detail): `averages`, `commutation`, `pulses` | Averages, the currents of each winding, or every pulse |
| `t_ramp` | `0.2` | `s` | Shortest time from no throttle to all of it |
| `throttle_start` | `0` |  | Throttle at the start, for a run that begins while the motor turns |
| `I_most` | `30` | `A` | Largest current of the motor |
| `braking` | `true` | `true or false` | May the motor be braked, with its energy going to the battery? |
| `I_brake` | `20` | `A` | Largest current of the motor while it is braked |
| `t_c` | `0.5` | `ms` | Time constant of the current at its limit |
| `V_low` | `13.2` | `V` | Voltage of the battery below which the power is reduced |
| `V_band` | `1` | `V` | Voltage below V\_low at which nothing is left |
| `t_voltage` | `20` | `ms` | Time constant of the measured voltage |
| `pole_pairs` | `7` |  | Pairs of poles of the motor |
| `K_v` | `900` | `rpm/V` | Speed of the motor for each volt without load |
| `R_line` | `0.1` | `Ohm` | Resistance between two terminals of the motor |
| `L_line` | `25` | `uH` | Inductance between two terminals of the motor |
| `f_pwm` | `24` | `kHz` | Frequency of the pulses |
| `R_on` | `3` | `mOhm` | Resistance of a closed switch, when it is warm |
| `V_diode` | `0.8` | `V` | Voltage at which the diode of a switch conducts |
| `t_edge` | `0.1` | `us` | Half of the time in which the voltage rises and falls in a period |
| `t_dead` | `0.5` | `us` | Dead time, twice in each period |
| `C_dc` | `470` | `uF` | Capacitor at the battery |
| `R_dc` | `20` | `mOhm` | Its resistance in series |
| `v_start` | `15` | `V` | Voltage of the capacitor at the start, used if the wires to the battery have inductance |
| `T_start` | `298.15` | `K` | Temperature at the start |
| `T_most` | `373.15` | `K` | Temperature above which the limit of the current falls |
| `C_body` | `20` | `J/K` | Heat capacity of the controller |
| `R_body` | `6` | `K/W` | Thermal resistance from the controller to the air at H |
| `T_band` | `20` | `K` | Temperature above T\_most at which no current is left |

| Part | Component | Meaning |
| --- | --- | --- |
| `link` | `propulsion.controllers.buffer_capacitor` | at(1, 3) |
| `voltage` | `foundation.electrical.sensors.voltage` | at(1, 2) |
| `command` | `propulsion.controllers.throttle_command` | at(1, 1) |
| `warmth` | `propulsion.controllers.losses` | at(2, 4) |
| `body` | `foundation.thermal.elements.mass` | at(3, 4) |
| `wall` | `foundation.thermal.elements.resistance` | at(3, 5) |
| `limiter` | `propulsion.controllers.current_limit` | at(2, 1) |
| `measured` | `propulsion.controllers.winding_current` | at(3, 1) |
| `edges` | [`propulsion.controllers.edge_loss`](propulsion.controllers.md#edge_loss) | at(2, 3) |
| `currents` | `foundation.electrical.sensors.three_phase` | at(4, 3) |
| `bridge` | [`propulsion.controllers.averaged_bridge`](propulsion.controllers.md#averaged_bridge) | at(3, 3) |
| `bridge` | [`propulsion.controllers.averaged_bridge`](propulsion.controllers.md#averaged_bridge) | at(3, 3) |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | It no longer follows the throttle and keeps one of its own, which it reaches within t\_ramp. The limits of current, voltage and temperature still work. |
| `stuck.at` | `0.5` |  | Throttle that it keeps |
| `off` |  |  | It gives no current any more, and the motor turns on until the air has stopped it. That the diodes brake a motor whose voltage is above that of the battery is as without the fault. |

Equations from `propulsion.controllers.controller_base`:

```scape
connections
    connect(p, link.p, voltage.p);
    connect(n, link.n, voltage.n);
    connect(throttle, command.throttle);
    connect(voltage.V, command.v);
    connect(warmth.T, command.T, T);
    connect(link.heat, buffer, warmth.buffer);
    connect(warmth.H, body.M, wall.A);
    connect(wall.B, H);
end

equations
    assert(pole_pairs >= 1 && pole_pairs == round(pole_pairs), 'pole_pairs must be a whole number of 1 or more');
    assert(K_v > {0, 'rpm/V'}, 'K_v must be greater than 0 rpm/V');
    assert(R_line > {0, 'Ohm'} && L_line > {0, 'H'}, 'R_line and L_line must be greater than 0');
    assert(R_on > {0, 'Ohm'} && R_dc > {0, 'Ohm'}, 'R_on and R_dc must be greater than 0 Ohm');
    assert(C_body > {0, 'J/K'} && R_body > {0, 'K/W'}, 'C_body and R_body must be greater than 0');
    {5, 'ms'} * der(i_slow) == current - i_slow;
    assert(i_slow <= 1.05 * I_most && i_slow >= -1.05 * (if braking, I_brake else {0, 'A'} end) - 0.05 * I_most, ...
        'the current of the motor is beyond its limit: it turns faster than the voltage of the supply can hold back', Action = simscape.enum.assert.action.warn);
    reported : limit == (if abs(side) > 0.5 && command.hot > 0.5, double(propulsion.controllers.reason.temperature) ...
        elseif side > 0.5, double(propulsion.controllers.reason.current) ...
        elseif side < -0.5, double(propulsion.controllers.reason.braking) ...
        elseif command.low > 0.5, double(propulsion.controllers.reason.voltage) ...
        else double(propulsion.controllers.reason.none) end);
end

equations(Initial = true)
    link.i == {0, 'A'};  % The capacitor is charged at the start
    i_slow == current;
end

faults
    fault stuck
        % It no longer follows the throttle and keeps one of its own, which it reaches within t_ramp. The limits of current,
        % voltage and temperature still work.
        parameters
            at = 0.5;  % Throttle that it keeps
        end
        changes
            lowest = at;
            highest = at;
        end
        equations
            assert(at >= 0 && at <= 1, 'at must be between 0 and 1');
        end
    end
    fault off
        % It gives no current any more, and the motor turns on until the air has stopped it. That the diodes brake a motor
        % whose voltage is above that of the battery is as without the fault.
        changes
            give = 1e-9;
        end
        equations
            reported : limit == double(propulsion.controllers.reason.off);
        end
    end
end
```

Equations:

```scape
if model == propulsion.controllers.detail.averages
    components
        bridge = propulsion.controllers.averaged_bridge(pole_pairs = pole_pairs, K_v = K_v, R_line = R_line, L_line = L_line, ...
            R_on = R_on, V_diode = V_diode);  % at(3, 3)
    end
    connections
        connect(bridge.current, limiter.i, current);
    end
else
    components
        bridge = electronics.drivers.six_step_bridge(f_pwm = f_pwm, R_on = R_on, V_diode = V_diode, R_diode = R_on, ...
            model = if pulsed, electronics.drivers.detail.pulses else electronics.drivers.detail.averages end);  % at(3, 3)
    end
    connections
        connect(measured.i, limiter.i, current);
    end
end

connections
    connect(p, edges.p, bridge.p);
    connect(n, edges.n, bridge.n);
    connect(bridge.heat, conduction, warmth.conduction);
    connect(bridge.a, currents.p);
    connect(currents.n, s);
    connect(h, bridge.h, measured.h);
    connect(currents.I, measured.I);
    connect(voltage.V, measured.v);
    connect(command.share, limiter.share);
    connect(command.most, limiter.most);
    connect(command.least, limiter.least);
    connect(measured.chopped, edges.i);
    connect(measured.v_seen, limiter.v);
    connect(limiter.u, bridge.u, edges.u);
    connect(edges.heat, switching, warmth.switching);
end

equations
    assert(~pulsed || t_c * f_pwm > 3, 't_c must be longer than three periods of the pulses, because the current is measured once in each');
    side == limiter.side;
    assert(model == propulsion.controllers.detail.averages || time > {0, 's'} || sum(abs(h - [1, 0, 1])) > 0.5, ...
        'the motor seems to have only averages: choose model = windings for it, or model = averages for the controller', Action = simscape.enum.assert.action.warn);
end
```
