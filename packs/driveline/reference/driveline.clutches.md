<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.clutches

## `centrifugal_clutch`

Centrifugal clutch
Connects a motor to its load by itself when it turns fast enough. Shoes on the shaft R move outward
and rub in the drum C.

**Assumptions:** springs hold the shoes back up to the speed engage, and the shoes move outward so little that these
keep their force. Each shoe presses evenly and does not tighten itself.

**Equations:** the shoes press with N = shoes \* mass \* centre \* (w\_R^2 - engage^2), which is zero below engage, and
pass on friction \* N \* drum while they slip. At rest, static\_friction takes the place of friction.
Energy: makes heat of torque times slip speed, and none while it is locked.
Limits: R needs an inertia.
driveline.data\_sheets.centrifugal\_clutch finds the mass of the shoes from the torque at one speed.
The default values are typical of a small petrol engine.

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
| `drag` | `0` | `N*m*s/rad` | Viscous drag between the surfaces, also if they are open |
| `shoes` | `2` |  | Number of shoes |
| `mass` | `0.1` | `kg` | Mass of each shoe |
| `centre` | `30` | `mm` | Radius of the centre of mass of a shoe |
| `drum` | `40` | `mm` | Inner radius of the drum |
| `engage` | `2500` | `rpm` | Speed of R at which the shoes touch the drum |
| `friction` | `0.3` |  | Friction coefficient while slipping |
| `static_friction` | `0.35` |  | Friction coefficient at rest |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |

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

Equations from `driveline.friction_pair`:

```scape
branches
    t : R.t -> C.t;
end

intermediates(ExternalAccess = observe)
    hold_ahead = {0, 'N*m'};              % Largest torque at rest if R wants to go ahead
    hold_behind = {0, 'N*m'};             % Largest torque at rest if R wants to fall behind
    slide_ahead = {0, 'N*m'};             % Torque while R is faster
    slide_behind = {0, 'N*m'};            % Torque while R is slower
    turned_ahead = slide_ahead;           % Torque if R breaks loose to fall behind, but goes ahead
    turned_behind = slide_behind;         % Torque if R breaks loose to go ahead, but falls behind
    turning = tanh(w / {0.01, 'rad/s'});  % Direction of the slip at the start
end

equations
    assert(drag >= {0, 'N*m*s/rad'}, 'drag must be 0 N*m*s/rad or greater');
    w == R.w - C.w;
    heat == t * w;
end

modecharts(ExternalAccess = observe)
    surface = modechart
        modes
            mode START  % Only for finding out how the run begins
                equations
                    t == ((slide_ahead + slide_behind) / 2 + (slide_ahead - slide_behind) / 2 * turning) * turning + drag * w;
                end
            end
            mode LOCKED
                equations
                    w == {0, 'rad/s'};
                end
            end
            mode AHEAD
                equations
                    t == slide_ahead + drag * w;
                end
            end
            mode BEHIND
                equations
                    t == -slide_behind + drag * w;
                end
            end
            mode LEAVING_AHEAD  % Broken loose, but hardly faster yet
                equations
                    t == slide_ahead + drag * w;
                end
            end
            mode LEAVING_BEHIND  % Broken loose, but hardly slower yet
                equations
                    t == -slide_behind + drag * w;
                end
            end
            mode TURNED_AHEAD  % Broken loose to fall behind, but hardly ahead
                equations
                    t == turned_ahead + drag * w;
                end
            end
            mode TURNED_BEHIND  % Broken loose to go ahead, but hardly behind
                equations
                    t == -turned_behind + drag * w;
                end
            end
        end
        transitions
            % Speeds below 1e-9 rad/s are only rounding errors. A slip that was larger
            % ends exactly at zero: if it ended later, the surfaces would have to stop
            % the rest of it at once, which a heavy shaft can make too hard for them.
            START -> AHEAD : w > {1e-9, 'rad/s'};
            START -> BEHIND : w < {-1e-9, 'rad/s'};
            START -> LOCKED : w >= {-1e-9, 'rad/s'};
            LOCKED -> LEAVING_AHEAD : t > hold_ahead;
            LOCKED -> LEAVING_BEHIND : t < -hold_behind;
            LEAVING_AHEAD -> AHEAD : w > {1e-9, 'rad/s'};
            LEAVING_AHEAD -> TURNED_BEHIND : w < {-1e-9, 'rad/s'};
            LEAVING_BEHIND -> BEHIND : w < {-1e-9, 'rad/s'};
            LEAVING_BEHIND -> TURNED_AHEAD : w > {1e-9, 'rad/s'};
            % Friction that depends on the load can allow two accelerations, and the one
            % that was found first can have the wrong direction.
            TURNED_AHEAD -> AHEAD : w > {1e-6, 'rad/s'};
            TURNED_AHEAD -> BEHIND : w < {-1e-9, 'rad/s'};
            TURNED_BEHIND -> BEHIND : w < {-1e-6, 'rad/s'};
            TURNED_BEHIND -> AHEAD : w > {1e-9, 'rad/s'};
            AHEAD -> LOCKED : w < {0, 'rad/s'};
            BEHIND -> LOCKED : w > {0, 'rad/s'};
        end
    end
end
```

