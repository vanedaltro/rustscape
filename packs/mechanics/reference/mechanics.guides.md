<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# mechanics.guides

## `damped_stop`

Damped stop
A plunger in oil that catches a moving mass softly at the end of its way, and then comes out again by a spring.

**Assumptions:** the plunger has no mass, and the oil is not compressed. What arrives only touches the plunger, so
it can leave again at any time.

**Equations:** x is the way of R toward C beyond the plunger at rest, and y the way of the plunger. While they
touch, y = x. The force is return\_preload + return\_rate \* y plus that of the oil: damping \* der(y)^2/(1 -
y/stroke) on the way in, and return\_damping \* der(y) on the way out. The holes for the oil close along the way,
so that a mass slows down evenly if damping = mass/(2 stroke). After stroke, the plunger meets a bottom with
bottom\_stiffness and bottom\_damping. If R goes away faster than the plunger comes out, they part.
Energy: stores that of the spring and of the bottom, and makes heat in the oil.
Limits: x at the start is negative if R is still away. If R already presses the plunger, y starts with the same
value. The holes keep one twentieth of their size at the end.
mechanics.data\_sheets.damped\_stop gives the damping for a mass that is also pushed.
The default values are typical of a small stop for 20 kg.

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
| `stroke` | `25` | `mm` | Way of the plunger |
| `damping` | `400` | `N*s^2/m^2` | Force of the oil for the square of the speed, at the beginning of the way |
| `return_rate` | `600` | `N/m` | Rate of the spring |
| `return_preload` | `10` | `N` | Force of the spring at the beginning of the way |
| `return_damping` | `200` | `N*s/m` | Damping of the way out |
| `bottom_stiffness` | `1e7` | `N/m` | Stiffness at the end of the way |
| `bottom_damping` | `5000` | `N*s/m` | Damping at the end of the way |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `0` | `m` | Way of R toward C, zero where it meets the plunger at rest |
| `y` | `0` | `m` | Way of the plunger |
| `v` | `0` | `m/s` | Speed of R relative to C |
| `u` | `0` | `m/s` | Speed of the plunger |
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

Equations:

```scape
branches
    f : R.f -> C.f;
end

intermediates(Access = private)
    soft = {0.01, 'mm'};
    out = {0.01, 'mm'};  % Way on which the preload of the spring begins, so that the plunger comes to rest
    spring = return_rate * y + return_preload * (if y < out, y / out else 1 end);
    oil = if nozc(u) > {0, 'm/s'}, damping * u^2 / max(1 - y / stroke, 0.05) else return_damping * u end;
    resisting = spring + oil + mechanics.contact_push(y - stroke, u, bottom_stiffness, bottom_damping, soft);
end

intermediates(Access = private, Energy = stored)
    kept = return_rate * y^2 / 2 + return_preload * (if y < out, y^2 / out / 2 else y - out / 2 end) + mechanics.contact_energy(y - stroke, bottom_stiffness, soft);
end

intermediates(Access = private, Energy = lost)
    warmth = oil * u + mechanics.contact_loss(y - stroke, u, bottom_stiffness, bottom_damping, soft);
end

equations
    assert(stroke > {0, 'm'}, 'stroke must be greater than 0 mm');
    assert(damping >= {0, 'N*s^2/m^2'}, 'damping must be 0 N*s^2/m^2 or greater');
    assert(return_rate >= {0, 'N/m'}, 'return_rate must be 0 N/m or greater');
    assert(return_preload > {0, 'N'}, 'return_preload must be greater than 0 N');
    assert(return_damping > {0, 'N*s/m'}, 'return_damping must be greater than 0 N*s/m');
    assert(bottom_stiffness > {0, 'N/m'}, 'bottom_stiffness must be greater than 0 N/m');
    assert(bottom_damping >= {0, 'N*s/m'}, 'bottom_damping must be 0 N*s/m or greater');
    v == R.v - C.v;
    der(x) == v;
    der(y) == u;
    heat == warmth;
end

equations(Initial = true)
    assert(x <= y + {1, 'nm'}, 'R is beyond the plunger: y must start with the value of x');
end

modecharts(ExternalAccess = observe)
    contact = modechart
        modes
            mode APART
                equations
                    f == {0, 'N'};
                    resisting == {0, 'N'};
                end
            end
            mode TOUCHING
                equations
                    f == resisting;
                    u == v;
                end
            end
        end
        transitions
            APART -> TOUCHING : x >= y && v > u;
            TOUCHING -> APART : f < {0, 'N'};
        end
    end
end
```

## `linear_guide`

Linear guide
A carriage R on a rail C, whose friction grows with the load across the rail.

**Assumptions:** friction does not depend on the way, and the carriage does not jam. Its mass is a separate part.

