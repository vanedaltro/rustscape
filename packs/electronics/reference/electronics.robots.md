<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.robots

## `approach_control`

Control that drives to a wall and stops
Finds the speed that suits the distance, and the voltage for a motor from the difference to its
speed. It works at regular times, as a program in a small computer.

**Assumptions:** a step of the control takes no time.

**Equations:** every T, wanted = gain (distance - stop), limited to v\_most in both directions, and
e = wanted - speed. Then u = K\_p e + s, limited to -1 and 1, where s grows by K\_i e T as
long as u is not at its limit. Within rest of the place to stop, wanted is 0.
Energy: exchanges none.

| Input | Unit | Meaning |
| --- | --- | --- |
| `distance` | `m` | d |
| `speed` | `m/s` | v |

| Output | Unit | Meaning |
| --- | --- | --- |
| `u` |  | u |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `T` | `1` | `ms` | Time from one sampling instant to the next |
| `t_start` | `0` | `s` | First sampling instant |
| `stop` | `0.3` | `m` | Distance at which the robot shall stand |
| `v_most` | `0.4` | `m/s` | Largest speed |
| `gain` | `1.5` | `1/s` | Speed for each metre that is left |
| `K_p` | `1` | `s/m` | Share of the supply for each metre per second of difference |
| `K_i` | `8` | `1/m` | The same for each second that the difference lasts |
| `rest` | `5` | `mm` | Difference of the distance that does not matter |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `n` | `0` |  | Number of instants so far |

Equations from `foundation.signal.discrete.sampled`:

```scape
intermediates
  due = time >= (t_start + n*T)*(1 - 1e-14);
  at_start = t_start <= {0, 's'};
end

events
  when (initialevent && at_start) || edge(due)
    % One event may have to do for several instants if T is tiny.
    n = max(n + 1, floor((time - t_start)/T) + 1);
  end
end

equations
  assert(T > {0, 's'}, 'T must be greater than 0 s');
  assert(t_start >= {0, 's'}, 't_start must be 0 s or more');
  assert(t_start + T > t_start, 'T is too short to change the time');
  assert(t_start + (n + 1)*T > t_start + n*T, 'T is too short to change the time');
end
```

Equations:

```scape
intermediates(Access = private)
    left = distance - stop;
    wanted = if abs(left) < rest, {0, 'm/s'} else min(max(gain * left, -v_most), v_most) end;
    e = wanted - speed;
    asked = K_p * e + sum_e;
end

events
    when (initialevent && at_start) || edge(due)
        held = min(max(asked, -1), 1);
        sum_e = sum_e + (if abs(asked) < 1, K_i * e * T else 0 end);
    end
end

equations
    assert(v_most > {0, 'm/s'} && gain > {0, '1/s'}, 'v_most and gain must be greater than 0');
    assert(K_p >= {0, 's/m'} && K_i >= {0, '1/m'}, 'K_p and K_i must be 0 or more');
    assert(rest >= {0, 'm'}, 'rest must be 0 m or more');
    u == held;
end
```

## `drive_unit`

Driven wheel of a robot
A bridge, a current shunt, a gear motor with an encoder on its output, and a wheel that does not
slip.

**Assumptions:** those of electronics.drivers.motor\_bridge, electronics.sensors.current\_shunt,
electronics.motors.gear\_motor and electronics.sensors.quadrature\_encoder. The wheel rolls without slip and
without resistance.

**Equations:** speed of V = radius times the speed of the motor.
Energy: that of its parts. The motor stores the motion of its rotor and the wheel its own.
The default values are typical of a robot for a desk.