Equations:

```scape
intermediates(ExternalAccess = observe)
    pressed = shoes * mass * centre * drum * max(R.w^2 - engage^2, {0, 'rad^2/s^2'});  % Force of all shoes times the radius of the drum
end

equations
    assert(shoes >= 1 && floor(shoes) == shoes, 'shoes must be a whole number, 1 or greater');
    assert(mass > {0, 'kg'}, 'mass must be greater than 0 kg');
    assert(centre > {0, 'm'} && centre < drum, 'centre must be greater than 0 m and less than drum');
    assert(engage >= {0, 'rad/s'}, 'engage must be 0 rpm or greater');
    assert(friction > 0, 'friction must be greater than 0');
    assert(static_friction >= friction, 'static_friction must be friction or greater');
end
```

## `cone_clutch`

Cone clutch
Connects two shafts by two cones that a force presses into each other. The wedge makes the
torque larger than that of a flat disk.

**Assumptions:** the pressure is the same everywhere on the cones, which do not wear. The friction depends
neither on speed nor on temperature.

**Equations:** torque = friction \* F/sin(half\_angle) \* 2/3 \* (outer^3 - inner^3)/(outer^2 - inner^2) while the clutch
slips. At rest, static\_friction takes the place of friction. A negative F counts as zero.
Energy: makes heat of torque times slip speed, and none while it is locked.
Limits: at least one of the shafts needs an inertia. A real clutch whose half\_angle is below the angle of friction sticks after F has
gone; this one opens.
The default values are typical of an industrial clutch with a dry lining.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `F` | `N` | Force along the axis, F |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `drag` | `0` | `N*m*s/rad` | Viscous drag between the surfaces, also if they are open |
| `outer` | `110` | `mm` | Largest radius of the lining |
| `inner` | `90` | `mm` | Smallest radius of the lining |
| `half_angle` | `12.5` | `deg` | Angle between the cone and its axis |
| `friction` | `0.3` |  | Friction coefficient while slipping |
| `static_friction` | `0.35` |  | Friction coefficient at rest |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `slipping` |  |  | Oil or heat took a part of the friction of the lining |
| `slipping.share` | `0.4` |  | Friction that is left, as a share |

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

Equations from `driveline.friction_pair`:

