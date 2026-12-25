<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# battery.balancing

## `bleed_resistor`

Bleed resistor for balancing
Takes charge out of a group of cells whose voltage is too far above that of the
lowest group.

**Assumptions:** the switch has no resistance of its own and changes at once.

**Equations:** the resistor is connected if v is above lowest + start and above v\_least, until v
falls below lowest + stop or v\_least, but at least for the time least\_on. While it is
connected, i = v/R.
Heat: v \* i, which flows out at H if thermal\_port is true.
Energy: makes heat of all energy that it takes.
Limits: its own current lowers v. If that takes more than start - stop, the resistor
is connected again and again for least\_on, until the rest is small enough. If it takes
more than start, a group that is discharged this way can look like the lowest one.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `lowest` | `V` | Voltage of the lowest group, low |

| Output | Unit | Meaning |
| --- | --- | --- |
| `measured` | `V` | Voltage of this group, v |
| `heat` | `W` | Heat in the resistor, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R` | `33` | `Ohm` | Resistance |
| `start` | `10` | `mV` | Difference to the lowest group at which it is connected |
| `stop` | `3` | `mV` | Difference at which it is disconnected again |
| `v_least` | `3` | `V` | Voltage below which it is never connected |
| `least_on` | `10` | `s` | Shortest time for which it is connected |
| `thermal_port` | `false` | `true or false` | Give the heat to a thermal port H? |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `V` | Voltage of p above n |
| `i` | `0` | `A` | Current from p to n |
| `since` | `0` | `s` | Time at which it was connected last |
| `Q` | `0` | `W` | Heat flow from the port H into the resistor |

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
    assert(R > {0, 'Ohm'}, 'R must be greater than 0 Ohm');
    assert(start > stop && stop > {0, 'V'}, 'start must be greater than stop, and stop greater than 0 V');
    assert(least_on > {0, 's'}, 'least_on must be greater than 0 s');
    measured == v;
    heat == v * i;
end

modecharts(ExternalAccess = observe)
    contact = modechart
        modes
            mode OPEN
                equations
                    i == {0, 'A'};
                end
            end
            mode CLOSED
                entry
                    since = time;
                end
                equations
                    v == R * i;
                end
            end
        end
        transitions
            OPEN -> CLOSED : v > lowest + start && v > v_least + {10, 'mV'};
            CLOSED -> OPEN : (v < lowest + stop || v < v_least) && time > since + least_on;
        end
    end
end

if thermal_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    variables
        Q = {0, 'W'};  % Heat flow from the port H into the resistor
    end
    branches
        Q : H.Q -> *;
    end
    equations
        Q == -heat;
    end
end
```

## `extremes`

Lowest and highest of several signals
Compares the voltages of the groups of a module.

**Equations:** lowest = min(u) and highest = max(u)

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` | `1 by 2 array V` | u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `lowest` | `V` | min |
| `highest` | `V` | max |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `count` | `2` |  | Number of signals |

Equations:

```scape
equations
    assert(count >= 1, 'count must be 1 or greater');
    lowest == min(u);
    highest == max(u);
end
```
