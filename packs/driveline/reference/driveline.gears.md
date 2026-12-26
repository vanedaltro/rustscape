<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.gears

## `ball_screw`

Ball screw
A screw whose nut rolls on balls. It loses little, so a force on the nut turns the screw: it needs a brake
to hold a load.

**Assumptions:** those of driveline.gears.lead\_screw. The rolling of the balls counts as a small
coefficient of friction, and the nut has no preload.

**Equations:** those of driveline.gears.lead\_screw.
Energy: makes heat of the friction.
Limits: the drag of a preloaded nut can be added as a friction at the shaft.
The default values are typical of a screw with 20 mm and 5 mm lead; it passes on 94 %.

![Parts and connections of `ball_screw`](diagrams/driveline.gears.ball_screw.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `S` | `foundation.mechanical.rotational.rotational` | S |
| `P` | `foundation.mechanical.translational.translational` | P |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `lead` | `5` | `mm/rev` | Way of the nut for one turn |
| `diameter` | `20` | `mm` | Mean diameter of the thread |
| `flank_angle` | `0` | `deg` | Half the angle between the flanks; 0 deg for a square thread |
| `friction` | `0.005` |  | Friction coefficient while sliding |
| `static_friction` | `0.007` |  | Friction coefficient at rest |
| `bearing_drag` | `0` | `N*m*s/rad` | Viscous drag of the bearings |
| `slope` | `2 * lead / diameter` |  | Way of the nut relative to that of the thread, lead for one turn over pi \* diameter |
| `lead_angle` | `atan(slope)` |  | Lead angle of the thread |
| `efficiency` | `slope / tan(lead_angle + atan(friction / cos(flank_angle)))` |  | Share of the power that arrives at the nut |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed of the screw |
| `v` | `0` | `m/s` | Speed of the nut |
| `t` | `0` | `N*m` | Torque at the screw |
| `f` | `0` | `N` | Force at the nut |

| Part | Component | Meaning |
| --- | --- | --- |
| `thread` | `driveline.gears.wedge` | at(1, 1) |
| `nut` | `foundation.mechanical.mechanisms.wheel_axle` | at(2, 1) |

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

Equations from [`driveline.gears.lead_screw`](driveline.gears.md#lead_screw):

```scape
connections
    connect(S, thread.R);
    connect(thread.C, *);
    connect(thread.B, nut.A);
    connect(nut.P, P);
end

equations
    assert(lead > {0, 'm/rad'}, 'lead must be greater than 0 mm/rev');
    assert(diameter > {0, 'm'}, 'diameter must be greater than 0 mm');
    assert(flank_angle >= {0, 'deg'} && flank_angle < {60, 'deg'}, 'flank_angle must be 0 deg or greater and less than 60 deg');
    assert(friction >= 0, 'friction must be 0 or greater');
    assert(static_friction >= friction, 'static_friction must be friction or greater');
    assert(bearing_drag >= {0, 'N*m*s/rad'}, 'bearing_drag must be 0 N*m*s/rad or greater');
    w == S.w;
    v == P.v;
    t == thread.load + thread.t;
    f == nut.f;
    heat == thread.heat;
end
```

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

## `harmonic_drive`

Harmonic drive
A gear with a flexible ring, which has a high ratio, no play and a little elasticity. S is its
wave generator and O the flexible ring; the outer ring is fixed.

**Assumptions:** the drive has no inertia; put that of the wave generator at S. Its spring has no
hysteresis. The teeth lose the same share at all loads.

**Equations:** without load, O turns by -angle/ratio + error \* sin(2 \* angle), where angle is that of S. The first term is
the ratio, and the second the error of the teeth, which comes twice for each turn of the wave generator.
The spring between this and O has the torque T = stiffness \* twist + stiffening \* twist^3 + damping \* der(twist). S needs the torque
that passes this power on, that of the losses in the teeth, and no\_load \* tanh(w/slow) + drag \* w.
Torques are positive if they act on the drive.
Energy: stores stiffness \* twist^2/2 + stiffening \* twist^4/4, and makes heat of all losses.
Limits: below about slow the losses of the teeth fade out, so the drive does not lock itself.
driveline.data\_sheets.harmonic\_drive finds stiffness and stiffening from two points of a data sheet.
The default values are typical of a drive with a ring of 50 mm for 40 N\*m.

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
| `ratio` | `100` |  | Turns of S for one turn of O, which turns the other way |
| `stiffness` | `1.6e4` | `N*m/rad` | Stiffness without load |
| `stiffening` | `9e8` | `N*m/rad^3` | Growth of the stiffness with the twist |
| `damping` | `10` | `N*m*s/rad` | Damping of the twist |
| `error` | `0.15` | `mrad` | Amplitude of the error of the angle at O |
| `efficiency` | `0.8` |  | Share of the power that the teeth pass on |
| `no_load` | `0.02` | `N*m` | Torque at S that turns the drive without load |
| `drag` | `2e-5` | `N*m*s/rad` | Its growth with the speed |
| `slow` | `1` | `rad/s` | Speed of S below which the losses fade out |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `angle` | `0` | `rad` | Angle of S |
| `twist` | `0` | `rad` | Twist of the spring, seen at O |
| `w` | `0` | `rad/s` | Speed of S |
| `t_S` | `0` | `N*m` | Torque at the wave generator |
| `t_O` | `0` | `N*m` | Torque at the flexible ring |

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
    moved = -1 / ratio + 2 * error * cos(2 * angle);  % Turns of O for one turn of S at this angle
    passed = -t_O * moved;
    rubbing = driveline.gears.mesh_loss(-passed, w, efficiency, slow) + no_load * tanh(w / slow) + drag * w;
end

intermediates(Access = private, Energy = stored)
    twisted = stiffness * twist^2 / 2 + stiffening * twist^4 / 4;
end

intermediates(Access = private, Energy = lost)
    warmth = rubbing * w + damping * der(twist)^2;
end

equations
    assert(ratio >= 10, 'ratio must be 10 or greater');
    assert(stiffness > {0, 'N*m/rad'}, 'stiffness must be greater than 0 N*m/rad');
    assert(stiffening >= {0, 'N*m/rad^3'}, 'stiffening must be 0 N*m/rad^3 or greater');
    assert(damping >= {0, 'N*m*s/rad'}, 'damping must be 0 N*m*s/rad or greater');
    assert(error >= {0, 'rad'} && 2 * error * ratio < {1, 'rad'}, 'error must be 0 rad or greater and less than 1/(2*ratio), or O would turn back');
    assert(efficiency > 0 && efficiency <= 1, 'efficiency must be greater than 0 and at most 1');
    assert(no_load >= {0, 'N*m'}, 'no_load must be 0 N*m or greater');
    assert(drag >= {0, 'N*m*s/rad'}, 'drag must be 0 N*m*s/rad or greater');
    assert(slow > {0, 'rad/s'}, 'slow must be greater than 0 rad/s');
    w == S.w;
    der(angle) == w;
    der(twist) == moved * w - O.w;
    t_O == -(stiffness * twist + stiffening * twist^3 + damping * der(twist));
    t_S == passed + rubbing;
    heat == warmth;
end
```

## `lead_screw`

Lead screw
A screw S whose nut P moves along it. With more friction than its lead angle, a force on the nut cannot turn
the screw: it locks itself.

**Assumptions:** screw and nut are rigid, without inertia, mass or play. The screw turns in a fixed
bearing, and something keeps the nut from turning. The friction follows the law of Coulomb.

**Equations:** v = lead \* w/(2 pi). The lead angle a has tan(a) = lead/(pi \* diameter), and the angle of friction q has
tan(q) = friction/cos(flank\_angle). To push with the force F, the screw needs
the torque F \* diameter/2 \* tan(a + q), and F \* diameter/2 \* tan(a - q) if the force helps. At rest the
friction holds everything between these two, with static\_friction instead of friction. The bearings
take bearing\_drag \* w. Torque and force are positive if they act on the screw and the nut.
Energy: makes heat of the friction and none while it stands.
Limits: thread.surface is 1 while the screw stands. A heavy load that drives a self-locking screw
which still turns jams it, as in driveline.gears.worm\_gear; put a spring between them then. The friction of a collar is left out.
The default values are typical of a trapezoidal thread with 20 mm and 4 mm lead that has a nut of
bronze.

![Parts and connections of `lead_screw`](diagrams/driveline.gears.lead_screw.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `S` | `foundation.mechanical.rotational.rotational` | S |
| `P` | `foundation.mechanical.translational.translational` | P |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `lead` | `4` | `mm/rev` | Way of the nut for one turn |
| `diameter` | `18` | `mm` | Mean diameter of the thread |
| `flank_angle` | `15` | `deg` | Half the angle between the flanks; 0 deg for a square thread |
| `friction` | `0.12` |  | Friction coefficient while sliding |
| `static_friction` | `0.15` |  | Friction coefficient at rest |
| `bearing_drag` | `0` | `N*m*s/rad` | Viscous drag of the bearings |
| `slope` | `2 * lead / diameter` |  | Way of the nut relative to that of the thread, lead for one turn over pi \* diameter |
| `lead_angle` | `atan(slope)` |  | Lead angle of the thread |
| `efficiency` | `slope / tan(lead_angle + atan(friction / cos(flank_angle)))` |  | Share of the power that arrives at the nut |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed of the screw |
| `v` | `0` | `m/s` | Speed of the nut |
| `t` | `0` | `N*m` | Torque at the screw |
| `f` | `0` | `N` | Force at the nut |

| Part | Component | Meaning |
| --- | --- | --- |
| `thread` | `driveline.gears.wedge` | at(1, 1) |
| `nut` | `foundation.mechanical.mechanisms.wheel_axle` | at(2, 1) |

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
connections
    connect(S, thread.R);
    connect(thread.C, *);
    connect(thread.B, nut.A);
    connect(nut.P, P);
end

equations
    assert(lead > {0, 'm/rad'}, 'lead must be greater than 0 mm/rev');
    assert(diameter > {0, 'm'}, 'diameter must be greater than 0 mm');
    assert(flank_angle >= {0, 'deg'} && flank_angle < {60, 'deg'}, 'flank_angle must be 0 deg or greater and less than 60 deg');
    assert(friction >= 0, 'friction must be 0 or greater');
    assert(static_friction >= friction, 'static_friction must be friction or greater');
    assert(bearing_drag >= {0, 'N*m*s/rad'}, 'bearing_drag must be 0 N*m*s/rad or greater');
    w == S.w;
    v == P.v;
    t == thread.load + thread.t;
    f == nut.f;
    heat == thread.heat;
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
Limits: with the smooth friction, the losses of the teeth fade out below about slow, so a loaded gear
creeps until the torques agree without losses. With friction = foundation.enum.friction\_model.modechart the teeth keep
their losses down to rest, and there hold every torque t\_S between efficiency and 1/efficiency times
the one without losses. That costs an event for each stop, and S needs an inertia. In both cases a load turns
an input without a torque, even if the efficiency is below one half.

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
| `slow` | `0.1` | `rad/s` | Speed of S below which the losses fade out (smooth) |
| `friction` | `foundation.enum.friction_model.smooth` | `foundation.enum.friction_model`: `smooth`, `modechart` | Behaviour of the teeth at rest |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed of S |
| `t_S` | `0` | `N*m` | Torque at the input shaft |
| `t_O` | `0` | `N*m` | Torque at the output shaft |

| Part | Component | Meaning |
| --- | --- | --- |
| `mesh` |  |  |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `broken` |  |  | The teeth are gone, so the shafts turn freely |
| `broken.loose` | `1e-6` | `N*m*s/rad` | What still holds loose ends, for the slip at S |
| `worn` |  |  | The teeth are rough |
| `worn.share` | `0.9` |  | Efficiency that is left, as a share |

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
equations
    assert(ratio < 0 || ratio > 0, 'ratio must not be 0');
    assert(efficiency > 0 && efficiency <= 1, 'efficiency must be greater than 0 and at most 1');
    assert(bearing_drag >= {0, 'N*m*s/rad'}, 'bearing_drag must be 0 N*m*s/rad or greater');
    assert(slow > {0, 'rad/s'}, 'slow must be greater than 0 rad/s');
    w == S.w;
end

if friction == foundation.enum.friction_model.smooth
    branches
        t_S : S.t -> *;
        t_O : O.t -> *;
    end

    intermediates(Access = private)
        teeth = t_S - bearing_drag * w;
        lost = driveline.gears.mesh_loss(teeth, w, efficiency, slow);
    end

    equations
        pairing : w == ratio * O.w;
        t_O == -ratio * (teeth - lost);
        warming : heat == lost * w + bearing_drag * w^2;
    end
else
    components(ExternalAccess = observe)
        mesh = driveline.gears.gripping_teeth(efficiency = efficiency, drag = bearing_drag);
    end

    nodes(Access = private)
        behind = foundation.mechanical.rotational.rotational;  % Between the teeth and the ideal gear
    end

    branches
        teeth : behind.t -> *;
        t_O : O.t -> *;
    end

    variables(Access = private)
        teeth = {0, 'N*m'};  % Torque that the teeth pass on
    end

    connections
        connect(S, mesh.R);
        connect(mesh.C, *);
        connect(mesh.B, behind);
    end

    equations
        t_S == mesh.load + mesh.t;
        t_O == -ratio * teeth;
        pairing : behind.w == ratio * O.w;
        warming : heat == mesh.heat;
    end
end

faults
    fault broken
        % The teeth are gone, so the shafts turn freely
        parameters
            loose = {1e-6, 'N*m*s/rad'};  % What still holds loose ends, for the slip at S
        end
        equations
            assert(loose >= {0, 'N*m*s/rad'}, 'loose must be 0 N*m*s/rad or more');
            pairing : teeth == loose * (w - ratio * O.w);
            % What goes in at one shaft and not out at the other
            warming : heat == t_S * w + t_O * O.w;
        end
    end
    fault worn
        % The teeth are rough
        parameters
            share = 0.9;  % Efficiency that is left, as a share
        end
        changes
            efficiency = efficiency * (1 - (1 - share) * severity);
        end
        equations
            assert(share > 0 && share <= 1, 'share must be greater than 0 and at most 1');
        end
    end
end
```

## `worm_gear`

Worm gear
A worm S that turns a wheel O slowly and strongly. With more friction than its lead angle, the wheel
cannot turn the worm: the gear locks itself.

**Assumptions:** the gears are rigid, without inertia or play, and the case is fixed. The friction between the
teeth follows the law of Coulomb, with one coefficient while sliding and a larger one at rest.

**Equations:** w\_S = ratio \* w\_O with ratio = wheel\_teeth/starts. The angle of friction q has
tan(q) = friction/cos(pressure\_angle). Without the drag of the bearings,
the worm needs t\_S = L/ratio \* tan(lead\_angle + q)/tan(lead\_angle) to turn the wheel against the load torque
L, and L/ratio \* tan(lead\_angle - q)/tan(lead\_angle) if the load helps. At rest the friction
holds everything between these two, with static\_friction instead of friction. The bearings
take bearing\_drag \* w\_S. Torques are positive if they act on the gears.
Energy: makes heat of the friction and none while it stands.
Limits: teeth.surface is 1 while the gear stands. A load that drives a self-locking gear which still turns
jams it: if its inertia at the worm, inertia/ratio^2, times tan(q - lead\_angle)/tan(lead\_angle) is above the inertia of
the worm, no finite torque can stop it, and
the run ends with no-solution. Put a flexible coupling or a rope between them then. The friction
depends neither on speed nor on temperature.
The default values are typical of a small gear of steel and bronze that locks itself.

![Parts and connections of `worm_gear`](diagrams/driveline.gears.worm_gear.svg)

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
| `starts` | `1` |  | Threads of the worm |
| `wheel_teeth` | `40` |  | Teeth of the wheel |
| `lead_angle` | `4.5` | `deg` | Lead angle of the worm |
| `pressure_angle` | `20` | `deg` | Pressure angle of the teeth, normal to them |
| `friction` | `0.09` |  | Friction coefficient while sliding |
| `static_friction` | `0.12` |  | Friction coefficient at rest |
| `bearing_drag` | `0` | `N*m*s/rad` | Viscous drag of the bearings, at S |
| `ratio` | `wheel_teeth / starts` |  | Turns of S for one turn of O |
| `efficiency` | `tan(lead_angle) / tan(lead_angle + atan(friction / cos(pressure_angle)))` |  | Share of the power that arrives at the wheel |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed of S |
| `t_S` | `0` | `N*m` | Torque at the worm |
| `t_O` | `0` | `N*m` | Torque at the wheel |

| Part | Component | Meaning |
| --- | --- | --- |
| `teeth` | `driveline.gears.wedge` | at(1, 1) |
| `pair` | `foundation.mechanical.mechanisms.gear_box` | at(2, 1) |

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
connections
    connect(S, teeth.R);
    connect(teeth.C, *);
    connect(teeth.B, pair.S);
    connect(pair.O, O);
end

equations
    assert(starts >= 1 && floor(starts) == starts, 'starts must be a whole number, 1 or greater');
    assert(wheel_teeth > starts && floor(wheel_teeth) == wheel_teeth, 'wheel_teeth must be a whole number greater than starts');
    assert(lead_angle > {0, 'deg'} && lead_angle < {60, 'deg'}, 'lead_angle must be greater than 0 deg and less than 60 deg');
    assert(pressure_angle >= {0, 'deg'} && pressure_angle < {45, 'deg'}, 'pressure_angle must be 0 deg or greater and less than 45 deg');
    assert(friction >= 0, 'friction must be 0 or greater');
    assert(static_friction >= friction, 'static_friction must be friction or greater');
    assert(bearing_drag >= {0, 'N*m*s/rad'}, 'bearing_drag must be 0 N*m*s/rad or greater');
    w == S.w;
    t_S == teeth.load + teeth.t;
    t_O == pair.t_O;
    heat == teeth.heat;
end
```
