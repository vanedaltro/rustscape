<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.loads

## `conveyor`

Belt conveyor
A belt that carries bulk material along a way, which may rise. The signal feed says how much falls onto it.

**Assumptions:** the belt neither stretches nor slips on its pulley. The material
lies on it evenly, so that material \* abs(v)/len leaves at the end; if the feed changes, this comes sooner than in reality.

**Equations:** v = radius \* w. With M as the mass of the material on the belt,
der(M) = feed - M \* abs(v)/len. The belt needs the force
(moving\_mass \* len + M) \* der(v) + feed \* v to move and to speed up the material, M \* gravity \* sin(incline) to lift it, and
friction \* extra \* gravity \* (moving\_mass \* len + M \* cos(incline)) \* tanh(v/slow) against the friction, as in DIN 22101.
Energy: stores that of the motion. It makes heat of the friction and of the material that slips
until it is as fast as the belt; the material takes along what lifted it and its motion.
That counts as lost. If the belt sinks, the material gives this work back, so an audit can say that the belt created energy.
Limits: the friction needs a little speed, so a rising belt without a drive creeps backward. A
driveline.clutches.freewheel can stop it.
The default values are typical of a small conveyor for gravel with 50 m.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `A` | `foundation.mechanical.rotational.rotational` | A |

| Input | Unit | Meaning |
| --- | --- | --- |
| `feed` | `kg/s` | Material that falls onto the belt, feed |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |
| `delivered` | `kg/s` | Material that leaves the belt, out |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `radius` | `0.16` | `m` | Radius of the pulley with half of the belt |
| `len` | `50` | `m` | Way from the feed to the end |
| `incline` | `8` | `deg` | Angle at which the belt rises |
| `moving_mass` | `25` | `kg/m` | Mass of both strands of the belt and of the rollers, for each metre of way |
| `friction` | `0.022` |  | Friction coefficient of the rollers |
| `extra` | `1.8` |  | Factor for all other resistances; it is larger for short conveyors |
| `gravity` | `9.81` | `m/s^2` | Acceleration of gravity |
| `slow` | `0.01` | `m/s` | Speed at which 76 % of the friction act |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `M` | `0` | `kg` | Material on the belt |
| `v` | `0` | `m/s` | Speed of the belt |
| `t` | `0` | `N*m` | Torque at the pulley |
| `F` | `0` | `N` | Force that moves the belt |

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
    t : A.t -> *;
end

intermediates(Access = private)
    moved = moving_mass * len + M;
    resistance = friction * extra * gravity * (moving_mass * len + M * cos(incline)) * tanh(v / slow);
end

intermediates(Access = private, Energy = stored)
    motion = moved * v^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = resistance * v + feed * v^2 / 2;
    taken = delivered * v^2 / 2 + M * gravity * sin(incline) * v;
end

equations
    assert(radius > {0, 'm'}, 'radius must be greater than 0 m');
    assert(len > {0, 'm'}, 'len must be greater than 0 m');
    assert(incline > {-90, 'deg'} && incline < {90, 'deg'}, 'incline must be between -90 deg and 90 deg');
    assert(moving_mass > {0, 'kg/m'}, 'moving_mass must be greater than 0 kg/m');
    assert(friction >= 0, 'friction must be 0 or greater');
    assert(extra >= 1, 'extra must be 1 or greater');
    assert(gravity >= {0, 'm/s^2'}, 'gravity must be 0 m/s^2 or greater');
    assert(slow > {0, 'm/s'}, 'slow must be greater than 0 m/s');
    assert(feed >= {0, 'kg/s'}, 'feed must be 0 kg/s or greater');
    v == radius * A.w;
    delivered == M * abs(v) / len;
    der(M) == feed - delivered;
    F == moved * der(v) + feed * v + M * gravity * sin(incline) + resistance;
    t == radius * F;
    heat == warmth;
end
```

## `fan`

Fan
The load that a fan or a blower is for its motor. Its torque grows with the square of the speed.

**Assumptions:** the duct does not change, so the flow follows the speed. The inertia is separate.

**Equations:** power = rated\_power \* density/rated\_density \* (w/speed)^3, and torque = power/w, by the laws of similarity for
turbomachines. The flow is rated\_flow \* w/speed.
Energy: gives all of its power to the air.
Limits: a fan that turns backward counts as if it needed the same torque. The flow of real fans is smaller then.
The default values are typical of a fan for a small building.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.mechanical.rotational.rotational` | A |

