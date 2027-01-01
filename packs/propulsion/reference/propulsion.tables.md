<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# propulsion.tables

## `held`

Each point of a list several times
Repeats each value of points count times in a row, so that a table over time stays at it.

```scape
values = held(points, count)
```

## `holding`

Times at which points of a table begin and end
For count points that follow each other after hold, the times between which each is held: point k = 0, 1, ... from (k - 1/2) hold to (k + 1/4) hold.

```scape
times = holding(count, hold)
```

## `load_pulses`

Current that discharges a battery in pulses
Takes two currents in turn, so that one run shows the voltage over the charge, and how far it falls with the current.

**Equations:** current goes to low within ramp, stays there for the first half of each period, then does the same with high. After the last pulse it
stays at high.
Energy: has only signals, so it neither stores nor loses any.
Limits: it does not see the battery, so choose currents and times that do not take more than its charge.
The default values are our own, and take 90 % from a battery of 5 A\*hr in 18 pulses.

| Output | Unit | Meaning |
| --- | --- | --- |
| `current` | `A` | i |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `times` | `reshape([1; 1] * (period * (0:2 * pulses - 1) / 2) + [0; 1] * (ramp * ones(1, 2 * pulses)), 1, 4 * pulses)` | `1 by 72 array s` | Times of the table |
| `low` | `5` | `A` | First current of each period |
| `high` | `20` | `A` | Second current |
| `period` | `72` | `s` | Time from one pulse to the next |
| `ramp` | `1` | `s` | Time of each change |
| `pulses` | `18` |  | Number of pulses |

Equations from `propulsion.flights.schedule`:

```scape
intermediates(Access = protected)
    next = tablelookup(1:numel(times), times, row, extrapolation = nearest);
    now = min(time, next);  % Time at which an extension reads its table
end

events
    when edge(row <= numel(times) && time >= next)
        row = max(row, sum(double(times <= time))) + 1;
    end
end

equations
    assert(numel(times) >= 2 && all(times(2:end) > times(1:end - 1)), 'times must have two or more values that rise');
end
```

Equations:

```scape
equations
    assert(ramp > {0, 's'} && period > 2 * ramp, 'ramp must be greater than 0 s and less than half of period');
    assert(pulses >= 1 && pulses == round(pulses), 'pulses must be a whole number of 1 or more');
    current == tablelookup(times, currents(1:end - 1), now, extrapolation = nearest);
end
```

## `motor_points`

Points for the map of a motor
Goes through a grid of throttles and speeds, so that one run gives the map of a motor with its controller as a table. Record the run
with an interval of hold: the first row is at rest, and row k after it shows point k once it has settled.

**Equations:** point k = 1, 2, ... holds from (k - 1/2) hold to (k + 1/4) hold, and straight lines lead to the next one. For each throttle, the speed goes
through speed\_shares K\_v throttle voltage, which are shares of the speed without load and without resistance. So the current is about
throttle voltage (1 - share)/resistance, and no point asks for a speed that the motor cannot have.
Energy: has only signals, so it neither stores nor loses any.
Limits: hold must be long enough for the controller and the currents to settle, and the temperature of the motor should not change meanwhile:
give it a very large heat capacity.
The default values are our own, for a motor with 900 rpm/V and 0.1 Ohm at four cells, and lead to currents of 1 A to 28 A.

| Output | Unit | Meaning |
| --- | --- | --- |
| `throttle` |  | u |
| `speed` | `rad/s` | w |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `times` | `[0 * hold, hold + propulsion.tables.holding(numel(throttle_points) * numel(speed_shares), hold)]` | `1 by 109 array s` | Times of the table |
| `throttle_points` | `[0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1]` | `1 by 9 array` | Throttles of the map |
| `speed_shares` | `[0.97, 0.92, 0.87, 0.82, 0.77, 0.72]` | `1 by 6 array` | Speeds of the map, as shares of the speed without load at each throttle |
| `K_v` | `900` | `rpm/V` | Speed of the motor for each volt without load |
| `voltage` | `14.8` | `V` | Voltage of the supply |
| `hold` | `1` | `s` | Time from one point to the next |

