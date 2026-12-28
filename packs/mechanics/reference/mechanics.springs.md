<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# mechanics.springs

## `coil_spring`

Coil spring
A round wire that is wound into a spring, with its rate and stress from its size. It becomes solid when the
turns touch.

**Assumptions:** the wire is round and elastic, the turns are alike, and the spring has no mass and does not buckle.

**Equations:** rate = shear\_modulus \* wire^4/(8 \* diameter^3 \* turns), and force = rate \* x. With c = diameter/wire,
the largest shear stress is (c + 0.5)/(c - 0.75) \* 8 \* diameter \* force/(pi \* wire^3), where the first factor is
that of Bergstraesser for the curved wire. The way until the turns touch is len - (turns + end\_turns) \* wire.
Then block\_stiffness and block\_damping act too.
Energy: stores rate \* x^2/2. Friction and the damping of the block make heat.
Limits: with loose = true the spring only pushes, and its end stays behind if the seat moves away. x at the
start is the way by which it is pressed when it is put in; a negative one is a gap. There is a warning if the
stress is above strength. Long springs buckle: guide them if len is more than about 2.6 times the diameter.
The default values are those of a steel spring with a rate of 6.5 N/mm.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `R` | `foundation.mechanical.translational.translational` | R |
| `C` | `foundation.mechanical.translational.translational` | C |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |
| `stress` | `MPa` | Largest shear stress in the wire, stress |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `friction` | `0` |  | Friction inside the spring, as a share of its force |
| `slow` | `1` | `mm/s` | Speed below which this friction fades out |
| `block_stiffness` | `1e7` | `N/m` | Stiffness once it is solid |
| `block_damping` | `1000` | `N*s/m` | Damping once it is solid |
| `wire` | `3` | `mm` | Diameter of the wire |
| `diameter` | `25` | `mm` | Mean diameter of the turns, from wire centre to wire centre |
| `turns` | `8` |  | Turns that bend |
| `end_turns` | `2` |  | Turns at the ends that lie flat |
| `len` | `80` | `mm` | Length without load |
| `shear_modulus` | `80` | `GPa` | Shear modulus of the wire |
| `strength` | `900` | `MPa` | Shear stress that the wire bears |
| `loose` | `true` | `true or false` | Do its ends only lie against their seats? |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `0` | `m` | Way of R toward C since the spring was free |
| `v` | `0` | `m/s` | Speed of R relative to C |
| `f` | `0` | `N` | Force from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `broken` |  |  | It passes on almost nothing any more. What it held counts as lost. |
| `broken.drag` | `1e-6` | `N*s/m` | What still holds loose ends |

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

Equations from `mechanics.springs.elastic`:

```scape
branches
    f : R.f -> C.f;
end

intermediates(ExternalAccess = observe)
    force = {0, 'N'};  % Force of the spring without friction
    held = {0, 'J'};   % Energy in the spring
    room = {1, 'm'};   % Way until it is solid
    share = friction;  % Share of the force that friction adds or takes away
end

intermediates(Access = private)
    soft = {0.01, 'mm'};
    rub = share * abs(force) * tanh(v / slow);
end

intermediates(Access = private, Energy = stored)
    kept = held + mechanics.contact_energy(x - room, block_stiffness, soft);
end

intermediates(Access = private, Energy = lost)
    warmth = rub * v + mechanics.contact_loss(x - room, v, block_stiffness, block_damping, soft);
end

equations
    assert(friction >= 0 && friction < 1, 'friction must be 0 or greater and less than 1');
    assert(slow > {0, 'm/s'}, 'slow must be greater than 0 mm/s');
    assert(block_stiffness > {0, 'N/m'}, 'block_stiffness must be greater than 0 N/m');
    assert(block_damping >= {0, 'N*s/m'}, 'block_damping must be 0 N*s/m or greater');
    v == R.v - C.v;
    der(x) == v;
    pull : f == force + rub + mechanics.contact_push(x - room, v, block_stiffness, block_damping, soft);
    heat == warmth;
end

faults
    fault broken
        % It passes on almost nothing any more. What it held counts as lost.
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

Equations:

```scape
equations
    assert(wire > {0, 'm'}, 'wire must be greater than 0 mm');
    assert(diameter > 2 * wire, 'diameter must be more than twice wire');
    assert(turns > 0, 'turns must be greater than 0');
    assert(end_turns >= 0, 'end_turns must be 0 or greater');
    assert(len > (turns + end_turns) * wire, 'len must be longer than that of all turns side by side');
    assert(shear_modulus > {0, 'Pa'}, 'shear_modulus must be greater than 0 GPa');
    assert(strength > {0, 'Pa'}, 'strength must be greater than 0 MPa');
    stress == stress_rate * abs(force);
    assert(stress <= strength, 'the stress in the wire is above strength', Action = simscape.enum.assert.action.warn);