| Output | Unit | Meaning |
| --- | --- | --- |
| `flow` | `m^3/s` | Flow of air, q |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `speed` | `1450` | `rpm` | Speed for which the following values hold |
| `rated_power` | `1.5` | `kW` | Power of the shaft at this speed |
| `rated_flow` | `1.2` | `m^3/s` | Flow of air at this speed |
| `rated_density` | `1.2` | `kg/m^3` | Density of the air for which rated\_power holds |
| `density` | `1.2` | `kg/m^3` | Density of the air |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w` | `0` | `rad/s` | Speed |
| `t` | `0` | `N*m` | Torque at the shaft |
| `power` | `0` | `W` | Power that goes into the air |

Equations:

```scape
branches
    t : A.t -> *;
end

equations
    assert(speed > {0, 'rad/s'}, 'speed must be greater than 0 rpm');
    assert(rated_power > {0, 'W'}, 'rated_power must be greater than 0 W');
    assert(rated_flow >= {0, 'm^3/s'}, 'rated_flow must be 0 m^3/s or greater');
    assert(rated_density > {0, 'kg/m^3'} && density > {0, 'kg/m^3'}, 'density and rated_density must be greater than 0 kg/m^3');
    w == A.w;
    t == rated_power / speed * density / rated_density * (w / speed) * abs(w / speed);
    power == t * w;
    flow == rated_flow * w / speed;
end
```

## `propeller`

Propeller
Turns the torque of a shaft A into a thrust on what carries it, P, from the coefficients of thrust and power.

**Assumptions:** the air flows along the axis of the propeller, and its flow follows the speeds at once. The inertia is separate.

**Equations:** with n = w/(2 pi) in turns for each second and the speed u = v + wind of the air, the advance ratio is
J = u/(n \* diameter). The thrust is C\_T(J) \* density \* n^2 \* diameter^4, and the power
C\_P(J) \* density \* n^3 \* diameter^5, with straight lines between the points of the curves.
F is positive if it pushes P forward, and t if it acts on the propeller.
Energy: gives the power t \* w - F \* v to the air, which is its output wake.
Limits: outside the range of the curves, the coefficients are those at its ends. If C\_T is still positive
at the last point, C\_P grows beyond it to J \* C\_T, the least that the thrust needs. A propeller that stands has
no drag, and one that turns backward follows the same curves in the other direction.
driveline.data\_sheets.propeller fits the curves to a test of thrust and power at rest.
The default values are typical of a propeller of 10 inches with a pitch of 4.5 inches.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.mechanical.rotational.rotational` | A |
| `P` | `foundation.mechanical.translational.translational` | P |

| Input | Unit | Meaning |
| --- | --- | --- |
| `wind` | `m/s` | Speed of the wind from the front, wind |

| Output | Unit | Meaning |
| --- | --- | --- |
| `wake` | `W` | Power that stays in the air, wake |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `diameter` | `254` | `mm` | Diameter |
| `advance` | `[0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7]` | `1 by 8 array` | Advance ratios of the curves |
| `C_T` | `[0.110, 0.104, 0.095, 0.082, 0.066, 0.047, 0.025, 0]` | `1 by 8 array` | Coefficient of thrust at each of them |
| `C_P` | `[0.045, 0.046, 0.046, 0.044, 0.040, 0.033, 0.023, 0.010]` | `1 by 8 array` | Coefficient of power at each of them |
| `density` | `1.225` | `kg/m^3` | Density of the air |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w` | `0` | `rad/s` | Speed of the shaft |
| `v` | `0` | `m/s` | Speed of P |
| `t` | `0` | `N*m` | Torque on the propeller |
| `F` | `0` | `N` | Thrust |
| `f` | `0` | `N` | Force from P into the propeller |
| `J` | `0` |  | Advance ratio |

Equations:

```scape
branches
    t : A.t -> *;
    f : P.f -> *;
end

intermediates(Access = private)
    n = w / {2 * pi, 'rad'};
    % The time of one turn, negative if it turns backward. Below 0.01 turns for each second there is no
    % thrust to speak of, and it goes to zero, so that there is no division by zero.
    turn = n / max(n^2, {1e-4, '1/s^2'});
    push = density * n * abs(n) * diameter^4;
    thrusting = tablelookup(advance, C_T, J, extrapolation = nearest);
    turned = max(tablelookup(advance, C_P, J, extrapolation = nearest), J * thrusting);
end

