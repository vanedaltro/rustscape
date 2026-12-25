<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.shafts

## `flexible_shaft`

Flexible shaft
A round shaft that twists, with its mass spread along its length.

**Assumptions:** the material is elastic, and the shaft bends or whirls in no way.
The shaft is divided into equal segments, each with its inertia in the
middle of two springs, so that n segments show about the first n/3 natural
frequencies well.

**Equations:** with Ip = pi/32 \* (outer^4 - inner^4), the shaft has the
stiffness modulus \* Ip/len and the moment of inertia density \* Ip \* len. The damping
of each spring is its stiffness times damping\_time.
Energy: stores what twists and turns it, and makes heat in the dampers.
Limits: the heat only disappears; there is no thermal port.

![Parts and connections of `flexible_shaft`](diagrams/driveline.shafts.flexible_shaft.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `len` | `1` | `m` | Length |
| `outer` | `30` | `mm` | Outer diameter |
| `inner` | `0` | `mm` | Inner diameter; 0 mm for a solid shaft |
| `modulus` | `80` | `GPa` | Shear modulus |
| `density` | `7850` | `kg/m^3` | Density |
| `damping_time` | `1e-6` | `s` | Damping relative to the stiffness |
| `segments` | `4` |  | Number of segments |
| `section` | `pi / 32 * (outer^4 - inner^4)` | `m^4` | Polar moment of the cross section |
| `stiffness` | `modulus * section / len` | `kg*m^2*s^-2` | Stiffness of the whole shaft |
| `moment` | `density * section * len` | `kg*m^2` | Moment of inertia of the whole shaft |
| `rates` | `stiffness * segments * [2, ones(1, segments - 1), 2]` | `1 by 5 array kg*m^2*s^-2` | Stiffness of each spring |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `stress` | `0` | `MPa` | Shear stress at the surface near C |

Equations:

```scape
for k = 1:segments + 1
    components
        twist(k) = spring(spr_rate = rates(k));
        loss(k) = damper(D = rates(k) * damping_time);
    end
    connections
        connect(twist(k).R, loss(k).R);
        connect(twist(k).C, loss(k).C);
    end
end

for k = 1:segments
    connections
        connect(twist(k).C, piece(k).I);
        connect(piece(k).J, twist(k + 1).R);
    end
end

connections
    connect(R, twist(1).R);
    connect(twist(segments + 1).C, C);
end

equations
    assert(segments >= 1, 'segments must be 1 or greater');
    assert(len > {0, 'm'}, 'len must be greater than 0 m');
    assert(inner >= {0, 'm'} && outer > inner, 'inner must be 0 m or greater, and outer must be greater');
    assert(modulus > {0, 'Pa'}, 'modulus must be greater than 0 Pa');
    assert(density > {0, 'kg/m^3'}, 'density must be greater than 0 kg/m^3');
    assert(damping_time >= {0, 's'}, 'damping_time must be 0 s or greater');
    stress == twist(segments + 1).t * outer / (2 * section);
end
```

## `flywheel`

Flywheel
A disk that stores energy while it turns, with its inertia and its stress from its size.

**Assumptions:** the disk has the same width everywhere, is balanced, and its material is elastic and the same in all directions.

**Equations:** inertia = pi/2 \* density \* width \* (outer^4 - inner^4). The largest stress is that along
the rim of the bore, density \* w^2/4 \* ((3 + poisson) \* outer^2 + (1 - poisson) \* inner^2), or
(3 + poisson)/8 \* density \* w^2 \* outer^2 in the middle of a disk without a bore.
Energy: stores inertia \* w^2/2.
Limits: the run stops when the stress reaches strength, because a real flywheel would burst. Drag of the air and bearings are separate parts.
The default values are those of a steel disk with 60 kg.

| Node | Domain | Meaning |
| --- | --- | --- |
| `I` | `foundation.mechanical.rotational.rotational` | I |
| `J` | `foundation.mechanical.rotational.rotational` | J |

| Output | Unit | Meaning |
| --- | --- | --- |
| `energy` | `kJ` | Stored energy, E |
| `stress` | `MPa` | Largest stress, stress |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `inertia` | `pi / 2 * density * width * (outer^4 - inner^4)` | `kg*m^2` | Moment of inertia |
| `outer` | `0.2` | `m` | Outer radius |
| `inner` | `0.03` | `m` | Radius of the bore; 0 m for a disk without one |
| `width` | `62` | `mm` | Width |
| `density` | `7850` | `kg/m^3` | Density |
| `poisson` | `0.3` |  | Poisson's ratio of the material |
| `strength` | `400` | `MPa` | Stress at which it would burst |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w` | `0` | `rad/s` | Angular velocity |
| `t` | `0` | `N*m` | Torque on the body |

Equations from `foundation.mechanical.rotational.inertia`:

```scape
branches
  t : I.t -> *;
end

connections
  connect(I, J);
end

equations
  assert(inertia > {0, 'kg*m^2'}, 'inertia must be greater than 0 kg*m^2');
  w == I.w;
  t == inertia*der(w);
end
```

Equations:

```scape
equations
    assert(inner >= {0, 'm'} && outer > inner, 'inner must be 0 m or greater, and outer must be greater');
    assert(width > {0, 'm'}, 'width must be greater than 0 m');
    assert(density > {0, 'kg/m^3'}, 'density must be greater than 0 kg/m^3');
    assert(poisson >= 0 && poisson <= 0.5, 'poisson must be between 0 and 0.5');
    assert(strength > {0, 'Pa'}, 'strength must be greater than 0 MPa');
    energy == inertia * w^2 / 2;
    stress == density * w^2 * shape;
    assert(stress < strength, 'the flywheel turns so fast that it would burst');
end
```