end
```

## `constant_force_spring`

Constant-force spring
A strip that is wound up by itself. Whoever draws it out feels almost the same force on the whole way.

**Assumptions:** the strip has the same radius everywhere when it is free, and becomes straight where it leaves the
coil.

**Equations:** straightening a strip with the bending stiffness modulus \* width \* thickness^3/(12 \* (1 - poisson^2))
takes the energy stiffness/(2 \* radius^2) for each metre, which is the force. It grows along a straight line on
the way run\_in.
Energy: stores the energy of the straight part. Friction makes heat.
Limits: C is the coil and R the end of the strip, which goes ahead of C when it is drawn out. After len the
strip is at its end, and block\_stiffness acts too. The end does not push.
The default values are those of a steel strip for 10 N.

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
| `friction` | `0` |  | Friction inside the spring, as a share of its force |
| `slow` | `1` | `mm/s` | Speed below which this friction fades out |
| `block_stiffness` | `1e7` | `N/m` | Stiffness once it is solid |
| `block_damping` | `1000` | `N*s/m` | Damping once it is solid |
| `width` | `15` | `mm` | Width of the strip |
| `thickness` | `0.2` | `mm` | Thickness of the strip |
| `radius` | `10.5` | `mm` | Radius of the coil without load |
| `run_in` | `80` | `mm` | Way on which the force grows |
| `len` | `600` | `mm` | Longest way |
| `modulus` | `206` | `GPa` | Young's modulus |
| `poisson` | `0.3` |  | Poisson's ratio |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `0` | `m` | Way of R toward C since the spring was free |
| `v` | `0` | `m/s` | Speed of R relative to C |
| `f` | `0` | `N` | Force from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `broken` |  |  | It passes on almost nothing any more. What it held counts as lost. |
| `broken.drag` | `1e-6` | `N*s/m` | What still holds loose ends |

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

Equations from `mechanics.springs.elastic`:

```scape
branches
    f : R.f -> C.f;
end

intermediates(ExternalAccess = observe)
    force = {0, 'N'};  % Force of the spring without friction
    held = {0, 'J'};   % Energy in the spring
    room = {1, 'm'};   % Way until it is solid
    share = friction;  % Share of the force that friction adds or takes away
end

intermediates(Access = private)
    soft = {0.01, 'mm'};
    rub = share * abs(force) * tanh(v / slow);
end

intermediates(Access = private, Energy = stored)
    kept = held + mechanics.contact_energy(x - room, block_stiffness, soft);
end

intermediates(Access = private, Energy = lost)
    warmth = rub * v + mechanics.contact_loss(x - room, v, block_stiffness, block_damping, soft);
end

equations
    assert(friction >= 0 && friction < 1, 'friction must be 0 or greater and less than 1');
    assert(slow > {0, 'm/s'}, 'slow must be greater than 0 mm/s');
    assert(block_stiffness > {0, 'N/m'}, 'block_stiffness must be greater than 0 N/m');
    assert(block_damping >= {0, 'N*s/m'}, 'block_damping must be 0 N*s/m or greater');
    v == R.v - C.v;
    der(x) == v;
    pull : f == force + rub + mechanics.contact_push(x - room, v, block_stiffness, block_damping, soft);
    heat == warmth;
end

faults
    fault broken
        % It passes on almost nothing any more. What it held counts as lost.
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

Equations:

