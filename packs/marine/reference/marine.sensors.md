<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# marine.sensors

## `power_meter`

Power that passes a line, and its mean
Stands between p and n in one of two lines and measures the voltage of n above the other line at M.

**Assumptions:** the meter needs no power itself.

**Equations:** power = u i for the current i from p to n and the voltage u of n above M; mean is the mean of the power
over the latest window, and energy its integral since the start.
Energy: exchanges none.
Limits: before the first window has passed, mean counts what came before the start as zero. In a regular wave window should be a
whole number of periods.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `M` | `foundation.electrical.electrical` | M |

| Output | Unit | Meaning |
| --- | --- | --- |
| `power` | `W` | Power that passes from p to n, P |
| `mean` | `W` | Its mean, mean |
| `energy` | `J` | Its integral, E |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `window` | `8` | `s` | Time over which mean is taken |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `i_M` | `0` | `A` | Current into M |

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
    i_M : M.i -> *;
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    none = {0, 'W'};
end

equations
    assert(window > {0, 's'}, 'window must be greater than 0 s');
    v == {0, 'V'};
    i_M == {0, 'A'};
    power == (n.v - M.v) * i;
    mean == integ(power, window) / window;
    energy == integ(power);
end
```
