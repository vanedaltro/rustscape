<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# fluid\_power.thermal

## `oil`

Hydraulic oil that becomes thin as it warms up
Makes the liquid of the network that it is connected to a mineral oil. Its viscosity follows from
those at 40 degC and 100 degC. Without it, a network contains water.

**Assumptions:** specific heat and conductivity are constant, the density changes in proportion to pressure and
temperature, and the pressure does not change the viscosity. The oil hardly evaporates.

**Equations:** density = rho\_40 (1 + (p - p\_ref)/beta - alpha (T - T\_ref)) and enthalpy = cp (T - T\_ref) +
(1 - alpha T\_ref) (p - p\_ref)/rho\_40, with T\_ref = 40 degC and p\_ref = 1 atm; the viscosity is that of
fluid\_power.data\_sheets.oil\_viscosity.
Energy: none passes through it.
Limits: from -10 degC to 110 degC and up to 500 bar.
The default values are typical of an oil of the class ISO VG 46.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `mu_TLU` | `rho_TLU.*nu_TLU` | `13 by 5 array kg*m^-1*s^-1` | Dynamic viscosity, only for components of your own |
| `Pr_TLU` | `mu_TLU.*cp_TLU./k_TLU` | `13 by 5 array` | Prandtl number, only for components of your own |
| `T_min` | `263.15` | `K` | Lowest temperature of the range |
| `T_max` | `383.15` | `K` | Highest temperature of the range |
| `p_min` | `1e4` | `Pa` | Lowest pressure of the range |
| `p_max` | `5e7` | `Pa` | Highest pressure of the range |
| `range_check` | `foundation.enum.range_check.error` | `foundation.enum.range_check`: `error`, `warn`, `limit` | What happens outside the range |
| `nu_40` | `46` | `mm^2/s` | Kinematic viscosity at 40 degC |
| `nu_100` | `6.8` | `mm^2/s` | Kinematic viscosity at 100 degC |
| `rho_40` | `860` | `kg/m^3` | Density at 40 degC |
| `beta` | `1.5e9` | `Pa` | Bulk modulus |
| `alpha` | `7e-4` | `1/K` | Thermal expansion |
| `cp` | `1950` | `J/(kg*K)` | Specific heat |
| `k` | `0.13` | `W/(m*K)` | Thermal conductivity |

Equations from `foundation.thermal_liquid.utilities.properties`:

```scape
equations
  assert(all(diff(rho_TLU, 1, 2) > {0, 'kg/m^3'}, 'all'), 'rho_TLU must rise with the pressure in every row');
  assert(all(rho_TLU > {0, 'kg/m^3'}, 'all'), 'rho_TLU must be greater than 0 kg/m^3');
  assert(all(diff(u_TLU, 1, 1) > {0, 'J/kg'}, 'all'), 'u_TLU must rise with the temperature in every column');
  assert(all(nu_TLU > {0, 'm^2/s'}, 'all'), 'nu_TLU must be greater than 0 m^2/s');
  assert(all(cp_TLU > {0, 'J/(kg*K)'}, 'all'), 'cp_TLU must be greater than 0 J/(kg*K)');
  assert(all(k_TLU > {0, 'W/(m*K)'}, 'all'), 'k_TLU must be greater than 0 W/(m*K)');
  assert(T_min > {0, 'K'} && T_min < T_max, 'T_min must be above 0 K and below T_max');
  assert(p_min > {0, 'Pa'} && p_min < p_max, 'p_min must be above 0 Pa and below p_max');
end
```

Equations:

```scape
equations
    assert(rho_40 > {0, 'kg/m^3'} && beta > {0, 'Pa'}, 'rho_40 and beta must be greater than 0');
    assert(cp > {0, 'J/(kg*K)'} && k > {0, 'W/(m*K)'}, 'cp and k must be greater than 0');
end
```

## `tank`

Tank with a level, for thermal liquids
An open tank from which a pump sucks and to which all liquid returns. All lines end below the surface.

**Assumptions:** the walls are upright, the liquid rests and is well mixed, and air passes freely, so the pressure above the surface
stays the same. All ports lie at the bottom, because a network knows no heights.