```scape
equations
    assert(width > {0, 'm'}, 'width must be greater than 0 mm');
    assert(thickness > {0, 'm'}, 'thickness must be greater than 0 mm');
    assert(radius > thickness, 'radius must be greater than thickness');
    assert(run_in > {0, 'm'}, 'run_in must be greater than 0 mm');
    assert(len > run_in, 'len must be longer than run_in');
    assert(modulus > {0, 'Pa'}, 'modulus must be greater than 0 GPa');
    assert(poisson >= 0 && poisson < 0.5, 'poisson must be 0 or greater and less than 0.5');
end
```

## `curve_spring`

Spring with a measured curve
A spring whose force is given at some points, for example one that becomes stiffer.

**Assumptions:** the spring has no mass, and its force depends on its way only, apart from friction.

**Equations:** the force lies on straight lines between the points forces over ways, and goes on along the first and
the last of them outside. After travel, block\_stiffness and block\_damping act too.
Energy: stores the area under the curve. Friction makes heat.
Limits: a force of zero over a part of the curve is a gap. x is zero where the curve has its zero, and x at the
start is the way by which it is pressed.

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
| `friction` | `0` |  | Friction inside the spring, as a share of its force |
| `slow` | `1` | `mm/s` | Speed below which this friction fades out |
| `block_stiffness` | `1e7` | `N/m` | Stiffness once it is solid |
| `block_damping` | `1000` | `N*s/m` | Damping once it is solid |
| `ways` | `[0, 10, 20, 30]` | `1 by 4 array mm` | Ways of the points, which rise |
| `forces` | `[0, 100, 250, 500]` | `1 by 4 array N` | Forces at these points |
| `travel` | `40` | `mm` | Way until it is solid |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `0` | `m` | Way of R toward C since the spring was free |
| `v` | `0` | `m/s` | Speed of R relative to C |
| `f` | `0` | `N` | Force from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `broken` |  |  | It passes on almost nothing any more. What it held counts as lost. |
| `broken.drag` | `1e-6` | `N*s/m` | What still holds loose ends |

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

Equations from `mechanics.springs.elastic`:

```scape
branches
    f : R.f -> C.f;
end

intermediates(ExternalAccess = observe)
    force = {0, 'N'};  % Force of the spring without friction
    held = {0, 'J'};   % Energy in the spring
    room = {1, 'm'};   % Way until it is solid
    share = friction;  % Share of the force that friction adds or takes away
end

intermediates(Access = private)
    soft = {0.01, 'mm'};
    rub = share * abs(force) * tanh(v / slow);
end

intermediates(Access = private, Energy = stored)
    kept = held + mechanics.contact_energy(x - room, block_stiffness, soft);
end

intermediates(Access = private, Energy = lost)
    warmth = rub * v + mechanics.contact_loss(x - room, v, block_stiffness, block_damping, soft);
end

equations
    assert(friction >= 0 && friction < 1, 'friction must be 0 or greater and less than 1');
    assert(slow > {0, 'm/s'}, 'slow must be greater than 0 mm/s');
    assert(block_stiffness > {0, 'N/m'}, 'block_stiffness must be greater than 0 N/m');
    assert(block_damping >= {0, 'N*s/m'}, 'block_damping must be 0 N*s/m or greater');
    v == R.v - C.v;
    der(x) == v;
    pull : f == force + rub + mechanics.contact_push(x - room, v, block_stiffness, block_damping, soft);
    heat == warmth;
end

faults
    fault broken
        % It passes on almost nothing any more. What it held counts as lost.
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

Equations:

```scape
intermediates(Access = private)
    part = min(max(x, lower), upper) - start;
end

equations
    assert(numel(ways) >= 2 && numel(ways) == numel(forces), 'ways and forces must have the same number of points, at least two');
    assert(travel > max(ways(:)) || travel == max(ways(:)), 'travel must not be less than the last of ways');
