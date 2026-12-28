<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# piping.pumps

## `centrifugal_pump`

Centrifugal pump
Moves liquid from A to B while its shaft R turns forward against C. The numbers are points of the curve of a data sheet.

**Assumptions:** the curve is a parabola and the power a straight line, which holds for impellers with blades that lean back. The viscosity does not
matter, so the liquid must be thin like water. The pump holds little liquid, which counts to its casing, and its rotor has no inertia; add that at R.

**Equations:** H = H\_0 n^2 + a n V - b V \|V\|, with n = w/w\_nominal and the parabola through the points at n = 1, and
power = (P\_0 n^3 + c n^2 \|V\|) rho/rho\_nominal, both from the similarity laws. The pressure rises by rho gravity H.
Where the net positive suction head h = (p\_A - p\_vapor)/(rho gravity) is small, the head at zero flow is
multiplied by tanh(2.09 h/(NPSH n^2)), which is 0.97 at h = NPSH n^2.
Mass: passes on all of it.
The losses warm the casing: C\_casing dT/dt = power - (p\_B - p\_A) V - Q, and Q = K\_casing (T - T\_liquid) goes to the liquid that leaves.
Energy: gives the liquid the power of the shaft, part of it through the casing, which stores C\_casing T.
Limits: liquid that flows backwards finds more head than at zero flow, and at rest the pump is a resistance b V \|V\|. It takes no
power from the liquid, so it is no turbine. Turned backwards, a real pump gives much less head than this one, and there is a warning.
The default values are typical of a pump for the heating of a large house.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |
| `R` | `foundation.mechanical.rotational.rotational` | R |
| `C` | `foundation.mechanical.rotational.rotational` | C |

| Output | Unit | Meaning |
| --- | --- | --- |
| `H` | `m` | Head that the pump gives, H |
| `V` | `m^3/s` | Volume flow, V |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `1` | `mm` | Distance over which heat is conducted between the ports |
| `flows` | `[0, 2, 4]` | `1 by 3 array m^3/hr` | Flows of the points of the curve |
| `heads` | `[6, 5, 2]` | `1 by 3 array m` | Heads at these flows |
| `powers` | `[35, 50, 65]` | `1 by 3 array W` | Powers at the shaft at these flows, with rho\_nominal |
| `rho_nominal` | `998` | `kg/m^3` | Density for which powers hold |
| `NPSH` | `1` | `m` | Net positive suction head at which 3 % of the head are lost, at the nominal speed |
| `gravity` | `9.80665` | `m/s^2` | Acceleration of gravity |
| `C_casing` | `4` | `kJ/K` | Heat capacity of the casing |
| `K_casing` | `100` | `W/K` | Conductance from the casing to the liquid |
| `T_start` | `293.15` | `K` | Temperature of the casing at the start |
| `w_nominal` | `2900` | `rpm` | Speed at which the points hold |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the liquid |
| `dp` | `0` | `Pa` | Pressure of A above B |
| `T_casing` | `T_start` | `K` | Temperature of the casing |
| `Q_A` | `0` | `W` | Heat from the casing to the liquid at A |
| `Q_B` | `0` | `W` | Heat from the casing to the liquid at B |
| `w` | `0` | `rad/s` | Speed of R relative to C |
| `t` | `0` | `N*m` | Torque from R to C |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `worn` |  |  | The gap at the impeller has become wider, and a part of the flow returns through it |
| `worn.head_left` | `0.85` |  | Head that is left, as a share |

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

Equations from `piping.pumps.wet_end`:

