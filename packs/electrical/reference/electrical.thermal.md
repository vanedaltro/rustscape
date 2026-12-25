<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# electrical.thermal

## `cauer_network`

Layers between a chip and its case
A chain of heat capacities and resistances, from the chip at A to the case at
B. Each step stands for a layer, so chains can be put in series, and heat that
enters at A needs time to appear at B.

**Assumptions:** heat flows in one direction, and nothing depends on the
temperature.

**Equations:** C\_k dT\_k/dt = Q\_k - Q\_(k+1) and T\_k - T\_(k+1) = R\_k Q\_(k+1), where
T\_1 is the temperature of A and the last resistance ends at B.
Heat: stores the sum of C\_k T\_k.
The default values are typical of a power module of 200 A.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal.thermal` | A |
| `B` | `foundation.thermal.thermal` | B |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R` | `[0.01, 0.03, 0.05, 0.03]` | `1 by 4 array K/W` | Resistances from the chip to the case |
| `C` | `[0.05, 0.3, 1, 6]` | `1 by 4 array J/K` | Heat capacities in front of them |
| `T_start` | `25` | `degC` | Temperature of all layers at the start |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `T` | `repmat(T_start, 1, numel(R))` | `1 by 4 array degC` | Temperatures of the layers |
| `Q_A` | `0` | `W` | Heat flow that enters at A |
| `Q_B` | `0` | `W` | Heat flow that enters at B |

Equations:

```scape
intermediates(Access = private)
    Q = (T - [T(2:end), B.T]) ./ R;  % Heat flow out of each layer towards B
end

intermediates(Access = private, Energy = stored)
    warmth = sum(C .* T);
end

intermediates(Access = private, Energy = lost)
    given = -(Q_A + Q_B);  % Heat that leaves at A and B
end

branches
    Q_A : A.Q -> *;
    Q_B : B.Q -> *;
end

equations
    assert(numel(R) == numel(C), 'R and C must have the same number of values');
    assert(all(R > {0, 'K/W'}), 'every R must be greater than 0 K/W');
    assert(all(C > {0, 'J/K'}), 'every C must be greater than 0 J/K');
    T(1) == A.T;
    C .* der(T) == [Q_A, Q(1:end - 1)] - Q;
    Q_B == -Q(end);
end
```

## `foster_network`

Thermal impedance from a datasheet
Gives the difference of the temperatures between the chip at A and the case at
B as datasheets do: a sum of exponential functions, each with a resistance and
a time constant.

**Assumptions:** the terms have no meaning of their own, so the network is right
only for the temperature of A. All heat appears at B at once. If what follows
at B has a heat capacity of a similar size, use cauer\_network.

**Equations:** T\_A - T\_B = the sum of dT\_k, with tau\_k d(dT\_k)/dt = R\_k Q - dT\_k.
A constant heat flow from the start on gives
T\_A - T\_B = Q times the sum of R\_k (1 - exp(-t/tau\_k)).
The default values are typical of a power module of 200 A.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal.thermal` | A |
| `B` | `foundation.thermal.thermal` | B |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `R` | `[0.01, 0.03, 0.05, 0.03]` | `1 by 4 array K/W` | Resistances of the terms |
| `tau` | `[0.5, 10, 50, 200]` | `1 by 4 array ms` | Time constants of the terms |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `J/s` | Heat flow from A to B |
| `T` | `0` | `K` | Temperature of A above B |
| `dT` | `zeros(size(R))` | `1 by 4 array K` | Terms of the difference |

Equations from `foundation.thermal.branch`:

```scape
branches
  Q : A.Q -> B.Q;
end

equations
  T == A.T - B.T;
end
```

Equations:

```scape
equations
    assert(numel(R) == numel(tau), 'R and tau must have the same number of values');
    assert(all(R > {0, 'K/W'}), 'every R must be greater than 0 K/W');
    assert(all(tau > {0, 's'}), 'every tau must be greater than 0 s');
    T == sum(dT);
    tau .* der(dT) == R * Q - dT;
end
```
