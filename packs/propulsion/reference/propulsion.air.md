<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# propulsion.air

## `air_source`

Where a propeller gets its air from

| Choice | Value | Meaning |
| --- | --- | --- |
| `height` | `0` | From the height, by the standard atmosphere |
| `given` | `1` | Density and speed of sound are inputs |

## `atmosphere`

Standard atmosphere
Gives the state of the air at a height, for several parts that fly together or for a display.

**Assumptions:** dry air at rest that has the state of the International Standard Atmosphere, apart from offset.

**Equations:** those of propulsion.air.standard.
Energy: has only signals, so it neither stores nor loses any.
Limits: height is that above the sea, not above the ground. The run warns below -5 km and above 20 km. Weather, which changes the
density by some percent, and the water in the air, which makes it lighter by up to 2 percent, are neglected.
Compared with the table of the U.S. Standard Atmosphere, 1976, which is a calculation itself: at 13 heights, all
five properties are within one unit of its last digit.

| Input | Unit | Meaning |
| --- | --- | --- |
| `height` | `m` | Height above the sea, h |

| Output | Unit | Meaning |
| --- | --- | --- |
| `T` | `K` | Temperature, T |
| `p` | `Pa` | Pressure, p |
| `density` | `kg/m^3` | Density, rho |
| `sound` | `m/s` | Speed of sound, a |
| `viscosity` | `Pa*s` | Dynamic viscosity, mu |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `offset` | `0` | `K` | Temperature above that of the standard |

Equations:

```scape
intermediates(Access = private)
    [T_h, p_h, density_h, sound_h, viscosity_h] = propulsion.air.standard(height, offset);
end

equations
    assert(offset > {-100, 'K'} && offset < {100, 'K'}, 'offset must be between -100 K and 100 K');
    assert(height >= {-5, 'km'} && height <= {20, 'km'}, 'the height is outside -5 km to 20 km, for which the atmosphere is made', Action = simscape.enum.assert.action.warn);
    T == T_h;
    p == p_h;
    density == density_h;
    sound == sound_h;
    viscosity == viscosity_h;
end
```

## `curve_axes`

What the coefficients of a propeller depend on

| Choice | Value | Meaning |
| --- | --- | --- |
| `advance` | `0` | The advance ratio only |
| `mach` | `1` | The advance ratio and the Mach number of the tips |
| `speed` | `2` | The advance ratio and the speed of the shaft |

## `propeller`

Propeller in the air of a height
Turns the torque of a shaft A into a thrust on what carries it, P, from measured or given coefficients of thrust and power. The air
gets thinner with the height, and the coefficients can also depend on the speed of the tips.

**Assumptions:** the air flows along the axis of the propeller, and its flow follows the speeds at once. The inertia is separate.

