<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.couplings

## `backlash`

Play between two shafts
Two shafts whose teeth or claws have play: C follows R only after R has gone through it.

**Assumptions:** the contact has no mass, and nothing sticks or rubs within the play.

**Equations:** with angle as that of R relative to C, zero in the middle of the play, the torque is zero as
long as abs(angle) is below play/2. Beyond it, each flank is a spring with a damper.
Energy: stores the energy of the flanks and makes heat in their dampers.
Limits: with much damping a flank can hold back for a moment what leaves it. The library has
foundation.mechanical.rotational.hard\_stop for two rigid limits that are not alike.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `play` | `1` | `deg` | Angle between both contacts |
| `stiffness` | `1e4` | `N*m/rad` | Stiffness of the flanks |
| `damping` | `5` | `N*m*s/rad` | Damping of the flanks |
| `soft` | `0.1` | `mrad` | Depth over which the flanks begin to press |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `angle` | `0` | `rad` | Angle of R relative to C |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |
| `squeezed` | `0` | `J` | Energy of the flanks |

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
    t : R.t -> C.t;
end

intermediates(Access = private, Energy = stored)
    flanks = squeezed;
end

intermediates(Access = private, Energy = lost)
    warmth = heat;
end

equations
    assert(play >= {0, 'rad'}, 'play must be 0 deg or greater');
    assert(stiffness > {0, 'N*m/rad'}, 'stiffness must be greater than 0 N*m/rad');
    assert(damping >= {0, 'N*m*s/rad'}, 'damping must be 0 N*m*s/rad or greater');
    assert(soft > {0, 'rad'}, 'soft must be greater than 0 rad');
    w == R.w - C.w;
    der(angle) == w;
    let
        [push, stored, lost] = driveline.contact(angle, w, play, stiffness, damping, soft);
    in
        t == push;
        squeezed == stored;
        heat == lost;
    end
end
```

## `flexible_coupling`

Flexible coupling
Two hubs with an elastic ring between them, which takes up shocks and makes a drive swing more slowly.

**Assumptions:** the coupling has no mass or play, and the shafts are in line. The damping is viscous.

**Equations:** torque = stiffness \* twist + stiffening \* twist^3 + damping \* der(twist), with twist as the angle of R
relative to C.
Energy: stores stiffness \* twist^2/2 + stiffening \* twist^4/4 and makes heat of damping \* der(twist)^2.
Limits: rubber loses the same share of its energy at each frequency, a viscous damper does not. Take the damping for the
frequency that matters, with driveline.data\_sheets.flexible\_coupling. There is a warning if
the torque is above torque\_limit.
The default values are typical of a jaw coupling with a ring of polyurethane for 60 N\*m.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `stiffness` | `3000` | `N*m/rad` | Stiffness without load |
| `stiffening` | `0` | `N*m/rad^3` | Growth of the stiffness with the twist |
| `damping` | `3` | `N*m*s/rad` | Damping of the twist |
| `torque_limit` | `120` | `N*m` | Largest torque that the ring bears |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `twist` | `0` | `rad` | Angle of R relative to C |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `torn` |  |  | The ring is torn. What it stored counts as lost. |
| `torn.drag` | `1e-6` | `N*m*s/rad` | What still holds loose ends |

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
    t : R.t -> C.t;
end

intermediates(Access = private, Energy = stored)
    ring = stiffness * twist^2 / 2 + stiffening * twist^4 / 4;
end

intermediates(Access = private, Energy = lost)
    warmth = damping * w^2;
end

equations
    assert(stiffness > {0, 'N*m/rad'}, 'stiffness must be greater than 0 N*m/rad');
    assert(stiffening >= {0, 'N*m/rad^3'}, 'stiffening must be 0 N*m/rad^3 or greater');
    assert(damping >= {0, 'N*m*s/rad'}, 'damping must be 0 N*m*s/rad or greater');
    assert(torque_limit > {0, 'N*m'}, 'torque_limit must be greater than 0 N*m');
    assert(abs(t) <= torque_limit, 'the torque of the coupling is above torque_limit', Action = simscape.enum.assert.action.warn);
    w == R.w - C.w;
    der(twist) == w;
    pull : t == stiffness * twist + stiffening * twist^3 + damping * w;
    heat == warmth;
end

faults
    fault torn
        % The ring is torn. What it stored counts as lost.
        parameters
            drag = {1e-6, 'N*m*s/rad'};  % What still holds loose ends
        end
        changes
            ring = {0, 'J'};
            warmth = drag * w^2;
        end
        equations
            assert(drag >= {0, 'N*m*s/rad'}, 'drag must be 0 N*m*s/rad or more');
            pull : t == drag * w;
        end
    end
end
```

## `torque_converter`

Torque converter
A pump S, a turbine O and a guide wheel in one housing with oil. It lets a car start without a clutch and multiplies the torque
while the turbine is slow.

**Assumptions:** the oil is warm and follows the speeds at once. The guide wheel sits on a freewheel in the fixed case.