**Equations:** p = p\_environment + density gravity h at A, and mass = density area h.
The liquid gives off heat through the walls to the thermal port H, with conductance K.
Energy: stores that of the liquid and of its weight, density gravity area h^2/2, and gives p\_environment
times the change of its volume to the air.
Limits: the run stops if the tank runs dry or over.
The default values are typical of a small power unit with 40 l.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `level` | `m` | level |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `area` | `0.12` | `m^2` | Area of the bottom |
| `height` | `0.4` | `m` | Height of the walls |
| `level_min` | `0.02` | `m` | Level at which the pump would suck air |
| `level_start` | `0.33` | `m` | Level at the start |
| `p_environment` | `101325` | `Pa` | Pressure of the air |
| `gravity` | `9.81` | `m/s^2` | Acceleration of gravity |
| `K` | `15` | `W/K` | Conductance of the walls to H |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `p` | `101325` | `Pa` | Pressure |
| `T` | `293.15` | `K` | Temperature |
| `mdot` | `0` | `kg/s` | Mass flow into the volume |
| `Phi` | `0` | `W` | Energy flow into the volume |
| `Q` | `0` | `W` | Heat flow into the liquid |
| `mass` | `1` | `kg` | Mass of the liquid |
| `energy` | `0` | `J` | Internal energy of the liquid |
| `h` | `level_start` | `m` | Level |
| `rate` | `0` | `m/s` | Speed at which the level rises |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `fan_stopped` |  |  | The walls are cooled by still air only, which this counts as a share of K |
| `fan_stopped.share` | `0.3` |  | Conductance that is left, as a share |

Equations from `foundation.thermal_liquid.volume`:

```scape
branches
  mdot : A.mdot -> *;
  Phi : A.Phi -> *;
  Q : H.Q -> *;
end

intermediates
  space = {1e-3, 'm^3'};
  growth = {0, 'm^3/s'};
  rho = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.rho_TLU, T, p);
  u = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.u_TLU, T, p);
  p_vapor = tablelookup(A.T_TLU, A.p_vapor_TLU, T, interpolation = smooth, extrapolation = nearest);
end

intermediates (Access = private, Energy = stored)
  contents = energy;
end

intermediates (Access = private, Energy = lost)
  warmth = -Q;   % Heat that leaves at H
end

equations
  assert(space > {0, 'm^3'}, 'the volume of the liquid must stay above 0 m^3');
  assert(p >= p_vapor || A.properties_range_check ~= 1, ...
      'the pressure is below that at which the liquid boils');
  assert(p >= p_vapor || A.properties_range_check ~= 2, ...
      'the pressure is below that at which the liquid boils', Action = simscape.enum.assert.action.warn);
  p == A.p;
  T == A.T;
  mass == space*rho;
  energy == mass*u;
  let
    rho_rate = foundation.thermal_liquid.rate(A.T_TLU, A.p_TLU, A.rho_TLU, T, p, der(T), der(p));
    u_rate = foundation.thermal_liquid.rate(A.T_TLU, A.p_TLU, A.u_TLU, T, p, der(T), der(p));
  in
    mdot == space*rho_rate + rho*growth;
    Phi + Q == mdot*u + mass*u_rate + p*growth;
  end
end
```

Equations:

```scape
equations
    assert(area > {0, 'm^2'}, 'area must be greater than 0 m^2');
    assert(gravity >= {0, 'm/s^2'}, 'gravity must be 0 m/s^2 or more');
    assert(level_min > {0, 'm'} && level_min < height, 'level_min must be above 0 m and below height');
    assert(level_start > level_min && level_start < height, 'level_start must be between level_min and height');
    assert(h > level_min, 'the tank runs dry');
    assert(h < height, 'the tank runs over');
    assert(K >= {0, 'W/K'}, 'K must be 0 W/K or more');
    der(h) == rate;
    Q == K * (H.T - T);
    p == p_environment + rho * gravity * h;
    level == h;
end

faults
    fault fan_stopped
        % The walls are cooled by still air only, which this counts as a share of K
        parameters
            share = 0.3;  % Conductance that is left, as a share
        end
        changes
            K = K * (1 - (1 - share) * severity);
        end
        equations
            assert(share >= 0 && share <= 1, 'share must be between 0 and 1');
        end
    end
end
```

## `throttle`

Adjustable throttle, for thermal liquids
An opening that a signal sets from closed to fully open. The liquid becomes warmer as it loses pressure.

