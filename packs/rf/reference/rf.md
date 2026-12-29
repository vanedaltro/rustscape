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

## `coupled_lines`

Two coupled lines
Two equal conductors side by side above a common return. A wave on one makes
waves on the other: one that comes out at the near end, and, if both modes have
different speeds, one at the far end.

**Assumptions:** impedances, speeds and losses are the same at all frequencies. At the
start no wave is on the lines.

**Equations:** in the even mode both conductors have the same voltage, in the odd mode
opposite ones. Each mode is a line with its own impedance, which is that of one
conductor, its own travel time and its own loss.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p1` | `foundation.electrical.electrical` | 1 |
| `p2` | `foundation.electrical.electrical` | 2 |
| `p3` | `foundation.electrical.electrical` | 3 |
| `p4` | `foundation.electrical.electrical` | 4 |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `Z_even` | `60` | `Ohm` | Impedance of the even mode |
| `Z_odd` | `40` | `Ohm` | Impedance of the odd mode |
| `travel_even` | `1` | `ns` | Travel time of the even mode |
| `travel_odd` | `1` | `ns` | Travel time of the odd mode |
| `loss_even` | `0` |  | Loss of the even mode in decibels |
| `loss_odd` | `0` |  | Loss of the odd mode in decibels |
| `noise_temperature` | `290` | `K` | Temperature for its thermal noise |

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
    assert(Z_even > {0, 'Ohm'}, 'Z_even must be greater than 0 Ohm');
    assert(Z_odd > {0, 'Ohm'}, 'Z_odd must be greater than 0 Ohm');
    assert(travel_even > {0, 's'}, 'travel_even must be greater than 0 s');
    assert(travel_odd > {0, 's'}, 'travel_odd must be greater than 0 s');
    assert(loss_even >= 0, 'loss_even must be 0 or more');
    assert(loss_odd >= 0, 'loss_odd must be 0 or more');
    assert(noise_temperature >= {0, 'K'}, 'noise_temperature must be at least 0 K');
    v1 == p1.v - n.v;
    v2 == p2.v - n.v;
    v3 == p3.v - n.v;
    v4 == p4.v - n.v;
    v1 + v3 - Z_even * (i1 + i3) == k_even * delay(v2 + v4 + Z_even * (i2 + i4), travel_even, History = {0, 'V'});
    v2 + v4 - Z_even * (i2 + i4) == k_even * delay(v1 + v3 + Z_even * (i1 + i3), travel_even, History = {0, 'V'});
    v1 - v3 - Z_odd * (i1 - i3) == k_odd * delay(v2 - v4 + Z_odd * (i2 - i4), travel_odd, History = {0, 'V'});
    v2 - v4 - Z_odd * (i2 - i4) == k_odd * delay(v1 - v3 + Z_odd * (i1 - i3), travel_odd, History = {0, 'V'});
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

## `line`

Transmission line
Two conductors along which waves travel. What enters at one end arrives at the
other after the time travel. If a load does not match Z, a part comes back.

**Assumptions:** impedance, speed and loss are the same at all frequencies, constant
voltages included. For losses that change with the frequency, make a component
from a line in Rust. Each end has its own return, and nothing connects both. At
the start no wave is on the line.

**Equations:** v1 - Z i1 = k (v2 + Z i2) and v2 - Z i2 = k (v1 + Z i1), where the
right sides are those of a time travel ago, and k = 10^(-loss/20).

| Node | Domain | Meaning |
| --- | --- | --- |
| `p1` | `foundation.electrical.electrical` | 1+ |
| `n1` | `foundation.electrical.electrical` | 1- |
| `p2` | `foundation.electrical.electrical` | 2+ |
| `n2` | `foundation.electrical.electrical` | 2- |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `Z` | `50` | `Ohm` | Wave impedance |
| `travel` | `1` | `ns` | Time that a wave needs |
| `loss` | `0` |  | Loss in decibels |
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
    assert(Z > {0, 'Ohm'}, 'Z must be greater than 0 Ohm');
    assert(travel > {0, 's'}, 'travel must be greater than 0 s');
    assert(loss >= 0, 'loss must be 0 or more');
    assert(noise_temperature >= {0, 'K'}, 'noise_temperature must be at least 0 K');
    v1 - Z * i1 == k * delay(v2 + Z * i2, travel, History = {0, 'V'});
    v2 - Z * i2 == k * delay(v1 + Z * i1, travel, History = {0, 'V'});
end
```

## `microstrip`

Microstrip line
A strip on a board above a plane. Impedance, speed and loss follow from its
dimensions, and are those at one frequency.

**Assumptions:** they are the same at all other frequencies. For a sweep with
dispersion, use the Microstrip of the Rust interface. The formulas hold for
widths from 0.1 to 10 heights, permittivities up to 18, and boards thinner than a
tenth of a wavelength; beyond, a warning says so. Each end has its own return. At
the start no wave is on the line.

**Equations:** E. Hammerstad and O. Jensen (1980) for the impedance, the effective
permittivity, the thickness of the strip and the losses; M. Kirschning and R. H.
Jansen (1982, 1983) for the change of the first two with the frequency.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p1` | `foundation.electrical.electrical` | 1+ |
| `n1` | `foundation.electrical.electrical` | 1- |
| `p2` | `foundation.electrical.electrical` | 2+ |
| `n2` | `foundation.electrical.electrical` | 2- |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `width` | `1` | `mm` | Width of the strip |
| `height` | `0.635` | `mm` | Thickness of the board |
| `permittivity` | `9.8` |  | Relative permittivity of the board |
| `length` | `10` | `mm` | Length of the line |
| `frequency` | `1e9` | `Hz` | Frequency for impedance, speed and loss |
| `thickness` | `17` | `um` | Thickness of the strip |
| `loss_tangent` | `0` |  | Loss tangent of the board |
| `resistivity` | `0` | `Ohm*m` | Resistivity of the metal, 0 for no losses |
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
    assert(width > {0, 'm'}, 'width must be greater than 0 m');
    assert(height > {0, 'm'}, 'height must be greater than 0 m');
    assert(permittivity >= 1, 'permittivity must be 1 or more');
    assert(length > {0, 'm'}, 'length must be greater than 0 m');
    assert(frequency >= {0, 'Hz'}, 'frequency must be 0 Hz or more');
    assert(thickness >= {0, 'm'}, 'thickness must be 0 m or more');
    assert(loss_tangent >= 0, 'loss_tangent must be 0 or more');
    assert(resistivity >= {0, 'Ohm*m'}, 'resistivity must be 0 Ohm*m or more');
    assert(noise_temperature >= {0, 'K'}, 'noise_temperature must be at least 0 K');
    assert(width / height >= 0.1 && width / height <= 10, 'the formulas hold for widths from 0.1 to 10 heights', Warn = true);
    assert(permittivity <= 18, 'the formulas hold for permittivities up to 18', Warn = true);
    assert(frequency * height <= 0.1 * c0, 'the formulas hold for boards thinner than a tenth of a wavelength', Warn = true);
    v1 - Z * i1 == k * delay(v2 + Z * i2, travel, History = {0, 'V'});
    v2 - Z * i2 == k * delay(v1 + Z * i1, travel, History = {0, 'V'});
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
