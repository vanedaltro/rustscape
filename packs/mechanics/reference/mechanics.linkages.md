<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# mechanics.linkages

## `cam`

Cam with follower
A disk that lifts a follower while it turns. The follower only lies on it, so it lifts off if the cam falls away
too quickly.

**Assumptions:** cam and follower touch in an elastic contact without friction or mass. profile is the way of a
follower that never lifts off, so the shape of the roller is already in it.

**Equations:** from angle = 0 the cam lifts by lift during the angle rise, stays there during dwell, comes down
during fall, and rests for the remainder of the turn. With s from 0 to 1, cycloidal motion is s - sin(2 pi s)/(2
pi), harmonic motion (1 - cos(pi s))/2 and the polynomial 10 s^3 - 15 s^4 + 6 s^5. The contact presses with
stiffness \* depth + damping \* der(depth), blended in over the depth soft, where depth = profile - x; it never
pulls. The torque on the shaft that balances it is this force times the slope of the profile.
Energy: stores that of the contact, and makes heat of its damping.
Limits: the follower needs a mass and something that presses it on, such as a mechanics.springs.coil\_spring or
its weight. x at the start must not be far inside the cam. If the follower bounces, the run becomes slow. The
side force on the guide is not computed.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `S` | `foundation.mechanical.rotational.rotational` | S |
| `P` | `foundation.mechanical.translational.translational` | P |
| `G` | `foundation.mechanical.translational.translational` | G |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `lift` | `10` | `mm` | Way of the follower |
| `rise` | `90` | `deg` | Angle on which it is lifted |
| `dwell` | `30` | `deg` | Angle on which it stays lifted |
| `fall` | `90` | `deg` | Angle on which it comes down |
| `law` | `mechanics.linkages.motion.cycloidal` | [`mechanics.linkages.motion`](mechanics.linkages.md#motion): `cycloidal`, `harmonic`, `polynomial` | Kind of the motion |
| `stiffness` | `5e6` | `N/m` | Stiffness of the contact |
| `damping` | `2000` | `N*s/m` | Damping of the contact |
| `soft` | `5` | `um` | Depth over which the force is blended in |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `angle` | `0` | `rad` | Angle of the shaft |
| `x` | `0` | `m` | Position of the follower, zero on the base circle |
| `w` | `0` | `rad/s` | Speed of the shaft |
| `v` | `0` | `m/s` | Speed of the follower relative to the frame |
| `t` | `0` | `N*m` | Torque on the shaft |
| `f` | `0` | `N` | Force on the follower from outside |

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
    t : S.t -> *;
    f : P.f -> G.f;
end

intermediates(Access = private)
    place = mod(angle, 2 * pi);
    up = place / rise;
    down = (place - rise - dwell) / fall;
end

intermediates(ExternalAccess = observe)
    % Position of a follower that lies on the cam, and its way for a small turn
    profile = lift * (if place < rise, raised(up, law) elseif place < rise + dwell, 1 ...
        elseif place < rise + dwell + fall, 1 - raised(down, law) else 0 end);
    slope = lift * (if place < rise, raised_slope(up, law) / rise elseif place < rise + dwell, 0 ...
        elseif place < rise + dwell + fall, -raised_slope(down, law) / fall else 0 end);
    depth = profile - x;  % How far the contact is pressed; negative if the follower has lifted off
end

intermediates(Access = private, Energy = stored)
    kept = mechanics.contact_energy(depth, stiffness, soft);
end

intermediates(Access = private, Energy = lost)
    warmth = mechanics.contact_loss(depth, slope * w - v, stiffness, damping, soft);
end

equations
    assert(lift > {0, 'm'}, 'lift must be greater than 0 mm');
    assert(rise > {0, 'deg'} && fall > {0, 'deg'}, 'rise and fall must be greater than 0 deg');
    assert(dwell >= {0, 'deg'}, 'dwell must be 0 deg or greater');
    assert(rise + dwell + fall <= {360, 'deg'}, 'rise, dwell and fall must not be more than 360 deg together');
    assert(stiffness > {0, 'N/m'}, 'stiffness must be greater than 0 N/m');
    assert(damping >= {0, 'N*s/m'}, 'damping must be 0 N*s/m or greater');
    assert(soft > {0, 'm'}, 'soft must be greater than 0 mm');
    w == S.w;
    v == P.v - G.v;
    der(angle) == w;
    der(x) == v;
    f == -mechanics.contact_push(depth, slope * w - v, stiffness, damping, soft);
    t == -slope * f;
    heat == warmth;
end
```

## `four_bar`

Four-bar linkage
A crank and a rocker that a coupler joins. Depending on the lengths, a turning crank makes the rocker swing or
turn unevenly.

**Assumptions:** the links are stiff and have no mass or play, the joints have no friction, and both bearings are
fixed.

**Equations:** the bearing of the crank S lies at zero and that of the rocker O at the distance frame. The angles of
both are counted from the line between the bearings. The coupler keeps its length, which gives the angle of the
rocker, turned, and by its rate the ratio moved = w\_O/w. The torques follow from t\_S = -moved \* t\_O. Both are
positive if they act on the linkage.
Energy: passes on all of it at each moment.
Limits: the same lengths fit together in two ways. Seen from the bearing of the rocker, its pin lies clockwise
of the pin of the crank, or counter-clockwise if crossed is true. The run stops where coupler and rocker come
into line, because S cannot turn any further there. After F. Grashof the crank turns all around if it is the
shortest link, and it and the longest one together are shorter than the other two. If O drives, crank and
coupler in line are a dead point, which only an inertia on S passes.

| Node | Domain | Meaning |
| --- | --- | --- |
| `S` | `foundation.mechanical.rotational.rotational` | S |
| `O` | `foundation.mechanical.rotational.rotational` | O |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `crank` | `40` | `mm` | Length of the crank at S |
| `coupler` | `120` | `mm` | Length of the coupler |
| `rocker` | `80` | `mm` | Length of the rocker at O |
| `frame` | `100` | `mm` | Distance between both bearings |
| `crossed` | `false` | `true or false` | Take the second way in which the links fit together? |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `angle` | `0` | `rad` | Angle of the shaft S |
| `w` | `0` | `rad/s` | Speed of S |
| `w_O` | `0` | `rad/s` | Speed of O |
| `t_S` | `0` | `N*m` | Torque on S |
| `t_O` | `0` | `N*m` | Torque on O |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `broken` |  |  | A pin is broken, so both shafts turn by themselves |
| `broken.drag` | `1e-6` | `N*m*s/rad` | What still holds loose ends, for the slip at O |

Equations from `mechanics.linkages.turned_shaft`:

```scape
branches
    t_S : S.t -> *;
    t_O : O.t -> *;
end

intermediates(ExternalAccess = observe)
    moved = 0;  % Speed of O relative to that of S
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = {0, 'W'};
end

equations
    w == S.w;
    w_O == O.w;
    der(angle) == w;
    joint : w_O == moved * w;
    t_S == -moved * t_O;
end

faults
    fault broken
        % A pin is broken, so both shafts turn by themselves
        parameters
            drag = {1e-6, 'N*m*s/rad'};  % What still holds loose ends, for the slip at O
        end
        changes
            warmth = drag * (w_O - moved * w)^2;
        end
        equations
            assert(drag >= {0, 'N*m*s/rad'}, 'drag must be 0 N*m*s/rad or more');
            joint : t_O == drag * (w_O - moved * w);
        end
    end
end
```

Equations:

```scape
intermediates(Access = private)
    % Position of the pin of the crank, and its distance from the bearing of the rocker
    a_x = crank * cos(angle);
    a_y = crank * sin(angle);
    far = sqrt((a_x - frame)^2 + a_y^2);
    % With a crank shorter than the frame this direction swings around 180 degrees, with a longer one it turns with
    % the crank.
    towards = if crank < frame, pi - atan2(a_y, frame - a_x) ...
        else angle + atan2(frame * sin(angle), crank - frame * cos(angle)) end;
    inside = (rocker^2 + far^2 - coupler^2) / (2 * rocker * far);
    corner = acos(min(max(inside, 1e-9 - 1), 1 - 1e-9));
    c_x = rocker * cos(turned);
    c_y = rocker * sin(turned);
    reach_x = a_x - frame - c_x;
    reach_y = a_y - c_y;
end

intermediates(ExternalAccess = observe)
    turned = towards + (if crossed, corner else -corner end);  % Angle of the rocker
end

equations
    assert(crank > {0, 'm'}, 'crank must be greater than 0 mm');
    assert(coupler > {0, 'm'}, 'coupler must be greater than 0 mm');
    assert(rocker > {0, 'm'}, 'rocker must be greater than 0 mm');
    assert(frame > {0, 'm'}, 'frame must be greater than 0 mm');
    assert(abs(crank - frame) > 1e-6 * frame, 'crank and frame must have different lengths');
    assert(2 * max(max(crank, coupler), max(rocker, frame)) < crank + coupler + rocker + frame, ...
        'the longest link must be shorter than the other three together');
    assert(abs(inside) < 1 - 1e-9, 'the links do not reach each other at this angle');
end
```

## `geneva`

Geneva drive
A pin on a driver that enters the slots of a wheel one after the other. The wheel makes one step for each turn
of the driver and stands still between them.

**Assumptions:** pin and slots are stiff and have no mass, play or friction. The pin enters and leaves along the
slot, so the wheel starts and stops without a shock. Between the steps the driver holds the wheel with its rim.

**Equations:** with ratio = sin(180 deg/slots) as the length of the driver relative to the distance of the axes, and
near as the angle of the driver from the middle of a step, the wheel has turned by atan(ratio \* sin(near)/(1 -
ratio \* cos(near))) from the middle of this step. It moves while abs(near) is less than 90 deg - 180 deg/slots.
moved is its rate for each turn of the driver, and t\_S = -moved \* t\_O. The wheel turns against the driver.
Energy: passes on all of it at each moment.
Limits: the acceleration of the wheel jumps when the pin enters and leaves. angle is 0 in the middle of a step,
and 180 deg, as at the start, in the middle of a rest.

| Node | Domain | Meaning |
| --- | --- | --- |
| `S` | `foundation.mechanical.rotational.rotational` | S |
| `O` | `foundation.mechanical.rotational.rotational` | O |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `slots` | `6` |  | Slots of the wheel |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `angle` | `0` | `deg` | Angle of the shaft S |
| `w` | `0` | `rad/s` | Speed of S |
| `w_O` | `0` | `rad/s` | Speed of O |
| `t_S` | `0` | `N*m` | Torque on S |
| `t_O` | `0` | `N*m` | Torque on O |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `broken` |  |  | A pin is broken, so both shafts turn by themselves |
| `broken.drag` | `1e-6` | `N*m*s/rad` | What still holds loose ends, for the slip at O |

Equations from `mechanics.linkages.turned_shaft`:

```scape
branches
    t_S : S.t -> *;
    t_O : O.t -> *;
end

intermediates(ExternalAccess = observe)
    moved = 0;  % Speed of O relative to that of S
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = {0, 'W'};
end

equations
    w == S.w;
    w_O == O.w;
    der(angle) == w;
    joint : w_O == moved * w;
    t_S == -moved * t_O;
end

faults
    fault broken
        % A pin is broken, so both shafts turn by themselves
        parameters
            drag = {1e-6, 'N*m*s/rad'};  % What still holds loose ends, for the slip at O
        end
        changes
            warmth = drag * (w_O - moved * w)^2;
        end
        equations
            assert(drag >= {0, 'N*m*s/rad'}, 'drag must be 0 N*m*s/rad or more');
            joint : t_O == drag * (w_O - moved * w);
        end
    end
end
```

Equations:

```scape
intermediates(Access = private)
    steps = floor((angle + pi) / (2 * pi));
    near = angle - 2 * pi * steps;
    inside = abs(near) < half;
end

intermediates(ExternalAccess = observe)
    % Angle of the wheel
    turned = -2 * pi / slots * steps - (if inside, atan(ratio * sin(near) / (1 - ratio * cos(near))) ...
        elseif near > 0, pi / slots else -pi / slots end);
end

equations
    assert(slots >= 3 && mod(slots, 1) == 0, 'slots must be a whole number from 3');
end
```

## `motion`

How a cam lifts its follower

| Choice | Value | Meaning |
| --- | --- | --- |
| `cycloidal` | `0` | Without a jump of the acceleration |
| `harmonic` | `1` | With the smallest largest speed, and a jump of the acceleration at both ends |
| `polynomial` | `2` | Polynomial of the fifth degree, without a jump of the acceleration |

## `ratchet`

Ratchet
A toothed wheel and a pawl that lets it turn forward only. Backward, the wheel turns until the last tooth meets
the pawl.

**Assumptions:** the pawl falls behind each tooth at once and has no mass. Tooth and pawl touch in an elastic
contact.

**Equations:** the pawl rests behind the last tooth that has passed, at the angle seat \* 360 deg/teeth. If the wheel
R is behind this angle, relative to the frame C, it is held with stiffness \* depth + damping \* der(depth),
blended in over the angle soft. Forward, lifting the pawl over a tooth takes the energy click, which acts as an
even torque.
Energy: stores that of the contact. The clicks and the damping make heat.
Limits: the play is up to one tooth; a driveline.clutches.freewheel has none. A wheel with much speed that falls
into the pawl gives a hard shock, because nothing else is elastic here: add a driveline.couplings.flexible\_coupling.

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
| `teeth` | `24` |  | Teeth of the wheel |
| `click` | `0.02` | `J` | Energy that one tooth takes to lift the pawl |
| `stiffness` | `2e4` | `N*m/rad` | Stiffness of tooth and pawl |
| `damping` | `20` | `N*m*s/rad` | Damping of tooth and pawl |
| `soft` | `1e-5` | `rad` | Angle over which the contact is blended in |
| `slow` | `0.01` | `rad/s` | Speed below which the clicks fade out |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `angle` | `0` | `rad` | Angle of the wheel R relative to C |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |
| `seat` | `0` |  | Number of the tooth behind which the pawl rests |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `lifted` |  |  | The pawl does not fall in any more, so the wheel turns both ways. What the contact held counts as lost. |
| `lifted.loose` | `1e-6` | `N*m*s/rad` | What still holds loose ends |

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

intermediates(Access = private)
    depth = seat * pitch - angle;
    drag = click / pitch * max(tanh(w / slow), 0);
end

intermediates(Access = private, Energy = stored)
    kept = mechanics.contact_energy(depth, stiffness, soft);
end

intermediates(Access = private, Energy = lost)
    warmth = drag * w + mechanics.contact_loss(depth, -w, stiffness, damping, soft);
end

events
    when edge(angle > (seat + 1) * pitch)
        seat = seat + 1;
    end
end

equations(Initial = true)
    seat == floor(angle / pitch + 1e-9);  % Rounding must not matter for a wheel that starts at a tooth
end

equations
    assert(teeth >= 2 && mod(teeth, 1) == 0, 'teeth must be a whole number from 2');
    assert(click >= {0, 'J'}, 'click must be 0 J or greater');
    assert(stiffness > {0, 'N*m/rad'}, 'stiffness must be greater than 0 N*m/rad');
    assert(damping >= {0, 'N*m*s/rad'}, 'damping must be 0 N*m*s/rad or greater');
    assert(soft > {0, 'rad'}, 'soft must be greater than 0 rad');
    assert(slow > {0, 'rad/s'}, 'slow must be greater than 0 rad/s');
    w == R.w - C.w;
    der(angle) == w;
    catch_tooth : t == drag - mechanics.contact_push(depth, -w, stiffness, damping, soft);
    heat == warmth;
end

faults
    fault lifted
        % The pawl does not fall in any more, so the wheel turns both ways. What the contact held counts as lost.
        parameters
            loose = {1e-6, 'N*m*s/rad'};  % What still holds loose ends
        end
        changes
            kept = {0, 'J'};
            warmth = loose * w^2;
        end
        equations
            assert(loose >= {0, 'N*m*s/rad'}, 'loose must be 0 N*m*s/rad or more');
            catch_tooth : t == loose * w;
        end
    end
end
```

## `scotch_yoke`

Scotch yoke
A pin on a crank that moves a slide with a slot across. The slide follows a pure cosine.

**Assumptions:** pin and slot are stiff and have no mass, play or friction. The frame G carries the bearing and the
guide, and does not turn.

**Equations:** x = crank \* cos(angle) is the position of the slide relative to the middle of its way, v = slope \* w
with slope = dx/dangle, and t = -slope \* f. Torque and force are positive if they act on the shaft and on the
slide.
Energy: passes on all of it at each moment.
Limits: at the dead points slope is zero, as in mechanics.linkages.slider\_crank. Put an inertia on S.

| Node | Domain | Meaning |
| --- | --- | --- |
| `S` | `foundation.mechanical.rotational.rotational` | S |
| `P` | `foundation.mechanical.translational.translational` | P |
| `G` | `foundation.mechanical.translational.translational` | G |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `crank` | `50` | `mm` | Distance of the pin from the axis |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `angle` | `0` | `rad` | Angle of the shaft |
| `w` | `0` | `rad/s` | Speed of the shaft |
| `v` | `0` | `m/s` | Speed of the slide P relative to the frame G |
| `t` | `0` | `N*m` | Torque on the shaft |
| `f` | `0` | `N` | Force on the slide |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `broken` |  |  | A pin is broken, so shaft and slide move by themselves |
| `broken.drag` | `1e-6` | `N*s/m` | What still holds loose ends, for the slip between both |

Equations from `mechanics.linkages.turned_slide`:

```scape
branches
    t : S.t -> *;
    f : P.f -> G.f;
end

intermediates(ExternalAccess = observe)
    x = {0, 'm'};          % Position of the slide
    slope = {0, 'm/rad'};  % Way of the slide for a small turn of the shaft
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = {0, 'W'};
end

equations
    w == S.w;
    v == P.v - G.v;
    der(angle) == w;
    joint : v == slope * w;
    t == -slope * f;
end

faults
    fault broken
        % A pin is broken, so shaft and slide move by themselves
        parameters
            drag = {1e-6, 'N*s/m'};  % What still holds loose ends, for the slip between both
        end
        changes
            warmth = drag * (v - slope * w)^2;
        end
        equations
            assert(drag >= {0, 'N*s/m'}, 'drag must be 0 N*s/m or more');
            joint : f == drag * (v - slope * w);
        end
    end
end
```

Equations:

```scape
equations
    assert(crank > {0, 'm'}, 'crank must be greater than 0 mm');
end
```

## `slider_crank`

Slider crank
A crank, a rod and a slide, as in a piston engine, a pump or a press. It changes turning into sliding and back.

**Assumptions:** the links are stiff and have no mass or play, and the joints have no friction. The frame G carries
the bearing of the crank and the guide of the slide, and does not turn.

**Equations:** x = crank \* cos(angle) + sqrt(rod^2 - (crank \* sin(angle) - offset)^2) is the distance of the slide
from the bearing, v = slope \* w with slope = dx/dangle, and t = -slope \* f. At angle = 0 the crank points to the
slide. Torque and force are positive if they act on the shaft and on the slide.
Energy: passes on all of it at each moment.
Limits: rod must be longer than crank + abs(offset). At the dead points slope is zero: there no force on the
slide turns the shaft, and only its inertia carries it on. Put an inertia on S; a mass on P alone has no speed
of its own there.

| Node | Domain | Meaning |
| --- | --- | --- |
| `S` | `foundation.mechanical.rotational.rotational` | S |
| `P` | `foundation.mechanical.translational.translational` | P |
| `G` | `foundation.mechanical.translational.translational` | G |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `crank` | `50` | `mm` | Length of the crank |
| `rod` | `200` | `mm` | Length of the rod |
| `offset` | `0` | `mm` | Distance of the line of the slide from the axis of the crank |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `angle` | `0` | `rad` | Angle of the shaft |
| `w` | `0` | `rad/s` | Speed of the shaft |
| `v` | `0` | `m/s` | Speed of the slide P relative to the frame G |
| `t` | `0` | `N*m` | Torque on the shaft |
| `f` | `0` | `N` | Force on the slide |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `broken` |  |  | A pin is broken, so shaft and slide move by themselves |
| `broken.drag` | `1e-6` | `N*s/m` | What still holds loose ends, for the slip between both |

Equations from `mechanics.linkages.turned_slide`:

```scape
branches
    t : S.t -> *;
    f : P.f -> G.f;
end

intermediates(ExternalAccess = observe)
    x = {0, 'm'};          % Position of the slide
    slope = {0, 'm/rad'};  % Way of the slide for a small turn of the shaft
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = {0, 'W'};
end

equations
    w == S.w;
    v == P.v - G.v;
    der(angle) == w;
    joint : v == slope * w;
    t == -slope * f;
end

faults
    fault broken
        % A pin is broken, so shaft and slide move by themselves
        parameters
            drag = {1e-6, 'N*s/m'};  % What still holds loose ends, for the slip between both
        end
        changes
            warmth = drag * (v - slope * w)^2;
        end
        equations
            assert(drag >= {0, 'N*s/m'}, 'drag must be 0 N*s/m or more');
            joint : f == drag * (v - slope * w);
        end
    end
end
```

Equations:

```scape
intermediates(Access = private)
    across = crank * sin(angle);
    along = crank * cos(angle);
    rod_way = sqrt(rod^2 - (across - offset)^2);
    reach = along + rod_way;
end

equations
    assert(crank > {0, 'm'}, 'crank must be greater than 0 mm');
    assert(rod > crank + abs(offset), 'rod must be longer than crank + abs(offset)');
end
```

## `toggle`

Toggle
Two links with a knee between them. Pushing the knee into line moves the slide little and with a very large
force, as in presses, clamps and stone crushers.

**Assumptions:** the links are stiff and have no mass or play, and the joints have no friction. One link is fixed to
the frame G, on which the slide P moves along the line through its joint. The force at the knee acts across this
line.

**Equations:** height is the distance of the knee from the line, and the slide is at x = sqrt(first^2 - height^2) +
sqrt(second^2 - height^2). With slope = -dx/dheight, v\_P = slope \* v\_K and f\_K = -slope \* f\_P. The speed of K is
positive if the knee moves toward the line from above, and that of P if it moves away from the fixed joint.
Forces are positive if they act on K and P.
Energy: passes on all of it at each moment.
Limits: with the links in line slope is zero, and no force on the slide moves the knee. It may go through and
come out below, where height is negative. The run stops if a link would stand across the line.

| Node | Domain | Meaning |
| --- | --- | --- |
| `K` | `foundation.mechanical.translational.translational` | K |
| `P` | `foundation.mechanical.translational.translational` | P |
| `G` | `foundation.mechanical.translational.translational` | G |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `first` | `150` | `mm` | Length of the link at the frame |
| `second` | `150` | `mm` | Length of the link at the slide |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `height` | `40` | `mm` | Distance of the knee from the line |
| `v_K` | `0` | `m/s` | Speed of the knee toward the line |
| `v_P` | `0` | `m/s` | Speed of the slide relative to the frame |
| `f_K` | `0` | `N` | Force on the knee |
| `f_P` | `0` | `N` | Force on the slide |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `broken` |  |  | A pin is broken, so knee and slide move by themselves |
| `broken.drag` | `1e-6` | `N*s/m` | What still holds loose ends, for the slip between both |

Equations:

```scape
branches
    f_K : K.f -> G.f;
    f_P : P.f -> G.f;
end

intermediates(ExternalAccess = observe)
    x = sqrt(first^2 - height^2) + sqrt(second^2 - height^2);                        % Position of the slide
    slope = height / sqrt(first^2 - height^2) + height / sqrt(second^2 - height^2);  % Way of the slide for a small way of the knee
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    warmth = {0, 'W'};
end

equations
    assert(first > {0, 'm'} && second > {0, 'm'}, 'first and second must be greater than 0 mm');
    assert(abs(height) < 0.999 * min(first, second), 'a link stands across the line');
    v_K == K.v - G.v;
    v_P == P.v - G.v;
    der(height) == -v_K;
    joint : v_P == slope * v_K;
    f_K == -slope * f_P;
end

faults
    fault broken
        % A pin is broken, so knee and slide move by themselves
        parameters
            drag = {1e-6, 'N*s/m'};  % What still holds loose ends, for the slip between both
        end
        changes
            warmth = drag * (v_P - slope * v_K)^2;
        end
        equations
            assert(drag >= {0, 'N*s/m'}, 'drag must be 0 N*s/m or more');
            joint : f_P == drag * (v_P - slope * v_K);
        end
    end
end
```
