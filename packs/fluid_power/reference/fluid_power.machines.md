<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# fluid\_power.machines

## `compensated_pump`

Pump with a pressure compensator
Moves liquid from A to B, as much as is needed to hold a pressure. It works with its full
displacement until the pressure difference comes near p\_set, and then reduces it, down to what its leak takes.

**Assumptions:** the leak goes from one port to the other, not to a separate drain. The machine holds no liquid
and has no inertia. The flow does not pulse. The density is that at the mean pressure.

**Equations:** mass flow = density (y D w + leakage D dp/mu) and torque from R to C = friction - y D dp, where D is the
displacement, dp the pressure of A above B, w the speed of R relative to C and mu the dynamic viscosity.
The friction is drag D mu w + friction D \|dp\|, against the motion. This is the model of W. E. Wilson.
fluid\_power.data\_sheets.pump\_losses finds the coefficients from the efficiencies.
The share y of the displacement follows (p\_set + dp)/p\_range, held between 0 and 1, with the time constant tau.
Energy: turns the power of the shaft into that of the liquid; heat is the difference, which leaves the network.
Limits: without a flow, the pressure stays a little below p\_set, where the pump covers its leak. If the flow
stops suddenly, the pressure rises above p\_set until the pump has turned back, so a relief valve is needed.
Above p\_max at a port, the machine only gives a warning.
The default values are typical of an axial piston machine of 45 cm^3.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that leak and friction take, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `displacement` | `45` | `cm^3/rev` | Largest volume moved by each turn |
| `leakage` | `k_leak` |  | Coefficient of the leak |
| `drag` | `k_drag` |  | Coefficient of the viscous friction |
| `friction` | `k_friction` |  | Coefficient of the friction in proportion to the pressure |
| `no_load_torque` | `0` | `N*m` | Friction that depends on nothing |
| `w_transition` | `5` | `rpm` | Speed over which the friction changes its sign |
| `p_max` | `350` | `bar` | Highest absolute pressure at the ports that is permitted |
| `dp_nominal` | `200` | `bar` | Pressure difference at which the efficiencies hold |
| `w_nominal` | `1500` | `rpm` | Speed at which they hold |
| `nu_nominal` | `46` | `mm^2/s` | Kinematic viscosity at which they hold |
| `rho_nominal` | `870` | `kg/m^3` | Density at which they hold |
| `efficiency_volumetric` | `0.95` |  | Volumetric efficiency there, with full displacement |
| `efficiency_total` | `0.88` |  | Total efficiency there, with full displacement |
| `viscous_share` | `0.3` |  | Part of the friction there that comes from the viscosity |
| `p_set` | `200` | `bar` | Pressure difference at which nothing is moved any more |
| `p_range` | `10` | `bar` | Range below it over which the displacement falls |
| `tau` | `30` | `ms` | Time constant of the displacement |
| `y_start` | `1` |  | Share of the displacement at the start |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `dp` | `0` | `Pa` | Pressure of A above B |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |
| `y` | `y_start` |  | Share of the displacement |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | The gaps have become wider and the surfaces rough. The losses keep their dependence on pressure, speed and viscosity. |
| `worn.leaks` | `3` |  | Leak relative to that before |
| `worn.rubs` | `1` |  | Friction relative to that before |

Equations from `foundation.isothermal_liquid.branch`:

```scape
branches
  mdot : A.mdot -> B.mdot;
end

equations
  dp == A.p - B.p;
end
```

Equations from `fluid_power.machines.machine`:

