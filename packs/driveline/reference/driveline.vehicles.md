<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.vehicles

## `tyre`

Tyre
Turns the rotation of an axle A into a force on the hub P, by friction with the
road. One tyre with the load of an axle can stand for all its wheels.

**Assumptions:** the wheel runs straight ahead, and the force follows the slip
at once. The inertia of the wheel is separate.

**Equations:** the slip is k = (radius \* w - v)/sqrt(v^2 + slow^2), where v is the speed
of the hub. The force is
load \* peak \* sin(shape \* atan(s \* k - curvature \* (s \* k - atan(s \* k)))) with s = stiffness, the
formula that E. Bakker, L. Nyborg and H. B. Pacejka published in 1987 (SAE paper
870421), without its shifts. The rolling resistance acts as the torque
load \* radius \* (rolling + rolling\_rise \* v^2) against the rotation. A negative
load counts as zero.
Energy: makes heat of the slip and of the rolling resistance.
Limits: a tyre at rest on a slope creeps slowly, because the force needs a slip.
The defaults are typical of a car on a dry road.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `A` | `foundation.mechanical.rotational.rotational` | A |
| `P` | `foundation.mechanical.translational.translational` | P |

| Input | Unit | Meaning |
| --- | --- | --- |
| `load` | `N` | Force that presses the tyre onto the road, N |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `radius` | `0.31` | `m` | Rolling radius |
| `stiffness` | `10` |  | Factor B of the formula |
| `shape` | `1.9` |  | Factor C of the formula |
| `peak` | `1` |  | Factor D of the formula: largest force relative to the load |
| `curvature` | `0.97` |  | Factor E of the formula |
| `rolling` | `0.01` |  | Rolling resistance relative to the load |
| `rolling_rise` | `1.6e-6` | `s^2/m^2` | Its increase with the square of the speed |
| `slow` | `0.5` | `m/s` | Speed below which the slip is limited |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `k` | `0` |  | Slip; positive if the tyre drives |
| `F` | `0` | `N` | Force that drives the hub forward |
| `t` | `0` | `N*m` | Torque from the axle |
| `f` | `0` | `N` | Force from the hub into the tyre |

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

intermediates(Access = private)
    w = A.w;
    v = P.v;
    pressed = max(load, {0, 'N'});
    resistance = pressed * radius * (rolling + rolling_rise * v^2) * tanh(w * radius / slow);
end

equations
    assert(radius > {0, 'm'}, 'radius must be greater than 0 m');
    assert(stiffness > 0, 'stiffness must be greater than 0');
    assert(shape > 0, 'shape must be greater than 0');
    assert(peak >= 0, 'peak must be 0 or greater');
    assert(curvature <= 1, 'curvature must be 1 or less');
    assert(rolling >= 0, 'rolling must be 0 or greater');
    assert(rolling_rise >= {0, 's^2/m^2'}, 'rolling_rise must be 0 s^2/m^2 or greater');
    assert(slow > {0, 'm/s'}, 'slow must be greater than 0 m/s');
    k == (radius * w - v) / sqrt(v^2 + slow^2);
    F == pressed * peak * sin(shape * atan(stiffness * k - curvature * (stiffness * k - atan(stiffness * k))));
    f == -F;
    t == radius * F + resistance;
    heat == F * (radius * w - v) + resistance * w;
end
```

## `vehicle_body`

Body of a vehicle
The mass of a vehicle that drives straight ahead, with drag, slope and the loads
of its two axles.

**Assumptions:** the body does not pitch, and the drag acts at the height of the
centre of mass. The masses of the wheels belong to the body, their inertia
does not.

**Equations:** f = mass \* der(v) + mass \* gravity \* sin(slope) + air\_drag, where
air\_drag = air\_density/2 \* drag\_area \* u \* \|u\| and u = v + wind. The load of the
front axle is (mass \* gravity \* cos(slope) \* to\_rear - height \* f)/(to\_front + to\_rear) and
that of the rear axle the rest, so accelerating moves load to the rear.
Energy: stores mass \* v^2 / 2 and mass \* gravity \* climb, where der(climb) = v \* sin(slope),
and makes heat of the drag.
Limits: a load can become negative if an axle would lift; the tyres then pass on
no force.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.mechanical.translational.translational` | H |

| Input | Unit | Meaning |
| --- | --- | --- |
| `slope` | `deg` | Angle of the road, positive uphill, slope |
| `wind` | `m/s` | Speed of the wind from the front, wind |

| Output | Unit | Meaning |
| --- | --- | --- |
| `load_front` | `N` | Load of the front axle, NF |
| `load_rear` | `N` | Load of the rear axle, NR |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `mass` | `1400` | `kg` | Mass with load |
| `drag_area` | `0.65` | `m^2` | Drag coefficient times frontal area |
| `air_density` | `1.2` | `kg/m^3` | Density of the air |
| `to_front` | `1.1` | `m` | Distance from the centre of mass to the front axle |
| `to_rear` | `1.5` | `m` | Distance from the centre of mass to the rear axle |
| `height` | `0.55` | `m` | Height of the centre of mass |
| `gravity` | `9.81` | `m/s^2` | Acceleration of gravity |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `v` | `0` | `m/s` | Speed |
| `x` | `0` | `m` | Distance along the road |
| `climb` | `0` | `m` | Height gained since the start |
| `f` | `0` | `N` | Force that drives the body |
| `air_drag` | `0` | `N` | Drag of the air |

Equations:

```scape
branches
    f : H.f -> *;
end

intermediates(Access = private)
    u = v + wind;
end

intermediates(Access = private, Energy = stored)
    motion = mass * v^2 / 2;
    weight = mass * gravity * climb;
end

intermediates(Access = private, Energy = lost)
    warmth = air_drag * v;
end

equations
    assert(mass > {0, 'kg'}, 'mass must be greater than 0 kg');
    assert(drag_area >= {0, 'm^2'}, 'drag_area must be 0 m^2 or greater');
    assert(air_density >= {0, 'kg/m^3'}, 'air_density must be 0 kg/m^3 or greater');
    assert(to_front > {0, 'm'} && to_rear > {0, 'm'}, 'to_front and to_rear must be greater than 0 m');
    assert(height >= {0, 'm'}, 'height must be 0 m or greater');
    assert(gravity >= {0, 'm/s^2'}, 'gravity must be 0 m/s^2 or greater');
    v == H.v;
    der(x) == v;
    der(climb) == v * sin(slope);
    air_drag == air_density / 2 * drag_area * u * abs(u);
    f == mass * der(v) + mass * gravity * sin(slope) + air_drag;
    load_front == (mass * gravity * cos(slope) * to_rear - height * f) / (to_front + to_rear);
    load_front + load_rear == mass * gravity * cos(slope);
end
```