**Equations:** with n = w/(2 pi) in turns for each second and the speed u = v + wind of the air, the advance ratio is
J = u/(n \* diameter). The thrust is C\_T \* density \* n^2 \* diameter^4, and the power at the shaft
C\_P \* density \* n^3 \* diameter^5, with straight lines between the points of the curves. The efficiency is J \* C\_T/C\_P, and the
Mach number of the tips sqrt((w \* diameter/2)^2 + u^2)/sound. With axes = advance, the equations are those of
driveline.loads.propeller, whose density is fixed. With mach or speed, the columns of C\_T\_tips and C\_P\_tips
hold for the Mach numbers tip\_mach\_points or the speeds of the shaft speed\_points, and the rows for the advance ratios.
The air is that of propulsion.air.standard, or comes from the inputs density and sound.
The unbalance makes the force shake = unbalance \* w^2, which turns with the shaft. It is only shown, and has no effect on the rest.
Energy: gives the power torque \* w - thrust \* v to the air, which is its output wake. It is negative if wind turns a
propeller whose P does not move: then the energy comes from the wind, which is a signal.
Standstill: the coefficients count with n^2, so a propeller that stands has no thrust, no torque and no drag, also in the wind. A
real one has the drag of its blades, and wind can start it; this one waits for a motor.
In the wind: beyond the advance ratio where C\_P becomes negative, the air turns the propeller. It then gives work to the shaft and, with
C\_T below zero, brakes the aircraft. The curves must contain this range. The efficiency is zero outside of the range with thrust
and power above zero.
Backward: a propeller that turns backward and flies backward follows the same curves in the other direction. Real blades are made for one
direction and give much less thrust in the other.
Limits: outside the range of the advance ratios, the coefficients are those at its ends, and the run warns; so it does if a
propeller sinks into its own wake and the curves begin at 0. If C\_T is still positive at the last point, C\_P grows beyond it to J \* C\_T, the least that the
thrust needs. Above the last Mach number or speed the run warns too. Below the first one, the first column holds without a warning, because
every start goes through there.
Neglects wind from the side, other propellers and the body behind it, blades that bend, and the time that the
wake needs to form. What small blades lose at low speeds, by their Reynolds number, is only in the curves.
The default values are our own, typical of a propeller of 10 inches with a pitch of 4.5 inches. They were not
compared with a measurement; the equations were, with coefficients that were measured at three propellers.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.mechanical.rotational.rotational` | A |
| `P` | `foundation.mechanical.translational.translational` | P |

| Input | Unit | Meaning |
| --- | --- | --- |
| `wind` | `m/s` | Speed of the wind from the front, wind |
| `height` | `m` | Height above the sea, h |
| `density` | `kg/m^3` | Density of the air, rho |
| `sound` | `m/s` | Speed of sound, a |

| Output | Unit | Meaning |
| --- | --- | --- |
| `thrust` | `N` | Thrust, positive if it pushes P forward, F |
| `torque` | `N*m` | Torque that the propeller takes from the shaft, t |
| `power` | `W` | Power that it takes from the shaft, P |
| `efficiency` |  | Power of the thrust in the air as a share of power, eta |
| `tip_mach` |  | Mach number of the tips, M |
| `wake` | `W` | Power that stays in the air, wake |
| `shake` | `N` | Force that turns with the shaft and comes from the unbalance, Fu |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `diameter` | `254` | `mm` | Diameter |
| `axes` | `propulsion.air.curve_axes.advance` | [`propulsion.air.curve_axes`](propulsion.air.md#curve_axes): `advance`, `mach`, `speed` | What the coefficients depend on |
| `air` | `propulsion.air.air_source.height` | [`propulsion.air.air_source`](propulsion.air.md#air_source): `height`, `given` | Where the air comes from |
| `advance` | `[0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9]` | `1 by 10 array` | Advance ratios J of the curves |
| `unbalance` | `0` | `g*mm` | Mass of the propeller times the distance of its centre from the axis |
| `offset` | `0` | `K` | Temperature of the air above that of the standard |
| `C_T` | `[0.110, 0.104, 0.095, 0.082, 0.066, 0.047, 0.025, 0, -0.027, -0.055]` | `1 by 10 array` | Coefficient of thrust at each advance ratio |
| `C_P` | `[0.045, 0.046, 0.046, 0.044, 0.040, 0.033, 0.023, 0.010, -0.005, -0.022]` | `1 by 10 array` | Coefficient of power at each advance ratio |
| `C_T_tips` | `[0.11, 0.1155, 0.1188, 0.11; 0.104, 0.1092, 0.1123, 0.104; 0.095, 0.0998, 0.1026, 0.095; 0.082, 0.0861, 0.0886, 0.082; 0.066, 0.0693, 0.0713, 0.066; 0.047, 0.0494, 0.0508, 0.047; 0.025, 0.0263, 0.027, 0.025; 0, 0, 0, 0; -0.027, -0.0284, -0.0292, -0.027; -0.055, -0.0578, -0.0594, -0.055]` |  | Coefficient of thrust, one row for each advance ratio |
| `C_P_tips` | `[0.045, 0.0473, 0.0515, 0.0615; 0.046, 0.0483, 0.0526, 0.0626; 0.046, 0.0483, 0.0526, 0.0626; 0.044, 0.0462, 0.0504, 0.0604; 0.04, 0.042, 0.046, 0.056; 0.033, 0.0347, 0.0383, 0.0483; 0.023, 0.0242, 0.0273, 0.0373; 0.01, 0.0105, 0.013, 0.023; -0.005, -0.0053, -0.0035, 0.0065; -0.022, -0.0231, -0.0222, -0.0122]` |  | Coefficient of power, one row for each advance ratio |
| `tip_mach_points` | `[0.3, 0.6, 0.75, 0.9]` |  | Mach numbers of the tips, one for each column |
| `speed_points` | `[7700, 15300, 19200, 23000]` | `rpm` | Speeds of the shaft, one for each column |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w` | `0` | `rad/s` | Speed of the shaft |
| `v` | `0` | `m/s` | Speed of P |
| `t` | `0` | `N*m` | Torque on the propeller |
| `f` | `0` | `N` | Force from P into the propeller |
| `J` | `0` |  | Advance ratio |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `broken_blade` |  |  | The outer part of one blade is gone. Each piece of a blade is taken to give thrust and power in proportion to the square of its distance from the axis, so the blade keeps the share left^3 of both. This leaves out how the air at the other blades changes. The blade is taken to have the same mass everywhere along its length, which gives the unbalance blade\_mass \* diameter/2 \* (1 - left^2)/2. The inertia of the rotor, which belongs to another part, stays. |
| `broken_blade.blades` | `2` |  | Number of blades |
| `broken_blade.left` | `0.5` |  | Share of the length that the broken blade still has |
| `broken_blade.blade_mass` | `4` | `g` | Mass of a whole blade |

