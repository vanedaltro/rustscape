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

equations
    assert(radius_A > {0, 'm'}, 'radius_A must be greater than 0 m');
    assert(radius_B > {0, 'm'}, 'radius_B must be greater than 0 m');
    assert(stiffness > {0, 'N/m'}, 'stiffness must be greater than 0 N/m');
    assert(damping >= {0, 'N*s/m'}, 'damping must be 0 N*s/m or greater');
    der(x) == radius_A * A.w - radius_B * B.w;
    F == stiffness * x + damping * der(x);
    t_A == radius_A * F;
    t_B == -radius_B * F;
    heat == damping * der(x)^2;
end
```