Equations from `propulsion.flights.schedule`:

```scape
intermediates(Access = protected)
    next = tablelookup(1:numel(times), times, row, extrapolation = nearest);
    now = min(time, next);  % Time at which an extension reads its table
end

events
    when edge(row <= numel(times) && time >= next)
        row = max(row, sum(double(times <= time))) + 1;
    end
end

equations
    assert(numel(times) >= 2 && all(times(2:end) > times(1:end - 1)), 'times must have two or more values that rise');
end
```

Equations:

```scape
equations
    assert(hold > {0, 's'}, 'hold must be greater than 0 s');
    assert(all(throttle_points >= 0) && all(throttle_points <= 1), 'throttle_points must be between 0 and 1');
    throttle == tablelookup(times, each_throttle, now, extrapolation = nearest);
    speed == K_v * voltage * tablelookup(times, each_throttle .* each_share, now, extrapolation = nearest);
end
```

## `propeller_stand`

Stand that measures a propeller
Turns a propeller at a constant speed, lets the air come faster from point to point, and finds its coefficients from thrust and power. So one run
gives the table with J, CT and CP that flight simulators read. Connect A with the shaft of the propeller, wind with its input, and its
outputs thrust and power with those of the stand. Record the run with an interval of hold.

**Equations:** with n = speed/(2 pi) in turns for each second, wind = advance n diameter,
CT = thrust/(density n^2 diameter^4) and CP = power/(density n^3 diameter^5). Point k = 0, 1, ... of advance\_points holds
from (k - 1/2) hold to (k + 1/4) hold, and straight lines lead to the next one.
Energy: the power at A comes from outside the model.
Limits: coefficients that depend on the speed of the tips hold for the speed of the stand only. Simulators take straight lines between
the points, so choose those of the curves.
The default values are our own, for a propeller of 10 inches.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.mechanical.rotational.rotational` | A |

| Input | Unit | Meaning |
| --- | --- | --- |
| `thrust` | `N` | F |
| `power` | `W` | P |

| Output | Unit | Meaning |
| --- | --- | --- |
| `wind` | `m/s` | v |
| `J` |  | Advance ratio, J |
| `CT` |  | Coefficient of thrust, CT |
| `CP` |  | Coefficient of power, CP |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `times` | `propulsion.tables.holding(numel(advance_points), hold)` | `1 by 20 array s` | Times of the table |
| `advance_points` | `[0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9]` | `1 by 10 array` | Advance ratios at which it measures |
| `diameter` | `254` | `mm` | Diameter of the propeller |
| `speed` | `6000` | `rpm` | Speed of the shaft |
| `density` | `1.225` | `kg/m^3` | Density of the air |
| `hold` | `1` | `s` | Time from one point to the next |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `t` | `0` | `N*m` | Torque into the propeller |

Equations from `propulsion.flights.schedule`:

```scape
intermediates(Access = protected)
    next = tablelookup(1:numel(times), times, row, extrapolation = nearest);
    now = min(time, next);  % Time at which an extension reads its table
end

events
    when edge(row <= numel(times) && time >= next)
        row = max(row, sum(double(times <= time))) + 1;
    end
end

equations
    assert(numel(times) >= 2 && all(times(2:end) > times(1:end - 1)), 'times must have two or more values that rise');
end
```

Equations:

```scape
branches
    t : * -> A.t;
end

equations
    assert(hold > {0, 's'} && diameter > {0, 'mm'}, 'hold and diameter must be greater than 0');
    assert(speed > {0, 'rpm'} && density > {0, 'kg/m^3'}, 'speed and density must be greater than 0');
    A.w == speed;
    J == tablelookup(times, propulsion.tables.held(advance_points, 2), now, extrapolation = nearest);
    wind == J * n * diameter;
    CT == thrust / (density * n^2 * diameter^4);
    CP == power / (density * n^3 * diameter^5);
end
```