equations
    assert(diameter > {0, 'm'}, 'diameter must be greater than 0 mm');
    assert(density > {0, 'kg/m^3'}, 'density must be greater than 0 kg/m^3');
    assert(advance(1) >= 0, 'advance must begin with 0 or more');
    assert(gain <= 1e-9, 'C_T and C_P contradict each other: at the points or between them, the thrust would give more power than the shaft');
    w == A.w;
    v == P.v;
    J == (v + wind) * turn / diameter;
    F == push * thrusting;
    f == -F;
    t == push * diameter / {2 * pi, 'rad'} * turned;
    wake == t * w - F * v;
end
```

## `pump`

Centrifugal pump
The load that a centrifugal pump is for its motor, with a pipe that leads upward. It delivers nothing until it turns fast
enough for the height.

**Assumptions:** a valve keeps the liquid from flowing back. The liquid follows the speed at once. The inertia is separate.

**Equations:** with n = w/speed, the head of the pump is shutoff\_head \* n^2 - a \* flow^2, and the pipe needs static\_head + b \* flow^2.
Both curves go through the point of the data sheet, so
flow = rated\_flow \* sqrt((shutoff\_head \* n^2 - static\_head)/(shutoff\_head - static\_head)). The power at the shaft
is P \* n^3 \* (idle\_share + (1 - idle\_share) \* flow/(n \* rated\_flow)), with
P = density \* gravity \* rated\_flow \* rated\_head/efficiency, a straight line that follows the laws of similarity.
Numbers with which the pump would give more power than it takes at some flow are refused.
Energy: gives density \* gravity \* flow \* head to the liquid and makes heat of the rest.
Limits: a pump that turns backward delivers nothing and needs the torque of a closed valve.
The default values are typical of a pump for water with 1450 rpm.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `A` | `foundation.mechanical.rotational.rotational` | A |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |
| `flow` | `l/s` | Flow, q |
| `head` | `m` | Head of the pump, h |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `speed` | `1450` | `rpm` | Speed for which the following values hold |
| `rated_flow` | `10` | `l/s` | Flow at the point of the data sheet |
| `rated_head` | `20` | `m` | Head at this point |
| `shutoff_head` | `25` | `m` | Head without flow |
| `efficiency` | `0.7` |  | Efficiency at this point |
| `idle_share` | `0.4` |  | Power without flow, relative to that at this point |
| `static_head` | `8` | `m` | Height to which the liquid is lifted |
| `density` | `998` | `kg/m^3` | Density of the liquid |
| `gravity` | `9.81` | `m/s^2` | Acceleration of gravity |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed |
| `t` | `0` | `N*m` | Torque at the shaft |
| `useful` | `0` | `W` | Power that the liquid takes along |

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
    t : A.t -> *;
end

intermediates(Access = private)
    n = w / speed;
    excess = max((shutoff_head * n * abs(n) - static_head) / (shutoff_head - static_head), 0);
    % A root whose slope stays finite where the flow begins; it is exact at the point of the data sheet.
    share = excess * sqrt((1 + 1e-6) / (excess + 1e-6));
    rated_power = density * gravity * rated_flow * rated_head / efficiency;
end

equations
    assert(speed > {0, 'rad/s'}, 'speed must be greater than 0 rpm');
    assert(rated_flow > {0, 'm^3/s'} && rated_head > {0, 'm'}, 'rated_flow and rated_head must be greater than 0');
    assert(shutoff_head > rated_head, 'shutoff_head must be greater than rated_head, because the head falls with the flow');
    assert(static_head >= {0, 'm'} && static_head <= rated_head, 'static_head must be between 0 m and rated_head');
    assert(efficiency > 0 && efficiency < 1, 'efficiency must be greater than 0 and less than 1');
    assert(idle_share > 0 && idle_share <= 1, 'idle_share must be greater than 0 and at most 1');
    assert(all(along <= 1), 'efficiency, idle_share and shutoff_head contradict each other: at another flow, the liquid would get more power than the shaft gives');
    assert(density > {0, 'kg/m^3'}, 'density must be greater than 0 kg/m^3');
    assert(gravity > {0, 'm/s^2'}, 'gravity must be greater than 0 m/s^2');
    w == A.w;
    flow == rated_flow * share;
    head == shutoff_head * n * abs(n) - (shutoff_head - rated_head) * share^2;
    t == rated_power / speed * abs(n) * (idle_share * n + (1 - idle_share) * share);
    useful == density * gravity * flow * head;
    heat == t * w - useful;
end
```

## `winch`

Winch with rope
A drum A that winds up a rope with its end at P. The rope stretches, cannot push, and lies on the drum
in layers.

**Assumptions:** the rope has no weight and does not slip on the drum. Its inertia and that of the drum are separate.
P moves toward the drum if its speed is positive.

