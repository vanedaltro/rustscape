<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.gears

## `differential`

Differential
Drives two shafts that may turn at different speeds, as on the two sides of a
car. Friction between the sides limits the slip if locking is greater than zero.

**Assumptions:** the gears are rigid, without inertia or play. The final drive in
front of the differential has the ratio and the losses.

**Equations:** w\_D = ratio \* (w\_A + w\_B)/2. Each side gets half of the torque that
passes the final drive. The friction moves up to locking/2 from the faster to
the slower side; it follows tanh((w\_A - w\_B)/creep). Torques are positive if they
act on the gears.
Energy: makes heat of the losses in the final drive and of the friction.
Limits: a locked differential creeps slowly instead of standing still.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `D` | `foundation.mechanical.rotational.rotational` | D |
| `A` | `foundation.mechanical.rotational.rotational` | A |
| `B` | `foundation.mechanical.rotational.rotational` | B |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `ratio` | `4` |  | Turns of D for one turn of both sides |
| `efficiency` | `0.97` |  | Share of the power that the final drive passes on |
| `locking` | `0` | `N*m` | Largest difference between the torques of the sides |
| `creep` | `0.5` | `rad/s` | Difference of the speeds at which the friction builds up |
| `slow` | `0.1` | `rad/s` | Speed of D below which the losses fade out |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed of D |
| `dw` | `0` | `rad/s` | Speed of A relative to B |
| `t_D` | `0` | `N*m` | Torque at the input |
| `t_A` | `0` | `N*m` | Torque at the side A |
| `t_B` | `0` | `N*m` | Torque at the side B |

Equations from `driveline.heated`:

```scape
if heat_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    variables
        Q = {0, 'W'};  % Heat flow from the port H into the part
    end
    branches
        Q : H.Q -> *;
    end
    equations
        Q == -heat;
    end
end
```

Equations:

```scape
branches
    t_D : D.t -> *;
    t_A : A.t -> *;
    t_B : B.t -> *;
end

intermediates(Access = private)
    lost = driveline.gears.mesh_loss(t_D, w, efficiency, slow);
    rubbing = locking * tanh(dw / creep);
end

equations
    assert(ratio < 0 || ratio > 0, 'ratio must not be 0');
    assert(efficiency > 0 && efficiency <= 1, 'efficiency must be greater than 0 and at most 1');
    assert(locking >= {0, 'N*m'}, 'locking must be 0 N*m or greater');
    assert(creep > {0, 'rad/s'}, 'creep must be greater than 0 rad/s');
    assert(slow > {0, 'rad/s'}, 'slow must be greater than 0 rad/s');
    w == D.w;
    dw == A.w - B.w;
    w == ratio * (A.w + B.w) / 2;
    t_A == -ratio * (t_D - lost) / 2 + rubbing / 2;
    t_B == -ratio * (t_D - lost) / 2 - rubbing / 2;
    heat == lost * w + rubbing * dw / 2;
end
```

## `mesh_loss`

Torque that a pair of teeth loses
The share 1 - efficiency of the power t\*w that enters the teeth, as a torque
at the speed w. If the power is negative, it leaves here, and the other side
supplies it divided by the efficiency, so the share is 1/efficiency - 1. Near
rest, below the speed `slow`, the loss fades out smoothly. Mean and half
difference of both shares give this without a choice between two cases,
which could not be made at rest.

```scape
lost = mesh_loss(t, w, efficiency, slow)
```

## `planetary_gear`

Planetary gear set
A sun gear and a ring gear with planets between them that sit on a carrier.
Each of the three can be driven, held or loaded.

**Assumptions:** the gears are rigid and have no play and no inertia, also the
planets; the losses arise only in the teeth, as if the carrier stood still.

**Equations:** with g = ring\_teeth/sun\_teeth, the speeds satisfy
(1 + g) \* w\_C = w\_S + g \* w\_R, which is the equation of Willis. Without losses
t\_R = g \* t\_S and t\_C = -(1 + g) \* t\_S. The power in the teeth is that of the
sun relative to the carrier, t\_S \* (w\_S - w\_C). Its share 1 - efficiency is lost, which
lowers t\_R; the three torques always add up to zero. Torques are positive if they
act on the gears.
Energy: makes heat of the losses.
Limits: below about slow the losses of the teeth fade out.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `S` | `foundation.mechanical.rotational.rotational` | S |
| `C` | `foundation.mechanical.rotational.rotational` | C |
| `R` | `foundation.mechanical.rotational.rotational` | R |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `sun_teeth` | `30` |  | Teeth of the sun |
| `ring_teeth` | `75` |  | Teeth of the ring |
| `efficiency` | `0.98` |  | Share of the power that passes from sun to ring while the carrier rests |
| `slow` | `0.1` | `rad/s` | Relative speed below which the losses fade out |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed of the sun relative to the carrier |
| `t_S` | `0` | `N*m` | Torque at the sun |
| `t_C` | `0` | `N*m` | Torque at the carrier |
| `t_R` | `0` | `N*m` | Torque at the ring |