```scape
branches
    t : R.t -> C.t;
end

intermediates
    share = 1;
    [rho, softness] = foundation.isothermal_liquid.density((A.p + B.p) / 2, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
    mu = rho * A.nu_atm;
    [leak, rub] = fluid_power.machines.losses(dp, w, mu, displacement, leakage, drag, friction, no_load_torque, ...
        {1, 'bar'}, w_transition);
end

equations
    assert(displacement > {0, 'm^3/rad'}, 'displacement must be greater than 0 m^3/rad');
    assert(leakage >= 0 && drag >= 0 && friction >= 0, 'leakage, drag and friction must be 0 or more');
    assert(no_load_torque >= {0, 'N*m'}, 'no_load_torque must be 0 N*m or more');
    assert(w_transition > {0, 'rad/s'}, 'w_transition must be greater than 0 rad/s');
    assert(p_max > {0, 'Pa'}, 'p_max must be greater than 0 Pa');
    assert(max(A.p, B.p) <= p_max, 'the pressure at a port of the machine is above p_max; a relief valve could limit it', Action = simscape.enum.assert.action.warn);
    w == R.w - C.w;
    mdot == rho * (share * displacement * w + leak);
    t == rub - share * displacement * dp;
    heat == t * w + mdot * (A.w - B.w);
end

faults
    fault worn
        % The gaps have become wider and the surfaces rough. The losses keep their dependence on pressure, speed and viscosity.
        parameters
            leaks = 3;  % Leak relative to that before
            rubs = 1;   % Friction relative to that before
        end
        changes
            leakage = leakage * (1 + (leaks - 1) * severity);
            drag = drag * (1 + (rubs - 1) * severity);
            friction = friction * (1 + (rubs - 1) * severity);
        end
        equations
            assert(leaks >= 0, 'leaks must be 0 or more');
            assert(rubs >= 0, 'rubs must be 0 or more');
        end
    end
end
```

Equations:

```scape
intermediates(Access = private, Energy = stored)
    kept = {0, 'J'};
end

intermediates(Access = private, Energy = lost)
    taken = heat;
end

equations
    assert(p_range > {0, 'Pa'} && p_range < p_set, 'p_range must be above 0 Pa and below p_set');
    assert(tau > {0, 's'}, 'tau must be greater than 0 s');
    assert(y_start >= 0 && y_start <= 1, 'y_start must be between 0 and 1');
    tau * der(y) == fluid_power.valves.ramp((p_set + dp) / p_range) - y;
end
```

## `losses`

Leak and friction of a displacement machine
The model of W. E. Wilson: the leak is laminar, and the friction consists of a part from the
viscosity, a part from the pressure and a constant one. `leak` is a volume flow in the direction of the falling
pressure and `rub` the torque that friction takes, with the sign of the speed.

```scape
[leak, rub] = losses(dp, w, mu, displacement, leakage, drag, friction, no_load_torque, dp_small, w_small)
```

## `variable_motor`

Hydraulic motor with a variable displacement
Liquid that flows from A to B turns R forward against C. The signal u sets the volume that each
turn takes; a negative u turns the motion round. With u = 1 it is a motor with a fixed displacement.

**Assumptions:** the leak goes from one port to the other, not to a separate drain. The machine holds no liquid
and has no inertia. The flow does not pulse. The density is that at the mean pressure.

**Equations:** mass flow = density (u D w + leakage D dp/mu) and torque from R to C = friction - u D dp, where D is the
displacement, dp the pressure of A above B, w the speed of R relative to C and mu the dynamic viscosity.
The friction is drag D mu w + friction D \|dp\|, against the motion. This is the model of W. E. Wilson.
fluid\_power.data\_sheets.motor\_losses finds the coefficients from the efficiencies.
Energy: turns the power of the liquid into that of the shaft; heat is the difference, which leaves the network.
Limits: the liquid at each port needs a chamber or a reservoir.
Above p\_max at a port, the machine only gives a warning.
The default values are typical of an axial piston machine of 45 cm^3.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | Share of the displacement from -1 to 1, u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that leak and friction take, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `displacement` | `45` | `cm^3/rev` | Largest volume moved by each turn |
| `leakage` | `k_leak` |  | Coefficient of the leak |
| `drag` | `k_drag` |  | Coefficient of the viscous friction |
| `friction` | `k_friction` |  | Coefficient of the friction in proportion to the pressure |
| `no_load_torque` | `0` | `N*m` | Friction that depends on nothing |
| `w_transition` | `5` | `rpm` | Speed over which the friction changes its sign |
| `p_max` | `350` | `bar` | Highest absolute pressure at the ports that is permitted |
| `dp_nominal` | `200` | `bar` | Pressure difference at which the efficiencies hold |
| `w_nominal` | `1500` | `rpm` | Speed at which they hold |
| `nu_nominal` | `46` | `mm^2/s` | Kinematic viscosity at which they hold |
| `rho_nominal` | `870` | `kg/m^3` | Density at which they hold |
| `efficiency_volumetric` | `0.95` |  | Volumetric efficiency there, with full displacement |
| `efficiency_total` | `0.88` |  | Total efficiency there, with full displacement |
| `viscous_share` | `0.3` |  | Part of the friction there that comes from the viscosity |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `dp` | `0` | `Pa` | Pressure of A above B |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | The gaps have become wider and the surfaces rough. The losses keep their dependence on pressure, speed and viscosity. |
| `worn.leaks` | `3` |  | Leak relative to that before |
| `worn.rubs` | `1` |  | Friction relative to that before |

