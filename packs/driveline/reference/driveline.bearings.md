<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# driveline.bearings

## `oil_viscosity`

Viscosity of an oil or grease while the temperature changes
From the kinematic viscosities at 40 degC and 100 degC, as data sheets give them.

**Equations:** log10(log10(nu + 0.7)) falls in a straight line with log10(T), with nu in mm^2/s and T in kelvin, after
C. Walther and ASTM D341.

```scape
nu = oil_viscosity(nu_40, nu_100, T)
```

## `rolling_bearing`

Friction of a rolling bearing
The torque that a ball or roller bearing between the shaft R and the case C takes, from its load, speed and the
viscosity of its oil or grease, which becomes thinner as it warms up.

**Assumptions:** the bearing runs well lubricated, and oil and rings have the same temperature.

**Equations:** those of A. Palmgren. With the mean diameter d in mm, the viscosity nu in mm^2/s and the speed n in rpm, the oil takes
f\_0 \* 1e-10 \* max(nu \* n, 2000)^(2/3) \* d^3 in N\*m. The load adds
z \* (load/C\_0)^y \* load \* d. At rest, the bearing holds start\_share times the torque of the slowest motion.
The viscosity follows driveline.bearings.oil\_viscosity.
Energy: makes heat of torque times speed, and none while it holds.
Limits: with heat\_port = true, the temperature is that of the port H, and otherwise the parameter temperature. The oil may be from
233 K to 473 K. Seals are left out; drag can stand for them.
The default values are those of a deep-groove ball bearing with grease, 25 mm bore and 52 mm outer diameter.

| Node | Domain | Meaning |
| --- | --- | --- |
| `H` | `foundation.thermal.thermal` | H |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `load` | `N` | Load of the bearing, load |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat that the losses make, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `heat_port` | `false` | `true or false` | Give the heat to a thermal port H? |
| `drag` | `0` | `N*m*s/rad` | Viscous drag between the surfaces, also if they are open |
| `diameter` | `38.5` | `mm` | Mean of bore and outer diameter |
| `C_0` | `7.8` | `kN` | Static load rating |
| `f_0` | `2` |  | Factor for type and lubrication: about 1 for oil mist, 2 for grease or an oil bath, 4 for a jet of oil |
| `z` | `5e-4` |  | Factor for the load |
| `y` | `0.55` |  | Exponent for the load; 0 for roller bearings |
| `nu_40` | `110` | `mm^2/s` | Viscosity of the oil at 40 degC |
| `nu_100` | `11` | `mm^2/s` | Viscosity of the oil at 100 degC |
| `temperature` | `313.15` | `K` | Temperature without the port H |
| `start_share` | `1.5` |  | Torque that starts the bearing, relative to that of slow motion |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `Q` | `0` | `W` | Heat flow from the port H into the part |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | The grease is used up or dirty, so all friction grows |
| `worn.factor` | `5` |  | Friction relative to that before |
| `seized` |  |  | The rolling elements jam. The bearing brakes with a constant torque and then holds the shaft. |
| `seized.torque` | `50` | `N*m` | Friction besides that before |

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
if heat_port
    intermediates(Access = protected)
        T = H.T;
    end
else
    intermediates(Access = protected)
        T = temperature;
    end
end

intermediates(ExternalAccess = observe)
    nu = driveline.bearings.oil_viscosity(nu_40, nu_100, T);                % Viscosity of the oil
    thick = f_0 * {1e-10, 'N*m'} * 2000^(2 / 3) * value(diameter, 'mm')^3;  % Torque of the oil at low speed
    churning = f_0 * {1e-10, 'N*m'} * value(diameter, 'mm')^3 ...
        * max(value(nu, 'mm^2/s') * value(abs(w), 'rpm'), 2000)^(2 / 3);  % Torque of the oil
    rolling = z * max(abs(load) / C_0, 1e-9)^y * abs(load) * diameter;    % Torque from the load
end

equations
    assert(diameter > {0, 'm'}, 'diameter must be greater than 0 mm');
    assert(C_0 > {0, 'N'}, 'C_0 must be greater than 0 N');
    assert(f_0 > 0, 'f_0 must be greater than 0');
    assert(z >= 0, 'z must be 0 or greater');
    assert(y >= 0, 'y must be 0 or greater');
    assert(nu_100 >= {2, 'mm^2/s'} && nu_40 > nu_100, 'nu_100 must be 2 mm^2/s or greater, and nu_40 above it, because oil is thinner at 100 degC');
    assert(start_share >= 1, 'start_share must be 1 or greater');
    assert(T >= {233.15, 'K'} && T <= {473.15, 'K'}, 'the temperature of the oil must be between 233 K and 473 K');
end

faults
    fault worn
        % The grease is used up or dirty, so all friction grows
        parameters
            factor = 5;  % Friction relative to that before
        end
        changes
            thick = thick * (1 + (factor - 1) * severity);
            churning = churning * (1 + (factor - 1) * severity);
            rolling = rolling * (1 + (factor - 1) * severity);
        end
        equations
            assert(factor >= 0, 'factor must be 0 or more');
        end
    end
    fault seized
        % The rolling elements jam. The bearing brakes with a constant torque and then holds the shaft.
        parameters
            torque = {50, 'N*m'};  % Friction besides that before
        end
        changes
            hold_ahead = hold_ahead + torque;
            hold_behind = hold_behind + torque;
            slide_ahead = slide_ahead + torque;
            slide_behind = slide_behind + torque;
        end
        equations
            assert(torque >= {0, 'N*m'}, 'torque must be 0 N*m or more');
        end
    end
end
```