end
```

## `disc_spring`

Disc springs
A stack of slightly conical discs, which carry a large load on a short way.

**Assumptions:** the discs keep a cross-section that only turns, as J. O. Almen and A. Laszlo assumed, are pressed
at their edges and have no mass.

**Equations:** with u = x/(series \* thickness), rise = cone/thickness and q = outer/inner, one disc has the force 4
\* modulus/(1 - poisson^2) \* thickness^4/(K \* outer^2) \* u \* ((rise - u) \* (rise - u/2) + 1), where K = ((q -
1)/q)^2/((q + 1)/(q - 1) - 2/log(q))/pi. Discs in parallel add their forces, those in series their ways. When
all of them are flat, after series \* cone, block\_stiffness and block\_damping act too.
Energy: stores the integral of the force. The friction between parallel discs makes heat.
Limits: friction is the share of the force for each pair of discs that lie in each other. The discs only push.
If cone is more than 1.41 times the thickness, the force falls again before the disc is flat, and it can snap
through. Near flat, real discs become stiffer because they roll on each other; the equation holds up to about
three quarters of the way.
The default values are those of a steel disc for about 5 kN.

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
| `friction` | `0` |  | Friction inside the spring, as a share of its force |
| `slow` | `1` | `mm/s` | Speed below which this friction fades out |
| `block_stiffness` | `1e7` | `N/m` | Stiffness once it is solid |
| `block_damping` | `1000` | `N*s/m` | Damping once it is solid |
| `outer` | `50` | `mm` | Outer diameter |
| `inner` | `25.4` | `mm` | Inner diameter |
| `thickness` | `2` | `mm` | Thickness of one disc |
| `cone` | `1.4` | `mm` | Height of the cone of one disc without load |
| `parallel` | `1` |  | Discs that lie in each other |
| `series` | `1` |  | Groups of them, one against the other |
| `modulus` | `206` | `GPa` | Young's modulus |
| `poisson` | `0.3` |  | Poisson's ratio |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `0` | `m` | Way of R toward C since the spring was free |
| `v` | `0` | `m/s` | Speed of R relative to C |
| `f` | `0` | `N` | Force from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `broken` |  |  | It passes on almost nothing any more. What it held counts as lost. |
| `broken.drag` | `1e-6` | `N*s/m` | What still holds loose ends |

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

Equations from `mechanics.springs.elastic`:

```scape
branches
    f : R.f -> C.f;
end

intermediates(ExternalAccess = observe)
    force = {0, 'N'};  % Force of the spring without friction
    held = {0, 'J'};   % Energy in the spring
    room = {1, 'm'};   % Way until it is solid
    share = friction;  % Share of the force that friction adds or takes away
end

intermediates(Access = private)
    soft = {0.01, 'mm'};
    rub = share * abs(force) * tanh(v / slow);
end

intermediates(Access = private, Energy = stored)
    kept = held + mechanics.contact_energy(x - room, block_stiffness, soft);
end

intermediates(Access = private, Energy = lost)
    warmth = rub * v + mechanics.contact_loss(x - room, v, block_stiffness, block_damping, soft);
end

equations
    assert(friction >= 0 && friction < 1, 'friction must be 0 or greater and less than 1');
    assert(slow > {0, 'm/s'}, 'slow must be greater than 0 mm/s');
    assert(block_stiffness > {0, 'N/m'}, 'block_stiffness must be greater than 0 N/m');
    assert(block_damping >= {0, 'N*s/m'}, 'block_damping must be 0 N*s/m or greater');
    v == R.v - C.v;
    der(x) == v;
    pull : f == force + rub + mechanics.contact_push(x - room, v, block_stiffness, block_damping, soft);
    heat == warmth;
end

faults
    fault broken
        % It passes on almost nothing any more. What it held counts as lost.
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

Equations:

```scape
intermediates(Access = private)
    u = x / (series * thickness);
end

equations
    assert(inner > {0, 'm'} && outer > inner, 'inner must be greater than 0 mm, and outer must be greater');
    assert(thickness > {0, 'm'}, 'thickness must be greater than 0 mm');
    assert(cone > {0, 'm'}, 'cone must be greater than 0 mm');
    assert(parallel >= 1 && mod(parallel, 1) == 0, 'parallel must be a whole number from 1');
    assert(series >= 1 && mod(series, 1) == 0, 'series must be a whole number from 1');
    assert(modulus > {0, 'Pa'}, 'modulus must be greater than 0 GPa');
    assert(poisson >= 0 && poisson < 0.5, 'poisson must be 0 or greater and less than 0.5');
    assert(friction * (parallel - 1) < 1, 'friction must be less than 1/(parallel - 1)');
end
```