**Equations:** while it slides, the friction is friction \* (abs(load) + preload) + seal + viscous \* v. At rest it
holds up to static\_friction \* (abs(load) + preload) + seal exactly, without creeping.
Energy: makes heat of friction times speed, and none at rest.
Limits: R or C needs a mass. The input load is the force across the rail in either direction. A crank that
starts exactly at a dead point cannot start against a guide that holds: begin a little beside it, or take model
= foundation.enum.friction\_model.smooth, with which the friction fades out below slow, so a loaded carriage
creeps.
The default values are typical of a guide with rolling balls; for one that slides on oil take a friction near
0.1.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `R` | `foundation.mechanical.translational.translational` | R |
| `C` | `foundation.mechanical.translational.translational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `load` | `N` | Force across the rail, load |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `friction` | `0.004` |  | Friction coefficient while sliding |
| `static_friction` | `0.006` |  | Friction coefficient at rest |
| `preload` | `500` | `N` | Force between carriage and rail without a load |
| `seal` | `5` | `N` | Friction of the seals |
| `viscous` | `10` | `N*s/m` | Drag of the grease |
| `model` | `foundation.enum.friction_model.modechart` | `foundation.enum.friction_model`: `smooth`, `modechart` | Behaviour at rest |
| `slow` | `1` | `mm/s` | Speed below which the friction fades out (smooth) |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `v` | `0` | `m/s` | Speed of the carriage relative to the rail |
| `f` | `0` | `N` | Force from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | Dirt or missing grease makes the friction larger |
| `worn.factor` | `5` |  | Friction coefficients relative to those before |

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

intermediates(ExternalAccess = observe)
    slides = friction * (abs(load) + preload) + seal;        % Friction while sliding
    holds = static_friction * (abs(load) + preload) + seal;  % Largest friction at rest
end

equations
    assert(friction >= 0, 'friction must be 0 or greater');
    assert(static_friction >= friction, 'static_friction must be friction or greater');
    assert(preload >= {0, 'N'}, 'preload must be 0 N or greater');
    assert(seal >= {0, 'N'}, 'seal must be 0 N or greater');
    assert(viscous >= {0, 'N*s/m'}, 'viscous must be 0 N*s/m or greater');
    assert(slow > {0, 'm/s'}, 'slow must be greater than 0 mm/s');
    v == R.v - C.v;
    heat == f * v;
end

if model == foundation.enum.friction_model.smooth
    equations
        f == slides * tanh(v / slow) + viscous * v;
    end
else
    modecharts(ExternalAccess = observe)
        surface = modechart
            modes
                mode START  % Only for finding out how the run begins
                    equations
                        f == slides * tanh(v / slow) + viscous * v;
                    end
                end
                mode STUCK
                    equations
                        v == {0, 'm/s'};
                    end
                end
                mode LEAVING_FORWARD  % Broken loose, but hardly moving yet
                    equations
                        f == slides + viscous * v;
                    end
                end
                mode LEAVING_BACKWARD
                    equations
                        f == -slides + viscous * v;
                    end
                end
                mode FORWARD
                    equations
                        f == slides + viscous * v;
                    end
                end
                mode BACKWARD
                    equations
                        f == -slides + viscous * v;
                    end
                end
            end
            transitions
                % Speeds below 1e-10 m/s are only rounding errors.
                START -> FORWARD : v > {1e-10, 'm/s'};
                START -> BACKWARD : v < {-1e-10, 'm/s'};
                START -> STUCK : v >= {-1e-10, 'm/s'};
                STUCK -> LEAVING_FORWARD : f > holds;
                STUCK -> LEAVING_BACKWARD : f < -holds;
                % A crank takes the slide through its dead point at once, and then on in the other direction.
                LEAVING_FORWARD -> FORWARD : v > {1e-10, 'm/s'};
                LEAVING_FORWARD -> BACKWARD : v < {-1e-10, 'm/s'};
                LEAVING_BACKWARD -> BACKWARD : v < {-1e-10, 'm/s'};
                LEAVING_BACKWARD -> FORWARD : v > {1e-10, 'm/s'};
                FORWARD -> STUCK : v < {-1e-10, 'm/s'};
                BACKWARD -> STUCK : v > {1e-10, 'm/s'};
            end
        end
    end
end

faults
    fault worn
        % Dirt or missing grease makes the friction larger
        parameters
            factor = 5;  % Friction coefficients relative to those before
        end
        changes
            friction = friction * (1 + (factor - 1) * severity);
            static_friction = static_friction * (1 + (factor - 1) * severity);
        end
        equations
            assert(factor >= 0, 'factor must be 0 or more');
        end
    end
end
```
