<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# rf

## `attenuator`

Matched attenuator
Lets a part of each wave pass and turns the rest into heat. Between ports with
its resistance, nothing comes back.

**Assumptions:** its loss is the same at all frequencies, constant voltages
included, and all of it has one temperature.

**Equations:** v1 - R i1 = k (v2 + R i2) and v2 - R i2 = k (v1 + R i1) with
k = 10^(-loss/20). At the temperature T, its noise factor is
1 + (1/k^2 - 1) T / 290 K.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p1` | `foundation.electrical.electrical` | 1+ |
| `n1` | `foundation.electrical.electrical` | 1- |
| `p2` | `foundation.electrical.electrical` | 2+ |
| `n2` | `foundation.electrical.electrical` | 2- |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `loss` | `10` |  | Loss in decibels |
| `R` | `50` | `Ohm` | Wave resistance |
| `noise_temperature` | `290` | `K` | Temperature for its thermal noise |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v1` | `0` | `V` | Voltage of p1 above n1 |
| `i1` | `0` | `A` | Current from p1 to n1 |
| `v2` | `0` | `V` | Voltage of p2 above n2 |
| `i2` | `0` | `A` | Current from p2 to n2 |

Equations from `foundation.electrical.two_port`:

```scape
branches
  i1 : p1.i -> n1.i;
  i2 : p2.i -> n2.i;
end

equations
  v1 == p1.v - n1.v;
  v2 == p2.v - n2.v;
end
```

Equations:

```scape
equations
    assert(loss > 0, 'loss must be greater than 0');
    assert(R > {0, 'Ohm'}, 'R must be greater than 0 Ohm');
    assert(noise_temperature >= {0, 'K'}, 'noise_temperature must be at least 0 K');
    v1 - R * i1 == k * (v2 + R * i2);
    v2 - R * i2 == k * (v1 + R * i1);
end
```

## `four_port`

Network with four ports from a file
Stands for S-parameters over frequency, such as those of a Touchstone file. The
analysis of S-parameters gets the file with the name of this part.

**Assumptions:** for the operating point, each port is a resistance of R\_rest, since
a file does not say what constant voltages do. It cannot run over time: make a
passive model of the file for that.

**Equations:** b = S a, with the waves of the reference impedances of the file.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p1` | `foundation.electrical.electrical` | 1 |
| `p2` | `foundation.electrical.electrical` | 2 |
| `p3` | `foundation.electrical.electrical` | 3 |
| `p4` | `foundation.electrical.electrical` | 4 |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R_rest` | `1e9` | `Ohm` | Resistance of each port at the operating point |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v1` | `0` | `V` | Voltage of p1 above n |
| `i1` | `0` | `A` | Current into p1 |
| `v2` | `0` | `V` | Voltage of p2 above n |
| `i2` | `0` | `A` | Current into p2 |
| `v3` | `0` | `V` | Voltage of p3 above n |
| `i3` | `0` | `A` | Current into p3 |
| `v4` | `0` | `V` | Voltage of p4 above n |
| `i4` | `0` | `A` | Current into p4 |

Equations:

```scape
branches
    i1 : p1.i -> n.i;
    i2 : p2.i -> n.i;
    i3 : p3.i -> n.i;
    i4 : p4.i -> n.i;
end

equations
    assert(R_rest > {0, 'Ohm'}, 'R_rest must be greater than 0 Ohm');
    assert(time <= {0, 's'}, 'a network from a file has no equations over time; make a passive model of it');
    v1 == p1.v - n.v;
    v1 == R_rest * i1;
    v2 == p2.v - n.v;
    v2 == R_rest * i2;
    v3 == p3.v - n.v;
    v3 == R_rest * i3;
    v4 == p4.v - n.v;
    v4 == R_rest * i4;
end
```

## `one_port`

Network with one port from a file
Stands for S-parameters over frequency, such as those of a Touchstone file. The
analysis of S-parameters gets the file with the name of this part.

**Assumptions:** for the operating point, each port is a resistance of R\_rest, since
a file does not say what constant voltages do. It cannot run over time: make a
passive model of the file for that.

**Equations:** b = S a, with the waves of the reference impedances of the file.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p1` | `foundation.electrical.electrical` | 1 |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R_rest` | `1e9` | `Ohm` | Resistance of each port at the operating point |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v1` | `0` | `V` | Voltage of p1 above n |
| `i1` | `0` | `A` | Current into p1 |

