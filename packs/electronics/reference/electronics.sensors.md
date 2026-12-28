<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electronics.sensors

## `accelerometer`

Accelerometer for one axis
A small mass on a spring in a chip, whose deflection is read at regular times. It moves with V and shows
the acceleration along the axis, and gravity as if it were one: at rest, an
axis that points up reads 9.81 m/s^2.

**Assumptions:** mass, spring and damper are linear, and other axes have no influence.

**Equations:** the deflection follows the acceleration as a system of second order with the
natural frequency f\_n and the relative damping. The reading adds offset and noise, is
limited to -most and most and rounded to resolution, at the times k T.
The signal up is the sine of the angle of the axis above the horizontal.
Energy: stores that of its mass and its spring, which are tiny, and makes heat in its damper.
The default values are typical of a chip for telephones with a range of 2 g.

![Parts and connections of `accelerometer`](diagrams/electronics.sensors.accelerometer.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `V` | `foundation.mechanical.translational.translational` | V |

| Input | Unit | Meaning |
| --- | --- | --- |
| `up` |  | up |

| Output | Unit | Meaning |
| --- | --- | --- |
| `A` | `m/s^2` | A |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `f_n` | `1` | `kHz` | Natural frequency of the mass |
| `damping` | `0.7` |  | Damping relative to the critical one |
| `m` | `1` | `mg` | Mass |
| `T` | `1` | `ms` | Time from one reading to the next |
| `most` | `19.6` | `m/s^2` | Largest reading |
| `resolution` | `6e-4` | `m/s^2` | Distance between neighbouring readings |
| `noise` | `0.02` | `m/s^2` | Standard deviation of the noise |
| `offset` | `0` | `m/s^2` | Error that all readings have in common |
| `seed` | `1` |  | Whole number that selects the noise |

| Part | Component | Meaning |
| --- | --- | --- |
| `mass` | `electronics.sensors.proof_mass` | at(1, 1) |
| `chip` | [`electronics.sensors.readout`](electronics.sensors.md#readout) | at(2, 1) |

Equations:

```scape
connections
    connect(V, mass.V);
    connect(up, mass.up);
    connect(mass.q, chip.u);
    connect(chip.y, A);
end
```

## `current_shunt`

Current shunt with amplifier
A small resistance in the path of the current, and an amplifier that makes a voltage of
what falls across it.

**Assumptions:** the amplifier takes no current from the circuit, and its supply is not part of the model. The
voltage that both ends of the shunt have in common does not matter.

**Equations:** v = R i. The amplifier follows gain (v + V\_offset) + V\_zero with the time constant
1/(2 pi bandwidth), and its output y stays between 0 V and V\_supply.
Energy: stores none for the circuit; R i^2 is heat.
Limits: beyond (V\_supply - V\_zero)/(gain R) the reading stays at its end. Add
electronics.sensors.readout for the steps and the noise of a converter.
The default values are typical of a motor driver: 1 V for each ampere, for both directions.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Output | Unit | Meaning |
| --- | --- | --- |
| `y` | `V` | y |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R` | `50` | `mOhm` | Resistance of the shunt |
| `gain` | `20` |  | Gain of the amplifier |
| `V_offset` | `0` | `V` | Error at the input of the amplifier |
| `V_zero` | `1.65` | `V` | Output without current |
| `V_supply` | `3.3` | `V` | Supply of the amplifier |
| `bandwidth` | `100` | `kHz` | Frequency up to which the amplifier follows |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |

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
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = R * i^2;
end

equations
    assert(R > {0, 'Ohm'}, 'R must be greater than 0 Ohm');
    assert(gain > 0, 'gain must be greater than 0');
    assert(V_supply > {0, 'V'} && V_zero >= {0, 'V'} && V_zero < V_supply, 'V_zero must be 0 V or more and less than V_supply');
    assert(bandwidth > {0, 'Hz'}, 'bandwidth must be greater than 0 Hz');
    v == R * i;
    der(x) == value(bandwidth, 'Hz') * {2 * pi, '1/s'} * (gain * (v + V_offset) + V_zero - x);
    y == min(max(x, {0, 'V'}), V_supply);
end
```

## `gyroscope`

Gyroscope for one axis
Shows how fast R turns relative to C, read at regular times. Connect C to the ground.

**Assumptions:** the sensor is linear, has no inertia of its own and does not feel accelerations. Its
offset is constant.

**Equations:** a filter of second order follows the speed up to the frequency bandwidth. The reading adds
offset and noise, is limited to -most and most and rounded to resolution, at the
times k T.
Energy: exchanges none, because the torque is zero.
Limits: whoever adds up the readings to an angle also adds up the offset, which grows without end.
The default values are typical of a chip for telephones with a range of 250 degrees per second.

![Parts and connections of `gyroscope`](diagrams/electronics.sensors.gyroscope.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Output | Unit | Meaning |
| --- | --- | --- |
| `W` | `rad/s` | W |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `bandwidth` | `100` | `Hz` | Frequency up to which the output follows |
| `T` | `1` | `ms` | Time from one reading to the next |
| `most` | `250` | `deg/s` | Largest reading |
| `resolution` | `0.0076` | `deg/s` | Distance between neighbouring readings |
| `noise` | `0.05` | `deg/s` | Standard deviation of the noise |
| `offset` | `0.5` | `deg/s` | Error that all readings have in common |
| `seed` | `1` |  | Whole number that selects the noise |

| Part | Component | Meaning |
| --- | --- | --- |
| `delay_part` | `electronics.sensors.rate_filter` | at(1, 1) |
| `chip` | [`electronics.sensors.readout`](electronics.sensors.md#readout) | at(2, 1) |

Equations:

```scape
connections
    connect(R, delay_part.R);
    connect(C, delay_part.C);
    connect(delay_part.y, chip.u);
    connect(chip.y, W);
end
```

## `hall_switch`

Hall switch
Turns on in a strong magnetic field and off in a weak one. The gap between both limits keeps
it from flickering.

**Assumptions:** the output follows after the time t\_delay, and a change that is shorter is lost.

**Equations:** y becomes 1 at t\_delay after B rises above B\_on, and 0 at t\_delay after B falls
below B\_off. A negative B\_off makes a latch, which only the opposite pole turns off.
Energy: exchanges none.
The default values are typical of a switch for motors and doors.

| Input | Unit | Meaning |
| --- | --- | --- |
| `B` | `T` | B |

| Output | Unit | Meaning |
| --- | --- | --- |
| `y` |  | y |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `B_on` | `5` | `mT` | Flux density at which the switch turns on |
| `B_off` | `3` | `mT` | Flux density at which it turns off |
| `t_delay` | `3` | `us` | Time until the output follows |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `no_signal` |  |  | The output is zero all the time |
| `stuck` |  |  | The output does not change any more |

Equations:

```scape
equations(Initial = true)
    near == (if B >= B_on, 1 else 0 end);
    shown == (if B >= B_on, 1 else 0 end);
end

events
    when edge(B >= B_on) && near < 0.5
        near = 1;
        t_change = time;
    elsewhen edge(B <= B_off) && near > 0.5
        near = 0;
        t_change = time;
    end
    when edge(time >= t_change + t_delay)
        shown = near;
    end
end

equations
    assert(B_on > B_off, 'B_on must be greater than B_off');
    assert(t_delay > {0, 's'}, 't_delay must be greater than 0 s');
    reading : y == shown;
end

faults
    fault no_signal
        % The output is zero all the time
        equations
            reading : y == 0;
        end
    end
    fault stuck
        % The output does not change any more
        equations
            reading : y == frozen(shown);
        end
    end
end
```

## `light_dependent_resistor`

Light-dependent resistor
Conducts better in the light. It follows light within some ten milliseconds, and
darkness more slowly.

**Assumptions:** the resistance follows a power of the illuminance and has no memory of the
light of the last hours. It does not depend on temperature.

**Equations:** i = g v, where dg/dt = (g\_E - g)/t with t = t\_light while g rises and
t = t\_dark while it falls. For constant light g\_E = 1/R\_dark + (E/10 lx)^gamma/R\_10.
Energy: stores none; v i is heat.
The default values are typical of a cell of 5 mm with cadmium sulfide.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Input | Unit | Meaning |
| --- | --- | --- |
| `E` | `lx` | E |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R_10` | `15` | `kOhm` | Resistance at 10 lx |
| `gamma` | `0.7` |  | Exponent of the illuminance |
| `R_dark` | `1` | `MOhm` | Resistance in the dark |
| `t_light` | `30` | `ms` | Time constant when it becomes brighter |
| `t_dark` | `60` | `ms` | Time constant when it becomes darker |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `g` | `1 / R_dark` | `kg^-1*m^-2*s^3*A^2` | Conductance |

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
intermediates(Access = private)
    % The slope of the power would have no limit in the dark.
    wanted = 1 / R_dark + (max(E, {1e-6, 'lx'}) / {10, 'lx'})^gamma / R_10;
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = g * v^2;
end

equations
    assert(R_10 > {0, 'Ohm'} && R_dark > R_10, 'R_10 must be greater than 0 Ohm and less than R_dark');
    assert(gamma > 0, 'gamma must be greater than 0');
    assert(t_light > {0, 's'} && t_dark > {0, 's'}, 't_light and t_dark must be greater than 0 s');
    assert(E >= {0, 'lx'}, 'E must be 0 lx or more');
    der(g) == (wanted - g) / (if wanted > g, t_light else t_dark end);
    i == g * v;
end
```

## `load_cell`

Load cell
A stiff piece of metal with four strain gauges. The force that stretches it from C to R gives a voltage of a above b in proportion to the supply between p and n.

**Assumptions:** linear, without mass, creep and influence of the temperature.

**Equations:** f = k x + damping dx/dt with k = F\_rated/x\_rated. Two of the four resistors are R (1 + y) and two R (1 - y) with y = sensitivity k x/F\_rated + zero, so without a load at a and b
the voltage is y times that of the supply.
Energy: stores k x^2/2; the resistors and the damping make heat.
Limits: beyond 1.5 F\_rated a real cell is damaged; here there is a warning.
The default values are typical of a small cell for 5 kg.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `a` | `foundation.electrical.electrical` | a |
| `b` | `foundation.electrical.electrical` | b |
| `R` | `foundation.mechanical.translational.translational` | R |
| `C` | `foundation.mechanical.translational.translational` | C |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `F_rated` | `50` | `N` | Rated load |
| `sensitivity` | `0.002` |  | Voltage of the output at F\_rated relative to the supply, 0.002 for 2 mV/V |
| `x_rated` | `0.2` | `mm` | Way at F\_rated |
| `R_0` | `1` | `kOhm` | Resistance of the bridge |
| `zero` | `0` |  | Output without a load, relative to the supply |
| `damping` | `5` | `N*s/m` | Damping of the metal |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `f` | `0` | `N` | Force, positive if it stretches the cell |
| `x` | `0` | `m` | Way |
| `i_1` | `0` | `A` | Current from p to a |
| `i_2` | `0` | `A` | Current from a to n |
| `i_3` | `0` | `A` | Current from p to b |
| `i_4` | `0` | `A` | Current from b to n |

Equations:

```scape
branches
    f : R.f -> C.f;
    i_1 : p.i -> a.i;
    i_2 : a.i -> n.i;
    i_3 : p.i -> b.i;
    i_4 : b.i -> n.i;
end

intermediates(Access = private)
    y = sensitivity * x / x_rated + zero;
end

intermediates(Access = private, Energy = stored)
    held = F_rated / x_rated * x^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = damping * der(x)^2 + R_0 * ((1 - y) * (i_1^2 + i_4^2) + (1 + y) * (i_2^2 + i_3^2));
end

equations
    assert(F_rated > {0, 'N'} && x_rated > {0, 'm'}, 'F_rated and x_rated must be greater than 0');
    assert(sensitivity > 0 && sensitivity <= 0.1, 'sensitivity must be greater than 0 and at most 0.1');
    assert(R_0 > {0, 'Ohm'} && damping >= {0, 'N*s/m'}, 'R_0 must be greater than 0 Ohm and damping 0 N*s/m or more');
    assert(abs(zero) <= 0.1, 'zero must be between -0.1 and 0.1');
    assert(abs(x) <= 1.5 * x_rated, 'the load is more than 1.5 F_rated', Action = simscape.enum.assert.action.warn);
    der(x) == R.v - C.v;
    f == F_rated / x_rated * x + damping * der(x);
    p.v - a.v == R_0 * (1 - y) * i_1;
    a.v - n.v == R_0 * (1 + y) * i_2;
    p.v - b.v == R_0 * (1 + y) * i_3;
    b.v - n.v == R_0 * (1 - y) * i_4;
end
```

## `photodiode`

Photodiode
Light drives a current from n to p, against the direction in which the diode
conducts. p is the anode.

**Assumptions:** the current of the light is proportional to the irradiance E up to any
strength. The junction has the temperature T\_j, and its capacitance does not depend on
the voltage.

**Equations:** i = I\_dark (exp(v/v\_t) - 1) + v/R\_sh + C dv/dt - S area E with
v\_t = n\_e k T\_j/q.
Energy: stores C v^2/2. What it loses is negative if light drives a current through a load.
Limits: I\_dark does not follow T\_j, so the voltage without a load rises with T\_j, whereas that of real diodes falls by about
2.6 mV for each kelvin; give I\_dark for the temperature T\_j. Above 80 v\_t the exponential goes on as a straight line. The time to follow the light is that of C with
the resistance of the circuit.
The default values are typical of a silicon diode of 7.5 mm^2 for 850 nm.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Input | Unit | Meaning |
| --- | --- | --- |
| `E` | `W/m^2` | E |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `S` | `0.6` | `A/W` | Current for each watt of light |
| `area` | `7.5` | `mm^2` | Area that takes up light |
| `I_dark` | `2` | `nA` | Current in the dark with a voltage against the diode |
| `n_e` | `1.2` |  | Emission coefficient |
| `T_j` | `298.15` | `K` | Temperature of the junction |
| `R_sh` | `1000` | `MOhm` | Resistance in parallel |
| `C` | `70` | `pF` | Capacitance |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `v_c` | `0` | `V` | Voltage of the capacitance |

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
intermediates(Access = private)
    v_t = n_e * {1.380649e-23, 'J/K'} * T_j / {1.602176634e-19, 'C'};
    x = v / v_t;
    i_o = I_dark * ((if x > 80, exp(80) * (x - 79) else exp(x) end) - 1) + v / R_sh - S * area * E;
end

intermediates(Access = private, Energy = stored)
    field = C * v_c^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = v * i_o;
end

equations
    assert(S > {0, 'A/W'} && area > {0, 'm^2'}, 'S and area must be greater than 0');
    assert(I_dark > {0, 'A'} && n_e > 0 && T_j > {0, 'K'}, 'I_dark, n_e and T_j must be greater than 0');
    assert(R_sh > {0, 'Ohm'} && C > {0, 'F'}, 'R_sh and C must be greater than 0');
    assert(E >= {0, 'W/m^2'}, 'E must be 0 W/m^2 or more');
    v == v_c;
    i == i_o + C * der(v_c);
end
```

## `quadrature_decoder`

Counter for an encoder with two tracks
Counts every edge of the signals of electronics.sensors.quadrature\_encoder, up if the shaft
turns forward and down otherwise, and finds the speed from the counts at regular times.

**Assumptions:** an edge that comes sooner than t\_least after the one before is not seen, as in the
filter of a counter.

**Equations:** angle = 2 pi count/(4 lines), and speed is the change of the angle
since the reading before, divided by T. The count begins at 0, wherever the shaft stands.
Energy: exchanges none.
Limits: the speed has steps of 2 pi/(4 lines T) and is late by half of T on average. Edges that are not
seen are counted in missed, and the angle stays wrong.

| Input | Unit | Meaning |
| --- | --- | --- |
| `a` |  | a |
| `b` |  | b |

| Output | Unit | Meaning |
| --- | --- | --- |
| `angle` | `rad` | angle |
| `speed` | `rad/s` | speed |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `T` | `1` | `ms` | Time from one sampling instant to the next |
| `t_start` | `0` | `s` | First sampling instant |
| `lines` | `100` |  | Lines on the disk of the encoder |
| `t_least` | `0.2` | `us` | Shortest time between two edges that are seen |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `n` | `0` |  | Number of instants so far |
| `count` | `0` |  | Edges forward minus edges backward |
| `missed` | `0` |  | Edges that came too soon |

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
    one = 2 * pi / (4 * lines);
    seen = time - t_edge >= t_least;
    % An encoder finds its first signals at the start, which is no edge.
    running = time > {0, 's'};
end

events
    when edge(a > 0.5) && running
        count = count + (if seen, 1 - 2 * b else 0 end);
        missed = missed + (if seen, 0 else 1 end);
        t_edge = time;
    elsewhen edge(a <= 0.5) && running
        count = count + (if seen, 2 * b - 1 else 0 end);
        missed = missed + (if seen, 0 else 1 end);
        t_edge = time;
    elsewhen edge(b > 0.5) && running
        count = count + (if seen, 2 * a - 1 else 0 end);
        missed = missed + (if seen, 0 else 1 end);
        t_edge = time;
    elsewhen edge(b <= 0.5) && running
        count = count + (if seen, 1 - 2 * a else 0 end);
        missed = missed + (if seen, 0 else 1 end);
        t_edge = time;
    end
    when edge(due)
        held = (count - before) * one / T;
        before = count;
    end
end

equations
    assert(lines >= 1 && lines == round(lines), 'lines must be a whole number of 1 or more');
    assert(t_least >= {0, 's'}, 't_least must be 0 s or more');
    angle == count * one;
    speed == held;
end
```

## `quadrature_encoder`

Encoder with two tracks
A disk with lines on the shaft gives two square waves a quarter of a line apart. Forward, a
rises before b. Every turn has 4 lines edges, and z shows one place of it.

**Assumptions:** the lines are perfectly even, and the sensors have no friction and no delay.

**Equations:** with x = lines phi + 45 deg, where phi is the angle of R relative to C, a is 1 while
sin(x) \> 0, and b while cos(x) \< 0. z is 1 while phi is closer than an eighth of a
line to a whole turn.
Energy: exchanges none, because the torque is zero.
Limits: the angle is only known in steps of 90 deg/lines. Each edge costs the solver a step.
The default is typical of a small optical encoder.

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Output | Unit | Meaning |
| --- | --- | --- |
| `a` |  | a |
| `b` |  | b |
| `z` |  | z |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `lines` | `100` |  | Lines on the disk |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |
| `phi` | `0` | `rad` | Angle of R relative to C |

Equations from `foundation.mechanical.rotational.branch`:

```scape
branches
  t : R.t -> C.t;
end

equations
  w == R.w - C.w;
end
```

Equations:

```scape
intermediates(Access = private)
    quarters = 4 * lines * phi / (2 * pi) + 0.5;
end

equations(Initial = true)
    n == floor(quarters);
end

events
    % Counting makes sure that no step of the solver passes an edge. The tiny gap keeps the
    % rounding of phi from moving the count back and forth.
    when edge(quarters >= n + 1)
        n = n + 1;
    elsewhen edge(quarters < n - 1e-9)
        n = n - 1;
    end
end

equations
    assert(lines >= 1 && lines == round(lines), 'lines must be a whole number of 1 or more');
    t == {0, 'N*m'};
    der(phi) == w;
    a == (if mod(n, 4) < 1.5, 1 else 0 end);
    b == (if abs(mod(n, 4) - 1.5) < 1, 1 else 0 end);
    z == (if mod(n, 4 * lines) < 0.5, 1 else 0 end);
end
```

## `readout`

Reading of a signal with noise and steps
What a converter makes of a signal: it reads at regular moments, adds an error and noise, limits
the value to its range and rounds it. Runs with the same seed give the same readings.

**Assumptions:** a reading takes no time, and the noise of one is independent of the others and
normally distributed.

**Equations:** at the times t\_start + k T, y = resolution round((u + offset + noise g)/resolution), limited
to lowest and highest, where g has the mean 0 and the standard deviation 1 (Box and
Muller, Annals of Mathematical Statistics 29, 610, 1958).
Energy: exchanges none.

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` | any | u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `y` | any | y |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `T` | `1` | `ms` | Time from one sampling instant to the next |
| `t_start` | `0` | `s` | First sampling instant |
| `seed` | `1` |  | Whole number that selects the sequence |
| `resolution` | `0.001 * unit(u)` |  | Distance between neighbouring readings |
| `lowest` | `-1 * unit(u)` |  | Smallest reading |
| `highest` | `1 * unit(u)` |  | Largest reading |
| `noise` | `0 * unit(u)` |  | Standard deviation of the noise |
| `offset` | `0 * unit(u)` |  | Error that all readings have in common |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `n` | `0` |  | Number of instants so far |
| `z` | `first` |  |  |
| `draw` | `first/modulus` |  |  |
| `second` | `mod(16807*(modulus - first), modulus)/modulus` |  |  |
| `held` | `0 * unit(u)` |  | The latest reading |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `no_signal` |  |  | All readings are zero |
| `stuck` |  |  | The latest reading stays |
| `biased` |  |  | The readings have a wrong scale and a wrong zero, also beyond the range |
| `biased.gain` | `1.1` |  | Factor for the readings |
| `biased.added` | `0` |  | Added to them, in the unit of the signal |
| `noisy` |  |  | The readings scatter |
| `noisy.deviation` | `0.01` |  | Standard deviation besides noise, in the unit of the signal |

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

Equations from `foundation.signal.sources.random_base`:

```scape
events
  when (initialevent && at_start) || edge(due)
    z = mod(16807*mod(16807*z, modulus), modulus);
    draw = mod(16807*z, modulus)/modulus;
    second = mod(16807*mod(16807*z, modulus), modulus)/modulus;
  end
end

equations
  assert(seed >= 1 && seed < modulus && seed == round(seed), 'seed must be a whole number from 1 to 2147483646');
end
```

Equations:

```scape
events
    when (initialevent && at_start) || edge(due)
        held = min(max(resolution * round((u + offset + noise * sqrt(-2 * log(draw)) * cos(2 * pi * second)) / resolution), lowest), highest);
    end
end

equations
    assert(resolution > 0 * unit(u), 'resolution must be greater than 0');
    assert(highest > lowest, 'highest must be greater than lowest');
    assert(noise >= 0 * unit(u), 'noise must be 0 or more');
    reading : y == held;
end

faults
    fault no_signal
        % All readings are zero
        equations
            reading : y == 0 * unit(u);
        end
    end
    fault stuck
        % The latest reading stays
        equations
            reading : y == frozen(held);
        end
    end
    fault biased
        % The readings have a wrong scale and a wrong zero, also beyond the range
        parameters
            gain = 1.1;  % Factor for the readings
            added = 0;   % Added to them, in the unit of the signal
        end
        equations
            reading : y == held * (1 + (gain - 1) * severity) + added * severity * unit(u);
        end
    end
    fault noisy
        % The readings scatter
        parameters
            deviation = 0.01;  % Standard deviation besides noise, in the unit of the signal
        end
        changes
            noise = sqrt(noise^2 + (deviation * severity * unit(u))^2);
        end
        equations
            assert(deviation >= 0, 'deviation must be 0 or more');
        end
    end
end
```

## `strain_gauge_bridge`

Strain gauge bridge
Four resistors between a supply at p and n, of which one, two or four are glued to a part that is
strained. The voltage of a above b shows the strain.

**Assumptions:** all resistors are equal without strain, and their temperature does not
matter. With two or four gauges, half of them are strained in the opposite direction, as on both
sides of a bent beam.

**Equations:** a strained gauge has R (1 + x) or R (1 - x) with x = gauge\_factor strain. Without
load at a and b, their voltage relative to the supply is x with four gauges, x/2 with
two and x/(4 + 2 x) with one.
Energy: stores none; the currents make heat in the resistors.
The default values are typical of metal foil.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `a` | `foundation.electrical.electrical` | a |
| `b` | `foundation.electrical.electrical` | b |

| Input | Unit | Meaning |
| --- | --- | --- |
| `strain` |  | strain |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R` | `350` | `Ohm` | Resistance of each gauge without strain |
| `gauge_factor` | `2` |  | Relative change of the resistance for each unit of strain |
| `active` | `4` |  | Number of strained gauges: 1, 2 or 4 |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `i_1` | `0` | `A` | Current from p to a |
| `i_2` | `0` | `A` | Current from a to n |
| `i_3` | `0` | `A` | Current from p to b |
| `i_4` | `0` | `A` | Current from b to n |

Equations:

```scape
branches
    i_1 : p.i -> a.i;
    i_2 : a.i -> n.i;
    i_3 : p.i -> b.i;
    i_4 : b.i -> n.i;
end

intermediates(Access = private)
    x = gauge_factor * strain;
    R_1 = R * (if active == 1, 1 else 1 - x end);
    R_2 = R * (1 + x);
    R_3 = R * (if active == 4, 1 + x else 1 end);
    R_4 = R * (if active == 4, 1 - x else 1 end);
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = R_1 * i_1^2 + R_2 * i_2^2 + R_3 * i_3^2 + R_4 * i_4^2;
end

equations
    assert(R > {0, 'Ohm'}, 'R must be greater than 0 Ohm');
    assert(gauge_factor > 0, 'gauge_factor must be greater than 0');
    assert(active == 1 || active == 2 || active == 4, 'active must be 1, 2 or 4');
    assert(abs(x) < 1, 'gauge_factor*strain must be between -1 and 1');
    p.v - a.v == R_1 * i_1;
    a.v - n.v == R_2 * i_2;
    p.v - b.v == R_3 * i_3;
    b.v - n.v == R_4 * i_4;
end
```

## `thermistor`

Thermistor
A resistor that conducts better when it is warm. It takes time to follow the
temperature at H, and the current that measures it warms it.

**Assumptions:** the whole sensor has one temperature. The constant B does not depend on it.

**Equations:** v = R(T) i with R(T) = R\_25 exp(B (1/T - 1/298.15 K)), and
C\_th dT/dt = v i + G\_th (T\_H - T).
Energy: stores none for the circuit; v i becomes heat, which leaves at H.
Limits: real sensors deviate by up to some 1 K at 0 and 100 degC, because B changes, and by about 3 K at -40 degC.
The default values are typical of a bead with 10 kOhm. electronics.data\_sheets.thermistor\_constant
finds B from two points.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R_25` | `10` | `kOhm` | Resistance at 25 degC |
| `B` | `3950` | `K` | Constant of the material |
| `G_th` | `2` | `mW/K` | Heat that flows to H for each kelvin |
| `C_th` | `20` | `mJ/K` | Heat capacity; C\_th/G\_th is the time constant |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `T` | `298.15` | `K` | Temperature |
| `Q` | `0` | `W` | Heat flow into H |
| `R` | `10` | `kOhm` | Resistance |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `open` |  |  | A wire inside is broken |
| `open.resistance` | `1e9` | `Ohm` | What is left of the way through it |
| `shorted` |  |  | Its ends touch |
| `shorted.resistance` | `1` | `mOhm` | Resistance of the short circuit |
| `drifted` |  |  | Its resistance has moved away from the curve |
| `drifted.factor` | `1.2` |  | Resistance relative to that before |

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
    Q : H.Q -> *;
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = v * i;
end

equations
    assert(R_25 > {0, 'Ohm'} && B > {0, 'K'}, 'R_25 and B must be greater than 0');
    assert(G_th > {0, 'W/K'} && C_th > {0, 'J/K'}, 'G_th and C_th must be greater than 0');
    assert(T > {1, 'K'}, 'T must stay above 1 K');
    R == R_25 * exp(B * (1 / T - 1 / {298.15, 'K'}));
    law : v == R * i;
    Q == G_th * (H.T - T);
    C_th * der(T) == v * i + Q;
end

faults
    fault open
        % A wire inside is broken
        parameters
            resistance = {1e9, 'Ohm'};  % What is left of the way through it
        end
        equations
            assert(resistance >= {0, 'Ohm'}, 'resistance must be 0 Ohm or more');
            law : v == resistance * i;
        end
    end
    fault shorted
        % Its ends touch
        parameters
            resistance = {1, 'mOhm'};  % Resistance of the short circuit
        end
        equations
            assert(resistance >= {0, 'Ohm'}, 'resistance must be 0 Ohm or more');
            law : v == resistance * i;
        end
    end
    fault drifted
        % Its resistance has moved away from the curve
        parameters
            factor = 1.2;  % Resistance relative to that before
        end
        changes
            R_25 = R_25 * (1 + (factor - 1) * severity);
        end
        equations
            assert(factor > 0, 'factor must be greater than 0');
        end
    end
end
```

## `thermocouple`

Thermocouple
Two wires of different metals that give a small voltage of p above n if the junction H is warmer than the ends C.

**Assumptions:** the wires are uniform. The junction follows H with one time constant.

**Equations:** v = E(T\_J) - E(T\_C) + R i for a current i from p to n, where E comes from the table and T\_J is the temperature of the junction. C\_th dT\_J/dt = G\_th (T\_H - T\_J) - w, where w = -(E(T\_J) - E(T\_C)) i is the
electrical power that it gives.
Energy: v i leaves the circuit as heat. The effects of Peltier and Thomson, which move heat between both ends, are taken together at the junction.
Limits: the table is that of type K from -200 to 1300 degC, rounded to 1 uV, and between its points a smooth curve deviates by less than 2 uV, which are 0.1 K or less. Outside of it the table goes on as a straight line. For another type give
another table; the temperatures must rise.
The default values are typical of a thin sensor with a sheath.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |
| `C` | `foundation.thermal.thermal` | C |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `T_data` | `[73.15, 98.15, 123.15, 148.15, 173.15, 198.15, 223.15, 248.15, 273.15, 298.15, 323.15, 348.15, 373.15, 398.15, 423.15, 448.15, 473.15, 498.15, 523.15, 548.15, 573.15, 623.15, 673.15, 723.15, 773.15, 873.15, 973.15, 1073.15, 1173.15, 1273.15, 1373.15, 1473.15, 1573.15]` | `1 by 33 array K` | Temperatures of the table |
| `E_data` | `[-5.891, -5.454, -4.913, -4.276, -3.554, -2.755, -1.889, -0.968, 0, 1, 2.023, 3.059, 4.096, 5.124, 6.138, 7.14, 8.138, 9.141, 10.153, 11.176, 12.209, 14.293, 16.397, 18.516, 20.644, 24.905, 29.129, 33.275, 37.326, 41.276, 45.119, 48.838, 52.41]` | `1 by 33 array mV` | Voltages with the ends at 0 degC |
| `R` | `10` | `Ohm` | Resistance of the wires |
| `G_th` | `5` | `mW/K` | Heat that flows from H to the junction for each kelvin |
| `C_th` | `10` | `mJ/K` | Heat capacity of the junction; C\_th/G\_th is the time constant |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `T` | `298.15` | `K` | Temperature of the junction |
| `e` | `0` | `V` | Voltage without current |
| `Q` | `0` | `W` | Heat flow into H |
| `Q_C` | `0` | `W` | Heat flow into C, that of the wires |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `open` |  |  | A wire is broken |
| `open.resistance` | `1e9` | `Ohm` | What is left of the way through it |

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
    Q : H.Q -> *;
    Q_C : C.Q -> *;
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = v * i;
end

equations
    assert(R >= {0, 'Ohm'}, 'R must be 0 Ohm or more');
    assert(G_th > {0, 'W/K'} && C_th > {0, 'J/K'}, 'G_th and C_th must be greater than 0');
    e == tablelookup(T_data, E_data, T, interpolation = smooth) - tablelookup(T_data, E_data, C.T, interpolation = smooth);
    law : v == e + R * i;
    Q == G_th * (H.T - T);
    C_th * der(T) == Q + e * i;
    Q_C == -R * i^2;
end

faults
    fault open
        % A wire is broken
        parameters
            resistance = {1e9, 'Ohm'};  % What is left of the way through it
        end
        equations
            assert(resistance >= {0, 'Ohm'}, 'resistance must be 0 Ohm or more');
            law : v == resistance * i;
        end
    end
end
```

## `ultrasonic_distance`

Distance by ultrasound
When trigger rises, the sensor sends a short sound and measures how long the echo takes. The output
echo is 1 in the meantime, and distance changes when it ends.

**Assumptions:** the sound meets one flat wall straight ahead. The sensor stands still while the echo
returns. A trigger during a measurement is ignored.

**Equations:** the speed of sound is c = 331.3 m/s sqrt(T\_air/273.15 K). The sound reaches the wall
when c times its time equals the distance d at that moment, and needs the same time
back. The sensor reckons with T\_assumed instead, and rounds to resolution.
Energy: exchanges none.
Limits: walls closer than nearest give nearest. Without an echo from within furthest, the measurement
ends after the time for this distance, and lost is 1 until the next good one. For noise, add
electronics.sensors.readout.
The default values are typical of a small sensor with two capsules.

| Input | Unit | Meaning |
| --- | --- | --- |
| `d` | `m` | d |
| `trigger` |  | trigger |

| Output | Unit | Meaning |
| --- | --- | --- |
| `echo` |  | echo |
| `distance` | `m` | distance |
| `lost` |  | lost |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `T_air` | `293.15` | `K` | Temperature of the air |
| `T_assumed` | `293.15` | `K` | Temperature with which the sensor reckons |
| `nearest` | `2` | `cm` | Smallest distance |
| `furthest` | `4` | `m` | Largest distance |
| `resolution` | `3` | `mm` | Distance between neighbouring readings |

Equations:

```scape
intermediates(Access = private)
    c = {331.3, 'm/s'} * sqrt(T_air / {273.15, 'K'});
    c_assumed = {331.3, 'm/s'} * sqrt(T_assumed / {273.15, 'K'});
    way = c * (time - t_sent);
end

events
    when edge(trigger > 0.5) && phase < 0.5
        phase = 1;
        t_sent = time;
    elsewhen edge(phase == 1 && way >= max(d, {0, 'm'}))
        phase = 2;
        t_back = time + (time - t_sent);
    elsewhen edge(phase == 1 && way >= furthest)
        phase = 2;
        t_back = {1e30, 's'};
    elsewhen edge(phase == 2 && time >= t_back)
        phase = 0;
        shown = max(resolution * round(c_assumed * (time - t_sent) / 2 / resolution), nearest);
        missing = 0;
    elsewhen edge(phase == 2 && way >= 2 * furthest)
        phase = 0;
        shown = furthest;
        missing = 1;
    end
end

equations
    assert(T_air > {0, 'K'} && T_assumed > {0, 'K'}, 'T_air and T_assumed must be greater than 0 K');
    assert(nearest >= {0, 'm'} && furthest > nearest, 'furthest must be greater than nearest, and nearest 0 m or more');
    assert(resolution > {0, 'm'}, 'resolution must be greater than 0 m');
    echo == (if phase > 0.5, 1 else 0 end);
    distance == shown;
    lost == missing;
end
```