Equations from `driveline.heated`:

```scape
if heat_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    variables
        Q = {0, 'W'};  % Heat flow from the port H into the part
    end
    branches
        Q : H.Q -> *;
    end
    equations
        Q == -heat;
    end
end
```

Equations:

```scape
branches
    t_S : S.t -> *;
    t_C : C.t -> *;
    t_R : R.t -> *;
end

intermediates(Access = private)
    g = ring_teeth / sun_teeth;
    lost = driveline.gears.mesh_loss(t_S, w, efficiency, slow);
end

equations
    assert(sun_teeth > 0, 'sun_teeth must be greater than 0');
    assert(ring_teeth > sun_teeth, 'ring_teeth must be greater than sun_teeth');
    assert(efficiency > 0 && efficiency <= 1, 'efficiency must be greater than 0 and at most 1');
    assert(slow > {0, 'rad/s'}, 'slow must be greater than 0 rad/s');
    w == S.w - C.w;
    w == g * (C.w - R.w);
    t_R == g * (t_S - lost);
    t_S + t_C + t_R == {0, 'N*m'};
    heat == lost * w;
end
```

## `simple_gear`

Gear pair with losses
Two shafts whose speeds have a fixed ratio, with losses in the teeth and
in the bearings.

**Assumptions:** the gears are rigid, without inertia or play, and the case is
fixed. The efficiency of the teeth is the same for all loads and both directions
of the power.

**Equations:** w\_S = ratio \* w\_O. The bearings take bearing\_drag \* w\_S from
the input shaft. If power flows from S to O, the teeth pass on its share
efficiency, so that t\_O = -ratio \* efficiency \* (t\_S - bearing\_drag \* w\_S); if it flows from
O to S, the teeth divide by the efficiency instead. A negative ratio
turns the output the other way. Torques are positive if they act on the gears.
Energy: makes heat of all losses.
Limits: below about slow the losses of the teeth fade out, so the gears
do not lock themselves, even if the efficiency is below one half.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `S` | `foundation.mechanical.rotational.rotational` | S |
| `O` | `foundation.mechanical.rotational.rotational` | O |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `ratio` | `3` |  | Turns of S for one turn of O |
| `efficiency` | `0.98` |  | Share of the power that the teeth pass on |
| `bearing_drag` | `0` | `N*m*s/rad` | Viscous drag of the bearings, at S |
| `slow` | `0.1` | `rad/s` | Speed of S below which the losses fade out |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed of S |
| `t_S` | `0` | `N*m` | Torque at the input shaft |
| `t_O` | `0` | `N*m` | Torque at the output shaft |

Equations from `driveline.heated`:

```scape
if heat_port
    nodes
        H = foundation.thermal.thermal;  % H:bottom
    end
    variables
        Q = {0, 'W'};  % Heat flow from the port H into the part
    end
    branches
        Q : H.Q -> *;
    end
    equations
        Q == -heat;
    end
end
```

Equations:

```scape
branches
    t_S : S.t -> *;
    t_O : O.t -> *;
end

intermediates(Access = private)
    teeth = t_S - bearing_drag * w;
    lost = driveline.gears.mesh_loss(teeth, w, efficiency, slow);
end

equations
    assert(ratio < 0 || ratio > 0, 'ratio must not be 0');
    assert(efficiency > 0 && efficiency <= 1, 'efficiency must be greater than 0 and at most 1');
    assert(bearing_drag >= {0, 'N*m*s/rad'}, 'bearing_drag must be 0 N*m*s/rad or greater');
    assert(slow > {0, 'rad/s'}, 'slow must be greater than 0 rad/s');
    w == S.w;
    w == ratio * O.w;
    t_O == -ratio * (teeth - lost);
    heat == lost * w + bearing_drag * w^2;
end
```
