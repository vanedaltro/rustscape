<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# piping.valves

## `balancing_valve`

Balancing valve
A valve that is set by hand once, so that each branch of a circuit gets its flow. It shows its flow, as a gauge at its nipples does.

**Assumptions:** the valve holds no liquid.

**Equations:** those of piping.valves.control\_valve, with the flow coefficient that a table gives for the turns of the wheel. V is what a gauge
finds from the pressure difference and this flow coefficient.
Mass: passes on all of it.
Energy: passes on all of it, so the liquid becomes warmer as its pressure falls.
Limits: the flow that it gives changes with the pressure difference; flow\_limiter keeps it.
The default values are typical of a valve in a pipe of three quarters of an inch.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |

| Output | Unit | Meaning |
| --- | --- | --- |
| `V` | `m^3/s` | Volume flow from A to B, V |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `10` | `mm` | Distance over which heat is conducted between the ports |
| `leak` | `1e-4` |  | Share of Kvs that a closed valve lets pass |
| `F_L` | `0.9` |  | Pressure recovery factor for liquids |
| `p_critical` | `220.64` | `bar` | Critical pressure of the liquid |
| `dp_laminar` | `10` | `Pa` | Pressure difference below which the flow is laminar |
| `turns` | `2` |  | Turns of the wheel from closed |
| `turns_points` | `[0, 1, 2, 3, 4]` | `1 by 5 array` | Turns in the table of the data sheet |
| `Kv_points` | `[0, 0.7, 1.9, 3.7, 5.2]` | `1 by 5 array` | Flow in m^3/h of water at 1 bar at these turns |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the liquid |
| `dp` | `0` | `Pa` | Pressure of A above B |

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

Equations from `piping.valves.valve_body`:

```scape
intermediates
    Kv_now = {1, 'm^3/hr'};
    open_share = 1;
    % The side that the liquid comes from decides when it boils.
    % Written without conditions, which would flicker in a circuit at rest.
    p_in = (A.p + B.p + sqrt(dp^2 + dp_laminar^2)) / 2;
    T_in = T_mean + (A.T - B.T) / 2 * dp / sqrt(dp^2 + dp_laminar^2);
    p_vapor = tablelookup(A.T_TLU, A.p_vapor_TLU, T_in, interpolation = smooth, extrapolation = nearest);
    F_F = 0.96 - 0.28 * sqrt(p_vapor / p_critical);
    dp_choked = F_L^2 * nozc(max(p_in - F_F * p_vapor, {1, 'Pa'}));
    most = piping.valves.kv_flow(Kv_now, dp_choked, rho, dp_choked, dp_laminar);
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};  % The states belong to stems and sensors
end

intermediates(Access = private, Energy = lost)
    none = {0, 'W'};
end

equations
    assert(leak > 0 && leak < 1, 'leak must be between 0 and 1');
    assert(F_L > 0 && F_L <= 1, 'F_L must be above 0 and at most 1');
    assert(p_critical > {0, 'Pa'}, 'p_critical must be greater than 0 Pa');
    assert(dp_laminar > {0, 'Pa'}, 'dp_laminar must be greater than 0 Pa');
    assert(abs(dp) <= dp_choked || open_share < 0.001, 'the liquid boils in the valve, so the flow does not grow any more', Action = simscape.enum.assert.action.warn);
    % Where the liquid boils, the pressure difference rises steeply: by 1 bar for each 0.01 % of the flow.
    dp == piping.valves.kv_loss(Kv_now, mdot, rho, dp_laminar) + {1e9, 'Pa'} * (nozc(max(mdot / most - 1, 0)) - nozc(max(-mdot / most - 1, 0)));
end
```

Equations:

```scape
equations
    assert(turns >= turns_points(1) && turns <= turns_points(end), 'turns must lie within turns_points');
    assert(all(diff(turns_points) > 0) && numel(turns_points) == numel(Kv_points), 'turns_points must rise and have as many values as Kv_points');
    assert(all(diff(Kv_points) > 0) && Kv_points(1) >= 0, 'Kv_points must rise from 0 or more');
    V == mdot / rho;
end
```