## `gas_spring`

Gas spring
A cylinder with nitrogen under pressure that pushes its rod out, as under the lid of a car or a desk.

**Assumptions:** the gas is ideal and has the same pressure on both sides of the piston, so that its force acts on
the area of the rod. It follows one polytropic curve and gives the heat of it to no port.

**Equations:** the force is (force + p A) \* T/293.15 K \* (1 - x/gas\_len)^(-exponent) - p A, with x as the way of the
rod into the cylinder, A as the area of the rod and p = 101325 Pa for the air around. Friction acts besides, and
damping\_in or damping\_out times the speed. At x = 0 the outer stop holds the rod, so a load below force does not
move it.
Energy: stores the work of the gas since x = 0. Friction, damping and the impacts at the stops make heat.
Limits: exponent is 1 for slow motion, in which the gas keeps its temperature, and at most 1.4 for fast motion.
Rigid stops need a mass on one side; see mechanics.springs.preloaded\_spring. Friction fades out below slow, so a
load that friction alone holds creeps. gas\_len and the forces of a data sheet belong together: see
mechanics.data\_sheets.gas\_spring.
The default values are typical of a gas spring for 400 N with 200 mm of way.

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
| `travel` | `200` | `mm` | Way between both stops |
| `stops` | `simscape.enum.hardstop.modechart` | `simscape.enum.hardstop`: `smooth`, `modechart` | Rigid stops (modechart) or elastic ones (smooth) |
| `stop_stiffness` | `1e7` | `N/m` | Stiffness of the stops (smooth) |
| `stop_damping` | `5000` | `N*s/m` | Damping of the stops (smooth) |
| `force` | `400` | `N` | Force without friction at 20 degC when it is drawn out |
| `gas_len` | `700` | `mm` | Way at which the gas would have no room left |
| `rod` | `8` | `mm` | Diameter of the rod |
| `exponent` | `1.1` |  | Exponent of the polytropic curve |
| `temperature` | `20` | `degC` | Temperature of the gas when it is drawn out |
| `friction` | `15` | `N` | Friction of the seals |
| `slow` | `1` | `mm/s` | Speed below which friction and damping change over |
| `damping_in` | `50` | `N*s/m` | Damping while the rod goes in |
| `damping_out` | `800` | `N*s/m` | Damping while the rod comes out |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `0` | `m` | Way of R toward C; zero at the outer stop |
| `v` | `0` | `m/s` | Speed of R relative to C |
| `f` | `0` | `N` | Force from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `leaking` |  |  | Gas has escaped, so it pushes less. The energy that is missing counts as lost. |
| `leaking.share` | `0.5` |  | Force that is left, as a share |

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

Equations from `mechanics.springs.captive`:

