<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# mechanics.mounts

## `rubber_mount`

Rubber mount
A block of rubber between a machine and its base. It is stiffer against fast motion than against slow one, and
turns a part of each vibration into heat.

**Assumptions:** the rubber is a spring beside a second one that relaxes through a damper, which is the standard
linear solid. It has no mass.

**Equations:** force = stiffness \* x + stiffening \* x^3 + extra \* (x - y) with extra \* (x - y) = extra \* relax\_time
\* der(y). For small vibrations with the angular frequency w and q = w \* relax\_time, the dynamic stiffness is
stiffness + extra \* q^2/(1 + q^2), and the part in step with the speed is extra \* q/(1 + q^2).
Energy: stores stiffness \* x^2/2 + stiffening \* x^4/4 + extra \* (x - y)^2/2 and makes heat of extra \* relax\_time
\* der(y)^2.
Limits: the loss is largest near q = 1 and falls on both sides; real rubber loses about the same share over many
frequencies. Fit it to the frequency that matters with mechanics.data\_sheets.rubber\_mount. Rubber that has
carried a load for long creeps, which is not included. There is a warning beyond way\_limit.
The default values are typical of a mount for 50 kg.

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
| `stiffness` | `150` | `N/mm` | Stiffness for slow motion |
| `stiffening` | `0` | `N/mm^3` | Growth of the stiffness with the way |
| `extra` | `60` | `N/mm` | Further stiffness for fast motion |
| `relax_time` | `8` | `ms` | Time after which the further stiffness has relaxed |
| `way_limit` | `8` | `mm` | Largest way in both directions |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `0` | `m` | Way of R toward C |
| `y` | `0` | `m` | Way that has relaxed |
| `v` | `0` | `m/s` | Speed of R relative to C |
| `f` | `0` | `N` | Force from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `torn` |  |  | The rubber is torn. What it held counts as lost. |
| `torn.drag` | `1e-6` | `N*s/m` | What still holds loose ends |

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

intermediates(Access = private, Energy = stored)
    kept = stiffness * x^2 / 2 + stiffening * x^4 / 4 + extra * (x - y)^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = extra * (x - y)^2 / relax_time;
end

equations
    assert(stiffness > {0, 'N/m'}, 'stiffness must be greater than 0 N/mm');
    assert(stiffening >= {0, 'N/m^3'}, 'stiffening must be 0 N/mm^3 or greater');
    assert(extra >= {0, 'N/m'}, 'extra must be 0 N/mm or greater');
    assert(relax_time > {0, 's'}, 'relax_time must be greater than 0 ms');
    assert(way_limit > {0, 'm'}, 'way_limit must be greater than 0 mm');
    assert(abs(x) <= way_limit, 'the mount is pressed or drawn beyond way_limit', Action = simscape.enum.assert.action.warn);
    v == R.v - C.v;
    der(x) == v;
    relax_time * der(y) == x - y;
    pull : f == stiffness * x + stiffening * x^3 + extra * (x - y);
    heat == warmth;
end

faults
    fault torn
        % The rubber is torn. What it held counts as lost.
        parameters
            drag = {1e-6, 'N*s/m'};  % What still holds loose ends
        end
        changes
            kept = {0, 'J'};
            warmth = drag * v^2;
        end
        equations
            assert(drag >= {0, 'N*s/m'}, 'drag must be 0 N*s/m or more');
            pull : f == drag * v;
        end
    end
end
```

## `tuned_damper`

Tuned damper
A small mass on a spring and a damper that is fixed to something that vibrates, and vibrates instead of it.

**Assumptions:** spring and damper are linear and have no mass.

**Equations:** with k = mass \* (2 pi frequency)^2 and c = 2 \* damping \* mass \* 2 pi frequency, the force on the mass
is k \* x + c \* der(x), where x is the way of M relative to the mass.
Energy: stores k \* x^2/2 and the kinetic energy of the mass, and makes heat of c \* der(x)^2.
Limits: it works in one direction and near one frequency. mechanics.data\_sheets.tuned\_damper gives the frequency
and the damping with which the largest amplitude of the machine is smallest. There is a warning beyond
way\_limit.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `M` | `foundation.mechanical.translational.translational` | M |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `mass` | `5` | `kg` | Mass that vibrates |
| `frequency` | `10` | `Hz` | Natural frequency of this mass if M stands still |
| `damping` | `0.15` |  | Damping, relative to the one with which it would not swing |
| `way_limit` | `50` | `mm` | Largest way of the mass in both directions |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `x` | `0` | `m` | Way of M relative to the mass |
| `u` | `0` | `m/s` | Speed of the mass |
| `v` | `0` | `m/s` | Speed of M |
| `f` | `0` | `N` | Force from M on the mass |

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
    f : M.f -> *;
end

intermediates(Access = private, Energy = stored)
    kept = stiffness * x^2 / 2 + mass * u^2 / 2;
end

intermediates(Access = private, Energy = lost)
    warmth = drag * (v - u)^2;
end

equations
    assert(mass > {0, 'kg'}, 'mass must be greater than 0 kg');
    assert(frequency > {0, 'Hz'}, 'frequency must be greater than 0 Hz');
    assert(damping >= 0, 'damping must be 0 or greater');
    assert(way_limit > {0, 'm'}, 'way_limit must be greater than 0 mm');
    assert(abs(x) <= way_limit, 'the mass of the damper goes beyond way_limit', Action = simscape.enum.assert.action.warn);
    v == M.v;
    der(x) == v - u;
    f == stiffness * x + drag * (v - u);
    mass * der(u) == f;
    heat == warmth;
end
```