Equations:

```scape
if air == propulsion.air.air_source.height
    inputs
        height = {0, 'm'};  % Height above the sea, h:top
    end
    parameters
        offset = {0, 'K'};  % Temperature of the air above that of the standard
    end
    intermediates(Access = private)
        [warmth, pressure, rho, a, mu] = propulsion.air.standard(height, offset);
    end
    equations
        assert(offset > {-100, 'K'} && offset < {100, 'K'}, 'offset must be between -100 K and 100 K');
        assert(height >= {-5, 'km'} && height <= {20, 'km'}, 'the height is outside -5 km to 20 km, for which the atmosphere is made', Action = simscape.enum.assert.action.warn);
    end
else
    inputs
        density = {1.225, 'kg/m^3'};  % Density of the air, rho:top
        sound = {340.29, 'm/s'};      % Speed of sound, a:top
    end
    intermediates(Access = private)
        rho = density;
        a = sound;
    end
    equations
        assert(density > {0, 'kg/m^3'}, 'density must be greater than 0 kg/m^3');
        assert(sound > {0, 'm/s'}, 'sound must be greater than 0 m/s');
    end
end

branches
    t : A.t -> *;
    f : P.f -> *;
end

intermediates(Access = private)
    n = w / {2 * pi, 'rad'};
    % The time of one turn, negative if it turns backward. Below 0.01 turns for each second there is no
    % thrust to speak of, and it goes to zero, so that there is no division by zero.
    turn = n / max(n^2, {1e-4, '1/s^2'});
    push = rho * n * abs(n) * diameter^4;
    % Below 1 mm/s the speed of the tips counts as 1 mm/s, because a root has no slope at zero.
    tips = sqrt(max((w / {1, 'rad'} * diameter / 2)^2 + (v + wind)^2, {1e-6, 'm^2/s^2'}));
end

if axes == propulsion.air.curve_axes.advance
    parameters
        C_T = [0.110, 0.104, 0.095, 0.082, 0.066, 0.047, 0.025, 0, -0.027, -0.055];      % Coefficient of thrust at each advance ratio
        C_P = [0.045, 0.046, 0.046, 0.044, 0.040, 0.033, 0.023, 0.010, -0.005, -0.022];  % Coefficient of power at each advance ratio
    end
    parameters(Access = private)
        gain = driveline.excess(advance, C_T, C_P);  % Largest power of the thrust less that of the shaft
    end
    intermediates(Access = private)
        thrusting = tablelookup(advance, C_T, J, extrapolation = nearest);
        taken = tablelookup(advance, C_P, J, extrapolation = nearest);
    end
else
    parameters
        C_T_tips = [0.11, 0.1155, 0.1188, 0.11; 0.104, 0.1092, 0.1123, 0.104; 0.095, 0.0998, 0.1026, 0.095; 0.082, 0.0861, 0.0886, 0.082; 0.066, 0.0693, 0.0713, 0.066; 0.047, 0.0494, 0.0508, 0.047; 0.025, 0.0263, 0.027, 0.025; 0, 0, 0, 0; -0.027, -0.0284, -0.0292, -0.027; -0.055, -0.0578, -0.0594, -0.055];                         % Coefficient of thrust, one row for each advance ratio
        C_P_tips = [0.045, 0.0473, 0.0515, 0.0615; 0.046, 0.0483, 0.0526, 0.0626; 0.046, 0.0483, 0.0526, 0.0626; 0.044, 0.0462, 0.0504, 0.0604; 0.04, 0.042, 0.046, 0.056; 0.033, 0.0347, 0.0383, 0.0483; 0.023, 0.0242, 0.0273, 0.0373; 0.01, 0.0105, 0.013, 0.023; -0.005, -0.0053, -0.0035, 0.0065; -0.022, -0.0231, -0.0222, -0.0122];  % Coefficient of power, one row for each advance ratio
    end
    if axes == propulsion.air.curve_axes.mach
        parameters
            tip_mach_points = [0.3, 0.6, 0.75, 0.9];  % Mach numbers of the tips, one for each column
        end
        intermediates(Access = private)
            thrusting = tablelookup(advance, tip_mach_points, C_T_tips, J, tips / a, extrapolation = nearest);
            taken = tablelookup(advance, tip_mach_points, C_P_tips, J, tips / a, extrapolation = nearest);
        end
        equations
            assert(tips / a <= tip_mach_points(end), 'the tips are faster than the last Mach number of the curves, whose coefficients are used', Action = simscape.enum.assert.action.warn);
        end
    else
        parameters
            speed_points = {[7700, 15300, 19200, 23000], 'rpm'};  % Speeds of the shaft, one for each column
        end
        intermediates(Access = private)
            thrusting = tablelookup(advance, speed_points, C_T_tips, J, abs(w), extrapolation = nearest);
            taken = tablelookup(advance, speed_points, C_P_tips, J, abs(w), extrapolation = nearest);
        end
        equations
            assert(abs(w) <= speed_points(end), 'the shaft is faster than the last speed of the curves, whose coefficients are used', Action = simscape.enum.assert.action.warn);
        end
    end
    parameters(Access = private)
        % The columns one below the other. Where one ends and the next begins, driveline.excess looks only at the points.
        gain = driveline.excess(repmat(advance(:), 1, size(C_T_tips, 2)), C_T_tips, C_P_tips);
    end
end

intermediates(Access = private)
    turned = max(taken, J * thrusting);
end

equations
    assert(diameter > {0, 'm'}, 'diameter must be greater than 0 mm');
    assert(gain <= 1e-9, 'the coefficients of thrust and power contradict each other: at the points or between them, the thrust would give more power than the shaft');
    assert(J >= advance(1) - 1e-9 && J <= advance(end) + 1e-9, 'the advance ratio is outside the curves, whose coefficients at the end are used', Action = simscape.enum.assert.action.warn);
    w == A.w;
    v == P.v;
    J == (v + wind) * turn / diameter;
    thrust == push * thrusting;
    f == -thrust;
    t == push * diameter / {2 * pi, 'rad'} * turned;
    torque == t;
    power == t * w;
    efficiency == if J > 0 && thrusting > 0 && turned > 0, J * thrusting / turned else 0 end;
    tip_mach == tips / a;
    wake == t * w - thrust * v;
    shake == unbalance * (w / {1, 'rad'})^2;
end

faults
    fault broken_blade
        % The outer part of one blade is gone. Each piece of a blade is taken to give thrust and power in proportion to the square of its
        % distance from the axis, so the blade keeps the share left^3 of both. This leaves out how the air at the other blades changes.
        % The blade is taken to have the same mass everywhere along its length, which gives the unbalance blade_mass
        % * diameter/2 * (1 - left^2)/2. The inertia of the rotor, which belongs to another part, stays.
        parameters
            blades = 2;             % Number of blades
            left = 0.5;             % Share of the length that the broken blade still has
            blade_mass = {4, 'g'};  % Mass of a whole blade
        end
        changes
            push = push * (1 - (1 - left^3) / blades);
            unbalance = unbalance + blade_mass * diameter * (1 - left^2) / 4;
        end
        equations
            assert(blades >= 1, 'blades must be 1 or more');
            assert(left >= 0 && left <= 1, 'left must be between 0 and 1');
            assert(blade_mass >= {0, 'g'}, 'blade_mass must be 0 g or more');
        end
    end
end
```

## `standard`

Air at a height by the International Standard Atmosphere
Gives temperature, pressure, density, speed of sound and dynamic viscosity. height counts from the level of the sea, as a
ruler would measure it. offset makes the air warmer than the standard; the pressure stays that of the standard.

**Equations:** with the height H = r height/(r + height), which corrects for the gravity that falls with the height,
T\_s = 288.15 K - 6.5 K/km H up to H = 11 km, and 216.65 K above. The pressure holds the weight of the air above it:
p = 1013.25 hPa (T\_s/288.15 K)^(g/(R 6.5 K/km)) up to 11 km, and above it falls with exp(-g (H - 11 km)/(R 216.65 K)).
Then T = T\_s + offset, density = p/(R T), sound = sqrt(1.4 R T), and the viscosity is by W. Sutherland
1.458e-6 kg/(m s K^0.5) T^1.5/(T + 110.4 K).
The constants are those of the U.S. Standard Atmosphere, 1976, NOAA-S/T 76-1562, a work of the government of the United States, which
has the same values as the international one up to 32 km.
Limits: dry air from 5 km below the sea to 20 km above it. Beyond that, the lines go on without a warning.

```scape
[T, p, density, sound, viscosity] = standard(height, offset)
```
