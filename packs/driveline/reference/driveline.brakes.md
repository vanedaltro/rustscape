<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.brakes

## `band_brake`

Band brake
A band around a drum, fixed at one end and pulled at the other. The drum turns
with R, and C is the frame. If the drum turns forward, it pulls the band tight
itself.

**Assumptions:** the band is thin and flexible, touches the whole angle wrap,
and has no weight.

**Equations:** the tension grows along the band by the factor exp(friction \* wrap),
which is the rope formula of Euler and Eytelwein. With F at the pulled end, the
torque is F \* radius \* (exp(friction \* wrap) - 1) forward and
F \* radius \* (1 - exp(-friction \* wrap)) backward. At rest static\_friction takes the
place of friction. A negative F counts as zero.
Energy: makes heat of torque times speed, and none while it holds.
Limits: the drum needs an inertia.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `F` | `N` | Force at the pulled end, F |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `drag` | `0` | `N*m*s/rad` | Viscous drag between the surfaces, also if they are open |
| `radius` | `0.1` | `m` | Radius of the drum |
| `wrap` | `270` | `deg` | Angle that the band touches |
| `friction` | `0.12` |  | Friction coefficient while slipping |
| `static_friction` | `0.15` |  | Friction coefficient at rest |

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
    pull = max(F, {0, 'N'});  % The force that acts on the band
end

equations
    assert(radius > {0, 'm'}, 'radius must be greater than 0 m');
    assert(wrap > {0, 'deg'}, 'wrap must be greater than 0 deg');
    assert(friction > 0, 'friction must be greater than 0');
    assert(static_friction >= friction, 'static_friction must be friction or greater');
end
```

## `disk_brake`

Disk brake
Two pads that a hydraulic pressure pushes against a disk. The disk turns with
R, and C is the calliper.

**Assumptions:** both pads press alike, the friction depends neither on speed nor
on temperature, and nothing wears.

**Equations:** torque = 2 \* friction \* p \* piston\_area \* radius while the disk
slips. At rest the brake holds hold\_share times as much. A negative
pressure counts as zero.
Energy: makes heat of torque times speed, and none while it holds.
Limits: the disk needs an inertia.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `p` | `bar` | Pressure in the calliper, p |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `drag` | `0` | `N*m*s/rad` | Viscous drag between the surfaces, also if they are open |
| `piston_area` | `20` | `cm^2` | Area of the pistons on one side |
| `radius` | `0.12` | `m` | Mean radius at which the pads act |
| `friction` | `0.4` |  | Friction coefficient of a slipping pad |
| `hold_share` | `1.1` |  | Torque at rest relative to that while slipping |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `slipping` |  |  | Oil or heat took a part of the friction of the lining |
| `slipping.share` | `0.4` |  | Friction that is left, as a share |
| `stuck` |  |  | The pistons stay pressed as they are |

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
    braking = 2 * friction * max(p, {0, 'bar'}) * piston_area * radius;  % Torque of a slipping disk
end

equations
    assert(piston_area > {0, 'm^2'}, 'piston_area must be greater than 0 m^2');
    assert(radius > {0, 'm'}, 'radius must be greater than 0 m');
    assert(friction > 0, 'friction must be greater than 0');
    assert(hold_share >= 1, 'hold_share must be 1 or greater');
end

faults
    fault slipping
        % Oil or heat took a part of the friction of the lining
        parameters
            share = 0.4;  % Friction that is left, as a share
        end
        changes
            friction = friction * (1 - (1 - share) * severity);
        end
        equations
            assert(share > 0 && share <= 1, 'share must be greater than 0 and at most 1');
        end
    end
    fault stuck
        % The pistons stay pressed as they are
        changes
            braking = frozen(braking);
        end
    end
end
```