**Assumptions:** sharp edges, so that the viscosity matters only for tiny flows. The throttle holds no
liquid and exchanges no heat with its surroundings.

**Equations:** mass flow = share times that of foundation.fluid.liquid\_orifice, where the share is s, but at
least leak. The enthalpy of the liquid stays the same.
Energy: passes on all of it.
Limits: it is tight if s and leak are 0; then liquid behind it needs a chamber.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | s |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `area` | `30` | `mm^2` | Area when fully open |
| `leak` | `0` |  | Share that stays open when the valve is closed |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the liquid |
| `dp` | `0` | `Pa` | Pressure of A above B |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | It does not move any more |
| `leaking` |  |  | Dirt or wear leaves a gap, also if it is closed |
| `leaking.gap` | `0.02` |  | Share of the area that is always open |
| `clogged` |  |  | Dirt narrows the way |
| `clogged.left` | `0.2` |  | Area that is left, as a share |

Equations from `foundation.thermal_liquid.branch`:

```scape
branches
  mdot : A.mdot -> B.mdot;
  Phi : A.Phi -> B.Phi;
  work : * -> B.Phi;
end

intermediates
  power = {0, 'W'};
  T_mean = (A.T + B.T)/2;
  p_mean = (A.p + B.p)/2;
  rho = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.rho_TLU, T_mean, p_mean);
  nu = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.nu_TLU, T_mean, p_mean);
end

equations
  assert(port_area > {0, 'm^2'}, 'port_area must be greater than 0 m^2');
  assert(port_distance > {0, 'm'}, 'port_distance must be greater than 0 m');
  dp == A.p - B.p;
  work == power;
  let
    h_A = foundation.thermal_liquid.enthalpy(A.T_TLU, A.p_TLU, A.rho_TLU, A.u_TLU, A.T, A.p);
    h_B = foundation.thermal_liquid.enthalpy(A.T_TLU, A.p_TLU, A.rho_TLU, A.u_TLU, B.T, B.p);
    k = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.k_TLU, T_mean, p_mean);
    cp = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.cp_TLU, T_mean, p_mean);
    exchange = k*port_area/(cp*port_distance);
    % The share of the liquid that enters at B: 0 or 1 for a large flow
    returning = (1 - mdot/sqrt(mdot^2 + 4*exchange^2))/2;
  in
    % The power joins the liquid on its way out, wherever that is.
    Phi == foundation.fluid.stream(mdot, h_A, h_B, exchange, ...
        k*port_area/port_distance*(A.T - B.T)) - returning*power;
  end
end
```

Equations from `fluid_power.thermal.path`:

