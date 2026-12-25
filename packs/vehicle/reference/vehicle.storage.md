<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# vehicle.storage

## `battery_pack`

Battery of a car
Many equal cells on one plate that is cooled. The cells are one battery.cells.cell, which stands
for all of them and has the defaults of its tables.

**Assumptions:** all cells have the same charge and the same temperature. The plate has one
temperature, and the port H is the coolant.

**Equations:** those of the cell, a resistance for all joints, and
plate\_capacity der(T) = heat of the cells - (T - H.T)/plate\_resistance.
Energy: stores that of the cells, and makes heat, which flows out at H.
Limits: for cells that differ, take battery.packs.pack in place of this part.

![Parts and connections of `battery_pack`](diagrams/vehicle.storage.battery_pack.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `soc` |  | State of charge, soc |
| `P` | `W` | Power that leaves at the terminals, P |
| `T` | `K` | Temperature of the cells, T |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `series` | `96` |  | Cells in series |
| `parallel` | `36` |  | Rows of cells in parallel |
| `capacity` | `5` | `A*hr` | Charge of a cell |
| `soc_start` | `0.9` |  | State of charge at the start |
| `T_start` | `298.15` | `K` | Temperature of the cells and the plate at the start |
| `joint_resistance` | `10` | `mOhm` | Resistance of all joints, cables and switches |
| `plate_capacity` | `30` | `kJ/K` | Heat capacity of the plate |
| `plate_resistance` | `0.005` | `K/W` | From the plate to the coolant |

| Part | Component | Meaning |
| --- | --- | --- |
| `cells` | `battery.cells.cell` | at(1, 1) |
| `joints` | `foundation.electrical.elements.resistor` | at(2, 1) |
| `plate` | `foundation.thermal.elements.mass` | at(1, 2) |
| `wall` | `foundation.thermal.elements.resistance` | at(2, 2) |

Equations:

```scape
connections
    connect(p, joints.p);
    connect(joints.n, cells.p);
    connect(cells.n, n);
    connect(cells.H, plate.M, wall.A);
    connect(wall.B, H);
end

equations
    soc == cells.soc;
    P == -(p.v - n.v) * joints.i;
    T == cells.T;
end
```

## `power_load`

Load with constant power
Everything in a car that needs electricity besides the drive, such as
computers, lights and pumps.

**Assumptions:** a converter in the load adjusts the current to the voltage at once.

**Equations:** v i = power, and below v\_least the load is a resistance:
i = power v/v\_least^2.
Energy: makes heat of all of it, which stays outside of the model.

| Node | Domain | Meaning |
| --- | --- | --- |
| `p` | `foundation.electrical.electrical` | + |
| `n` | `foundation.electrical.electrical` | - |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `power` | `300` | `W` | Power |
| `v_least` | `50` | `V` | Lowest voltage with the full power |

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
    assert(power >= {0, 'W'}, 'power must be 0 W or greater');
    assert(v_least > {0, 'V'}, 'v_least must be greater than 0 V');
    i == power * v / max(v, v_least)^2;
end
```