**Equations:** each layer has as many turns as fit, and the next one lies one rope\_diameter higher; the rope climbs
there during half a turn. With r as the radius of the middle of the rope and x as its stretch, der(x) = r \* w/(1 + x/len) - v, and
the free length changes by der(len) = -r \* w/(1 + x/len). The force is
rope\_stiffness/len \* (x + damping\_time \* der(x)), or zero if this is negative. A slack rope has no damping: it
begins with the stretch and is complete at 0.001 % of the length. The drum
passes on the share efficiency of the power, less what bends the rope and rubs in the bearings.
Energy: stores rope\_stiffness \* x^2/(2 len) in the free rope and the energy of the rope that was wound up
under tension, and makes heat of the losses.
Limits: the run stops if the rope has left the drum or if P is closer to it than its radius. Below about slow the losses of the drum fade
out, so the winch holds no load by itself.
The default values are typical of a small hoist with a steel rope of 6 mm.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `A` | `foundation.mechanical.rotational.rotational` | A |
| `P` | `foundation.mechanical.translational.translational` | P |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `drum_radius` | `80` | `mm` | Radius of the drum without rope |
| `rope_diameter` | `6` | `mm` | Diameter of the rope |
| `turns` | `20` |  | Turns of rope in one layer |
| `rope_stiffness` | `1.4e6` | `N` | Force for each part of stretch: modulus of the rope times its metal section |
| `damping_time` | `3` | `ms` | Damping of the rope relative to its stiffness |
| `efficiency` | `0.96` |  | Share of the power that passes the drum |
| `slow` | `0.01` | `rad/s` | Speed of the drum below which its losses fade out |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `angle` | `3` | `rev` | Angle of the rope on the drum, 3 turns at the start |
| `len` | `10` | `m` | Free length of the rope without tension |
| `x` | `0` | `m` | Stretch of the rope; negative if it is slack |
| `wound` | `0` | `J` | Energy of the tension in the rope on the drum |
| `w` | `0` | `rad/s` | Speed of the drum |
| `v` | `0` | `m/s` | Speed of P toward the drum |
| `F` | `0` | `N` | Force of the rope |
| `t` | `0` | `N*m` | Torque at the drum |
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
    t : A.t -> *;
    f : P.f -> *;
end

intermediates(ExternalAccess = observe)
    layers = value(angle, 'rev') / turns;                                              % Layers on the drum
    climbed = floor(layers) + max(0, 1 - 2 * turns * (1 - (layers - floor(layers))));  % Height of the rope in layers
    radius = drum_radius + rope_diameter * (climbed + 1 / 2);                          % Radius of the middle of the rope
end

intermediates(Access = private)
    strain = max(x, {0, 'm'}) / len;
    tight = min(strain / 1e-5, 1);
    damped = tight^2 * (3 - 2 * tight) * damping_time;
    reeled = radius * w / (1 + strain);  % Speed at which unstretched rope is wound up
    rubbing = driveline.gears.mesh_loss(-radius * F, w, efficiency, slow);
end

intermediates(Access = private, Energy = stored)
    tension = rope_stiffness * strain^2 * len / 2;
    kept = wound;
end

intermediates(Access = private, Energy = lost)
    warmth = rubbing * w + (F - rope_stiffness * strain) * der(x);
end

equations
    assert(drum_radius > {0, 'm'}, 'drum_radius must be greater than 0 mm');
    assert(rope_diameter > {0, 'm'}, 'rope_diameter must be greater than 0 mm');
    assert(turns >= 1, 'turns must be 1 or greater');
    assert(rope_stiffness > {0, 'N'}, 'rope_stiffness must be greater than 0 N');
    assert(damping_time >= {0, 's'}, 'damping_time must be 0 s or greater');
    assert(efficiency > 0 && efficiency <= 1, 'efficiency must be greater than 0 and at most 1');
    assert(slow > {0, 'rad/s'}, 'slow must be greater than 0 rad/s');
    assert(angle >= {0, 'rad'}, 'all of the rope has left the drum');
    assert(len > drum_radius, 'the end of the rope has arrived at the drum');
    w == A.w;
    v == P.v;
    der(angle) == w;
    der(len) == -reeled;
    der(x) == reeled - v;
    F == max(rope_stiffness / len * (x + damped * der(x)), {0, 'N'});
    der(wound) == reeled * strain * (F - rope_stiffness * strain / 2);
    t == radius * F + rubbing;
    f == -F;
    heat == warmth;
end
```
