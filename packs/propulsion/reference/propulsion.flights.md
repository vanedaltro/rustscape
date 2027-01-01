<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# propulsion.flights

## `flight`

Flight from a table
Gives thrust, throttle, speed of the air and height over time to the drives of an aircraft, such as
propulsion.drives.quadcopter.

**Equations:** each output goes in straight lines through its values at times, which are the columns of the table. Before the first
time and after the last one it stays at the first and the last value, so a run may be longer than the table.
Use thrust or throttle, whichever the drives follow.
Energy: has only signals, so it neither stores nor loses any.
Limits: nothing checks that thrust, speed and height belong to the same flight; that is the task of whoever writes the
table. Drives follow a thrust below 0 N only as far as the wind can brake with their propellers. Speed is that of the air along the axis of the propellers.
The default values are our own: a quadcopter of 1.5 kg hovers for ten minutes.

| Output | Unit | Meaning |
| --- | --- | --- |
| `thrust` | `N` | F |
| `throttle` |  | u |
| `speed` | `m/s` | v |
| `height` | `m` | h |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `times` | `[0, 2, 600]` | `1 by 3 array s` | Times of the table |
| `thrust_points` | `[0, 14.7, 14.7]` | `1 by 3 array N` | Thrust of all drives at each time |
| `throttle_points` | `zeros(1, numel(times))` | `1 by 3 array` | Throttle at each time, from 0 to 1 |
| `speed_points` | `zeros(1, numel(times))` | `1 by 3 array m/s` | Speed of the air at each time |
| `height_points` | `zeros(1, numel(times))` | `1 by 3 array m` | Height above the sea at each time |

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
    assert(numel(thrust_points) == numel(times) && numel(throttle_points) == numel(times), 'thrust_points and throttle_points must have one value for each time');
    assert(numel(speed_points) == numel(times) && numel(height_points) == numel(times), 'speed_points and height_points must have one value for each time');
    assert(all(throttle_points >= 0) && all(throttle_points <= 1), 'throttle_points must be between 0 and 1');
    thrust == tablelookup(times, thrust_points, now, extrapolation = nearest);
    throttle == tablelookup(times, throttle_points, now, extrapolation = nearest);
    speed == tablelookup(times, speed_points, now, extrapolation = nearest);
    height == tablelookup(times, height_points, now, extrapolation = nearest);
end
```

## `vtol_flight`

Flight of an aircraft with drives for lifting and for cruise, from a table
Gives thrust or throttle of both kinds of drives, the speeds of the air and the height over time to propulsion.drives.vtol.

**Equations:** each output goes in straight lines through its values at times, which are the columns of the table. Before the first
time and after the last one it stays at the first and the last value, so a run may be longer than the table.
Use thrusts or throttles, whichever the drives follow.
Energy: has only signals, so it neither stores nor loses any.
Limits: nothing checks that thrusts, speeds and height belong to the same flight; that is the task of whoever writes the
table. Drives follow a thrust below 0 N only as far as the wind can brake with their propellers. climb is the speed of the air along the axes of the propellers that lift, and speed that from the front.
The default values are our own: an aircraft of 2.5 kg rises to 50 m, changes to cruise at 18 m/s within 15 s, and lands
after eleven minutes.

| Output | Unit | Meaning |
| --- | --- | --- |
| `lift` | `N` | Fz |
| `cruise` | `N` | F |
| `lift_throttle` |  | uz |
| `cruise_throttle` |  | u |
| `climb` | `m/s` | vz |
| `speed` | `m/s` | v |
| `height` | `m` | h |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `times` | `[0, 2, 30, 32, 45, 600, 615, 640, 642]` | `1 by 9 array s` | Times of the table |
| `lift_points` | `[0, 24.5, 24.5, 24.5, 0, 0, 24.5, 24.5, 0]` | `1 by 9 array N` | Thrust of all drives that lift at each time |
| `cruise_points` | `[0, 0, 0, 5, 3.5, 3.5, 0, 0, 0]` | `1 by 9 array N` | Thrust of the drive for cruise at each time |
| `lift_throttle_points` | `zeros(1, numel(times))` | `1 by 9 array` | Throttle of the drives that lift at each time, from 0 to 1 |
| `cruise_throttle_points` | `zeros(1, numel(times))` | `1 by 9 array` | Throttle of the drive for cruise at each time, from 0 to 1 |
| `climb_points` | `zeros(1, numel(times))` | `1 by 9 array m/s` | Speed of the air along the axes of the propellers that lift at each time |
| `speed_points` | `[0, 0, 0, 0, 18, 18, 0, 0, 0]` | `1 by 9 array m/s` | Speed of the air from the front at each time |
| `height_points` | `[0, 0, 50, 50, 50, 50, 50, 0, 0]` | `1 by 9 array m` | Height above the sea at each time |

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
    assert(numel(lift_points) == numel(times) && numel(cruise_points) == numel(times), 'lift_points and cruise_points must have one value for each time');
    assert(numel(lift_throttle_points) == numel(times) && numel(cruise_throttle_points) == numel(times), 'lift_throttle_points and cruise_throttle_points must have one value for each time');
    assert(numel(climb_points) == numel(times) && numel(speed_points) == numel(times) && numel(height_points) == numel(times), 'climb_points, speed_points and height_points must have one value for each time');
    assert(all(lift_throttle_points >= 0) && all(lift_throttle_points <= 1), 'lift_throttle_points must be between 0 and 1');
    assert(all(cruise_throttle_points >= 0) && all(cruise_throttle_points <= 1), 'cruise_throttle_points must be between 0 and 1');
    lift == tablelookup(times, lift_points, now, extrapolation = nearest);
    cruise == tablelookup(times, cruise_points, now, extrapolation = nearest);
    lift_throttle == tablelookup(times, lift_throttle_points, now, extrapolation = nearest);
    cruise_throttle == tablelookup(times, cruise_throttle_points, now, extrapolation = nearest);
    climb == tablelookup(times, climb_points, now, extrapolation = nearest);
    speed == tablelookup(times, speed_points, now, extrapolation = nearest);
    height == tablelookup(times, height_points, now, extrapolation = nearest);
end
```