```scape
intermediates(Access = private)
    share = leak + (1 - leak) * fluid_power.valves.ramp(s);  % Share of the area that is open
end

equations
    assert(area > {0, 'm^2'} && area < port_area, 'area must be above 0 m^2 and below port_area');
    assert(leak >= 0 && leak < 1, 'leak must be at least 0 and below 1');
    assert(Cd > 0, 'Cd must be greater than 0');
    assert(Re_critical > 0, 'Re_critical must be greater than 0');
    mdot == share * foundation.fluid.liquid_orifice(dp, rho, nu, area, port_area, Cd, Re_critical);
end

faults
    fault stuck
        % It does not move any more
        changes
            share = frozen(share);
        end
    end
    fault leaking
        % Dirt or wear leaves a gap, also if it is closed
        parameters
            gap = 0.02;  % Share of the area that is always open
        end
        changes
            share = nozc(max(share, gap * severity));
        end
        equations
            assert(gap >= 0 && gap <= 1, 'gap must be between 0 and 1');
        end
    end
    fault clogged
        % Dirt narrows the way
        parameters
            left = 0.2;  % Area that is left, as a share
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

## `valve_4_3`

Directional valve with four ports and three positions, for thermal liquids
With s = 1 the pump at P feeds A, and B returns to the tank at T; with s = -1 it is the other way
round. In the middle, `middle` says what is joined. Positions between them throttle, as in a
proportional valve.

**Assumptions:** the ways through the valve act like sharp openings, whose area grows in proportion to the way of
the spool. The forces of the flow on the spool are left out. The valve holds no liquid.

**Equations:** each way opens from the share overlap of the stroke on. The ways of the middle position
close in proportion until the edges begin to open. The flow through a way follows from its
share, the area and the pressure difference as foundation.fluid.liquid\_orifice says. area comes from a point
of a data sheet with fluid\_power.data\_sheets.area\_from\_flow.
Energy: passes on all of it, so the liquid becomes warmer as it loses pressure.
Limits: put a chamber or a pipe at each port that can be shut off, because liquid there has no
pressure of its own.
The default values are typical of a valve of size 6.

![Parts and connections of `valve_4_3`](diagrams/fluid_power.thermal.valve_4_3.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `P` | `foundation.thermal_liquid.thermal_liquid` | P |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |
| `T` | `foundation.thermal_liquid.thermal_liquid` | T |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Position of the spool, s |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `area` | `30` | `mm^2` | Area of each way when fully open |
| `leak` | `1e-4` |  | Share of the area that leaks when closed |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |
| `middle` | `fluid_power.valves.centre.closed` | [`fluid_power.valves.centre`](fluid_power.valves.md#centre): `closed`, `open`, `tandem`, `float`, `regenerative` | What the middle position joins |
| `overlap` | `0.1` |  | Share of the stroke before an edge opens; negative if it is open in the middle |

| Part | Component | Meaning |
| --- | --- | --- |
| `edges` | `fluid_power.valves.spool_edges` |  |
| `pa` | `fluid_power.thermal.path` |  |
| `pb` | `fluid_power.thermal.path` |  |
| `at` | `fluid_power.thermal.path` |  |
| `bt` | `fluid_power.thermal.path` |  |
| `pt` | `fluid_power.thermal.path` |  |

Equations:

```scape
connections
    connect(s, edges.s);
    connect(P, pa.A);
    connect(pa.B, A);
    connect(edges.pa, pa.s);
    connect(P, pb.A);
    connect(pb.B, B);
    connect(edges.pb, pb.s);
    connect(A, at.A);
    connect(at.B, T);
    connect(edges.at, at.s);
    connect(B, bt.A);
    connect(bt.B, T);
    connect(edges.bt, bt.s);
    connect(P, pt.A);
    connect(pt.B, T);
    connect(edges.pt, pt.s);
end
```

## `variable_motor`

Hydraulic motor with a variable displacement, for thermal liquids
Liquid that flows from A to B turns R forward against C. The signal u sets the volume that each
turn takes; a negative u turns the motion round. With u = 1 it is a motor with a fixed displacement.

**Assumptions:** the leak goes from one port to the other, not to a separate drain. The machine holds no liquid
and has no inertia. The flow does not pulse. The density is that at the mean pressure.

**Equations:** mass flow = density (u D w + leakage D dp/mu) and torque from R to C = friction - u D dp, where D is the
displacement, dp the pressure of A above B, w the speed of R relative to C and mu the dynamic viscosity.
The friction is drag D mu w + friction D \|dp\|, against the motion. This is the model of W. E. Wilson.
fluid\_power.data\_sheets.motor\_losses finds the coefficients from the efficiencies.
Energy: takes the power of the shaft out of the liquid, so all losses warm it.
Limits: the liquid at each port needs a chamber or a reservoir.
Above p\_max at a port, the machine only gives a warning.
The default values are typical of an axial piston machine of 45 cm^3.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | Share of the displacement from -1 to 1, u |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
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
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the liquid |
| `dp` | `0` | `Pa` | Pressure of A above B |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | The gaps have become wider and the surfaces rough. The losses keep their dependence on pressure, speed and viscosity. |
| `worn.leaks` | `3` |  | Leak relative to that before |
| `worn.rubs` | `1` |  | Friction relative to that before |

Equations from `foundation.thermal_liquid.branch`:

```scape
branches
  mdot : A.mdot -> B.mdot;
  Phi : A.Phi -> B.Phi;
  work : * -> B.Phi;
end

intermediates
  power = {0, 'W'};
  T_mean = (A.T + B.T)/2;
  p_mean = (A.p + B.p)/2;
  rho = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.rho_TLU, T_mean, p_mean);
  nu = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.nu_TLU, T_mean, p_mean);
end

