<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# mechanics.ropes

## `capstan`

Capstan
A rope that lies around a drum a few times. Friction lets a small force at its loose end hold or draw a large
one at the other.

**Assumptions:** the rope is thin and flexible and has the same friction everywhere. Its mass on the drum moves as
one.

**Equations:** after L. Euler and J. A. Eytelwein, the larger force is at most the smaller one times
exp(static\_friction \* wrap) while the rope sticks, and it is the smaller one times exp(friction \* wrap) while it
slips. The rope arrives at A and leaves at B, and a drum S that turns forward moves it that way. rope\_mass times
the acceleration of the rope is the force of the drum on it, plus that at B, less that at A.
Energy: stores the kinetic energy of the rope on the drum, and makes heat of the friction while it slips.
Limits: put a mechanics.ropes.rope at A and at B, because this part itself does not know that ropes cannot push;
a pushing force counts as zero for the friction. S needs an inertia or a source of speed. slip is the speed of
the drum relative to the rope.
The default values are typical of a small mooring winch with a rope of natural fibre on steel.

![Parts and connections of `capstan`](diagrams/mechanics.ropes.capstan.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `S` | `foundation.mechanical.rotational.rotational` | S |
| `A` | `foundation.mechanical.translational.translational` | A |
| `B` | `foundation.mechanical.translational.translational` | B |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |
| `slip` | `m/s` | Speed of the drum relative to the rope, slip |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `radius` | `0.1` | `m` | Radius of the drum up to the middle of the rope |
| `wrap` | `540` | `deg` | Angle that the rope touches |
| `friction` | `0.12` |  | Friction coefficient while slipping |
| `static_friction` | `0.15` |  | Friction coefficient at rest |
| `rope_mass` | `0.5` | `kg` | Mass of the rope on the drum |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `v` | `0` | `m/s` | Speed of the rope from A to B |
| `F_A` | `0` | `N` | Pull of the rope at A |
| `F_B` | `0` | `N` | Pull of the rope at B |
| `f_A` | `0` | `N` | Force from A into the part |
| `f_B` | `0` | `N` | Force from B into the part |

| Part | Component | Meaning |
| --- | --- | --- |
| `grip` | `mechanics.ropes.rope_grip` | at(1, 1) |
| `rope` | `foundation.mechanical.rotational.inertia` | at(2, 1) |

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
    f_A : A.f -> *;
    f_B : B.f -> *;
end

branches
    t_rim : rim.t -> *;
end

connections
    connect(S, grip.R);
    connect(grip.C, rope.I);
    connect(rope.J, rim);
end

equations
    assert(radius > {0, 'm'}, 'radius must be greater than 0 m');
    assert(wrap > {0, 'deg'}, 'wrap must be greater than 0 deg');
    assert(friction > 0, 'friction must be greater than 0');
    assert(static_friction >= friction, 'static_friction must be friction or greater');
    assert(rope_mass > {0, 'kg'}, 'rope_mass must be greater than 0 kg');
    v == radius * rim.w;
    A.v == v;
    B.v == v;
    F_A == -f_A;
    F_B == f_B;
    t_rim == radius * (F_A - F_B);
    grip.leaving == max(F_B, {0, 'N'});
    grip.arriving == max(F_A, {0, 'N'});
    slip == radius * grip.w;
    heat == grip.heat;
end
```

## `counterweight`

Counterweight
A weight on a rope that runs over a sheave above and pulls P up, as in lifts and sash windows.

**Assumptions:** the sheave has no inertia or friction, and the rope no weight. The weight moves up and down only.

**Equations:** the rope stretches by x with der(x) = -(v + u), where v is the speed of P upward and u that of the
weight. Its force is stiffness/len \* (x + damping\_time \* der(x)), or zero if this is negative or the rope is
slack, and mass \* der(u) = F - mass \* gravity.
Energy: stores that of the stretched rope and the kinetic and potential energy of the weight, and makes heat of
the damping of the rope.
Limits: the rope becomes slack if P goes up with more than gravity, and catches the falling weight again later.
At the start the rope carries the weight at rest. The end of the way is not included.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `P` | `foundation.mechanical.translational.translational` | P |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `mass` | `50` | `kg` | Mass of the weight |
| `stiffness` | `1.4e6` | `N` | Force for each part of stretch of the rope |
| `len` | `5` | `m` | Length of the rope |
| `damping_time` | `3` | `ms` | Damping of the rope relative to its stiffness |
| `gravity` | `9.81` | `m/s^2` | Acceleration of gravity |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `mass * gravity * len / stiffness` | `m` | Stretch of the rope; negative if it is slack |
| `height` | `0` | `m` | Height of the weight above its start |
| `u` | `0` | `m/s` | Speed of the weight upward |
| `v` | `0` | `m/s` | Speed of P upward |
| `F` | `0` | `N` | Force of the rope |
| `f` | `0` | `N` | Force from P into the rope |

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
    f : P.f -> *;
end

intermediates(Access = private)
    rate = stiffness / len;
    tight = rate * max(x, {0, 'm'});
end

intermediates(Access = private, Energy = stored)
    kept = rate * max(x, {0, 'm'})^2 / 2 + mass * u^2 / 2 + mass * gravity * height;
end

intermediates(Access = private, Energy = lost)
    warmth = (F - tight) * -(v + u);
end

equations
    assert(mass > {0, 'kg'}, 'mass must be greater than 0 kg');
    assert(stiffness > {0, 'N'}, 'stiffness must be greater than 0 N');
    assert(len > {0, 'm'}, 'len must be greater than 0 m');
    assert(damping_time >= {0, 's'}, 'damping_time must be 0 s or greater');
    assert(gravity >= {0, 'm/s^2'}, 'gravity must be 0 m/s^2 or greater');
    v == P.v;
    der(x) == -(v + u);
    der(height) == u;
    F == mechanics.ropes.tension(x, rate, damping_time, -(v + u), 1e-5 * len);
    mass * der(u) == F - mass * gravity;
    f == -F;
    heat == warmth;
end
```

## `pulley_block`

Pulley block
A rope that runs several times between a fixed and a moving block, so that a small force lifts a heavy load
slowly.

**Assumptions:** the falls of the rope are parallel, the rope and its sheaves have no mass or weight, and the upper
block is fixed. Each sheave passes on the share efficiency of the force of the rope.

**Equations:** the load moves by 1/falls of the way of the rope P. Its force is that of all falls: F \* (e^leads +
e^(leads + 1) + ... + e^(leads + falls - 1)) with F at P and e = efficiency while it is lifted, and with
1/efficiency instead while it comes down. The rope stretches by x, and F is stiffness/len \* (x + damping\_time \*
der(x)), or zero if this is negative or the rope is slack. The speed of P is positive if the rope is drawn out,
and that of L if the load goes up.
Energy: stores stiffness \* x^2/(2 len) and makes heat of the losses.
Limits: the rope never pushes: if something else lifts the load, it becomes slack. Below about slow at the rope
the losses fade out, so a load at rest needs the same force as without them. leads counts the sheaves that the
rope passes between P and the first fall.
The default values are typical of a hand hoist with a rope of 10 mm.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `P` | `foundation.mechanical.translational.translational` | P |
| `L` | `foundation.mechanical.translational.translational` | L |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `falls` | `4` |  | Falls of the rope that carry the load |
| `leads` | `1` |  | Sheaves between P and the first fall |
| `efficiency` | `0.96` |  | Share of the force that one sheave passes on |
| `stiffness` | `2e5` | `N` | Force for each part of stretch of the rope |
| `len` | `20` | `m` | Length of the rope |
| `damping_time` | `5` | `ms` | Damping of the rope relative to its stiffness |
| `slow` | `1` | `mm/s` | Speed of the rope below which the losses fade out |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `0` | `m` | Stretch of the rope; negative if it is slack |
| `v_P` | `0` | `m/s` | Speed at which the rope is drawn out |
| `v_L` | `0` | `m/s` | Speed of the load upward |
| `F` | `0` | `N` | Force of the rope at P |
| `f_P` | `0` | `N` | Force from P into the rope |
| `f_L` | `0` | `N` | Force from L into the lower block |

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
    f_P : P.f -> *;
    f_L : L.f -> *;
end

intermediates(Access = private)
    rate = stiffness / len;
    tight = rate * max(x, {0, 'm'});
    turning = tanh(falls * v_L / slow);
    shares = efficiency.^(turning * ((0:falls - 1) + leads));
end

intermediates(ExternalAccess = observe)
    gain = sum(shares);  % Force on the load relative to that at P
end

intermediates(Access = private, Energy = stored)
    kept = rate * max(x, {0, 'm'})^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = (F - tight) * (v_P - falls * v_L) + F * v_L * (falls - gain);
end

equations
    assert(falls >= 1 && mod(falls, 1) == 0, 'falls must be a whole number from 1');
    assert(leads >= 0 && mod(leads, 1) == 0, 'leads must be a whole number from 0');
    assert(efficiency > 0 && efficiency <= 1, 'efficiency must be greater than 0 and at most 1');
    assert(stiffness > {0, 'N'}, 'stiffness must be greater than 0 N');
    assert(len > {0, 'm'}, 'len must be greater than 0 m');
    assert(damping_time >= {0, 's'}, 'damping_time must be 0 s or greater');
    assert(slow > {0, 'm/s'}, 'slow must be greater than 0 mm/s');
    v_P == P.v;
    v_L == L.v;
    der(x) == v_P - falls * v_L;
    F == mechanics.ropes.tension(x, rate, damping_time, v_P - falls * v_L, 1e-5 * len);
    f_P == F;
    f_L == -gain * F;
    heat == warmth;
end
```

## `rope`

Rope
A rope between R and C that stretches a little and hangs loose instead of pushing.

**Assumptions:** the rope has no weight, and its stretch is small. Its force is the same along it.

**Equations:** the rope is stretched by x if R is ahead of C. The force is stiffness/len \* (x + damping\_time \*
der(x)), or zero if this is negative or the rope is slack.
Energy: stores stiffness \* x^2/(2 len) while it is stretched, and makes heat of its damping.
Limits: x at the start says how tight it is; a negative one is slack.
The default values are those of a steel rope of 6 mm.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `R` | `foundation.mechanical.translational.translational` | R |
| `C` | `foundation.mechanical.translational.translational` | C |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `stiffness` | `1.4e6` | `N` | Force for each part of stretch: modulus of the rope times its metal section |
| `len` | `5` | `m` | Length without load |
| `damping_time` | `3` | `ms` | Damping of the rope relative to its stiffness |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `0` | `m` | Stretch; negative if the rope is slack |
| `v` | `0` | `m/s` | Speed of R relative to C |
| `f` | `0` | `N` | Force from R to C, which pulls both together |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `torn` |  |  | The rope is torn. What it held counts as lost. |
| `torn.drag` | `1e-6` | `N*s/m` | What still holds loose ends |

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
    f : R.f -> C.f;
end

intermediates(Access = private)
    rate = stiffness / len;
    tight = rate * max(x, {0, 'm'});
end

intermediates(Access = private, Energy = stored)
    kept = rate * max(x, {0, 'm'})^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = (f - tight) * v;
end

equations
    assert(stiffness > {0, 'N'}, 'stiffness must be greater than 0 N');
    assert(len > {0, 'm'}, 'len must be greater than 0 m');
    assert(damping_time >= {0, 's'}, 'damping_time must be 0 s or greater');
    v == R.v - C.v;
    der(x) == v;
    pull : f == mechanics.ropes.tension(x, rate, damping_time, v, 1e-5 * len);
    heat == warmth;
end

faults
    fault torn
        % The rope is torn. What it held counts as lost.
        parameters
            drag = {1e-6, 'N*s/m'};  % What still holds loose ends
        end
        changes
            kept = {0, 'J'};
            warmth = drag * v^2;
        end
        equations
            assert(drag >= {0, 'N*s/m'}, 'drag must be 0 N*s/m or more');
            pull : f == drag * v;
        end
    end
end
```

## `tension`

Force of a rope that is stretched by x
rate \* (x + damping\_time \* speed), where speed is the rate at which x grows, or zero if this is negative. A slack
rope has no damping either: it begins with the stretch and is complete at soft.

```scape
force = tension(x, rate, damping_time, speed, soft)
```