```scape
branches
    f : R.f -> C.f;
end

intermediates(ExternalAccess = observe)
    push = {0, 'N'};  % Force of the spring
    held = {0, 'J'};  % Energy in the spring
    rub = {0, 'N'};   % Friction and damping
    grip = {0, 'N'};  % Friction at rest
end

equations
    assert(travel > {0, 'm'}, 'travel must be greater than 0 mm');
    v == R.v - C.v;
    der(x) == v;
    heat == warmth;
end

if stops == simscape.enum.hardstop.smooth
    parameters(Access = private)
        soft = {0.01, 'mm'};
    end

    intermediates(Access = private, Energy = stored)
        kept = held + mechanics.contact_energy(x - travel, stop_stiffness, soft) + mechanics.contact_energy(-x, stop_stiffness, soft);
    end

    intermediates(Access = private, Energy = lost)
        warmth = rub * v + mechanics.contact_loss(x - travel, v, stop_stiffness, stop_damping, soft) + mechanics.contact_loss(-x, -v, stop_stiffness, stop_damping, soft);
    end

    equations
        assert(stop_stiffness > {0, 'N/m'}, 'stop_stiffness must be greater than 0 N/m');
        assert(stop_damping >= {0, 'N*s/m'}, 'stop_damping must be 0 N*s/m or greater');
        f == push + rub + mechanics.contact_push(x - travel, v, stop_stiffness, stop_damping, soft) ...
            - mechanics.contact_push(-x, -v, stop_stiffness, stop_damping, soft);
    end
else
    intermediates(Access = private, Energy = stored)
        kept = held;
    end

    intermediates(Access = private, Energy = lost)
        warmth = rub * v;
    end

    equations(Initial = true)
        assert(x >= {-1, 'nm'} && x <= travel + {1, 'nm'}, 'the run must start with x between 0 mm and travel');
    end

    modecharts(ExternalAccess = observe)
        stop = modechart
            modes
                mode START  % Only for finding out how the run begins
                    equations
                        f == push + rub;
                    end
                end
                mode FREE
                    equations
                        f == push + rub;
                    end
                end
                mode OUT  % At the outer stop
                    equations
                        v == {0, 'm/s'};
                    end
                end
                mode IN  % At the inner stop
                    equations
                        v == {0, 'm/s'};
                    end
                end
            end
            transitions
                START -> OUT : x <= {1, 'nm'} && v <= {1e-9, 'm/s'};
                START -> IN : x >= travel - {1, 'nm'} && v >= {-1e-9, 'm/s'};
                START -> FREE : x > {-1, 'm'};
                % Speeds below 1e-9 m/s are only rounding errors.
                FREE -> OUT : x <= {0, 'm'} && v < {-1e-9, 'm/s'};
                FREE -> IN : x >= travel && v > {1e-9, 'm/s'};
                OUT -> FREE : f > push + grip;
                IN -> FREE : f < push - grip;
            end
        end
    end
end
```

Equations:

```scape
intermediates(Access = private)
    squeeze = 1 - x / gas_len;
    way_in = tanh(v / slow);  % 1 while the rod goes in, -1 while it comes out
end

equations
    assert(force > {0, 'N'}, 'force must be greater than 0 N');
    assert(gas_len > travel, 'gas_len must be longer than travel');
    assert(rod > {0, 'm'}, 'rod must be greater than 0 mm');
    assert(exponent >= 1 && exponent <= 1.67, 'exponent must be between 1 and 1.67');
    assert(temperature > {200, 'K'}, 'temperature must be greater than 200 K');
    assert(friction >= {0, 'N'}, 'friction must be 0 N or greater');
    assert(slow > {0, 'm/s'}, 'slow must be greater than 0 mm/s');
    assert(damping_in >= {0, 'N*s/m'}, 'damping_in must be 0 N*s/m or greater');
    assert(damping_out >= {0, 'N*s/m'}, 'damping_out must be 0 N*s/m or greater');
end

faults
    fault leaking
        % Gas has escaped, so it pushes less. The energy that is missing counts as lost.
        parameters
            share = 0.5;  % Force that is left, as a share
        end
        changes
            force = force * (1 - (1 - share) * severity);
        end
        equations
            assert(share > 0 && share <= 1, 'share must be greater than 0 and at most 1');
        end
    end
end
```

## `leaf_spring`

Leaf spring
A pack of flat leaves that rests at both ends and carries the load in its middle.

**Assumptions:** the leaves have one thickness, lie on each other everywhere and bend only a little. The shorter
ones end so that their stress is the same along them.

**Equations:** with l = len/2, rate = modulus \* width \* thickness^3 \* (2 \* short + 3 \* full)/(6 \* l^3), which adds
the rates of the leaves with full length and of the shorter ones. The stress in a leaf with full length is 9 \*
force \* l/(width \* thickness^2 \* (2 \* short + 3 \* full)), and that in the shorter ones two thirds of it.
Energy: stores rate \* x^2/2. The friction between the leaves makes heat.
Limits: friction is a share of the force, so the pack bears more while it is loaded than while it is relieved.
Way and force can have both signs. After travel there is a stop. There is a warning if the stress is above
strength.
The default values are typical of a small trailer.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `R` | `foundation.mechanical.translational.translational` | R |
| `C` | `foundation.mechanical.translational.translational` | C |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |
| `stress` | `MPa` | Largest bending stress, stress |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `friction` | `0.05` |  | Friction inside the spring, as a share of its force |
| `slow` | `1` | `mm/s` | Speed below which this friction fades out |
| `block_stiffness` | `1e7` | `N/m` | Stiffness once it is solid |
| `block_damping` | `1000` | `N*s/m` | Damping once it is solid |
| `len` | `1` | `m` | Distance between both ends |
| `width` | `50` | `mm` | Width of the leaves |
| `thickness` | `6` | `mm` | Thickness of one leaf |
| `full` | `2` |  | Leaves with full length |
| `short` | `4` |  | Shorter leaves |
| `modulus` | `206` | `GPa` | Young's modulus |
| `strength` | `900` | `MPa` | Bending stress that the leaves bear |
| `travel` | `120` | `mm` | Way until a stop |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `0` | `m` | Way of R toward C since the spring was free |
| `v` | `0` | `m/s` | Speed of R relative to C |
| `f` | `0` | `N` | Force from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `broken` |  |  | It passes on almost nothing any more. What it held counts as lost. |
| `broken.drag` | `1e-6` | `N*s/m` | What still holds loose ends |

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

