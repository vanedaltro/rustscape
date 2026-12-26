<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.belts

## `belt_drive`

Belt drive
A flat belt or a V-belt between two pulleys, which slips if the load is too
large.

**Assumptions:** the belt keeps its length and the sum of its tensions, and bends
without resistance. Both pulleys turn the same way.

**Equations:** the smaller pulley touches the belt over the angle
wrap = pi - 2 asin(\|radius\_A - radius\_B\|/distance). By the rope formula of Euler and
Eytelwein the belt can pass on 2 \* T \* tanh(friction \* wrap/(2 sin(half\_angle))), where T is
pretension less belt\_mass \* speed^2 for the centrifugal force. The force F
on the belt is this limit times tanh(slip/creep), with slip as the difference
between the speeds of the two rims. Torques are positive if they act on the pulleys.
Energy: makes heat of F \* slip.
Limits: the tension in the shafts is not computed.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `A` | `foundation.mechanical.rotational.rotational` | A |
| `B` | `foundation.mechanical.rotational.rotational` | B |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `radius_A` | `50` | `mm` | Radius of the pulley at A |
| `radius_B` | `100` | `mm` | Radius of the pulley at B |
| `distance` | `400` | `mm` | Distance between the shafts |
| `pretension` | `300` | `N` | Tension of each strand at rest |
| `friction` | `0.4` |  | Friction coefficient between belt and pulley |
| `half_angle` | `19` | `deg` | Half the angle of the groove; 90 deg for a flat belt |
| `belt_mass` | `0.1` | `kg/m` | Mass of the belt for each metre |
| `creep` | `0.05` | `m/s` | Slip at which the force has 76 % of its limit |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `slip` | `0` | `m/s` | Speed of the rim of A relative to that of B |
| `F` | `0` | `N` | Force that the belt passes on from A to B |
| `t_A` | `0` | `N*m` | Torque at the pulley A |
| `t_B` | `0` | `N*m` | Torque at the pulley B |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `torn` |  |  | The belt is gone |
| `slack` |  |  | The belt has become longer |
| `slack.share` | `0.3` |  | Tension that is left, as a share |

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
    t_A : A.t -> *;
    t_B : B.t -> *;
end

intermediates(ExternalAccess = observe)
    wrap = pi - 2 * asin(abs(radius_A - radius_B) / distance);  % Angle of contact at the smaller pulley
    belt_speed = (radius_A * A.w + radius_B * B.w) / 2;         % Speed of the belt
    limit = 2 * max(pretension - belt_mass * belt_speed^2, {0, 'N'}) ...
        * tanh(friction * wrap / (2 * sin(half_angle)));  % Largest force that the belt passes on
end

equations
    assert(radius_A > {0, 'm'}, 'radius_A must be greater than 0 m');
    assert(radius_B > {0, 'm'}, 'radius_B must be greater than 0 m');
    assert(distance > radius_A + radius_B, 'distance must be greater than radius_A + radius_B');
    assert(pretension > {0, 'N'}, 'pretension must be greater than 0 N');
    assert(friction > 0, 'friction must be greater than 0');
    assert(half_angle > {0, 'deg'} && half_angle <= {90, 'deg'}, 'half_angle must be greater than 0 deg and at most 90 deg');
    assert(belt_mass >= {0, 'kg/m'}, 'belt_mass must be 0 kg/m or greater');
    assert(creep > {0, 'm/s'}, 'creep must be greater than 0 m/s');
    slip == radius_A * A.w - radius_B * B.w;
    F == limit * tanh(slip / creep);
    t_A == radius_A * F;
    t_B == -radius_B * F;
    heat == F * slip;
end

faults
    fault torn
        % The belt is gone
        changes
            limit = {0, 'N'};
        end
    end
    fault slack
        % The belt has become longer
        parameters
            share = 0.3;  % Tension that is left, as a share
        end
        changes
            pretension = pretension * (1 - (1 - share) * severity);
        end
        equations
            assert(share >= 0 && share <= 1, 'share must be between 0 and 1');
        end
    end