```scape
branches
    Q_A : * -> A.Phi;
    Q_B : * -> B.Phi;
end

intermediates
    turn = 1;
    p_vapor = tablelookup(A.T_TLU, A.p_vapor_TLU, A.T, interpolation = smooth, extrapolation = nearest);
    % Net positive suction head over that at which 3 % are lost. The small number keeps it finite at rest.
    margin = (A.p - p_vapor) / (rho * gravity * NPSH * (turn^2 + 1e-3));
    % 0.97 at a margin of one, and nothing without margin
    kept = tanh(2.0923 * nozc(max(margin, 0)));
    volume_flow = mdot / rho;
    [rise, load] = piping.pumps.impeller(turn, volume_flow, H_0, H_slope, H_bend, P_0, P_slope, small);
    whole_rise = piping.pumps.impeller(turn, {0, 'm^3/s'}, H_0, H_slope, H_bend, P_0, P_slope, small);
    given = rise - (1 - kept) * whole_rise;
    torque_power = load * rho / rho_nominal;  % Power over turn
    shaft_power = torque_power * turn;
    taken = shaft_power;
    from_shaft = shaft_power;  % Power that comes through a shaft
    % The casing warms the liquid that leaves it, and that at both ports if none flows.
    backwards = (1 - mdot / sqrt(mdot^2 + (rho_nominal * small)^2)) / 2;
end

intermediates(Access = private, Energy = stored)
    kept_warm = C_casing * T_casing;
end

intermediates(Access = private, Energy = lost)
    brought = from_shaft - taken;
end

equations
    assert(rho_nominal > {0, 'kg/m^3'}, 'rho_nominal must be greater than 0 kg/m^3');
    assert(NPSH > {0, 'm'}, 'NPSH must be greater than 0 m');
    assert(gravity > {0, 'm/s^2'}, 'gravity must be greater than 0 m/s^2');
    assert(all(rho_nominal * gravity * flows .* heads < powers), 'a point of the curve gives the liquid more power than the shaft has there');
    assert(margin >= 1, 'the pump cavitates, because the pressure at its inlet is close to that of vapour', Action = simscape.enum.assert.action.warn);
    assert(C_casing > {0, 'J/K'}, 'C_casing must be greater than 0 J/K');
    assert(K_casing > {0, 'W/K'}, 'K_casing must be greater than 0 W/K');
    C_casing * der(T_casing) == taken + dp * volume_flow - Q_A - Q_B;
    Q_A == K_casing * backwards * (T_casing - A.T);
    Q_B == K_casing * (1 - backwards) * (T_casing - B.T);
    dp == -rho * gravity * given;
    H == given;
    V == volume_flow;
end
```

Equations:

```scape
branches
    t : R.t -> C.t;
end

equations
    assert(w_nominal > {0, 'rad/s'}, 'w_nominal must be greater than 0 rad/s');
    assert(turn > -0.01, 'the pump turns backwards, where its head is much too large', Action = simscape.enum.assert.action.warn);
    w == R.w - C.w;
    t == torque_power / w_nominal;
end

faults
    fault worn
        % The gap at the impeller has become wider, and a part of the flow returns through it
        parameters
            head_left = 0.85;  % Head that is left, as a share
        end
        changes
            given = given - nozc(max(rise, {0, 'm'})) * (1 - head_left) * severity;
        end
        equations
            assert(head_left > 0 && head_left <= 1, 'head_left must be above 0 and at most 1');
        end
    end
end
```

## `circulator`

Circulator
A pump for heating or cooling circuits with its motor inside, which sets its speed itself. The signal u from 0 to 1 is the
speed or the head that it keeps, as a share of the largest.

**Assumptions:** those of centrifugal\_pump. The motor reaches the speed that its control asks for with the time t\_run\_up, and it lies in the liquid,
which takes up all losses.