```scape
branches
    t : R.t -> C.t;
end

intermediates(ExternalAccess = observe)
    hold_ahead = {0, 'N*m'};              % Largest torque at rest if R wants to go ahead
    hold_behind = {0, 'N*m'};             % Largest torque at rest if R wants to fall behind
    slide_ahead = {0, 'N*m'};             % Torque while R is faster
    slide_behind = {0, 'N*m'};            % Torque while R is slower
    turned_ahead = slide_ahead;           % Torque if R breaks loose to fall behind, but goes ahead
    turned_behind = slide_behind;         % Torque if R breaks loose to go ahead, but falls behind
    turning = tanh(w / {0.01, 'rad/s'});  % Direction of the slip at the start
end

equations
    assert(drag >= {0, 'N*m*s/rad'}, 'drag must be 0 N*m*s/rad or greater');
    w == R.w - C.w;
    heat == t * w;
end

modecharts(ExternalAccess = observe)
    surface = modechart
        modes
            mode START  % Only for finding out how the run begins
                equations
                    t == ((slide_ahead + slide_behind) / 2 + (slide_ahead - slide_behind) / 2 * turning) * turning + drag * w;
                end
            end
            mode LOCKED
                equations
                    w == {0, 'rad/s'};
                end
            end
            mode AHEAD
                equations
                    t == slide_ahead + drag * w;
                end
            end
            mode BEHIND
                equations
                    t == -slide_behind + drag * w;
                end
            end
            mode LEAVING_AHEAD  % Broken loose, but hardly faster yet
                equations
                    t == slide_ahead + drag * w;
                end
            end
            mode LEAVING_BEHIND  % Broken loose, but hardly slower yet
                equations
                    t == -slide_behind + drag * w;
                end
            end
            mode TURNED_AHEAD  % Broken loose to fall behind, but hardly ahead
                equations
                    t == turned_ahead + drag * w;
                end
            end
            mode TURNED_BEHIND  % Broken loose to go ahead, but hardly behind
                equations
                    t == -turned_behind + drag * w;
                end
            end
        end
        transitions
            % Speeds below 1e-9 rad/s are only rounding errors. A slip that was larger
            % ends exactly at zero: if it ended later, the surfaces would have to stop
            % the rest of it at once, which a heavy shaft can make too hard for them.
            START -> AHEAD : w > {1e-9, 'rad/s'};
            START -> BEHIND : w < {-1e-9, 'rad/s'};
            START -> LOCKED : w >= {-1e-9, 'rad/s'};
            LOCKED -> LEAVING_AHEAD : t > hold_ahead;
            LOCKED -> LEAVING_BEHIND : t < -hold_behind;
            LEAVING_AHEAD -> AHEAD : w > {1e-9, 'rad/s'};
            LEAVING_AHEAD -> TURNED_BEHIND : w < {-1e-9, 'rad/s'};
            LEAVING_BEHIND -> BEHIND : w < {-1e-9, 'rad/s'};
            LEAVING_BEHIND -> TURNED_AHEAD : w > {1e-9, 'rad/s'};
            % Friction that depends on the load can allow two accelerations, and the one
            % that was found first can have the wrong direction.
            TURNED_AHEAD -> AHEAD : w > {1e-6, 'rad/s'};
            TURNED_AHEAD -> BEHIND : w < {-1e-9, 'rad/s'};
            TURNED_BEHIND -> BEHIND : w < {-1e-6, 'rad/s'};
            TURNED_BEHIND -> AHEAD : w > {1e-9, 'rad/s'};
            AHEAD -> LOCKED : w < {0, 'rad/s'};
            BEHIND -> LOCKED : w > {0, 'rad/s'};
        end
    end
end
```

Equations:

```scape
intermediates(ExternalAccess = observe)
    pressed = max(F, {0, 'N'}) / sin(half_angle) * 2 / 3 * (outer^3 - inner^3) / (outer^2 - inner^2);  % Force between the cones times its radius
end

equations
    assert(inner >= {0, 'm'} && outer > inner, 'inner must be 0 m or greater, and outer must be greater');
    assert(half_angle > {0, 'deg'} && half_angle <= {90, 'deg'}, 'half_angle must be greater than 0 deg and at most 90 deg');
    assert(friction > 0, 'friction must be greater than 0');
    assert(static_friction >= friction, 'static_friction must be friction or greater');
end

faults
    fault slipping
        % Oil or heat took a part of the friction of the lining
        parameters
            share = 0.4;  % Friction that is left, as a share
        end
        changes
            friction = friction * (1 - (1 - share) * severity);
            static_friction = static_friction * (1 - (1 - share) * severity);
        end
        equations
            assert(share > 0 && share <= 1, 'share must be greater than 0 and at most 1');
        end
    end
end
```

## `disk_clutch`

Disk clutch
Connects two shafts by friction disks that a signal presses together.

**Assumptions:** the friction does not depend on speed or temperature and the
disks do not wear. The torque follows the signal at once.

**Equations:** with u as the signal, limited to the range from 0 to 1, the disks
stay locked up to the torque capacity \* u and pass on
slip\_share \* capacity \* u while they slip. For a clutch with n surfaces of
the outer radius Ro and the inner radius Ri, pressed by F, the capacity is
mu \* F \* n \* 2/3 \* (Ro^3 - Ri^3)/(Ro^2 - Ri^2).
Energy: makes heat of torque times slip speed, and none while it is locked.
Limits: at least one of the shafts needs an inertia.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | How far it is closed, from 0 to 1, u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `drag` | `0` | `N*m*s/rad` | Viscous drag between the surfaces, also if they are open |
| `capacity` | `300` | `N*m` | Torque that the closed clutch holds at rest |
| `slip_share` | `0.8` |  | Torque while slipping, relative to that at rest |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `slipping` |  |  | Oil or heat took a part of the friction of the lining |
| `slipping.share` | `0.4` |  | Torque that is left, as a share |
| `stuck` |  |  | It stays as far closed as it is |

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

Equations from `driveline.friction_pair`:

