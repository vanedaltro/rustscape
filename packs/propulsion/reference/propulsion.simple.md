<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# propulsion.simple

## `battery`

Battery of a flight simulator
A battery whose voltage falls with its charge in a straight line, with one resistance. rustscape fit finds the resistance, and the ends of the line if
they may be chosen, from a discharge of propulsion.batteries.polymer\_pack or from measurements.

**Assumptions:** the resistance acts at once, and depends neither on the charge nor on the temperature. All cells are equal.

**Equations:** capacity dsoc/dt = -current and v = empty\_voltage + (full\_voltage - empty\_voltage) soc - resistance current. These are
the equations of the flight simulator rustaerial at its commit 332f89c, whose files always have 4.2 V and 3.2 V for each
cell; its programs can choose others.
Energy: the charge at its voltage without current counts as stored, and resistance current^2 is the output loss, which leaves the model.
Limits: the line goes on below a soc of 0, and the run warns. rustaerial then gives no voltage any more.
The default values are our own, for four cells of 5 A\*hr.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Output | Unit | Meaning |
| --- | --- | --- |
| `soc` |  | State of charge, soc |
| `current` | `A` | Current out of the battery, i |
| `loss` | `W` | Power that is lost, P |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `full_voltage` | `16.8` | `V` | Voltage without current when it is full |
| `empty_voltage` | `12.8` | `V` | The same when it is empty |
| `capacity` | `5` | `A*hr` | Charge between both |
| `resistance` | `12` | `mOhm` | Resistance of the whole battery |
| `soc_start` | `1` |  | State of charge at the start |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `charge` | `soc_start` |  | State of charge |

Equations:

```scape
branches
    current : n.i -> p.i;
end

equations
    assert(full_voltage >= empty_voltage && empty_voltage > {0, 'V'}, 'empty_voltage must be greater than 0 V and at most full_voltage');
    assert(capacity > {0, 'A*hr'}, 'capacity must be greater than 0 A*hr');
    assert(resistance >= {0, 'Ohm'}, 'resistance must be 0 Ohm or more');
    assert(soc >= -1e-6, 'the battery is empty: its charge is below 0', Action = simscape.enum.assert.action.warn);
    v == p.v - n.v;
    capacity * der(charge) == -current;
    soc == charge;
    v == empty_voltage + (full_voltage - empty_voltage) * soc - resistance * current;
    loss == resistance * current^2;
end
```

## `motor`

Motor and controller of a flight simulator
A brushless motor with its speed controller in three numbers: speed for each volt, resistance and current without load. Flight simulators use
this model because it takes them next to no time. rustscape fit finds the three numbers from a table of
propulsion.motors.brushless with its controller, or from measurements, and says how large the error is that is left.

**Assumptions:** the controller passes on the share throttle of the voltage of the supply, loses nothing and cannot brake. The motor has one
resistance at all temperatures, and iron and bearings together brake it with the same torque at every speed.

**Equations:** with k = 1/K\_v, throttle v = resistance i + k w and the torque k (i - I\_0), where i is at least 0 and at most I\_most. The supply gives the power
i (resistance i + k w), which is the current throttle i as long as I\_most is not reached. These are the
equations of the flight simulator rustaerial at its commit 332f89c.
Energy: stores none. What the supply gives and the shaft does not get is the output loss. It has no thermal port, so the
heat leaves the model.
Limits: no inductance, so the current follows at once, and no inertia, which has to be a part beside it. Near rest, below 1 rad/s, the
torque without load fades as tanh(w/(1 rad/s)). In rustaerial it holds a motor that stands.
What it neglects, and how much that matters for one drive, is on the page of the package about simple models.
The default values are our own, typical of a motor of 60 g for a propeller of 10 inches.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `throttle` |  | Throttle from 0 to 1, u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `current` | `A` | Current from the supply, i |
| `torque` | `N*m` | Torque at the shaft, t |
| `loss` | `W` | Power that is lost, P |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `K_v` | `900` | `rpm/V` | Speed for each volt without load and without resistance |
| `resistance` | `0.1` | `Ohm` | Resistance of motor and controller together |
| `I_0` | `0.6` | `A` | Current without load |
| `I_most` | `1e6` | `A` | Largest current of the motor |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of the supply |
| `w` | `0` | `rad/s` | Speed |
| `i` | `0` | `A` | Current of the motor |

Equations:

```scape
branches
    current : p.i -> n.i;
    torque : C.t -> R.t;
end

intermediates(Access = private)
    k = {1, 'rad'} / K_v;
    share = min(max(throttle, 0), 1);
    slow = {1, 'rad/s'};
end

equations
    assert(K_v > {0, 'rpm/V'} && resistance > {0, 'Ohm'}, 'K_v and resistance must be greater than 0');
    assert(I_0 >= {0, 'A'} && I_most > {0, 'A'}, 'I_0 must be 0 A or more, and I_most greater than 0 A');
    v == p.v - n.v;
    w == R.w - C.w;
    i == min(max((share * v - k * w) / resistance, {0, 'A'}), I_most);
    torque == k * (i - I_0 * tanh(w / slow));
    current == i * min(share, (resistance * i + k * w) / max(v, {1, 'mV'}));
    loss == v * current - torque * w;
end
```
