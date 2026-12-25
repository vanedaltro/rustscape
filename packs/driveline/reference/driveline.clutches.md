<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.clutches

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
            LEAVING_AHEAD -> BEHIND : w < {-1e-9, 'rad/s'};
            LEAVING_BEHIND -> BEHIND : w < {-1e-9, 'rad/s'};
            LEAVING_BEHIND -> AHEAD : w > {1e-9, 'rad/s'};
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