Equations from `mechanics.springs.elastic`:

```scape
branches
    f : R.f -> C.f;
end

intermediates(ExternalAccess = observe)
    force = {0, 'N'};  % Force of the spring without friction
    held = {0, 'J'};   % Energy in the spring
    room = {1, 'm'};   % Way until it is solid
    share = friction;  % Share of the force that friction adds or takes away
end

intermediates(Access = private)
    soft = {0.01, 'mm'};
    rub = share * abs(force) * tanh(v / slow);
end

intermediates(Access = private, Energy = stored)
    kept = held + mechanics.contact_energy(x - room, block_stiffness, soft);
end

intermediates(Access = private, Energy = lost)
    warmth = rub * v + mechanics.contact_loss(x - room, v, block_stiffness, block_damping, soft);
end

equations
    assert(friction >= 0 && friction < 1, 'friction must be 0 or greater and less than 1');
    assert(slow > {0, 'm/s'}, 'slow must be greater than 0 mm/s');
    assert(block_stiffness > {0, 'N/m'}, 'block_stiffness must be greater than 0 N/m');
    assert(block_damping >= {0, 'N*s/m'}, 'block_damping must be 0 N*s/m or greater');
    v == R.v - C.v;
    der(x) == v;
    pull : f == force + rub + mechanics.contact_push(x - room, v, block_stiffness, block_damping, soft);
    heat == warmth;
end

faults
    fault broken
        % It passes on almost nothing any more. What it held counts as lost.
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

Equations:

```scape
equations
    assert(len > {0, 'm'}, 'len must be greater than 0 m');
    assert(width > {0, 'm'}, 'width must be greater than 0 mm');
    assert(thickness > {0, 'm'}, 'thickness must be greater than 0 mm');
    assert(full >= 0 && short >= 0 && full + short >= 1, 'full and short must be 0 or greater, and there must be a leaf');
    assert(modulus > {0, 'Pa'}, 'modulus must be greater than 0 GPa');
    assert(strength > {0, 'Pa'}, 'strength must be greater than 0 MPa');
    assert(travel > {0, 'm'}, 'travel must be greater than 0 mm');
    stress == stress_rate * abs(force);
    assert(stress <= strength, 'the stress in the leaves is above strength', Action = simscape.enum.assert.action.warn);
end
```

## `preloaded_spring`

Preloaded spring
A spring that is shut in between two stops under tension. It does not move until the load is larger than its
preload.

**Assumptions:** the spring has no mass. What hits a rigid stop stays there and does not bounce.

**Equations:** force = preload + rate \* x + damping \* v between the stops. At x = 0 the outer stop takes the
preload, so the part is rigid for every force below it, also for one that pulls. At x = travel the inner stop
takes what is above preload + rate \* travel.
Energy: stores preload \* x + rate \* x^2/2 beyond that of the preload. The damping and the impacts at the stops
make heat.
Limits: with rigid stops, one side needs a mass. If both sides can move, the solver needs its setting
conserve\_impulses to keep their common momentum, as with foundation.mechanical.translational.hard\_stop; with
stops = simscape.enum.hardstop.smooth it does not.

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
| `travel` | `50` | `mm` | Way between both stops |
| `stops` | `simscape.enum.hardstop.modechart` | `simscape.enum.hardstop`: `smooth`, `modechart` | Rigid stops (modechart) or elastic ones (smooth) |
| `stop_stiffness` | `1e7` | `N/m` | Stiffness of the stops (smooth) |
| `stop_damping` | `5000` | `N*s/m` | Damping of the stops (smooth) |
| `rate` | `10` | `N/mm` | Rate |
| `preload` | `200` | `N` | Force at which it begins to move |
| `damping` | `20` | `N*s/m` | Damping between the stops |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `0` | `m` | Way of R toward C; zero at the outer stop |
| `v` | `0` | `m/s` | Speed of R relative to C |
| `f` | `0` | `N` | Force from R to C |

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

Equations from `mechanics.springs.captive`:

```scape
branches
    f : R.f -> C.f;
