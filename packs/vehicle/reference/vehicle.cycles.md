<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# vehicle.cycles

## `urban`

Urban drive cycle of the US EPA
The Urban Dynamometer Driving Schedule, also known as UDDS or LA4: 1369 s in a
city, 11.99 km with a highest speed of 56.7 mph and 17 stops. It is the speed that a car
has to follow on a test bench.

**Assumptions:** the speed changes in a straight line within each second.

**Equations:** v goes through the published speeds, one for each second. The cycle begins
at t\_from, so that a run can show a part of it. After its end the car stands.
Source: uddscol.txt from the US Environmental Protection Agency, which has the
values of 40 CFR part 86, appendix I (a). It is a work of the government of the
United States and free of copyright there. Written by cargo xtask drive-cycle.

| Output | Unit | Meaning |
| --- | --- | --- |
| `v` | `m/s` | Speed to follow, v |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `t_from` | `0` | `s` | Place in the cycle at the start of the run |

Equations:

```scape
events
    % A solver that takes long steps while the car stands must not miss a hill.
    when edge(second < numel(speeds) && time + t_from >= second * {1, 's'})
        second = second + 1;
    end
end

equations
    assert(t_from >= {0, 's'}, 't_from must be 0 s or more');
    v == tablelookup({0:numel(speeds) - 1, 's'}, speeds, time + t_from, extrapolation = nearest);
end
```
