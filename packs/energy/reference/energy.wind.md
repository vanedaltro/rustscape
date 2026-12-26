<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# energy.wind

## `pitch_control`

Control of the pitch of a wind rotor
Turns the blades out of the wind as soon as the rotor becomes faster than it should, so that more wind
does not bring more power.

**Assumptions:** the drive of the blades follows its command with the time constant T\_blades.

**Equations:** with e = w - w\_max, wanted = K\_p e + s, limited to 0 and pitch\_max, ds/dt = K\_i e + (limited - wanted)/T\_back, and
T\_blades d(pitch)/dt = limited - pitch.
Energy: exchanges none; the drive of the blades needs power that is not in it.
The default values suit a small turbine of 5 kW.

| Input | Unit | Meaning |
| --- | --- | --- |
| `w` | `rad/s` | w |

| Output | Unit | Meaning |
| --- | --- | --- |
| `pitch` | `deg` | b |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `w_max` | `28` | `rad/s` | Speed that the rotor should not exceed |
| `K_p` | `2` | `deg*s/rad` | Pitch for each radian per second above it |
| `K_i` | `1` | `deg/rad` | The same for each second that this lasts |
| `pitch_max` | `45` | `deg` | Largest pitch |
| `T_blades` | `0.3` | `s` | Time constant of the blades |
| `T_back` | `1` | `s` | Time constant with which the sum leaves a limit |

Equations:

```scape
intermediates(Access = private)
    e = w - w_max;
    wanted = K_p * e + s;
    limited = min(max(wanted, 0), pitch_max);
end

equations
    assert(w_max > {0, 'rad/s'} && T_blades > {0, 's'} && T_back > {0, 's'}, 'w_max, T_blades and T_back must be greater than 0');
    assert(K_p >= {0, 'deg*s/rad'} && K_i >= {0, 'deg/rad'}, 'K_p and K_i must be 0 or more');
    assert(pitch_max > 0 && pitch_max <= pi / 2, 'pitch_max must be above 0 and at most 90 degrees');
    der(s) == K_i * e + (limited - wanted) / T_back;
    T_blades * der(angle) == limited - angle;
    pitch == angle;
end
```

## `power_coefficient`

Power coefficient of a wind rotor
The share of the power of the wind that a rotor takes, at the tip speed ratio times lambda\_opt and the pitch of the
blades in degrees. It is C\_p\_max at a ratio of 1 without pitch.

**Equations:** the curve of J. G. Slootweg et al., IEEE Transactions on Power Systems 18, 144 (2003), for the tip speed ratio l and the
pitch b, c = 0.73 (151 x - 0.58 b - 0.002 b^2.14 - 13.2) exp(-18.4 x) with x = 1/(l - 0.02 b) - 0.003/(b^3 + 1).
Without pitch its largest value is 0.4412 at l = 6.908, and both axes are stretched to C\_p\_max and lambda\_opt.

```scape
c = power_coefficient(ratio, pitch, C_p_max, lambda_opt)
```

## `turbine`

Wind rotor
Turns R forward against its case C with the share of the power of the wind that its power coefficient gives.

**Assumptions:** the wind is the same over the whole rotor and meets it from the front, and the rotor follows it at once. The inertia is
separate. The power coefficient has the shape of large turbines with three blades, stretched to C\_p\_max and lambda\_opt.

**Equations:** with l = w radius/wind, the power is rho/2 pi radius^2 wind^3 C\_p(l, pitch), and the torque is this
divided by w. energy.wind.power\_coefficient has the curve.
Energy: stores none. The power comes from the wind; it is negative if the rotor turns much faster than lambda\_opt demands.
Limits: below a tenth of lambda\_opt it has no torque, so it does not start by itself; give the shaft a speed at the start. Without wind it
does not brake. The shape of the curve below one half of lambda\_opt and above twice of it is only an estimate; far
above, C\_p is a large negative number, because it relates the power that turns the rotor to that of a weak wind. There is a
warning above three times lambda\_opt. Below 0.01 m/s, C\_p shows 0.
The default values are typical of a small turbine of 5 kW. energy.data\_sheets.wind\_turbine finds C\_p\_max and
lambda\_opt from the numbers of a data sheet.

| Node | Domain | Meaning |
| --- | --- | --- |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `wind` | `m/s` | Speed of the wind, v |
| `pitch` | `deg` | Angle by which the blades are turned out of the wind, b |

| Output | Unit | Meaning |
| --- | --- | --- |
| `power` | `W` | Power that the rotor gives to the shaft, P |
| `C_p` |  | Power coefficient, cp |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `radius` | `2.7` | `m` | Radius of the rotor |
| `C_p_max` | `0.42` |  | Largest power coefficient |
| `lambda_opt` | `7` |  | Ratio of the speed of the tips to that of the wind for which it holds |
| `rho` | `1.225` | `kg/m^3` | Density of the air |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `iced` |  |  | Ice or dirt on the blades takes a part of the torque at every speed |
| `iced.left` | `0.7` |  | Torque that is left, as a share |

Equations from `foundation.mechanical.rotational.branch`:

```scape
branches
  t : R.t -> C.t;
end

equations
  w == R.w - C.w;
end
```

Equations:

```scape
intermediates(Access = private)
    speed = max(wind, {0.01, 'm/s'});
    ratio = max(w * radius / speed / lambda_opt, 0.1);
    share = energy.wind.power_coefficient(ratio, 180 / pi * pitch, C_p_max, lambda_opt);
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    supply = t * w;
end

equations
    assert(radius > {0, 'm'} && rho > {0, 'kg/m^3'}, 'radius and rho must be greater than 0');
    assert(C_p_max > 0 && C_p_max < 16 / 27, 'C_p_max must be above 0 and below the limit of Betz, 16/27');
    assert(lambda_opt > 0, 'lambda_opt must be greater than 0');
    assert(wind >= {0, 'm/s'}, 'wind must be 0 m/s or more');
    assert(pitch >= -1e-6 && pitch <= pi / 2 + 1e-6, 'pitch must be between 0 and 90 degrees');
    t == -rho / 2 * pi * radius^3 * speed^2 * share / (ratio * lambda_opt);
    power == -t * w;
    C_p == (if wind > {0.01, 'm/s'}, share else 0 end);
    assert(ratio <= 3 || wind < {1, 'm/s'}, 'the rotor turns more than three times as fast as lambda_opt demands, where its curve is only a guess', Action = simscape.enum.assert.action.warn);
end

faults
    fault iced
        % Ice or dirt on the blades takes a part of the torque at every speed
        parameters
            left = 0.7;  % Torque that is left, as a share
        end
        changes
            share = share * (1 - (1 - left) * severity);
        end
        equations
            assert(left >= 0 && left <= 1, 'left must be between 0 and 1');
        end
    end
end
```