Equations from `foundation.isothermal_liquid.branch`:

```scape
branches
  mdot : A.mdot -> B.mdot;
end

equations
  dp == A.p - B.p;
end
```

Equations from `fluid_power.machines.machine`:

```scape
branches
    t : R.t -> C.t;
end

intermediates
    share = 1;
    [rho, softness] = foundation.isothermal_liquid.density((A.p + B.p) / 2, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
    mu = rho * A.nu_atm;
    [leak, rub] = fluid_power.machines.losses(dp, w, mu, displacement, leakage, drag, friction, no_load_torque, ...
        {1, 'bar'}, w_transition);
end

equations
    assert(displacement > {0, 'm^3/rad'}, 'displacement must be greater than 0 m^3/rad');
    assert(leakage >= 0 && drag >= 0 && friction >= 0, 'leakage, drag and friction must be 0 or more');
    assert(no_load_torque >= {0, 'N*m'}, 'no_load_torque must be 0 N*m or more');
    assert(w_transition > {0, 'rad/s'}, 'w_transition must be greater than 0 rad/s');
    assert(p_max > {0, 'Pa'}, 'p_max must be greater than 0 Pa');
    assert(max(A.p, B.p) <= p_max, 'the pressure at a port of the machine is above p_max; a relief valve could limit it', Action = simscape.enum.assert.action.warn);
    w == R.w - C.w;
    mdot == rho * (share * displacement * w + leak);
    t == rub - share * displacement * dp;
    heat == t * w + mdot * (A.w - B.w);
end

faults
    fault worn
        % The gaps have become wider and the surfaces rough. The losses keep their dependence on pressure, speed and viscosity.
        parameters
            leaks = 3;  % Leak relative to that before
            rubs = 1;   % Friction relative to that before
        end
        changes
            leakage = leakage * (1 + (leaks - 1) * severity);
            drag = drag * (1 + (rubs - 1) * severity);
            friction = friction * (1 + (rubs - 1) * severity);
        end
        equations
            assert(leaks >= 0, 'leaks must be 0 or more');
            assert(rubs >= 0, 'rubs must be 0 or more');
        end
    end
end
```

## `variable_pump`

Pump with a variable displacement
Moves liquid from A to B if R turns forward against C. The signal u sets the volume that each
turn moves; a negative u turns the flow round. With u = 1 it is a pump with a fixed displacement.

**Assumptions:** the leak goes from one port to the other, not to a separate drain. The machine holds no liquid
and has no inertia. The flow does not pulse. The density is that at the mean pressure.