**Equations:** those of centrifugal\_pump, where n is the speed as a share of the nominal one. t\_run\_up dn/dt = n\_set - n. In mode speed, n\_set = u. In mode constant, n\_set solves
H(n, V) = u H\_0, and in mode proportional H(n, V) = u H\_0 (1 + V/V\_max)/2, but n\_set is at most 1. The electric power is
P = power/efficiency + P\_standby, and its losses warm the casing.
Mass: passes on all of it.
Energy: gives the liquid the electric power P, which it brings into the model. The little energy in the spinning impeller is left out.
Limits: those of centrifugal\_pump. If the head cannot be reached at full speed, the pump runs along its curve.
The default values are typical of a pump for the heating of a large house.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `H` | `m` | Head that the pump gives, H |
| `V` | `m^3/s` | Volume flow, V |
| `P` | `W` | Electric power, P |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `1` | `mm` | Distance over which heat is conducted between the ports |
| `flows` | `[0, 2, 4]` | `1 by 3 array m^3/hr` | Flows of the points of the curve |
| `heads` | `[6, 5, 2]` | `1 by 3 array m` | Heads at these flows |
| `powers` | `[35, 50, 65]` | `1 by 3 array W` | Powers at the shaft at these flows, with rho\_nominal |
| `rho_nominal` | `998` | `kg/m^3` | Density for which powers hold |
| `NPSH` | `1` | `m` | Net positive suction head at which 3 % of the head are lost, at the nominal speed |
| `gravity` | `9.80665` | `m/s^2` | Acceleration of gravity |
| `C_casing` | `4` | `kJ/K` | Heat capacity of the casing |
| `K_casing` | `100` | `W/K` | Conductance from the casing to the liquid |
| `T_start` | `293.15` | `K` | Temperature of the casing at the start |
| `mode` | `piping.pumps.circulator_mode.speed` | [`piping.pumps.circulator_mode`](piping.pumps.md#circulator_mode): `speed`, `constant`, `proportional` | What the signal sets |
| `efficiency` | `0.7` |  | Efficiency of the motor and its converter |
| `P_standby` | `2` | `W` | Power that the control takes all the time |
| `t_run_up` | `1` | `s` | Time constant of the speed |
| `speed_start` | `0` |  | Speed at the start, as a share of the nominal one |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the liquid |
| `dp` | `0` | `Pa` | Pressure of A above B |
| `T_casing` | `T_start` | `K` | Temperature of the casing |
| `Q_A` | `0` | `W` | Heat from the casing to the liquid at A |
| `Q_B` | `0` | `W` | Heat from the casing to the liquid at B |
| `speed` | `speed_start` |  | Speed as a share of the nominal one |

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

Equations from `piping.pumps.wet_end`:

```scape
branches
    Q_A : * -> A.Phi;
    Q_B : * -> B.Phi;
end

intermediates
    turn = 1;
    p_vapor = tablelookup(A.T_TLU, A.p_vapor_TLU, A.T, interpolation = smooth, extrapolation = nearest);
    % Net positive suction head over that at which 3 % are lost. The small number keeps it finite at rest.
    margin = (A.p - p_vapor) / (rho * gravity * NPSH * (turn^2 + 1e-3));
    % 0.97 at a margin of one, and nothing without margin
    kept = tanh(2.0923 * nozc(max(margin, 0)));
    volume_flow = mdot / rho;
    [rise, load] = piping.pumps.impeller(turn, volume_flow, H_0, H_slope, H_bend, P_0, P_slope, small);
    whole_rise = piping.pumps.impeller(turn, {0, 'm^3/s'}, H_0, H_slope, H_bend, P_0, P_slope, small);
    given = rise - (1 - kept) * whole_rise;
    torque_power = load * rho / rho_nominal;  % Power over turn
    shaft_power = torque_power * turn;
    taken = shaft_power;
    from_shaft = shaft_power;  % Power that comes through a shaft
    % The casing warms the liquid that leaves it, and that at both ports if none flows.
    backwards = (1 - mdot / sqrt(mdot^2 + (rho_nominal * small)^2)) / 2;
end

intermediates(Access = private, Energy = stored)
    kept_warm = C_casing * T_casing;
end

intermediates(Access = private, Energy = lost)
    brought = from_shaft - taken;
end

equations
    assert(rho_nominal > {0, 'kg/m^3'}, 'rho_nominal must be greater than 0 kg/m^3');
    assert(NPSH > {0, 'm'}, 'NPSH must be greater than 0 m');
    assert(gravity > {0, 'm/s^2'}, 'gravity must be greater than 0 m/s^2');
    assert(all(rho_nominal * gravity * flows .* heads < powers), 'a point of the curve gives the liquid more power than the shaft has there');
    assert(margin >= 1, 'the pump cavitates, because the pressure at its inlet is close to that of vapour', Action = simscape.enum.assert.action.warn);
    assert(C_casing > {0, 'J/K'}, 'C_casing must be greater than 0 J/K');
    assert(K_casing > {0, 'W/K'}, 'K_casing must be greater than 0 W/K');
    C_casing * der(T_casing) == taken + dp * volume_flow - Q_A - Q_B;
    Q_A == K_casing * backwards * (T_casing - A.T);
    Q_B == K_casing * (1 - backwards) * (T_casing - B.T);
    dp == -rho * gravity * given;
    H == given;
    V == volume_flow;
end
```

Equations:

```scape
intermediates
    wanted = nozc(min(max(u, 0), 1));
    % The root keeps the flow above zero without a condition, which would flicker in a circuit at rest.
    forward = nozc(min((volume_flow + sqrt(volume_flow^2 + (1e-4 * V_max)^2)) / 2, 2 * V_max));
end

if mode == piping.pumps.circulator_mode.speed
    intermediates
        asked = wanted;
    end
else
    intermediates
        aim = H_0 * wanted * (if mode == piping.pumps.circulator_mode.constant, 1 else nozc(min((1 + forward / V_max) / 2, 1)) end);
        % The positive root of the parabola of the head for the speed
        root = (sqrt((H_slope * forward)^2 + 4 * H_0 * (aim + H_bend * forward^2) + (1e-3 * H_0)^2) - H_slope * forward) / (2 * H_0);
        asked = nozc(min(root, 1));
    end
end

equations
    assert(efficiency > 0 && efficiency <= 1, 'efficiency must be above 0 and at most 1');
    assert(P_standby >= {0, 'W'}, 'P_standby must be 0 W or more');
    assert(t_run_up > {0, 's'}, 't_run_up must be greater than 0 s');
    assert(speed_start >= 0 && speed_start <= 1, 'speed_start must be between 0 and 1');
    t_run_up * der(speed) == asked - speed;
    P == taken;
end
```

## `circulator_mode`

What a circulator keeps

| Choice | Value | Meaning |
| --- | --- | --- |
| `speed` | `0` | The speed that the signal says |
| `constant` | `1` | The head that the signal says, whatever the flow is |
| `proportional` | `2` | A head that rises from half of what the signal says at zero flow to all of it at the last flow of the curve |

## `impeller`

Rise and torque of an impeller at any speed and flow
turn is the speed as a share of the nominal one. The rise follows the parabola of the curve and the similarity laws; load
is the power at the shaft divided by turn, so that it is in proportion to the torque.

**Equations:** with the similarity laws, flow grows with turn, rise with turn^2 and power with turn^3:
rise = zero turn^2 + slope turn flow - bend flow \|flow\| and load = load\_0 turn \|turn\| + load\_slope \|turn\| flow.
At rest only the loss bend flow \|flow\| is left. Backwards flow counts for the load like forward flow, because it brakes the impeller too.

```scape
[rise, load] = impeller(turn, flow, zero, slope, bend, load_0, load_slope, small)
```

## `jet_pump`

Jet pump
A fast jet from the nozzle at P draws liquid in at S. Both mix in the throat, and a diffuser turns their speed into pressure at D.

**Assumptions:** both liquids are alike, and mix completely within the throat, whose section is constant. The tip of the nozzle is thin and
lies at the entry of the throat. The part holds no liquid. The pressures at the ports are total ones.

**Equations:** with the areas a of the nozzle and A of the throat, the flows m\_P and m\_S, c = 1/(2 rho) and the pressure p\_o at the entry of
the throat: p\_P - p\_o = c (1 + K\_nozzle) (m\_P/a)^2, p\_S - p\_o = c (1 + K\_suction) (m\_S/(A - a))^2, and from the momentum in the throat and the loss
behind it p\_D - p\_o = c (2 m\_P^2/(a A) + 2 m\_S^2/((A - a) A) - (1 + K\_throat + K\_diffuser) ((m\_P + m\_S)/A)^2). This is the usual theory of
J. E. Gosline and M. P. O'Brien. The difference p\_D - p\_o follows its value with the time constant t\_settle, and is zero at the start.
Mass: passes on all of it.
Energy: passes on all of it, so the losses warm the liquid.
Limits: a flow that goes backwards loses the same pressure and gives no momentum to the throat, which is only a rough picture
of such flows. The pressure at the entry of the throat
does not fall below that of vapour: the liquid boils there, less is drawn in, and there is a warning.
The default values are typical of a small jet pump; the loss coefficients are common ones for smooth parts.

![Parts and connections of `jet_pump`](diagrams/piping.pumps.jet_pump.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `P` | `foundation.thermal_liquid.thermal_liquid` | P |
| `S` | `foundation.thermal_liquid.thermal_liquid` | S |
| `D` | `foundation.thermal_liquid.thermal_liquid` | D |

| Output | Unit | Meaning |
| --- | --- | --- |
| `ratio` |  | Flow at S over that at P, ratio |
| `p_o` | `Pa` | Pressure at the entry of the throat, po |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `nozzle_diameter` | `5` | `mm` | Diameter of the nozzle |
| `throat_diameter` | `10` | `mm` | Diameter of the throat |
| `K_nozzle` | `0.05` |  | Loss coefficient of the nozzle |
| `K_suction` | `0.1` |  | Loss coefficient of the entry of the throat |
| `K_throat` | `0.1` |  | Loss coefficient of the friction in the throat |
| `K_diffuser` | `0.15` |  | Loss coefficient of the diffuser |
| `t_settle` | `20` | `ms` | Time constant with which the mixture in the throat follows |

| Part | Component | Meaning |
| --- | --- | --- |
| `drive` | `piping.fittings.way` | at(1, 0) |
| `suction` | `piping.fittings.way` | at(1, 2) |
| `throat` | `piping.pumps.throat` | at(1, 1) |

Equations:

```scape
connections
    connect(P, drive.A);
    connect(S, suction.A);
    connect(drive.B, suction.B, D);
    connect(drive.M, throat.m_P);
    connect(suction.M, throat.m_S);
    connect(drive.D, throat.rho_P);
    connect(drive.N, throat.most);
    connect(suction.D, throat.rho_S);
    connect(throat.fall_P, drive.fall);
    connect(throat.fall_S, suction.fall);
    connect(throat.ratio, ratio);
end

equations
    assert(nozzle_diameter > {0, 'm'} && nozzle_diameter < throat_diameter, 'nozzle_diameter must be above 0 m and below throat_diameter');
    assert(t_settle > {0, 's'}, 't_settle must be greater than 0 s');
    assert(K_nozzle >= 0 && K_suction >= 0 && K_throat >= 0 && K_diffuser >= 0, 'the loss coefficients must be 0 or more');
    p_o == D.p - throat.gain;
end
```