**Equations:** with s = w\_O/w\_S, the pump takes the torque capacity(s) \* w\_S^2, and the turbine gives
torque\_ratio(s) times as much; the guide wheel supplies the difference. Between the points of the curves
are straight lines. If the turbine is faster, it drives the pump with the torque
capacity(w\_S/w\_O) \* w\_O^2, and no torque is multiplied. Torques are positive if they act on the converter.
Energy: makes heat of the difference between the power at S and that at O.
Limits: a turbine that turns backward counts as standing for the curves, and a pump that turns
backward takes no torque. That both directions of the power have the same capacity is a common approximation. The inertias of pump and turbine
are separate. A driveline.clutches.disk\_clutch between S and O can bridge it.
driveline.data\_sheets.torque\_converter finds the capacity from the K factor of a data sheet.
The default values are typical of a car with an engine of 150 N\*m.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `S` | `foundation.mechanical.rotational.rotational` | S |
| `O` | `foundation.mechanical.rotational.rotational` | O |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |
| `s` |  | Speed of the slower wheel relative to the faster one, s |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `speed_ratios` | `[0, 0.2, 0.4, 0.6, 0.7, 0.8, 0.87, 0.95, 1]` | `1 by 9 array` | Speed of the turbine relative to the pump, for both curves |
| `capacity` | `[2.8, 2.8, 2.75, 2.65, 2.5, 2.2, 1.8, 0.8, 0] * 1e-3` | `1 by 9 array N*m*s^2/rad^2` | Torque of the pump over the square of its speed |
| `torque_ratio` | `[2, 1.78, 1.56, 1.32, 1.2, 1.08, 1, 1, 1]` | `1 by 9 array` | Torque of the turbine relative to that of the pump |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `t_S` | `0` | `N*m` | Torque at the pump |
| `t_O` | `0` | `N*m` | Torque at the turbine |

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
    % Below this speed there is no torque to speak of, and no ratio.
    still = {1e-3, 'rad/s'};
    ahead = max(max(S.w, O.w), still);
    behind = max(min(S.w, O.w), 0 * still);
    pull = tablelookup(speed_ratios, capacity, s, extrapolation = nearest) * max(max(S.w, O.w), 0 * still)^2;
end

equations
    assert(speed_ratios(1) == 0 && speed_ratios(end) == 1, 'speed_ratios must begin with 0 and end with 1');
    assert(all(capacity >= {0, 'N*m*s^2/rad^2'}), 'capacity must be 0 or greater');
    assert(capacity(end) == {0, 'N*m*s^2/rad^2'}, 'capacity must end with 0, because equal speeds pass on no torque');
    assert(torque_ratio(end) == 1, 'torque_ratio must end with 1, or the torque would jump when the turbine overtakes the pump');
    assert(gain <= 1e-9, 'torque_ratio and speed_ratios contradict each other: at the points or between them, the turbine would give more power than the pump takes');
    s == behind / ahead;
    if S.w >= O.w
        t_S == pull;
        t_O == -pull * tablelookup(speed_ratios, torque_ratio, s, extrapolation = nearest);
    else
        t_S == -pull;
        t_O == pull;
    end
    heat == t_S * S.w + t_O * O.w;
end
```

## `universal_joint`

Universal joint
Two forks and a cross that connect shafts at an angle. While S turns evenly, O runs ahead and falls behind twice in
each turn.

**Assumptions:** the joint is rigid, without inertia or play, and the angle between the shafts does not change.

**Equations:** w\_O = w\_S \* cos(bend)/(1 - sin(bend)^2 \* cos(angle)^2). angle is that of the fork at S, zero while
the pins of this fork lie in the plane of both shafts. The angle of O is that whose tangent is
tan(angle)/cos(bend). The share efficiency of the power passes the bearings of the cross.
Torques are positive if they act on the joint.
Energy: makes heat of the losses.
Limits: below about slow the losses fade out. The moments that bend the shafts are not computed.
Two joints with the same bend cancel each other's unevenness if both forks of the shaft between them lie
in one plane: angle at the start of the second one is then 90 deg ahead of the angle of that shaft.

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
| `bend` | `20` | `deg` | Angle between the two shafts |
| `efficiency` | `0.99` |  | Share of the power that the bearings pass on |
| `slow` | `0.1` | `rad/s` | Speed of S below which the losses fade out |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `angle` | `0` | `rad` | Angle of the fork at S |
| `w` | `0` | `rad/s` | Speed of S |
| `t_S` | `0` | `N*m` | Torque at S |
| `t_O` | `0` | `N*m` | Torque at O |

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

intermediates(ExternalAccess = observe)
    moved = cos(bend) / (1 - sin(bend)^2 * cos(angle)^2);  % Speed of O relative to that of S
end

intermediates(Access = private)
    lost = driveline.gears.mesh_loss(t_S, w, efficiency, slow);
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = lost * w;
end

equations
    assert(bend >= {0, 'deg'} && bend <= {60, 'deg'}, 'bend must be between 0 deg and 60 deg');
    assert(efficiency > 0 && efficiency <= 1, 'efficiency must be greater than 0 and at most 1');
    assert(slow > {0, 'rad/s'}, 'slow must be greater than 0 rad/s');
    w == S.w;
    der(angle) == w;
    O.w == moved * w;
    moved * t_O == -(t_S - lost);
    heat == warmth;
end
```