equations
  assert(port_area > {0, 'm^2'}, 'port_area must be greater than 0 m^2');
  assert(port_distance > {0, 'm'}, 'port_distance must be greater than 0 m');
  dp == A.p - B.p;
  work == power;
  let
    h_A = foundation.thermal_liquid.enthalpy(A.T_TLU, A.p_TLU, A.rho_TLU, A.u_TLU, A.T, A.p);
    h_B = foundation.thermal_liquid.enthalpy(A.T_TLU, A.p_TLU, A.rho_TLU, A.u_TLU, B.T, B.p);
    k = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.k_TLU, T_mean, p_mean);
    cp = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.cp_TLU, T_mean, p_mean);
    exchange = k*port_area/(cp*port_distance);
    % The share of the liquid that enters at B: 0 or 1 for a large flow
    returning = (1 - mdot/sqrt(mdot^2 + 4*exchange^2))/2;
  in
    % The power joins the liquid on its way out, wherever that is.
    Phi == foundation.fluid.stream(mdot, h_A, h_B, exchange, ...
        k*port_area/port_distance*(A.T - B.T)) - returning*power;
  end
end
```

Equations from `fluid_power.thermal.machine`:

```scape
branches
    t : R.t -> C.t;
end

intermediates
    share = 1;
    mu = rho * nu;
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

Pump with a variable displacement, for thermal liquids
Moves liquid from A to B if R turns forward against C. The signal u sets the volume that each
turn moves; a negative u turns the flow round. With u = 1 it is a pump with a fixed displacement.

**Assumptions:** the leak goes from one port to the other, not to a separate drain. The machine holds no liquid
and has no inertia. The flow does not pulse. The density is that at the mean pressure.

**Equations:** mass flow = density (u D w + leakage D dp/mu) and torque from R to C = friction - u D dp, where D is the
displacement, dp the pressure of A above B, w the speed of R relative to C and mu the dynamic viscosity.
The friction is drag D mu w + friction D \|dp\|, against the motion. This is the model of W. E. Wilson.
fluid\_power.data\_sheets.pump\_losses finds the coefficients from the efficiencies.
Energy: gives the liquid the power of the shaft, so all losses warm it.
Limits: the liquid at each port needs a chamber or a reservoir.
Above p\_max at a port, the machine only gives a warning.
The default values are typical of an axial piston machine of 45 cm^3.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | Share of the displacement from -1 to 1, u |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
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
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the liquid |
| `dp` | `0` | `Pa` | Pressure of A above B |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | The gaps have become wider and the surfaces rough. The losses keep their dependence on pressure, speed and viscosity. |
| `worn.leaks` | `3` |  | Leak relative to that before |
| `worn.rubs` | `1` |  | Friction relative to that before |

Equations from `foundation.thermal_liquid.branch`:

```scape
branches
  mdot : A.mdot -> B.mdot;
  Phi : A.Phi -> B.Phi;
  work : * -> B.Phi;
end

intermediates
  power = {0, 'W'};
  T_mean = (A.T + B.T)/2;
  p_mean = (A.p + B.p)/2;
  rho = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.rho_TLU, T_mean, p_mean);
  nu = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.nu_TLU, T_mean, p_mean);
end

equations
  assert(port_area > {0, 'm^2'}, 'port_area must be greater than 0 m^2');
  assert(port_distance > {0, 'm'}, 'port_distance must be greater than 0 m');
  dp == A.p - B.p;
  work == power;
  let
    h_A = foundation.thermal_liquid.enthalpy(A.T_TLU, A.p_TLU, A.rho_TLU, A.u_TLU, A.T, A.p);
    h_B = foundation.thermal_liquid.enthalpy(A.T_TLU, A.p_TLU, A.rho_TLU, A.u_TLU, B.T, B.p);
    k = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.k_TLU, T_mean, p_mean);
    cp = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.cp_TLU, T_mean, p_mean);
    exchange = k*port_area/(cp*port_distance);
    % The share of the liquid that enters at B: 0 or 1 for a large flow
    returning = (1 - mdot/sqrt(mdot^2 + 4*exchange^2))/2;
  in
    % The power joins the liquid on its way out, wherever that is.
    Phi == foundation.fluid.stream(mdot, h_A, h_B, exchange, ...
        k*port_area/port_distance*(A.T - B.T)) - returning*power;
  end
end
```

Equations from `fluid_power.thermal.machine`:

```scape
branches
    t : R.t -> C.t;
end

intermediates
    share = 1;
    mu = rho * nu;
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