end

intermediates(ExternalAccess = observe)
    push = {0, 'N'};  % Force of the spring
    held = {0, 'J'};  % Energy in the spring
    rub = {0, 'N'};   % Friction and damping
    grip = {0, 'N'};  % Friction at rest
end

equations
    assert(travel > {0, 'm'}, 'travel must be greater than 0 mm');
    v == R.v - C.v;
    der(x) == v;
    heat == warmth;
end

if stops == simscape.enum.hardstop.smooth
    parameters(Access = private)
        soft = {0.01, 'mm'};
    end

    intermediates(Access = private, Energy = stored)
        kept = held + mechanics.contact_energy(x - travel, stop_stiffness, soft) + mechanics.contact_energy(-x, stop_stiffness, soft);
    end

    intermediates(Access = private, Energy = lost)
        warmth = rub * v + mechanics.contact_loss(x - travel, v, stop_stiffness, stop_damping, soft) + mechanics.contact_loss(-x, -v, stop_stiffness, stop_damping, soft);
    end

    equations
        assert(stop_stiffness > {0, 'N/m'}, 'stop_stiffness must be greater than 0 N/m');
        assert(stop_damping >= {0, 'N*s/m'}, 'stop_damping must be 0 N*s/m or greater');
        f == push + rub + mechanics.contact_push(x - travel, v, stop_stiffness, stop_damping, soft) ...
            - mechanics.contact_push(-x, -v, stop_stiffness, stop_damping, soft);
    end
else
    intermediates(Access = private, Energy = stored)
        kept = held;
    end

    intermediates(Access = private, Energy = lost)
        warmth = rub * v;
    end

    equations(Initial = true)
        assert(x >= {-1, 'nm'} && x <= travel + {1, 'nm'}, 'the run must start with x between 0 mm and travel');
    end

    modecharts(ExternalAccess = observe)
        stop = modechart
            modes
                mode START  % Only for finding out how the run begins
                    equations
                        f == push + rub;
                    end
                end
                mode FREE
                    equations
                        f == push + rub;
                    end
                end
                mode OUT  % At the outer stop
                    equations
                        v == {0, 'm/s'};
                    end
                end
                mode IN  % At the inner stop
                    equations
                        v == {0, 'm/s'};
                    end
                end
            end
            transitions
                START -> OUT : x <= {1, 'nm'} && v <= {1e-9, 'm/s'};
                START -> IN : x >= travel - {1, 'nm'} && v >= {-1e-9, 'm/s'};
                START -> FREE : x > {-1, 'm'};
                % Speeds below 1e-9 m/s are only rounding errors.
                FREE -> OUT : x <= {0, 'm'} && v < {-1e-9, 'm/s'};
                FREE -> IN : x >= travel && v > {1e-9, 'm/s'};
                OUT -> FREE : f > push + grip;
                IN -> FREE : f < push - grip;
            end
        end
    end
end
```

Equations:

```scape
equations
    assert(rate >= {0, 'N/m'}, 'rate must be 0 N/m or greater');
    assert(preload >= {0, 'N'}, 'preload must be 0 N or greater');
    assert(damping >= {0, 'N*s/m'}, 'damping must be 0 N*s/m or greater');
end
```

## `wound_wire`

Rate of a coil spring, and its shear stress for each newton
The twist of a round wire, with the factor of Bergstraesser for the stress at the inside of the turns.

```scape
[rate, stress_rate] = wound_wire(wire, diameter, turns, shear_modulus)
```