**Equations:** mass flow = density (u D w + leakage D dp/mu) and torque from R to C = friction - u D dp, where D is the
displacement, dp the pressure of A above B, w the speed of R relative to C and mu the dynamic viscosity.
The friction is drag D mu w + friction D \|dp\|, against the motion. This is the model of W. E. Wilson.
fluid\_power.data\_sheets.pump\_losses finds the coefficients from the efficiencies.
Energy: turns the power of the shaft into that of the liquid; heat is the difference, which leaves the network.
Limits: the liquid at each port needs a chamber or a reservoir.
Above p\_max at a port, the machine only gives a warning.
The default values are typical of an axial piston machine of 45 cm^3.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | Share of the displacement from -1 to 1, u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that leak and friction take, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `displacement` | `45` | `cm^3/rev` | Largest volume moved by each turn |
| `leakage` | `k_leak` |  | Coefficient of the leak |
| `drag` | `k_drag` |  | Coefficient of the viscous friction |
| `friction` | `k_friction` |  | Coefficient of the friction in proportion to the pressure |
| `no_load_torque` | `0` | `N*m` | Friction that depends on nothing |
| `w_transition` | `5` | `rpm` | Speed over which the friction changes its sign |
| `p_max` | `350` | `bar` | Highest absolute pressure at the ports that is permitted |
| `dp_nominal` | `200` | `bar` | Pressure difference at which the efficiencies hold |
| `w_nominal` | `1500` | `rpm` | Speed at which they hold |
| `nu_nominal` | `46` | `mm^2/s` | Kinematic viscosity at which they hold |
| `rho_nominal` | `870` | `kg/m^3` | Density at which they hold |
| `efficiency_volumetric` | `0.95` |  | Volumetric efficiency there, with full displacement |
| `efficiency_total` | `0.88` |  | Total efficiency there, with full displacement |
| `viscous_share` | `0.3` |  | Part of the friction there that comes from the viscosity |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `dp` | `0` | `Pa` | Pressure of A above B |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | The gaps have become wider and the surfaces rough. The losses keep their dependence on pressure, speed and viscosity. |
| `worn.leaks` | `3` |  | Leak relative to that before |
| `worn.rubs` | `1` |  | Friction relative to that before |

Equations from `foundation.isothermal_liquid.branch`:

```scape
branches
  mdot : A.mdot -> B.mdot;
end

equations
  dp == A.p - B.p;
end
```

Equations from `fluid_power.machines.machine`:

```scape
branches
    t : R.t -> C.t;
end

intermediates
    share = 1;
    [rho, softness] = foundation.isothermal_liquid.density((A.p + B.p) / 2, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
    mu = rho * A.nu_atm;
    [leak, rub] = fluid_power.machines.losses(dp, w, mu, displacement, leakage, drag, friction, no_load_torque, ...
        {1, 'bar'}, w_transition);
end

equations
    assert(displacement > {0, 'm^3/rad'}, 'displacement must be greater than 0 m^3/rad');
    assert(leakage >= 0 && drag >= 0 && friction >= 0, 'leakage, drag and friction must be 0 or more');
    assert(no_load_torque >= {0, 'N*m'}, 'no_load_torque must be 0 N*m or more');
    assert(w_transition > {0, 'rad/s'}, 'w_transition must be greater than 0 rad/s');
    assert(p_max > {0, 'Pa'}, 'p_max must be greater than 0 Pa');
    assert(max(A.p, B.p) <= p_max, 'the pressure at a port of the machine is above p_max; a relief valve could limit it', Action = simscape.enum.assert.action.warn);
    w == R.w - C.w;
    mdot == rho * (share * displacement * w + leak);
    t == rub - share * displacement * dp;
    heat == t * w + mdot * (A.w - B.w);
end

faults
    fault worn
        % The gaps have become wider and the surfaces rough. The losses keep their dependence on pressure, speed and viscosity.
        parameters
            leaks = 3;  % Leak relative to that before
            rubs = 1;   % Friction relative to that before
        end
        changes
            leakage = leakage * (1 + (leaks - 1) * severity);
            drag = drag * (1 + (rubs - 1) * severity);
            friction = friction * (1 + (rubs - 1) * severity);
        end
        equations
            assert(leaks >= 0, 'leaks must be 0 or more');
            assert(rubs >= 0, 'rubs must be 0 or more');
        end
    end
end
```
