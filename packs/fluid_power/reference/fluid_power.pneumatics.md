<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# fluid\_power.pneumatics

## `check_valve`

Pneumatic check valve
Lets gas pass from A to B and holds back all that would return.

**Assumptions:** the flap has no mass and follows the pressure at once. No exchange of heat, and no gas inside.

**Equations:** the open share rises from 0 at dp\_crack to 1 at dp\_open by the polynomial 3 x^2 - 2 x^3; the flow is
that share of the law of ISO 6358, see fluid\_power.pneumatics.sonic\_flow.
Energy: passes on the enthalpy of the gas unchanged.
Limits: gas between two closed valves needs a chamber.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.gas.gas` | A |
| `B` | `foundation.gas.gas` | B |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `C` | `1` | `l/(s*bar)` | Sonic conductance when fully open |
| `b` | `0.35` |  | Critical pressure ratio |
| `rho_0` | `1.185` | `kg/m^3` | Density of the gas in the reference state of C |
| `T_0` | `293.15` | `K` | Temperature of the reference state |
| `linear` | `1e-3` |  | Relative pressure difference below which the flow is linear |
| `dp_crack` | `0.02` | `bar` | Pressure of A above B at which it begins to open |
| `dp_open` | `0.1` | `bar` | Pressure of A above B at which it is fully open |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the gas |
| `dp` | `0` | `Pa` | Pressure of A above B |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | It does not move any more |
| `leaking` |  |  | Dirt or wear leaves a gap, also if it is closed |
| `leaking.gap` | `0.02` |  | Share of the area that is always open |
| `clogged` |  |  | Dirt narrows the way |
| `clogged.left` | `0.2` |  | Area that is left, as a share |

Equations from `foundation.gas.branch`:

```scape
branches
  mdot : A.mdot -> B.mdot;
  Phi : A.Phi -> B.Phi;
  work : * -> B.Phi;
end

intermediates
  power = {0, 'W'};
  rho = (A.rho + B.rho)/2;
  mu = (A.mu + B.mu)/2;
  % Mass flow that would exchange as much heat as conduction does
  exchange = (A.k/A.cp + B.k/B.cp)/2*port_area/port_distance;
  % Share of the gas that enters at B: 0 or 1 for a large flow
  returning = (1 - mdot/sqrt(mdot^2 + 4*exchange^2))/2;
end

equations
  assert(port_area > {0, 'm^2'}, 'port_area must be greater than 0 m^2');
  assert(port_distance > {0, 'm'}, 'port_distance must be greater than 0 m');
  dp == A.p - B.p;
  work == power;
  % The power joins the gas on its way out, wherever that is.
  Phi == foundation.fluid.stream(mdot, A.h, B.h, exchange, ...
      (A.k + B.k)/2*port_area/port_distance*(A.T - B.T)) - returning*power;
end
```

Equations from `fluid_power.pneumatics.restriction`:

```scape
intermediates
    share = 1;
end

equations
    assert(C > {0, 'm^3/(s*Pa)'}, 'C must be greater than 0 m^3/(s*Pa)');
    assert(b >= 0 && b < 1, 'b must be at least 0 and below 1');
    assert(rho_0 > {0, 'kg/m^3'} && T_0 > {0, 'K'}, 'rho_0 and T_0 must be greater than 0');
    assert(linear > 0 && linear < 0.1, 'linear must be above 0 and below 0.1');
    mdot == share * fluid_power.pneumatics.sonic_flow(A.p, B.p, A.T, B.T, C, b, rho_0, T_0, linear);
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

Equations:

```scape
equations
    assert(dp_crack >= {0, 'Pa'} && dp_crack < dp_open, 'dp_crack must be 0 Pa or more and below dp_open');
end
```

## `cylinder`

Pneumatic cylinder with friction and cushions
Pressure at A pushes the rod R out against the case C, and pressure at B pulls it in. Before each end a
cushion throttles the gas that leaves, so that the piston arrives gently. H is the wall.