Equations:

```scape
branches
    i1 : p1.i -> n.i;
end

equations
    assert(R_rest > {0, 'Ohm'}, 'R_rest must be greater than 0 Ohm');
    assert(time <= {0, 's'}, 'a network from a file has no equations over time; make a passive model of it');
    v1 == p1.v - n.v;
    v1 == R_rest * i1;
end
```

## `port`

Port of a radio circuit
A place where waves enter and leave. S-parameters are those between the ports
1, 2 and so on of a model. Over time, it is a source with the voltage e behind
the resistance R, so with e at zero it is a load.

**Assumptions:** it adds no noise. The reference impedance is R + jX in analyses
over frequency, and R alone over time.

**Equations:** v = e + R i, where i enters at p. A source with the peak voltage e
offers the power e^2 / (8 R).

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Input | Unit | Meaning |
| --- | --- | --- |
| `e` | `V` | e |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_number` | `1` |  | Number of the port, from 1 |
| `R` | `50` | `Ohm` | Reference resistance |
| `X` | `0` | `Ohm` | Reference reactance, in analyses over frequency |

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
equations
    assert(R > {0, 'Ohm'}, 'R must be greater than 0 Ohm');
    assert(abs(X) < {inf, 'Ohm'}, 'X must be finite');
    assert(port_number >= 1 && port_number == round(port_number), 'port_number must be a whole number from 1 on');
    v == e + R * i;
end
```

## `three_port`

Network with three ports from a file
Stands for S-parameters over frequency, such as those of a Touchstone file. The
analysis of S-parameters gets the file with the name of this part.

**Assumptions:** for the operating point, each port is a resistance of R\_rest, since
a file does not say what constant voltages do. It cannot run over time: make a
passive model of the file for that.

**Equations:** b = S a, with the waves of the reference impedances of the file.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p1` | `foundation.electrical.electrical` | 1 |
| `p2` | `foundation.electrical.electrical` | 2 |
| `p3` | `foundation.electrical.electrical` | 3 |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R_rest` | `1e9` | `Ohm` | Resistance of each port at the operating point |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v1` | `0` | `V` | Voltage of p1 above n |
| `i1` | `0` | `A` | Current into p1 |
| `v2` | `0` | `V` | Voltage of p2 above n |
| `i2` | `0` | `A` | Current into p2 |
| `v3` | `0` | `V` | Voltage of p3 above n |
| `i3` | `0` | `A` | Current into p3 |

Equations:

```scape
branches
    i1 : p1.i -> n.i;
    i2 : p2.i -> n.i;
    i3 : p3.i -> n.i;
end

equations
    assert(R_rest > {0, 'Ohm'}, 'R_rest must be greater than 0 Ohm');
    assert(time <= {0, 's'}, 'a network from a file has no equations over time; make a passive model of it');
    v1 == p1.v - n.v;
    v1 == R_rest * i1;
    v2 == p2.v - n.v;
    v2 == R_rest * i2;
    v3 == p3.v - n.v;
    v3 == R_rest * i3;
end
```

## `two_port`

Network with two ports from a file
Stands for S-parameters over frequency, such as those of a Touchstone file. The
analysis of S-parameters gets the file with the name of this part.

**Assumptions:** for the operating point, each port is a resistance of R\_rest, since
a file does not say what constant voltages do. It cannot run over time: make a
passive model of the file for that.

**Equations:** b = S a, with the waves of the reference impedances of the file.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p1` | `foundation.electrical.electrical` | 1 |
| `p2` | `foundation.electrical.electrical` | 2 |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R_rest` | `1e9` | `Ohm` | Resistance of each port at the operating point |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v1` | `0` | `V` | Voltage of p1 above n |
| `i1` | `0` | `A` | Current into p1 |
| `v2` | `0` | `V` | Voltage of p2 above n |
| `i2` | `0` | `A` | Current into p2 |

Equations:

```scape
branches
    i1 : p1.i -> n.i;
    i2 : p2.i -> n.i;
end

equations
    assert(R_rest > {0, 'Ohm'}, 'R_rest must be greater than 0 Ohm');
    assert(time <= {0, 's'}, 'a network from a file has no equations over time; make a passive model of it');
    v1 == p1.v - n.v;
    v1 == R_rest * i1;
    v2 == p2.v - n.v;
    v2 == R_rest * i2;
end
```