```scape
branches
    t : R.t -> C.t;
end

intermediates(ExternalAccess = observe)
    hold_ahead = {0, 'N*m'};              % Largest torque at rest if R wants to go ahead
    hold_behind = {0, 'N*m'};             % Largest torque at rest if R wants to fall behind
    slide_ahead = {0, 'N*m'};             % Torque while R is faster
    slide_behind = {0, 'N*m'};            % Torque while R is slower
    turned_ahead = slide_ahead;           % Torque if R breaks loose to fall behind, but goes ahead
    turned_behind = slide_behind;         % Torque if R breaks loose to go ahead, but falls behind
    turning = tanh(w / {0.01, 'rad/s'});  % Direction of the slip at the start
end

equations
    assert(drag >= {0, 'N*m*s/rad'}, 'drag must be 0 N*m*s/rad or greater');
    w == R.w - C.w;
    heat == t * w;
end

modecharts(ExternalAccess = observe)
    surface = modechart
        modes
            mode START  % Only for finding out how the run begins
                equations
                    t == ((slide_ahead + slide_behind) / 2 + (slide_ahead - slide_behind) / 2 * turning) * turning + drag * w;
                end
            end
            mode LOCKED
                equations
                    w == {0, 'rad/s'};
                end
            end
            mode AHEAD
                equations
                    t == slide_ahead + drag * w;
                end
            end
            mode BEHIND
                equations
                    t == -slide_behind + drag * w;
                end
            end
            mode LEAVING_AHEAD  % Broken loose, but hardly faster yet
                equations
                    t == slide_ahead + drag * w;
                end
            end
            mode LEAVING_BEHIND  % Broken loose, but hardly slower yet
                equations
                    t == -slide_behind + drag * w;
                end
            end
            mode TURNED_AHEAD  % Broken loose to fall behind, but hardly ahead
                equations
                    t == turned_ahead + drag * w;
                end
            end
            mode TURNED_BEHIND  % Broken loose to go ahead, but hardly behind
                equations
                    t == -turned_behind + drag * w;
                end
            end
        end
        transitions
            % Speeds below 1e-9 rad/s are only rounding errors. A slip that was larger
            % ends exactly at zero: if it ended later, the surfaces would have to stop
            % the rest of it at once, which a heavy shaft can make too hard for them.
            START -> AHEAD : w > {1e-9, 'rad/s'};
            START -> BEHIND : w < {-1e-9, 'rad/s'};
            START -> LOCKED : w >= {-1e-9, 'rad/s'};
            LOCKED -> LEAVING_AHEAD : t > hold_ahead;
            LOCKED -> LEAVING_BEHIND : t < -hold_behind;
            LEAVING_AHEAD -> AHEAD : w > {1e-9, 'rad/s'};
            LEAVING_AHEAD -> TURNED_BEHIND : w < {-1e-9, 'rad/s'};
            LEAVING_BEHIND -> BEHIND : w < {-1e-9, 'rad/s'};
            LEAVING_BEHIND -> TURNED_AHEAD : w > {1e-9, 'rad/s'};
            % Friction that depends on the load can allow two accelerations, and the one
            % that was found first can have the wrong direction.
            TURNED_AHEAD -> AHEAD : w > {1e-6, 'rad/s'};
            TURNED_AHEAD -> BEHIND : w < {-1e-9, 'rad/s'};
            TURNED_BEHIND -> BEHIND : w < {-1e-6, 'rad/s'};
            TURNED_BEHIND -> AHEAD : w > {1e-9, 'rad/s'};
            AHEAD -> LOCKED : w < {0, 'rad/s'};
            BEHIND -> LOCKED : w > {0, 'rad/s'};
        end
    end
end
```

Equations:

```scape
intermediates(ExternalAccess = observe)
    pressed = min(max(u, 0), 1);  % The signal within its range
end

equations
    assert(capacity > {0, 'N*m'}, 'capacity must be greater than 0 N*m');
    assert(slip_share > 0 && slip_share <= 1, 'slip_share must be greater than 0 and at most 1');
end

faults
    fault slipping
        % Oil or heat took a part of the friction of the lining
        parameters
            share = 0.4;  % Torque that is left, as a share
        end
        changes
            capacity = capacity * (1 - (1 - share) * severity);
        end
        equations
            assert(share > 0 && share <= 1, 'share must be greater than 0 and at most 1');
        end
    end
    fault stuck
        % It stays as far closed as it is
        changes
            pressed = frozen(pressed);
        end
    end
end
```

## `dog_clutch`

Dog clutch
Connects two shafts by teeth that enter each other. It passes on any torque without slip or heat, but closes only if both
shafts turn almost equally fast.

**Assumptions:** the teeth enter and leave at once. Those of an open clutch that touch without entering rub no more than drag says.