**Assumptions:** the piston and the rod have no mass; connect a mass to R. It is tight. The friction does not
depend on the pressure, and its heat does not reach the gas. The gas in each chamber has one temperature.

**Equations:** two chambers of foundation.gas.elements.translational\_mechanical\_converter and a smooth stop at both
ends. The friction is that of foundation.mechanical.translational.friction, a smooth function of the speed or, with
model = foundation.enum.friction\_model.modechart, one that holds the rod at rest. Heat passes to H through the
resistance R\_wall for each chamber. Each port has the sonic conductance C\_port. Within cushion\_length of the end, it
falls for the gas that leaves to cushion\_share by the polynomial 3 x^2 - 2 x^3. A check valve lets gas
in freely.
Energy: stores that of the gas, and gives p times the rate of the volume to the piston and the surroundings.
Friction and stops make heat.
Limits: without a connection at H, heat only passes from one chamber to the other.
Above p\_max it only gives a warning. A loaded rod creeps with the smooth friction, and one that comes to rest needs very many steps with tight
tolerances; the friction with a mode chart cures both.
The default values are typical of a cylinder with a bore of 40 mm.

![Parts and connections of `cylinder`](diagrams/fluid_power.pneumatics.cylinder.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.gas.gas` | A |
| `B` | `foundation.gas.gas` | B |
| `R` | `foundation.mechanical.translational.translational` | R |
| `C` | `foundation.mechanical.translational.translational` | C |
| `H` | `foundation.thermal.thermal` | H |

| Output | Unit | Meaning |
| --- | --- | --- |
| `x` | `m` | Position of the rod, x |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `bore` | `40` | `mm` | Diameter of the piston |
| `rod` | `16` | `mm` | Diameter of the rod |
| `stroke` | `0.1` | `m` | Distance between the ends |
| `dead_volume` | `15` | `ml` | Volume left on each side at its end, with its pipe |
| `F_static` | `40` | `N` | Friction at rest |
| `F_sliding` | `25` | `N` | Friction of a slow piston |
| `v_static` | `5` | `mm/s` | Speed at which the friction is largest (smooth) |
| `viscous` | `60` | `N*s/m` | Friction that grows with the speed |
| `model` | `foundation.enum.friction_model.smooth` | `foundation.enum.friction_model`: `smooth`, `modechart` | Behaviour of the friction at rest |
| `C_port` | `2.5` | `l/(s*bar)` | Sonic conductance of each port |
| `b_port` | `0.4` |  | Critical pressure ratio of the ports and cushions |
| `cushion_length` | `15` | `mm` | Way before each end on which the cushion works |
| `cushion_share` | `0.02` |  | Share of the port that is left at the end; 1 is no cushion |
| `R_wall` | `2` | `K/W` | Thermal resistance from the gas of each chamber to H |
| `p_environment` | `101325` | `Pa` | Pressure around the rod |
| `p_max` | `11` | `bar` | Highest absolute pressure in the chambers that is permitted |
| `stiffness` | `1e7` | `N/m` | Stiffness of the ends |
| `damping` | `1e4` | `N*s/m` | Damping of the ends |
| `p_A_start` | `101325` | `Pa` | Pressure on the side of A at the start |
| `p_B_start` | `101325` | `Pa` | Pressure on the side of B at the start |
| `T_start` | `293.15` | `K` | Temperature of the gas at the start |
| `x_start` | `0` | `m` | Position at the start, 0 with the rod in |
| `area_A` | `pi * bore^2 / 4` | `m^2` | Area of the piston on the side of A |
| `area_B` | `pi * (bore^2 - rod^2) / 4` | `m^2` | Area on the side of B |

| Part | Component | Meaning |
| --- | --- | --- |
| `body` | `foundation.gas.elements.double_acting_cylinder` | at(2, 2) |
| `port_A` | `fluid_power.pneumatics.cushioned_port` | at(1, 1) |
| `port_B` | `fluid_power.pneumatics.cushioned_port` | at(1, 3) |
| `wall_A` | `foundation.thermal.elements.resistance` | at(2, 3) |
| `wall_B` | `foundation.thermal.elements.resistance` | at(3, 3) |
| `rub` | `foundation.mechanical.translational.friction` | at(3, 2) |
| `way` | `foundation.mechanical.sensors.translational_motion` | at(3, 1) |

Equations:

```scape
connections
    connect(A, port_A.A);
    connect(B, port_B.A);
    connect(port_A.B, body.A);
    connect(port_B.B, body.B);
    connect(body.HA, wall_A.A);
    connect(body.HB, wall_B.A);
    connect(wall_A.B, wall_B.B, H);
    connect(R, body.R, rub.R, way.R);
    connect(C, body.C, rub.C, way.C);
    connect(way.P, port_A.x, port_B.x, x);
end

equations
    assert(rod > {0, 'm'} && rod < bore, 'rod must be above 0 m and below bore');
    assert(F_sliding >= {0, 'N'} && F_static >= F_sliding, 'F_sliding must be 0 N or more, and F_static not less');
    assert(cushion_length > {0, 'm'} && cushion_length < stroke / 2, 'cushion_length must be above 0 m and below half of stroke');
    assert(cushion_share > 0 && cushion_share <= 1, 'cushion_share must be above 0 and at most 1');
    assert(p_max > {0, 'Pa'}, 'p_max must be greater than 0 Pa');
    assert(max(port_A.B.p, port_B.B.p) <= p_max, 'the pressure in the cylinder is above p_max', Action = simscape.enum.assert.action.warn);
end
```

## `ejector`

Vacuum ejector
Compressed air from P leaves a nozzle as a jet and takes gas from V along to the exhaust R. This makes a vacuum
for suction cups.

**Assumptions:** the suction is a straight line between the two numbers that data sheets give, the flow
without a vacuum and the vacuum without a flow. This describes measurements; it does not compute the jet. No exchange of heat, and
no gas inside.

**Equations:** the nozzle follows the law of ISO 6358, see fluid\_power.pneumatics.sonic\_flow. The suction is
s rho\_0 q\_most (1 - (p\_R - p\_V)/p\_deepest), where s rises in proportion from 0 to 1 while the pressure of P above R rises from
p\_start to p\_full. Without a jet, V is joined with R through C\_back.
Energy: all enthalpy that enters at P and V leaves at R.
Limits: supply pressures above p\_full use more air but do not suck more. There is no check valve in V, so
the vacuum is lost when the supply ends; add a fluid\_power.pneumatics.check\_valve to keep it.
The default values are typical of a nozzle of 1 mm.

![Parts and connections of `ejector`](diagrams/fluid_power.pneumatics.ejector.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `P` | `foundation.gas.gas` | 1 (P) |
| `V` | `foundation.gas.gas` | V |
| `R` | `foundation.gas.gas` | 3 (R) |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `C` | `0.15` | `l/(s*bar)` | Sonic conductance of the nozzle |
| `b` | `0.5` |  | Critical pressure ratio of the nozzle |
| `q_most` | `30` | `l/min` | Flow at V without a vacuum, as volume at 1 bar and 20 degC |
| `p_deepest` | `0.85` | `bar` | Vacuum without a flow, below the pressure at R |
| `p_start` | `1` | `bar` | Supply pressure above R at which the suction begins |
| `p_full` | `4.5` | `bar` | Supply pressure above R at which it is complete |
| `C_back` | `0.5` | `l/(s*bar)` | Sonic conductance from V to R without a jet |
| `tau` | `5` | `ms` | Time constant of the jet |

| Part | Component | Meaning |
| --- | --- | --- |
| `nozzle` | [`fluid_power.pneumatics.throttle`](fluid_power.pneumatics.md#throttle) |  |
| `suction` | `fluid_power.pneumatics.suction` |  |
| `jet` | `fluid_power.pneumatics.pilot` |  |

Equations:

```scape
connections
    connect(P, nozzle.A, jet.X);
    connect(V, suction.A);
    connect(R, nozzle.B, suction.B, jet.Y, jet.Z);
    connect(jet.s, suction.s);
end

equations
    assert(q_most > {0, 'm^3/s'}, 'q_most must be greater than 0 m^3/s');
    assert(p_deepest > {0, 'Pa'} && p_deepest < {1, 'bar'}, 'p_deepest must be above 0 bar and below 1 bar');
    assert(p_start >= {0, 'Pa'} && p_start < p_full, 'p_start must be 0 Pa or more and below p_full');
    assert(C_back > {0, 'm^3/(s*Pa)'}, 'C_back must be greater than 0 m^3/(s*Pa)');
end
```

## `quick_exhaust`

Quick exhaust valve
Feeds A from P. As soon as the pressure at P falls below that at A, the seal moves over and A empties
straight into the exhaust R, not through the valve and the pipe at P.

**Assumptions:** the seal has no mass but needs some time. No exchange of heat, and no gas inside.

**Equations:** the way from P to A is a fluid\_power.pneumatics.check\_valve. The way from A to R opens in proportion while the
pressure of A above P rises from p\_switch to 2 p\_switch, and follows with the time constant tau. The flow is
the open share of the law of ISO 6358, see fluid\_power.pneumatics.sonic\_flow.
Energy: passes on the enthalpy of the gas unchanged.
Limits: the pipe at P needs a chamber. The seal closes when A is p\_switch above P, so that pressure stays in A.
The default values are typical of a valve with threads of 1/8 inch.

![Parts and connections of `quick_exhaust`](diagrams/fluid_power.pneumatics.quick_exhaust.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `P` | `foundation.gas.gas` | P |
| `A` | `foundation.gas.gas` | A |
| `R` | `foundation.gas.gas` | R |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `C` | `1.5` | `l/(s*bar)` | Sonic conductance from P to A |
| `C_exhaust` | `4` | `l/(s*bar)` | Sonic conductance from A to R |
| `b` | `0.3` |  | Critical pressure ratio of both ways |
| `p_switch` | `0.1` | `bar` | Pressure of A above P that moves the seal |
| `tau` | `3` | `ms` | Time constant of the seal |

| Part | Component | Meaning |
| --- | --- | --- |
| `feed` | [`fluid_power.pneumatics.check_valve`](fluid_power.pneumatics.md#check_valve) |  |
| `exhaust` | `fluid_power.pneumatics.path` |  |
| `seal` | `fluid_power.pneumatics.pilot` |  |

Equations:

```scape
connections
    connect(P, feed.A, seal.Y, seal.Z);
    connect(A, feed.B, exhaust.A, seal.X);
    connect(R, exhaust.B);
    connect(seal.s, exhaust.s);
end

equations
    assert(p_switch > {0, 'Pa'}, 'p_switch must be greater than 0 Pa');
end
```

## `regulator`

Pressure regulator with relief
Feeds A from the higher pressure at P, and closes as the pressure at A comes near the limit. If something raises
the pressure at A above it, gas leaves through the exhaust R.

**Assumptions:** a spring holds the poppet, which needs some time but has no mass that swings. It has no hysteresis.
The spring side is open to R. No exchange of heat, and no gas inside.

**Equations:** with the pressure p of A above R, the way from P closes in proportion between p\_set - p\_range and
p\_set, and that to R opens between p\_set + p\_gap and p\_set + p\_gap + p\_range. Each follows with the time constant
tau. The flow is the open share of the law of ISO 6358, see fluid\_power.pneumatics.sonic\_flow.
Energy: passes on the enthalpy of the gas unchanged.
Limits: the gas at A needs a chamber, because both ways can be closed.
The default values are typical of a small service unit.

![Parts and connections of `regulator`](diagrams/fluid_power.pneumatics.regulator.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `P` | `foundation.gas.gas` | 1 (P) |
| `A` | `foundation.gas.gas` | 2 (A) |
| `R` | `foundation.gas.gas` | R |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `p_set` | `6` | `bar` | Pressure of A above R at which the way from P is closed |
| `p_range` | `1` | `bar` | Range of pressure for the whole way of the poppet |
| `p_gap` | `0.2` | `bar` | Pressure above p\_set from which A is relieved |
| `C` | `5` | `l/(s*bar)` | Sonic conductance from P to A when open |
| `C_relief` | `0.3` | `l/(s*bar)` | Sonic conductance from A to R when open |
| `b` | `0.3` |  | Critical pressure ratio of both ways |
| `tau` | `10` | `ms` | Time constant of the poppet |

| Part | Component | Meaning |
| --- | --- | --- |
| `supply` | `fluid_power.pneumatics.path` |  |
| `relief` | `fluid_power.pneumatics.path` |  |
| `closer` | `fluid_power.pneumatics.pilot` |  |
| `opener` | `fluid_power.pneumatics.pilot` |  |

Equations:

```scape
connections
    connect(P, supply.A);
    connect(supply.B, A, relief.A, closer.X, opener.X);
    connect(relief.B, R, closer.Y, closer.Z, opener.Y, opener.Z);
    connect(closer.s, supply.s);
    connect(opener.s, relief.s);
end

equations
    assert(p_set > p_range, 'p_set must be greater than p_range');
    assert(p_gap >= {0, 'Pa'}, 'p_gap must be 0 Pa or more');
end
```

## `sonic_flow`

Mass flow of air through a valve, positive from A to B
The law of ISO 6358. With p and T in front and the ratio r of the absolute pressures, the flow is
C rho\_0 p sqrt(T\_0/T) if r is below b, and otherwise that times sqrt(1 - ((r - b)/(1 - b))^2).
Where r is above 1 - linear, the flow turns proportional to the pressure difference. The air in front
comes from A or B without a condition for the direction, which would flip again and again at rest.

```scape
mdot = sonic_flow(p_A, p_B, T_A, T_B, C, b, rho_0, T_0, linear)
```

## `speed_controller`

Pneumatic throttle with a check valve
Throttles the gas from A to B, and lets it pass freely from B to A. With A at a cylinder, it holds back
the exhaust, which makes the piston run evenly.

**Assumptions:** those of fluid\_power.pneumatics.throttle and fluid\_power.pneumatics.check\_valve, which lie side by side.

**Equations:** those of the two parts; the flows add up.
Energy: passes on the enthalpy of the gas unchanged.
The default values are typical of a fitting for a cylinder with a bore of 40 mm.

![Parts and connections of `speed_controller`](diagrams/fluid_power.pneumatics.speed_controller.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.gas.gas` | A |
| `B` | `foundation.gas.gas` | B |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Share of the throttle that is open, s |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `C` | `0.4` | `l/(s*bar)` | Sonic conductance of the throttle when fully open |
| `b` | `0.3` |  | Critical pressure ratio of the throttle |
| `C_check` | `1.2` | `l/(s*bar)` | Sonic conductance of the check valve |
| `b_check` | `0.3` |  | Critical pressure ratio of the check valve |

| Part | Component | Meaning |
| --- | --- | --- |
| `throttle` | [`fluid_power.pneumatics.throttle`](fluid_power.pneumatics.md#throttle) |  |
| `check` | [`fluid_power.pneumatics.check_valve`](fluid_power.pneumatics.md#check_valve) |  |

Equations:

```scape
connections
    connect(A, throttle.A, check.B);
    connect(B, throttle.B, check.A);
    connect(s, throttle.s);
end
```

## `throttle`

Pneumatic throttle
An opening with a sonic conductance and a critical pressure ratio, as data sheets describe
valves, silencers and fittings. A signal sets it from closed to fully open.

**Assumptions:** no exchange of heat, and no gas inside. The critical pressure ratio does not depend on the
opening.

**Equations:** the law of ISO 6358, see fluid\_power.pneumatics.sonic\_flow, times s.
fluid\_power.data\_sheets.pneumatic\_flow finds C and b from two flows.
Energy: passes on the enthalpy of the gas unchanged.
Limits: C holds for the gas for which it was measured, usually air.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.gas.gas` | A |
| `B` | `foundation.gas.gas` | B |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Share that is open, s |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `C` | `1` | `l/(s*bar)` | Sonic conductance when fully open |
| `b` | `0.35` |  | Critical pressure ratio |
| `rho_0` | `1.185` | `kg/m^3` | Density of the gas in the reference state of C |
| `T_0` | `293.15` | `K` | Temperature of the reference state |
| `linear` | `1e-3` |  | Relative pressure difference below which the flow is linear |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the gas |
| `dp` | `0` | `Pa` | Pressure of A above B |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | It does not move any more |
| `leaking` |  |  | Dirt or wear leaves a gap, also if it is closed |
| `leaking.gap` | `0.02` |  | Share of the area that is always open |
| `clogged` |  |  | Dirt narrows the way |
| `clogged.left` | `0.2` |  | Area that is left, as a share |

Equations from `foundation.gas.branch`:

```scape
branches
  mdot : A.mdot -> B.mdot;
  Phi : A.Phi -> B.Phi;
  work : * -> B.Phi;
end

intermediates
  power = {0, 'W'};
  rho = (A.rho + B.rho)/2;
  mu = (A.mu + B.mu)/2;
  % Mass flow that would exchange as much heat as conduction does
  exchange = (A.k/A.cp + B.k/B.cp)/2*port_area/port_distance;
  % Share of the gas that enters at B: 0 or 1 for a large flow
  returning = (1 - mdot/sqrt(mdot^2 + 4*exchange^2))/2;
end

equations
  assert(port_area > {0, 'm^2'}, 'port_area must be greater than 0 m^2');
  assert(port_distance > {0, 'm'}, 'port_distance must be greater than 0 m');
  dp == A.p - B.p;
  work == power;
  % The power joins the gas on its way out, wherever that is.
  Phi == foundation.fluid.stream(mdot, A.h, B.h, exchange, ...
      (A.k + B.k)/2*port_area/port_distance*(A.T - B.T)) - returning*power;
end
```

Equations from `fluid_power.pneumatics.restriction`:

```scape
intermediates
    share = 1;
end

equations
    assert(C > {0, 'm^3/(s*Pa)'}, 'C must be greater than 0 m^3/(s*Pa)');
    assert(b >= 0 && b < 1, 'b must be at least 0 and below 1');
    assert(rho_0 > {0, 'kg/m^3'} && T_0 > {0, 'K'}, 'rho_0 and T_0 must be greater than 0');
    assert(linear > 0 && linear < 0.1, 'linear must be above 0 and below 0.1');
    mdot == share * fluid_power.pneumatics.sonic_flow(A.p, B.p, A.T, B.T, C, b, rho_0, T_0, linear);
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

## `valve_3_2`

Pneumatic valve with three ports and two positions
At rest, s = 0, the port A is joined with the exhaust R. Switched, s = 1, the supply P feeds A. A valve that is
normally open does it the other way round.

**Assumptions:** all ways have the same sonic conductance, which is in proportion to the open share. No exchange of
heat, and no gas inside.

**Equations:** the edges open and close around s = 0.5. overlap is the share of half the stroke in which all ways are
closed; if it is negative, all are partly open there. The flow is the open share of the law of ISO 6358, see
fluid\_power.pneumatics.sonic\_flow. fluid\_power.data\_sheets.pneumatic\_flow finds C and b from two flows.
Energy: passes on the enthalpy of the gas unchanged.
Limits: gas at a port that can be shut off needs a chamber.
The default values are typical of a valve with threads of 1/8 inch.

![Parts and connections of `valve_3_2`](diagrams/fluid_power.pneumatics.valve_3_2.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `P` | `foundation.gas.gas` | 1 (P) |
| `A` | `foundation.gas.gas` | 2 (A) |
| `R` | `foundation.gas.gas` | 3 (R) |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Position of the spool, s |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `normally_open` | `false` | `true or false` | Does P feed A at rest? |
| `C` | `2.5` | `l/(s*bar)` | Sonic conductance of each way |
| `b` | `0.35` |  | Critical pressure ratio |
| `overlap` | `0.1` |  | Share of the stroke before an edge opens; negative if it is open in the middle |
| `leak` | `1e-5` |  | Share that leaks when closed |

| Part | Component | Meaning |
| --- | --- | --- |
| `edges` | `fluid_power.valves.spool_edges` |  |
| `pa` | `fluid_power.pneumatics.path` |  |
| `ar` | `fluid_power.pneumatics.path` |  |

Equations:

```scape
connections
    connect(s, edges.s);
    connect(P, pa.A);
    connect(pa.B, A);
    connect(A, ar.A);
    connect(ar.B, R);
end

if normally_open
    connections
        connect(edges.pb, pa.s);
        connect(edges.bt, ar.s);
    end
else
    connections
        connect(edges.pa, pa.s);
        connect(edges.at, ar.s);
    end
end
```

## `valve_5_2`

Pneumatic valve with five ports and two positions
At rest, s = 0, the supply P feeds B, and A empties through the exhaust RA. Switched, s = 1, P feeds A, and B empties
through RB. Separate exhausts allow a throttle for each direction.

**Assumptions:** all ways have the same sonic conductance, which is in proportion to the open share. No exchange of
heat, and no gas inside.

**Equations:** the edges open and close around s = 0.5. overlap is the share of half the stroke in which all ways are
closed; if it is negative, all are partly open there. The flow is the open share of the law of ISO 6358, see
fluid\_power.pneumatics.sonic\_flow. fluid\_power.data\_sheets.pneumatic\_flow finds C and b from two flows.
Energy: passes on the enthalpy of the gas unchanged.
Limits: gas at a port that can be shut off needs a chamber.
The default values are typical of a valve with threads of 1/8 inch.

![Parts and connections of `valve_5_2`](diagrams/fluid_power.pneumatics.valve_5_2.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `P` | `foundation.gas.gas` | 1 (P) |
| `A` | `foundation.gas.gas` | 4 (A) |
| `B` | `foundation.gas.gas` | 2 (B) |
| `RA` | `foundation.gas.gas` | 5 (RA) |
| `RB` | `foundation.gas.gas` | 3 (RB) |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Position of the spool, s |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `C` | `2.5` | `l/(s*bar)` | Sonic conductance of each way |
| `b` | `0.35` |  | Critical pressure ratio |
| `overlap` | `0.1` |  | Share of the stroke before an edge opens; negative if it is open in the middle |
| `leak` | `1e-5` |  | Share that leaks when closed |

| Part | Component | Meaning |
| --- | --- | --- |
| `edges` | `fluid_power.valves.spool_edges` |  |
| `pa` | `fluid_power.pneumatics.path` |  |
| `pb` | `fluid_power.pneumatics.path` |  |
| `ar` | `fluid_power.pneumatics.path` |  |
| `br` | `fluid_power.pneumatics.path` |  |

Equations:

```scape
connections
    connect(s, edges.s);
    connect(P, pa.A);
    connect(pa.B, A);
    connect(P, pb.A);
    connect(pb.B, B);
    connect(A, ar.A);
    connect(ar.B, RA);
    connect(B, br.A);
    connect(br.B, RB);
    connect(edges.pa, pa.s);
    connect(edges.pb, pb.s);
    connect(edges.at, ar.s);
    connect(edges.bt, br.s);
end
```