end
```

## `chain`

Roller chain
Two sprockets and a chain, which sags a little. If the torque changes its direction, the other
strand becomes tight only after the slack is used up.

**Assumptions:** the chain has no mass, and no tooth jumps. The change of the speed from link to link, which is
1 - cos(180 deg/teeth), is left out. Both sprockets turn the same way.

**Equations:** the pitch radius is pitch/(2 sin(180 deg/teeth)), and the mean speed of the chain that of the radius
teeth \* pitch/(2 pi), which counts here. The way x of the rim at A ahead of that at B changes with the difference
of these speeds. Within slack/2 on both sides there is no force; beyond it a strand is a spring with a damper.
The links lose the share 1 - efficiency of the power. Torques are positive if they act on the sprockets.
Energy: stores that of the strands and makes heat of all losses.
Limits: with much damping, a strand that becomes loose pushes for a moment. Below about slow the losses of the
links fade out.
The default values are typical of a chain 08B with a pitch of 1/2 inch and 1 m between the shafts.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `A` | `foundation.mechanical.rotational.rotational` | A |
| `B` | `foundation.mechanical.rotational.rotational` | B |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `teeth_A` | `19` |  | Teeth of the sprocket at A |
| `teeth_B` | `38` |  | Teeth of the sprocket at B |
| `pitch` | `12.7` | `mm` | Length of a link |
| `slack` | `10` | `mm` | Way of the rim from one tight strand to the other |
| `stiffness` | `2e6` | `N/m` | Stiffness of a tight strand |
| `damping` | `500` | `N*s/m` | Damping of a tight strand |
| `soft` | `0.05` | `mm` | Stretch over which a strand becomes tight |
| `efficiency` | `0.98` |  | Share of the power that the links pass on |
| `slow` | `0.1` | `rad/s` | Speed of A below which the losses of the links fade out |
| `radius_A` | `teeth_A * pitch / (2 * pi)` | `mm` | Way of the chain for each radian of A |
| `radius_B` | `teeth_B * pitch / (2 * pi)` | `mm` | Way of the chain for each radian of B |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `0` | `m` | Way of the rim at A ahead of that at B |
| `F` | `0` | `N` | Force that the chain passes on from A to B |
| `t_A` | `0` | `N*m` | Torque at the sprocket A |
| `t_B` | `0` | `N*m` | Torque at the sprocket B |
| `stretched` | `0` | `J` | Energy of the strands |
| `rubbed` | `0` | `W` | Power of their dampers |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `torn` |  |  | The chain is gone. What it stored counts as lost. |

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
    t_A : A.t -> *;
    t_B : B.t -> *;
end

intermediates(Access = private)
    rubbing = driveline.gears.mesh_loss(-radius_A * F, A.w, efficiency, slow);
end

intermediates(Access = private, Energy = stored)
    strands = stretched;
end

intermediates(Access = private, Energy = lost)
    warmth = rubbed + rubbing * A.w;
end

equations
    assert(teeth_A >= 6 && floor(teeth_A) == teeth_A && teeth_B >= 6 && floor(teeth_B) == teeth_B, 'teeth_A and teeth_B must be whole numbers, 6 or greater');
    assert(pitch > {0, 'm'}, 'pitch must be greater than 0 mm');
    assert(slack >= {0, 'm'}, 'slack must be 0 mm or greater');
    assert(stiffness > {0, 'N/m'}, 'stiffness must be greater than 0 N/m');
    assert(damping >= {0, 'N*s/m'}, 'damping must be 0 N*s/m or greater');
    assert(soft > {0, 'm'}, 'soft must be greater than 0 mm');
    assert(efficiency > 0 && efficiency <= 1, 'efficiency must be greater than 0 and at most 1');
    assert(slow > {0, 'rad/s'}, 'slow must be greater than 0 rad/s');
    der(x) == radius_A * A.w - radius_B * B.w;
    pull : let
        [push, stored, lost] = driveline.contact(x, der(x), slack, stiffness, damping, soft);
    in
        F == push;
        stretched == stored;
        rubbed == lost;
    end
    t_A == radius_A * F + rubbing;
    t_B == -radius_B * F;
    heat == warmth;
end

faults
    fault torn
        % The chain is gone. What it stored counts as lost.
        equations
            pull : let
                none = 0;
            in
                F == {none, 'N'};
                stretched == {none, 'J'};
                rubbed == {none, 'W'};
            end
        end
    end
end
```

## `toothed_belt`

Toothed belt
A belt whose teeth do not slip, but which stretches under load.

**Assumptions:** the belt has no mass and is tight enough that no strand goes
slack and no tooth jumps. Both pulleys turn the same way.

**Equations:** the stretch x changes with radius\_A \* w\_A - radius\_B \* w\_B, and the
force on the belt is stiffness \* x + damping \* der(x). Torques are positive if they act on
the pulleys.
Energy: stores stiffness \* x^2 / 2 and makes heat of damping \* der(x)^2.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `A` | `foundation.mechanical.rotational.rotational` | A |
| `B` | `foundation.mechanical.rotational.rotational` | B |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `radius_A` | `20` | `mm` | Pitch radius of the pulley at A |
| `radius_B` | `40` | `mm` | Pitch radius of the pulley at B |
| `stiffness` | `2e5` | `N/m` | Force for each metre of stretch between the pulleys |
| `damping` | `50` | `N*s/m` | Damping of the stretch |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `0` | `m` | Stretch, positive if A is ahead |
| `F` | `0` | `N` | Force that the belt passes on from A to B |
| `t_A` | `0` | `N*m` | Torque at the pulley A |
| `t_B` | `0` | `N*m` | Torque at the pulley B |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `torn` |  |  | The belt is gone. What it stored counts as lost. |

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
    t_A : A.t -> *;
    t_B : B.t -> *;
end

intermediates(Access = private, Energy = stored)
    stretched = stiffness * x^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = damping * der(x)^2;
end

equations
    assert(radius_A > {0, 'm'}, 'radius_A must be greater than 0 m');
    assert(radius_B > {0, 'm'}, 'radius_B must be greater than 0 m');
    assert(stiffness > {0, 'N/m'}, 'stiffness must be greater than 0 N/m');
    assert(damping >= {0, 'N*s/m'}, 'damping must be 0 N*s/m or greater');
    der(x) == radius_A * A.w - radius_B * B.w;
    pull : F == stiffness * x + damping * der(x);
    t_A == radius_A * F;
    t_B == -radius_B * F;
    heat == warmth;
end

faults
    fault torn
        % The belt is gone. What it stored counts as lost.
        changes
            stretched = {0, 'J'};
            warmth = {0, 'W'};
        end
        equations
            pull : F == {0, 'N'};
        end
    end
end
```