**Equations:** if the signal u is above 0.5, the clutch closes at the first moment at which its slip is below
slip\_limit and the teeth stand before gaps, that is, when the angle between the shafts is within play/2 of a
multiple of 360 deg/dogs. Then the teeth have the play, and beyond it each flank is a
spring with a damper. If u is below 0.5, the clutch opens as soon as the torque is below release.
Energy: stores the energy of the flanks and makes heat in their dampers and of the drag. What is left in the flanks when
the clutch opens is lost.
Limits: shafts that stand with tooth before tooth do not connect until one of them turns a little.
The default values are typical of a gear box for a car.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | Closes the clutch if above 0.5, u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `dogs` | `6` |  | Number of teeth |
| `play` | `4` | `deg` | Angle that the closed clutch can turn freely |
| `slip_limit` | `5` | `rad/s` | Largest slip at which the teeth enter |
| `release` | `20` | `N*m` | Largest torque at which the teeth can be pulled apart |
| `stiffness` | `5e4` | `N*m/rad` | Stiffness of the flanks |
| `damping` | `20` | `N*m*s/rad` | Damping of the flanks |
| `soft` | `0.1` | `mrad` | Depth over which the flanks begin to press |
| `drag` | `0` | `N*m*s/rad` | Viscous drag, also if the clutch is open |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `angle` | `0` | `rad` | Angle of R relative to C; 0 with teeth in the middle of gaps |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |
| `pressing` | `0` | `N*m` | Part of it that the flanks pass on |
| `squeezed` | `0` | `J` | Energy of the flanks |
| `rubbed` | `0` | `W` | Power of their dampers |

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
    warmth = rubbed + drag * w^2;
end

equations
    assert(dogs >= 1 && floor(dogs) == dogs, 'dogs must be a whole number, 1 or greater');
    assert(play > {0, 'deg'} && play < {180, 'deg'} / dogs, 'play must be greater than 0 deg and less than half of the way from tooth to tooth');
    assert(slip_limit > {0, 'rad/s'}, 'slip_limit must be greater than 0 rad/s');
    assert(release > {0, 'N*m'}, 'release must be greater than 0 N*m');
    assert(stiffness > {0, 'N*m/rad'}, 'stiffness must be greater than 0 N*m/rad');
    assert(damping >= {0, 'N*m*s/rad'}, 'damping must be 0 N*m*s/rad or greater');
    assert(soft > {0, 'rad'}, 'soft must be greater than 0 rad');
    assert(drag >= {0, 'N*m*s/rad'}, 'drag must be 0 N*m*s/rad or greater');
    w == R.w - C.w;
    der(angle) == w;
    t == pressing + drag * w;
    heat == warmth;
end

modecharts(ExternalAccess = observe)
    teeth = modechart
        modes
            mode OPEN
                equations
                    pressing == {0, 'N*m'};
                    squeezed == {0, 'J'};
                    rubbed == {0, 'W'};
                end
            end
            mode CLOSED
                entry
                    gap = round(angle / pitch);
                end
                equations
                    let
                        [push, stored, lost] = driveline.contact(angle - gap * pitch, w, play, stiffness, damping, soft);
                    in
                        pressing == push;
                        squeezed == stored;
                        rubbed == lost;
                    end
                end
            end
        end
        transitions
            OPEN -> CLOSED : u > 0.5 && abs(w) < slip_limit && cos(dogs * angle) > cos(dogs * play / 2);
            CLOSED -> OPEN : u < 0.5 && abs(t) < release;
        end
    end
end
```

## `freewheel`

Freewheel
A clutch that lets C run ahead of R but never lets R run ahead of C.

**Assumptions:** it grips at once and without play, and has no largest torque.

**Equations:** with w as the speed of R relative to C, t = drag \* w as long as
w is negative. Once R has caught up, w = 0 holds until the torque from R to C
would become negative.
Energy: makes heat of drag \* w^2 while it runs free, and none while it grips.
Limits: the run must not start with R ahead of C.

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
| `drag` | `0.001` | `N*m*s/rad` | Viscous drag while it runs free |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |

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

equations
    assert(drag >= {0, 'N*m*s/rad'}, 'drag must be 0 N*m*s/rad or greater');
    w == R.w - C.w;
    heat == t * w;
end

equations(Initial = true)
    assert(w <= {1e-9, 'rad/s'}, 'R must not be ahead of C at the start');
end

modecharts(ExternalAccess = observe)
    rollers = modechart
        modes
            mode FREE
                equations
                    t == drag * w;
                end
            end
            mode GRIPPING
                equations
                    w == {0, 'rad/s'};
                end
            end
        end
        transitions
            FREE -> GRIPPING : w > {1e-9, 'rad/s'};
            GRIPPING -> FREE : t < {0, 'N*m'};
        end
    end
end
```
