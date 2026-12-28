<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# mechanics.dampers

## `shock_absorber`

Shock absorber
A damper that resists differently when it is pressed together and when it is drawn out, as at the wheel of a
car.

**Assumptions:** the force depends on the speed only, and nothing has mass. Its oil does not foam and does not
become thinner when it is warm.

**Equations:** the force lies on straight lines between its values at the speeds slow and fast, through zero at
rest, and goes on along the last line above fast. The speed is positive when R moves toward C and presses it
together.
Energy: makes heat of force times speed.
Limits: it has no end of its way; use a stop. The force of the gas in it is that of a
mechanics.springs.gas\_spring beside it.
The default values are typical of a small car.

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
| `slow` | `0.1` | `m/s` | Speed at the end of the first line |
| `fast` | `1` | `m/s` | Speed at the end of the second line |
| `press_slow` | `300` | `N` | Force at slow when it is pressed together |
| `press_fast` | `900` | `N` | Force at fast when it is pressed together |
| `draw_slow` | `800` | `N` | Force at slow when it is drawn out |
| `draw_fast` | `2500` | `N` | Force at fast when it is drawn out |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `v` | `0` | `m/s` | Speed of R relative to C |
| `f` | `0` | `N` | Force from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `leaking` |  |  | Oil is lost, so it resists less |
| `leaking.share` | `0.2` |  | Force that is left, as a share |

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

equations
    assert(slow > {0, 'm/s'} && fast > slow, 'slow must be greater than 0 m/s, and fast must be greater');
    assert(press_slow > {0, 'N'} && press_fast >= press_slow, 'press_slow must be greater than 0 N, and press_fast must not be less');
    assert(draw_slow > {0, 'N'} && draw_fast >= draw_slow, 'draw_slow must be greater than 0 N, and draw_fast must not be less');
    v == R.v - C.v;
    resistance : f == tablelookup(speeds, forces, v);
    heat == f * v;
end

faults
    fault leaking
        % Oil is lost, so it resists less
        parameters
            share = 0.2;  % Force that is left, as a share
        end
        equations
            assert(share >= 0 && share <= 1, 'share must be between 0 and 1');
            resistance : f == (1 - (1 - share) * severity) * tablelookup(speeds, forces, v);
        end
    end
end
```
