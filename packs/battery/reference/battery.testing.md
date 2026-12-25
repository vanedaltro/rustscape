<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# battery.testing

## `cycler`

Battery cycler
Charges and discharges a battery again and again, as in a laboratory: it charges with
a constant current up to a voltage, holds this voltage until the current has
become small, rests, discharges with a constant current down to a voltage, and
rests. The battery is connected with its positive terminal to p.

**Assumptions:** the cycler can take up and deliver any power.

**Equations:** i = -charge\_current, then v = v\_high until -i \< cut\_off, i = 0 for rest\_time,
i = discharge\_current until v \< v\_low, i = 0 for rest\_time. After the wanted number of
cycles the current stays zero.
Energy: supplies that of charging and takes up that of discharging.
Limits: the battery must have a resistance, and it must not be above v\_high at the start.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Output | Unit | Meaning |
| --- | --- | --- |
| `cycles` |  | Number of finished cycles, n |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `v_high` | `4.2` | `V` | Voltage at the end of charging |
| `v_low` | `2.5` | `V` | Voltage at the end of discharging |
| `charge_current` | `2.5` | `A` | Current while charging |
| `discharge_current` | `5` | `A` | Current while discharging |
| `cut_off` | `0.25` | `A` | Current at which charging ends |
| `rest_time` | `600` | `s` | Rest after charging and after discharging |
| `count` | `1` |  | Number of cycles |
| `first_discharge` | `false` | `true or false` | Begin with discharging? |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `since` | `0` | `s` | Time at which the last rest began |
| `done` | `0` |  | Finished cycles |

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
equations
    assert(v_high > v_low, 'v_high must be greater than v_low');
    assert(charge_current > cut_off && cut_off > {0, 'A'}, 'charge_current must be greater than cut_off, and cut_off greater than 0 A');
    assert(discharge_current > {0, 'A'}, 'discharge_current must be greater than 0 A');
    assert(rest_time > {0, 's'}, 'rest_time must be greater than 0 s');
    assert(count >= 1 && floor(count) == count, 'count must be a whole number from 1 on');
    cycles == done;
end

modecharts(ExternalAccess = observe)
    phase = modechart
        modes
            mode CHARGE
                equations
                    i == -charge_current;
                end
            end
            mode HOLD
                equations
                    v == v_high;
                end
            end
            mode REST_FULL
                entry
                    since = time;
                end
                equations
                    i == {0, 'A'};
                end
            end
            mode DISCHARGE
                equations
                    i == discharge_current;
                end
            end
            mode REST_EMPTY
                entry
                    since = time;
                    done = done + 1;
                end
                equations
                    i == {0, 'A'};
                end
            end
        end
        transitions
            CHARGE -> HOLD : v > v_high;
            HOLD -> REST_FULL : -i < cut_off;
            REST_FULL -> DISCHARGE : time > since + rest_time;
            DISCHARGE -> REST_EMPTY : v < v_low;
            REST_EMPTY -> CHARGE : time > since + rest_time && done < count;
        end
        initial
            DISCHARGE : first_discharge;
        end
    end
end
```