![Parts and connections of `drive_unit`](diagrams/electronics.robots.drive_unit.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `V` | `foundation.mechanical.translational.translational` | V |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | u |
| `enable` |  | on |

| Output | Unit | Meaning |
| --- | --- | --- |
| `speed` | `rad/s` | w |
| `current` | `V` | i |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `electronics.drivers.detail.averages` | [`electronics.drivers.detail`](electronics.drivers.md#detail): `averages`, `pulses` | Averages, or every pulse of the bridge |
| `radius` | `33` | `mm` | Radius of the wheel |
| `J_wheel` | `1.5e-5` | `kg*m^2` | Moment of inertia of the wheel |
| `lines` | `20` |  | Lines of the encoder for each turn of the wheel |
| `T` | `40` | `ms` | Time from one reading of the speed to the next |

| Part | Component | Meaning |
| --- | --- | --- |
| `bridge` | [`electronics.drivers.motor_bridge`](electronics.drivers.md#motor_bridge) | at(1, 1) |
| `shunt` | [`electronics.sensors.current_shunt`](electronics.sensors.md#current_shunt) | at(2, 1) |
| `motor` | [`electronics.motors.gear_motor`](electronics.motors.md#gear_motor) | at(3, 1) |
| `encoder` | [`electronics.sensors.quadrature_encoder`](electronics.sensors.md#quadrature_encoder) | at(4, 2) |
| `counter` | [`electronics.sensors.quadrature_decoder`](electronics.sensors.md#quadrature_decoder) | at(5, 2) |
| `rim` | `foundation.mechanical.rotational.inertia` | at(4, 1) |
| `wheel` | `foundation.mechanical.mechanisms.wheel_axle` | at(5, 1) |

Equations:

```scape
connections
    connect(p, bridge.p);
    connect(n, bridge.n);
    connect(u, bridge.u);
    connect(enable, bridge.enable);
    connect(bridge.a, shunt.p);
    connect(shunt.n, motor.p);
    connect(bridge.b, motor.n);
    connect(motor.R, encoder.R, rim.I);
    connect(encoder.C, *);
    connect(rim.J, wheel.A);
    connect(wheel.P, V);
    connect(encoder.a, counter.a);
    connect(encoder.b, counter.b);
    connect(counter.speed, speed);
    connect(shunt.y, current);
end
```

## `wheeled_robot`

Small robot that drives to a wall
A robot with two driven wheels on a straight way. It measures the distance to a wall with
ultrasound, slows down and stops in front of it. Two cells supply it through a fuse and a
relay, which closes after t\_start; a suppressor limits surges, and a regulator supplies
a lamp and a servo that lifts an arm.

**Assumptions:** both wheels turn alike and do not slip, and the robot drives straight ahead.
Rolling needs a constant force. The heat sink of the regulator has one temperature, and
the air around it stays at 25 degC.

**Equations:** those of its parts. x is the way, and the distance to the wall is wall - x.
Energy: that of its parts. The battery gives what motors, drivers, regulator, servo and
friction turn into heat, the light of the lamp, and the motion of the robot.
Limits: the program does not watch the current of the motors or the charge of the battery.

![Parts and connections of `wheeled_robot`](diagrams/electronics.robots.wheeled_robot.svg)

| Output | Unit | Meaning |
| --- | --- | --- |
| `x` | `m` | x |
| `distance` | `m` | d |
| `acceleration` | `m/s^2` | A |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `model` | `electronics.drivers.detail.averages` | [`electronics.drivers.detail`](electronics.drivers.md#detail): `averages`, `pulses` | Averages, or every pulse of the bridges |
| `wall` | `1.5` | `m` | Distance of the wall at the start |
| `stop` | `0.3` | `m` | Distance at which the robot shall stand |
| `radius` | `33` | `mm` | Radius of the wheels |
| `mass` | `0.7` | `kg` | Mass of the robot |
| `rolling` | `0.15` | `N` | Force that rolling needs |
| `v_most` | `0.4` | `m/s` | Largest speed |
| `t_start` | `50` | `ms` | Time at which the relay is turned on |
| `arm` | `2e-5` | `kg*m^2` | Moment of inertia of the arm at the servo |
| `t_arm` | `1` | `s` | Time at which the arm is lifted |

| Part | Component | Meaning |
| --- | --- | --- |
| `signals` | `electronics.robots.robot_signals` | at(2, 5) |
| `cells` | [`electronics.supplies.battery_holder`](electronics.supplies.md#battery_holder) | at(1, 1) |
| `fuse` | [`electronics.protection.fuse`](electronics.protection.md#fuse) | at(2, 1) |
| `master` | [`electronics.protection.relay`](electronics.protection.md#relay) | at(3, 1) |
| `key` | `foundation.electrical.elements.controlled_switch` | at(2, 2) |
| `turn_on` | `foundation.signal.sources.step` | at(1, 2) |
| `surge` | [`electronics.protection.transient_suppressor`](electronics.protection.md#transient_suppressor) | at(4, 2) |
| `freewheel` | `foundation.electrical.elements.diode` | at(3, 2) |
| `store` | `foundation.electrical.elements.capacitor` | at(4, 1) |
| `regulator` | [`electronics.supplies.voltage_regulator`](electronics.supplies.md#voltage_regulator) | at(5, 1) |
| `buffer` | `foundation.electrical.elements.capacitor` | at(6, 0) |
| `series` | `foundation.electrical.elements.resistor` | at(6, 1) |
| `lamp` | [`electronics.lights.led`](electronics.lights.md#led) | at(7, 1) |
| `left` | [`electronics.robots.drive_unit`](electronics.robots.md#drive_unit) | at(5, 3) |
| `right` | [`electronics.robots.drive_unit`](electronics.robots.md#drive_unit) | at(5, 4) |
| `body` | `foundation.mechanical.translational.mass` | at(6, 3) |
| `ground` | `foundation.mechanical.translational.friction` | at(7, 4) |
| `way` | `foundation.mechanical.sensors.translational_motion` | at(7, 3) |
| `shaking` | [`electronics.sensors.accelerometer`](electronics.sensors.md#accelerometer) | at(6, 4) |
| `ears` | [`electronics.sensors.ultrasonic_distance`](electronics.sensors.md#ultrasonic_distance) | at(2, 4) |
| `calls` | `foundation.signal.sources.pulse_train` | at(1, 4) |
| `program` | [`electronics.robots.approach_control`](electronics.robots.md#approach_control) | at(3, 4) |
| `servo` | [`electronics.motors.hobby_servo`](electronics.motors.md#hobby_servo) | at(6, 2) |
| `load` | `foundation.mechanical.rotational.inertia` | at(7, 2) |
| `sink` | `foundation.thermal.elements.mass` | at(6, 5) |
| `fins` | `foundation.thermal.elements.resistance` | at(7, 5) |
| `air` | `foundation.thermal.sources.constant_temperature` | at(8, 5) |
| `warmth` | [`electronics.sensors.thermistor`](electronics.sensors.md#thermistor) | at(5, 5) |
| `divider` | `foundation.electrical.elements.resistor` | at(4, 5) |

Equations:

```scape
connections
    % Supply
    connect(cells.p, fuse.p);
    connect(fuse.n, master.c, key.p);
    connect(turn_on.y, key.vT);
    connect(key.n, master.p, freewheel.n);
    connect(master.no, store.p, surge.p, regulator.p, left.p, right.p);
    connect(cells.n, master.n, freewheel.p, store.n, buffer.n, surge.n, regulator.n, left.n, right.n, *);
    % 5 V
    connect(regulator.o, buffer.p, series.p, servo.p, divider.p);
    connect(series.n, lamp.p);
    connect(lamp.n, servo.n, warmth.n, *);
    connect(divider.n, warmth.p);
    connect(regulator.H, sink.M, fins.A, warmth.H);
    connect(fins.B, air.B);
    connect(air.A, *);
    connect(servo.R, load.I);
    % Drive
    connect(left.V, right.V, body.M, shaking.V, way.R, ground.R);
    connect(way.C, ground.C, *);
    connect(program.u, left.u, right.u);
    % Signals
    connect(calls.y, ears.trigger);
    connect(ears.distance, program.distance, distance);
    connect(way.P, signals.x, x);
    connect(signals.d, ears.d);
    connect(left.speed, signals.w_left);
    connect(right.speed, signals.w_right);
    connect(signals.speed, program.speed);
    connect(signals.pulse, servo.pulse);
    connect(shaking.A, acceleration);
end

equations
    assert(wall > stop, 'wall must be greater than stop');
end
```
