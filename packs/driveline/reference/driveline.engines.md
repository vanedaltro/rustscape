<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.engines

## `engine`

Combustion engine with maps
Turns R against its case C with the torque that a map gives for its speed
and its throttle, and tells how much fuel it needs.

**Assumptions:** the engine is warm and follows the throttle at once. The maps hold
for steady running. The inertia of the moving parts is separate.

**Equations:** torque = torque\_map(speed, throttle), with straight lines between
the points and no change outside. Above top\_speed the torque falls to that of a
closed throttle within the range cut\_range. The fuel flow is fuel\_map(speed, throttle).
Without another fuel\_map, it follows the line of Willans: the fuel supplies
(torque + friction) \* speed/inner\_efficiency, but nothing if that is negative.
Energy: supplies torque times speed; with a closed throttle it takes energy from the
shaft.
Limits: the default maps are typical of a petrol engine with 1.6 litres and
are not those of a product. The engine does not stall; its torque is zero at rest.

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `throttle` |  | Throttle from 0 to 1, u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `fuel_flow` | `g/s` | Fuel flow, fuel |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `speeds` | `[0, 800, 1500, 2500, 3500, 4500, 5500, 6500]` | `1 by 8 array rpm` | Speeds of the maps |
| `throttles` | `[0, 0.25, 0.5, 0.75, 1]` | `1 by 5 array` | Throttles of the maps |
| `torque_map` | `[ ... 0, 0, 0, 0, 0; ... -15, 35, 65, 85, 95; ... -16, 34, 80, 108, 120; ... -18, 28, 84, 122, 138; ... -21, 18, 80, 128, 148; ... -25, 6, 70, 124, 146; ... -30, -6, 54, 112, 135; ... -36, -18, 36, 92, 114]` | `8 by 5 array N*m` | Torque at each speed (rows) and throttle (columns) |
| `top_speed` | `6500` | `rpm` | Speed above which the fuel is cut |
| `cut_range` | `200` | `rpm` | Range over which it is cut |
| `friction` | `18` | `N*m` | Torque that friction and pumping cost, for the default fuel\_map |
| `inner_efficiency` | `0.38` |  | Efficiency before friction and pumping, for the default fuel\_map |
| `heating_value` | `42.5` | `MJ/kg` | Lower heating value of the fuel |
| `fuel_map` | `max((torque_map + friction) .* repmat(transpose(speeds), 1, numel(throttles)), {0, 'W'}) ... / (inner_efficiency * heating_value)` | `8 by 5 array kg*s^-1` | Fuel flow at each speed and throttle |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from C to R |

Equations:

```scape
branches
    t : C.t -> R.t;
end

intermediates(Access = private)
    cut = min(max((w - top_speed) / cut_range, 0), 1);
    wanted = min(max(throttle, 0), 1);
    dragged = tablelookup(speeds, throttles, torque_map, w, 0, extrapolation = nearest);
    fired = tablelookup(speeds, throttles, torque_map, w, wanted, extrapolation = nearest);
end

equations
    assert(top_speed > {0, 'rad/s'}, 'top_speed must be greater than 0 rad/s');
    assert(cut_range > {0, 'rad/s'}, 'cut_range must be greater than 0 rad/s');
    w == R.w - C.w;
    t == fired + cut * (dragged - fired);
    fuel_flow == (1 - cut) * tablelookup(speeds, throttles, fuel_map, w, wanted, extrapolation = nearest);
end
```