## `characteristic`

How the flow coefficient of a valve follows its opening

| Choice | Value | Meaning |
| --- | --- | --- |
| `linear` | `0` | In proportion |
| `equal_percentage` | `1` | Each further step of the opening raises it by the same percentage |
| `quick_opening` | `2` | With the square root of the opening, so most of it comes at once |
| `points` | `3` | Through the points of the data sheet |

## `control_valve`

Control valve
A valve whose flow follows the signal s, from 0 for closed to 1 for fully open.

**Assumptions:** the valve holds no liquid, and its stem follows the signal after the lag t\_stroke.

**Equations:** the flow is Kv in m^3/h of water at 1 bar, and V = Kv sqrt(dp/bar 1000 kg/m^3/rho). Kv is Kvs times the inherent characteristic
of piping.valves.inherent, plus leak. Above dp = F\_L^2 (p\_in - F\_F p\_vapor), with F\_F = 0.96 - 0.28 sqrt(p\_vapor/p\_critical), the liquid boils in the
valve and the flow does not grow with dp any more (IEC 60534-2-1).
Mass: passes on all of it.
Energy: passes on all of it, so the liquid becomes warmer as its pressure falls.
Limits: a warning says when the flow is choked. The factor for fittings beside the valve and that for thick liquids are left out.
The default values are typical of a small globe valve.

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
| `port_distance` | `10` | `mm` | Distance over which heat is conducted between the ports |
| `leak` | `1e-4` |  | Share of Kvs that a closed valve lets pass |
| `F_L` | `0.9` |  | Pressure recovery factor for liquids |
| `p_critical` | `220.64` | `bar` | Critical pressure of the liquid |
| `dp_laminar` | `10` | `Pa` | Pressure difference below which the flow is laminar |
| `Kvs` | `2.5` |  | Flow in m^3/h of water at 1 bar when fully open |
| `kind` | `piping.valves.characteristic.linear` | [`piping.valves.characteristic`](piping.valves.md#characteristic): `linear`, `equal_percentage`, `quick_opening`, `points` | Inherent characteristic |
| `range` | `50` |  | Largest over smallest flow coefficient that the valve controls |
| `openings` | `[0, 0.25, 0.5, 0.75, 1]` | `1 by 5 array` | Openings of the points of the data sheet (points) |
| `shares` | `[0, 0.1, 0.3, 0.65, 1]` | `1 by 5 array` | Shares of Kvs at these (points) |
| `t_stroke` | `0` | `s` | Time constant with which the stem follows |
| `start` | `0` |  | Opening at the start (t\_stroke) |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the liquid |
| `dp` | `0` | `Pa` | Pressure of A above B |
| `position` | `start` |  | Opening that the stem has reached |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | The stem does not move any more |
| `leaking` |  |  | Dirt at the seat keeps the valve from closing |
| `leaking.gap` | `0.02` |  | Share of Kvs that stays open |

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

Equations from `piping.valves.valve_body`:

```scape
intermediates
    Kv_now = {1, 'm^3/hr'};
    open_share = 1;
    % The side that the liquid comes from decides when it boils.
    % Written without conditions, which would flicker in a circuit at rest.
    p_in = (A.p + B.p + sqrt(dp^2 + dp_laminar^2)) / 2;
    T_in = T_mean + (A.T - B.T) / 2 * dp / sqrt(dp^2 + dp_laminar^2);
    p_vapor = tablelookup(A.T_TLU, A.p_vapor_TLU, T_in, interpolation = smooth, extrapolation = nearest);
    F_F = 0.96 - 0.28 * sqrt(p_vapor / p_critical);
    dp_choked = F_L^2 * nozc(max(p_in - F_F * p_vapor, {1, 'Pa'}));
    most = piping.valves.kv_flow(Kv_now, dp_choked, rho, dp_choked, dp_laminar);
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};  % The states belong to stems and sensors
end

intermediates(Access = private, Energy = lost)
    none = {0, 'W'};
end

equations
    assert(leak > 0 && leak < 1, 'leak must be between 0 and 1');
    assert(F_L > 0 && F_L <= 1, 'F_L must be above 0 and at most 1');
    assert(p_critical > {0, 'Pa'}, 'p_critical must be greater than 0 Pa');
    assert(dp_laminar > {0, 'Pa'}, 'dp_laminar must be greater than 0 Pa');
    assert(abs(dp) <= dp_choked || open_share < 0.001, 'the liquid boils in the valve, so the flow does not grow any more', Action = simscape.enum.assert.action.warn);
    % Where the liquid boils, the pressure difference rises steeply: by 1 bar for each 0.01 % of the flow.
    dp == piping.valves.kv_loss(Kv_now, mdot, rho, dp_laminar) + {1e9, 'Pa'} * (nozc(max(mdot / most - 1, 0)) - nozc(max(-mdot / most - 1, 0)));
end
```

Equations:

```scape
intermediates
    share = piping.valves.inherent(kind, position, range, openings, shares);
end

if t_stroke > {0, 's'}
    variables
        position = {value = start, priority = priority.high};  % Opening that the stem has reached
    end
    equations
        t_stroke * der(position) == nozc(min(max(s, 0), 1)) - position;
    end
else
    intermediates
        position = s;
    end
end

equations
    assert(Kvs > 0, 'Kvs must be greater than 0');
    assert(range > 1, 'range must be greater than 1');
    assert(t_stroke >= {0, 's'}, 't_stroke must be 0 s or more');
    assert(start >= 0 && start <= 1, 'start must be between 0 and 1');
    assert(all(diff(openings) > 0) && openings(1) == 0 && openings(end) == 1 && numel(openings) == numel(shares), ...
        'openings must rise from 0 to 1 and have as many values as shares');
    assert(all(diff(shares) >= 0) && shares(1) >= 0 && abs(shares(end) - 1) < 1e-9, 'shares must rise from 0 or more to 1');
end

faults
    fault stuck
        % The stem does not move any more
        changes
            share = frozen(share);
        end
    end
    fault leaking
        % Dirt at the seat keeps the valve from closing
        parameters
            gap = 0.02;  % Share of Kvs that stays open
        end
        changes
            share = nozc(max(share, gap * severity));
        end
        equations
            assert(gap >= 0 && gap <= 1, 'gap must be between 0 and 1');
        end
    end
end
```

## `flow_limiter`

Automatic flow limiter
Keeps a flow from A to B at V\_set, whatever the pressure difference is, once this is large enough. It balances branches of a circuit by itself.

**Assumptions:** a spring holds a plug open, which closes as the pressure difference at a fixed opening in front of it grows. The plug has no mass.
The valve holds no liquid.

**Equations:** the pressure difference is that of a valve with Kvs, or that at which the flow V = V\_set (1 + droop dp/bar) passes, whichever is larger. So the flow
grows with the pressure difference only by the share droop for each bar.
Mass: passes on all of it.
Energy: passes on all of it, so the liquid becomes warmer as its pressure falls.
Limits: backwards it is open, with Kvs. Boiling in the valve is left out.
The default values are typical of a branch with a few radiators.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `10` | `mm` | Distance over which heat is conducted between the ports |
| `V_set` | `0.3` | `m^3/hr` | Flow that it keeps |
| `Kvs` | `1.5` |  | Flow in m^3/h of water at 1 bar when fully open |
| `droop` | `0.03` |  | How much more flows for each bar, as a share |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the liquid |
| `dp` | `0` | `Pa` | Pressure of A above B |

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

Equations:

```scape
intermediates(Access = private)
    limited = {1, 'bar'} * (mdot / (rho * V_set) - 1) / droop;  % Pressure difference at which the plug lets this flow pass
end

equations
    assert(V_set > {0, 'm^3/s'}, 'V_set must be greater than 0 m^3/s');
    assert(Kvs > 0, 'Kvs must be greater than 0');
    assert(droop > 0, 'droop must be greater than 0');
    dp == nozc(max(piping.valves.kv_loss(Kvs * {1, 'm^3/hr'}, mdot, rho, {10, 'Pa'}), limited));
end
```

## `inherent`

Flow coefficient of a valve as a share of the largest, from its opening
The opening counts from 0 to 1. range is the ratio of the largest to the smallest flow coefficient that the valve can control.

**Equations:** linear is 1/range + (1 - 1/range) s, equal percentage is range^(s - 1), and quick opening is sqrt(1/range^2 + (1 - 1/range^2) s). All of them
begin at 1/range. Below an opening of 0.05 they go to zero in a straight line, because the plug then sits down. points goes through openings and
shares.

```scape
share = inherent(kind, opening, range, openings, shares)
```

## `kv_flow`

Mass flow of a liquid through a valve from its flow coefficient
Kv is a volume flow, that of water with 1000 kg/m^3 at a pressure difference of 1 bar. Above dp\_max the flow does not grow any more. Below about
dp\_laminar it goes over to a proportional law, so that its slope stays finite.

**Equations:** mdot = Kv sqrt(rho {1000, 'kg/m^3'} dp/{1, 'bar'}), as IEC 60534-2-1 defines the flow coefficient.

```scape
mdot = kv_flow(Kv, dp, rho, dp_max, dp_laminar)
```

## `kv_loss`

Pressure difference of a liquid at a valve from its flow coefficient
The inverse of piping.valves.kv\_flow without choking. A search for the flows of a circuit finds its way better from this side, because the slope never becomes infinite.

**Equations:** with x = (mdot/Kv)^2 {1, 'bar'}/(rho {1000, 'kg/m^3'}), dp^2 = x^2/2 + x sqrt(x^2/4 + dp\_laminar^2).

```scape
dp = kv_loss(Kv, mdot, rho, dp_laminar)
```

## `mixing_valve`

Mixing valve with three ways
Joins the flows at A and B to that at AB. The signal s sets the mixture: at 0 all comes from B, and at 1 all from A. It also divides
a flow that comes in at AB.

**Assumptions:** the valve holds no liquid, and both streams mix completely.

**Equations:** each way is a piping.valves.control\_valve, with the opening s from A and 1 - s from B.
Mass: passes on all of it.
Energy: passes on all of it. The mixture has the enthalpy of both streams together.
Limits: the flow through AB stays the same for all s only if both ways are linear and see the same pressure difference.
The default values are typical of a valve in a small heating circuit.

![Parts and connections of `mixing_valve`](diagrams/piping.valves.mixing_valve.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |
| `AB` | `foundation.thermal_liquid.thermal_liquid` | AB |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | s |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `Kvs` | `4` |  | Flow in m^3/h of water at 1 bar through one fully open way |
| `kind_A` | `piping.valves.characteristic.linear` | [`piping.valves.characteristic`](piping.valves.md#characteristic): `linear`, `equal_percentage`, `quick_opening`, `points` | Inherent characteristic of the way from A |
| `kind_B` | `piping.valves.characteristic.linear` | [`piping.valves.characteristic`](piping.valves.md#characteristic): `linear`, `equal_percentage`, `quick_opening`, `points` | Inherent characteristic of the way from B |
| `range` | `50` |  | Largest over smallest flow coefficient that each way controls |
| `leak` | `1e-3` |  | Share of Kvs that a closed way lets pass |
| `t_stroke` | `0` | `s` | Time constant with which the valve follows |
| `start` | `0` |  | Position at the start, as for s (t\_stroke) |

| Part | Component | Meaning |
| --- | --- | --- |
| `from_A` | [`piping.valves.control_valve`](piping.valves.md#control_valve) | at(1, 1) |
| `from_B` | [`piping.valves.control_valve`](piping.valves.md#control_valve) | at(1, 2) |
| `other` | `piping.valves.rest` | at(0, 1) |

Equations:

```scape
connections
    connect(A, from_A.A);
    connect(B, from_B.A);
    connect(from_A.B, from_B.B, AB);
    connect(s, from_A.s, other.s);
    connect(other.y, from_B.s);
end
```

## `safety_valve`

Safety valve for liquids
Opens at once and fully when the pressure at A is p\_set above that at B, and closes when it has fallen by a stated share.

**Assumptions:** the valve holds no liquid, and its way out is short. The plug moves with one time constant.

**Equations:** V = K\_dr area sqrt(2 dp/rho), with the area of the seat and the certified coefficient of discharge K\_dr, as ISO 4126-1 defines it. The
target of the lift jumps to 1 at p\_set and back to 0 at p\_set (1 - blowdown), and t\_open d(lift)/dt = target - lift.
Mass: passes on all of it.
Energy: passes on all of it, so the liquid becomes warmer as its pressure falls.
Limits: it has no partial opening. In a small and stiff volume it opens and closes many times, which real valves do too. Water that
turns into steam behind the seat needs a valve that is sized for steam.
The default values are typical of a valve for a boiler with 50 kW.

![Parts and connections of `safety_valve`](diagrams/piping.valves.safety_valve.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |

| Output | Unit | Meaning |
| --- | --- | --- |
| `lift` |  | Opening from 0 to 1, lift |
| `count` |  | How often it has opened, count |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `p_set` | `3` | `bar` | Pressure difference at which it opens |
| `blowdown` | `0.2` |  | Share of p\_set by which the pressure falls until it closes |
| `seat_diameter` | `12` | `mm` | Diameter of the seat |
| `K_dr` | `0.4` |  | Certified coefficient of discharge |
| `leak` | `1e-9` |  | Share of the largest flow that passes the closed valve |
| `t_open` | `50` | `ms` | Time constant of the plug |

| Part | Component | Meaning |
| --- | --- | --- |
| `trip` | `piping.valves.trip` | at(1, 1) |
| `seat` | `piping.valves.seat` | at(1, 0) |

Equations:

```scape
connections
    connect(A, seat.A);
    connect(seat.B, B);
    connect(seat.over, trip.over);
    connect(trip.lift, seat.lift, lift);
    connect(trip.count, count);
end

equations
    assert(seat_diameter > {0, 'm'}, 'seat_diameter must be greater than 0 m');
    assert(K_dr > 0 && K_dr <= 1, 'K_dr must be above 0 and at most 1');
end
```

## `shut_off_kind`

How a shut-off valve closes

| Choice | Value | Meaning |
| --- | --- | --- |
| `gate` | `0` | A slide moves across the pipe |
| `ball` | `1` | A ball or cock with a bore as wide as the pipe turns by 90 degrees |
| `butterfly` | `2` | A disc in the pipe turns by 90 degrees |

## `shut_off_share`

Flow that a partly open shut-off valve lets pass, as a share
share is 1/sqrt(1 + K), where K is what the position adds to the loss coefficient. The opening counts from 0 for closed to 1 for fully open, in
proportion to the lift of a gate, or to the angle of a ball or disc.
The values are those that J. Weisbach measured in round pipes in the 19th century. Between them the share goes along a smooth curve.

```scape
share = shut_off_share(kind, opening)
```

## `shut_off_valve`

Gate, ball or butterfly valve
A valve that opens and closes a pipe. The signal s goes from 0 for closed to 1 for fully open.

**Assumptions:** the valve holds no liquid. Its section is that of the pipe.

**Equations:** dp = K rho/2 (V/area)^2, where area is that of the pipe and K = K\_open + what the position adds. The latter comes from the measurements of
J. Weisbach, see piping.valves.shut\_off\_share. The liquid boils as in piping.valves.control\_valve.
Mass: passes on all of it.
Energy: passes on all of it, so the liquid becomes warmer as its pressure falls.
Limits: modern valves differ from the measured ones, most of all when nearly closed; use control\_valve with points where a data sheet has them.
The default values are typical of a ball valve in a pipe of one inch.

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
| `port_distance` | `10` | `mm` | Distance over which heat is conducted between the ports |
| `leak` | `1e-4` |  | Share of Kvs that a closed valve lets pass |
| `F_L` | `0.7` |  | Pressure recovery factor for liquids |
| `p_critical` | `220.64` | `bar` | Critical pressure of the liquid |
| `dp_laminar` | `10` | `Pa` | Pressure difference below which the flow is laminar |
| `kind` | `piping.valves.shut_off_kind.ball` | [`piping.valves.shut_off_kind`](piping.valves.md#shut_off_kind): `gate`, `ball`, `butterfly` | How the valve closes |
| `diameter` | `25` | `mm` | Inner diameter of the pipe |
| `K_open` | `0.1` |  | Loss coefficient when fully open |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the liquid |
| `dp` | `0` | `Pa` | Pressure of A above B |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | The valve does not move any more |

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

Equations from `piping.valves.valve_body`:

```scape
intermediates
    Kv_now = {1, 'm^3/hr'};
    open_share = 1;
    % The side that the liquid comes from decides when it boils.
    % Written without conditions, which would flicker in a circuit at rest.
    p_in = (A.p + B.p + sqrt(dp^2 + dp_laminar^2)) / 2;
    T_in = T_mean + (A.T - B.T) / 2 * dp / sqrt(dp^2 + dp_laminar^2);
    p_vapor = tablelookup(A.T_TLU, A.p_vapor_TLU, T_in, interpolation = smooth, extrapolation = nearest);
    F_F = 0.96 - 0.28 * sqrt(p_vapor / p_critical);
    dp_choked = F_L^2 * nozc(max(p_in - F_F * p_vapor, {1, 'Pa'}));
    most = piping.valves.kv_flow(Kv_now, dp_choked, rho, dp_choked, dp_laminar);
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};  % The states belong to stems and sensors
end

intermediates(Access = private, Energy = lost)
    none = {0, 'W'};
end

equations
    assert(leak > 0 && leak < 1, 'leak must be between 0 and 1');
    assert(F_L > 0 && F_L <= 1, 'F_L must be above 0 and at most 1');
    assert(p_critical > {0, 'Pa'}, 'p_critical must be greater than 0 Pa');
    assert(dp_laminar > {0, 'Pa'}, 'dp_laminar must be greater than 0 Pa');
    assert(abs(dp) <= dp_choked || open_share < 0.001, 'the liquid boils in the valve, so the flow does not grow any more', Action = simscape.enum.assert.action.warn);
    % Where the liquid boils, the pressure difference rises steeply: by 1 bar for each 0.01 % of the flow.
    dp == piping.valves.kv_loss(Kv_now, mdot, rho, dp_laminar) + {1e9, 'Pa'} * (nozc(max(mdot / most - 1, 0)) - nozc(max(-mdot / most - 1, 0)));
end
```

Equations:

```scape
intermediates
    free = piping.valves.shut_off_share(kind, s);
end

equations
    assert(diameter > {0, 'm'}, 'diameter must be greater than 0 m');
    assert(K_open > 0, 'K_open must be greater than 0');
end

faults
    fault stuck
        % The valve does not move any more
        changes
            free = frozen(free);
        end
    end
end
```

## `thermostatic_valve`

Thermostatic valve
A valve for a radiator that closes as the room at S becomes warm.

**Assumptions:** the sensor takes no heat from the room, and follows its temperature with one time constant. The valve holds no liquid.

**Equations:** Kv = Kv\_band (T\_closed - T\_felt)/band, between 0 and Kvs, and t\_sensor dT\_felt/dt = T\_S - T\_felt. The flow is that of
piping.valves.control\_valve.
Mass: passes on all of it.
Energy: passes on all of it, so the liquid becomes warmer as its pressure falls.
Limits: friction in the stem, which keeps a real valve from small movements, and the warmth of the water at the sensor are left out.
The default values are typical; data sheets give the flow at 2 K below the closed valve (EN 215).

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |
| `S` | `foundation.thermal.thermal` | S |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `10` | `mm` | Distance over which heat is conducted between the ports |
| `leak` | `1e-4` |  | Share of Kvs that a closed valve lets pass |
| `F_L` | `0.9` |  | Pressure recovery factor for liquids |
| `p_critical` | `220.64` | `bar` | Critical pressure of the liquid |
| `dp_laminar` | `10` | `Pa` | Pressure difference below which the flow is laminar |
| `T_closed` | `22` | `degC` | Temperature at which the valve is closed |
| `Kv_band` | `0.5` |  | Flow in m^3/h of water at 1 bar at a temperature lower by band |
| `Kvs` | `0.9` |  | The same when fully open |
| `t_sensor` | `20` | `min` | Time constant of the sensor |
| `T_start` | `293.15` | `K` | Temperature of the sensor at the start |
| `band` | `2` | `K` | How far the room is below T\_closed for Kv\_band |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the liquid |
| `dp` | `0` | `Pa` | Pressure of A above B |
| `T_felt` | `T_start` | `K` | Temperature of the sensor |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | The stem does not move any more |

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

Equations from `piping.valves.valve_body`:

```scape
intermediates
    Kv_now = {1, 'm^3/hr'};
    open_share = 1;
    % The side that the liquid comes from decides when it boils.
    % Written without conditions, which would flicker in a circuit at rest.
    p_in = (A.p + B.p + sqrt(dp^2 + dp_laminar^2)) / 2;
    T_in = T_mean + (A.T - B.T) / 2 * dp / sqrt(dp^2 + dp_laminar^2);
    p_vapor = tablelookup(A.T_TLU, A.p_vapor_TLU, T_in, interpolation = smooth, extrapolation = nearest);
    F_F = 0.96 - 0.28 * sqrt(p_vapor / p_critical);
    dp_choked = F_L^2 * nozc(max(p_in - F_F * p_vapor, {1, 'Pa'}));
    most = piping.valves.kv_flow(Kv_now, dp_choked, rho, dp_choked, dp_laminar);
end

intermediates(Access = private, Energy = stored)
    nothing = {0, 'J'};  % The states belong to stems and sensors
end

intermediates(Access = private, Energy = lost)
    none = {0, 'W'};
end

equations
    assert(leak > 0 && leak < 1, 'leak must be between 0 and 1');
    assert(F_L > 0 && F_L <= 1, 'F_L must be above 0 and at most 1');
    assert(p_critical > {0, 'Pa'}, 'p_critical must be greater than 0 Pa');
    assert(dp_laminar > {0, 'Pa'}, 'dp_laminar must be greater than 0 Pa');
    assert(abs(dp) <= dp_choked || open_share < 0.001, 'the liquid boils in the valve, so the flow does not grow any more', Action = simscape.enum.assert.action.warn);
    % Where the liquid boils, the pressure difference rises steeply: by 1 bar for each 0.01 % of the flow.
    dp == piping.valves.kv_loss(Kv_now, mdot, rho, dp_laminar) + {1e9, 'Pa'} * (nozc(max(mdot / most - 1, 0)) - nozc(max(-mdot / most - 1, 0)));
end
```

Equations:

```scape
intermediates
    Kv_felt = nozc(min(max(Kv_band * (T_closed - T_felt) / band, 0), Kvs));
end

equations
    assert(Kv_band > 0 && Kv_band <= Kvs, 'Kv_band must be above 0 and at most Kvs');
    assert(band > {0, 'K'}, 'band must be greater than 0 K');
    assert(t_sensor > {0, 's'}, 't_sensor must be greater than 0 s');
    t_sensor * der(T_felt) == S.T - T_felt;
end

faults
    fault stuck
        % The stem does not move any more
        changes
            Kv_felt = frozen(Kv_felt);
        end
    end
end
```
