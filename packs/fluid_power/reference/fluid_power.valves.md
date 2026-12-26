<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# fluid\_power.valves

## `centre`

What a valve with three positions joins in its middle position

| Choice | Value | Meaning |
| --- | --- | --- |
| `closed` | `0` | Nothing |
| `open` | `1` | P, A, B and T |
| `tandem` | `2` | P with T; A and B are blocked |
| `float` | `3` | A and B with T; P is blocked |
| `regenerative` | `4` | P with A and B; T is blocked |

## `check_valve`

Tight check valve
Lets liquid pass from A to B and holds back all that would return. Unlike the check valve of the
library, it has no leak.

**Assumptions:** the poppet has no mass and follows the pressure at once. The valve holds no liquid.

**Equations:** the open share rises from 0 at dp\_crack to 1 at dp\_open by the polynomial 3 x^2 - 2 x^3;
mass flow = share times that of foundation.fluid.liquid\_orifice.
Energy: all pressure that is lost becomes heat, which leaves the network.
Limits: liquid between two closed valves needs a chamber.
The default values are typical of a valve in a pipe of 10 mm.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that the liquid loses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `area` | `30` | `mm^2` | Area when fully open |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |
| `dp_crack` | `0.5` | `bar` | Pressure of A above B at which it begins to open |
| `dp_open` | `2` | `bar` | Pressure of A above B at which it is fully open |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `dp` | `0` | `Pa` | Pressure of A above B |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | It does not move any more |
| `leaking` |  |  | Dirt or wear leaves a gap, also if it is closed |
| `leaking.gap` | `0.02` |  | Share of the area that is always open |
| `clogged` |  |  | Dirt narrows the way |
| `clogged.left` | `0.2` |  | Area that is left, as a share |

Equations from `foundation.isothermal_liquid.branch`:

```scape
branches
  mdot : A.mdot -> B.mdot;
end

equations
  dp == A.p - B.p;
end
```

Equations from `fluid_power.valves.restriction`:

```scape
intermediates
    share = 1;
    [rho, softness] = foundation.isothermal_liquid.density((A.p + B.p) / 2, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
    work_A = fluid_power.liquids.specific_work(A.p, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
    work_B = fluid_power.liquids.specific_work(B.p, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
end

equations
    assert(area > {0, 'm^2'} && area < port_area, 'area must be above 0 m^2 and below port_area');
    assert(Cd > 0, 'Cd must be greater than 0');
    assert(Re_critical > 0, 'Re_critical must be greater than 0');
    mdot == share * foundation.fluid.liquid_orifice(dp, rho, A.nu_atm, area, port_area, Cd, Re_critical);
    heat == mdot * (work_A - work_B);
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

## `counterbalance_valve`

Counterbalance valve
Holds a load that pulls at a cylinder and lets it down only as fast as the pump pushes. It lies
between the cylinder at A and the directional valve at B. The pressure at the pilot port X, from the other side
of the cylinder, helps to open it. Liquid gets freely from B to A.

**Assumptions:** a spring holds the poppet, which needs some time but has no mass that swings. It has no
hysteresis. The spring chamber is joined with B, so a pressure there acts against the opening. The valve
holds no liquid.

**Equations:** the acting pressure is (p\_A - p\_B) + pilot\_ratio (p\_X - p\_B). The way opens in
proportion while it rises from p\_set to p\_set + p\_range, and follows with the time constant tau. The flow is the
open share times that of foundation.fluid.liquid\_orifice. The check valve is fluid\_power.valves.check\_valve.
Energy: all pressure that is lost becomes heat, which leaves the network.
Limits: a high pilot\_ratio with a load that swings makes the load jerk, as in reality. The usual
setting is 1.3 times the largest pressure of the load.
The default values are typical of a cartridge for 60 l/min.

![Parts and connections of `counterbalance_valve`](diagrams/fluid_power.valves.counterbalance_valve.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |
| `X` | `foundation.isothermal_liquid.isothermal_liquid` | X |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that the liquid loses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `p_set` | `200` | `bar` | Pressure of A above B that opens it without a pilot |
| `p_range` | `60` | `bar` | Further pressure until it is fully open |
| `pilot_ratio` | `3` |  | Area of the pilot over the area on which A acts |
| `area` | `30` | `mm^2` | Area when fully open, also of the check valve |
| `tau` | `5` | `ms` | Time constant of the poppet |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Part | Component | Meaning |
| --- | --- | --- |
| `main` | `fluid_power.valves.path` |  |
| `free` | [`fluid_power.valves.check_valve`](fluid_power.valves.md#check_valve) |  |
| `opener` | `fluid_power.valves.pilot` |  |

Equations:

```scape
connections
    connect(A, main.A, free.B, opener.X);
    connect(B, main.B, free.A, opener.Y);
    connect(X, opener.Z);
    connect(opener.s, main.s);
end

equations
    assert(p_set > {0, 'Pa'}, 'p_set must be greater than 0 Pa');
    assert(pilot_ratio >= 0, 'pilot_ratio must be 0 or more');
    heat == main.heat + free.heat;
end
```

## `flow_control_valve`

Flow control valve with pressure compensation
Keeps the flow from A to B the same while the pressures change. A compensator behind the metering
edge closes just so far that the edge always has the same small pressure difference.

**Assumptions:** a spring holds the compensator, which needs some time but has no mass that swings.
Friction and forces of the flow are left out. The valve holds no liquid.

**Equations:** two openings in a row, each with the flow of foundation.fluid.liquid\_orifice: the
metering edge with the share s of area, and the compensator with area\_compensator. The latter
closes in proportion while the pressure difference of the edge rises from dp\_set to dp\_set + p\_range,
and follows with the time constant tau. So the flow stays between those that belong to these two
differences. If the pressures differ by less than that, the valve is a plain throttle.
fluid\_power.data\_sheets.area\_from\_flow finds area from the wanted flow at dp\_set.
Energy: all pressure that is lost becomes heat, which leaves the network.
Limits: at the first moment the compensator is open, so the flow jumps before it is held, as in real
valves. From B to A the valve is a plain throttle.
The default values are typical of a valve for 25 l/min.

![Parts and connections of `flow_control_valve`](diagrams/fluid_power.valves.flow_control_valve.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Share of the metering edge that is open, s |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that the liquid loses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `dp_set` | `8` | `bar` | Pressure difference that the compensator holds |
| `p_range` | `1` | `bar` | Further difference until it is closed |
| `area` | `15` | `mm^2` | Area of the metering edge when fully open |
| `area_compensator` | `40` | `mm^2` | Area of the compensator when fully open |
| `tau` | `3` | `ms` | Time constant of the compensator |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Part | Component | Meaning |
| --- | --- | --- |
| `edge` | [`fluid_power.valves.throttle`](fluid_power.valves.md#throttle) |  |
| `compensator` | `fluid_power.valves.path` |  |
| `closer` | `fluid_power.valves.pilot` |  |

Equations:

```scape
connections
    connect(A, edge.A, closer.X);
    connect(edge.B, compensator.A, closer.Y, closer.Z);
    connect(compensator.B, B);
    connect(s, edge.s);
    connect(closer.s, compensator.s);
end

equations
    assert(dp_set > {0, 'Pa'}, 'dp_set must be greater than 0 Pa');
    heat == edge.heat + compensator.heat;
end
```

## `pilot_check_valve`

Pilot-operated check valve
Lets liquid pass from A to B. From B to A it passes only while a pressure at the pilot port X
lifts the poppet. It holds a load without any leak.

**Assumptions:** the poppet needs some time but has no mass that swings. The room behind the pilot
piston is joined with A. The valve holds no liquid, and the pilot takes none.

**Equations:** the acting pressure is (p\_A - p\_B) + pilot\_ratio (p\_X - p\_A), without the second part while
p\_X is below p\_A, because the pilot piston can push the poppet but not pull it. The way opens in proportion while
it rises from dp\_crack to dp\_open, and follows with the time constant tau. So against a load the valve begins
to open at p\_X - p\_A = (p\_B - p\_A + dp\_crack)/pilot\_ratio. The flow is the open share times that of
foundation.fluid.liquid\_orifice.
Energy: all pressure that is lost becomes heat, which leaves the network.
Limits: a load that falls faster than the pump follows takes the pilot pressure away, and the valve
opens and closes in turn. Use a fluid\_power.valves.counterbalance\_valve then, or a throttle.
The default values are typical of a valve of size 6.

![Parts and connections of `pilot_check_valve`](diagrams/fluid_power.valves.pilot_check_valve.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |
| `X` | `foundation.isothermal_liquid.isothermal_liquid` | X |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that the liquid loses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `pilot_ratio` | `3` |  | Area of the pilot piston over that of the seat |
| `dp_crack` | `1` | `bar` | Acting pressure at which it begins to open |
| `dp_open` | `5` | `bar` | Acting pressure at which it is fully open |
| `area` | `30` | `mm^2` | Area when fully open |
| `tau` | `2` | `ms` | Time constant of the poppet |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Part | Component | Meaning |
| --- | --- | --- |
| `main` | `fluid_power.valves.path` |  |
| `opener` | `fluid_power.valves.pilot` |  |

Equations:

```scape
connections
    connect(A, main.A, opener.Y);
    connect(B, main.B, opener.X);
    connect(X, opener.Z);
    connect(opener.s, main.s);
end

equations
    assert(pilot_ratio > 0, 'pilot_ratio must be greater than 0');
    assert(dp_crack >= {0, 'Pa'} && dp_crack < dp_open, 'dp_crack must be 0 Pa or more and below dp_open');
    heat == main.heat;
end
```

## `ramp`

x held between 0 and 1
It makes no event, because a signal that rests at a limit would cause many.

```scape
share = ramp(x)
```

## `reducing_valve`

Pressure reducing valve
Feeds A from the higher pressure at P, and closes as the pressure at A comes near the limit. If something
pushes the pressure at A above it, the valve lets liquid out to the tank at T.

**Assumptions:** a spring holds the spool, which needs some time but has no mass that swings. It has no
hysteresis. The spring chamber is joined with T. The valve holds no liquid.

**Equations:** with the pressure p of A above T, the way from P closes in proportion between
p\_set - p\_range and p\_set, and that to T opens between p\_set + p\_gap and p\_set + p\_gap + p\_range.
Each follows with the time constant tau. The flow is the open share times that of
foundation.fluid.liquid\_orifice.
Energy: all pressure that is lost becomes heat, which leaves the network.
Limits: the liquid at A needs a chamber, because both ways can be closed.
The default values are typical of a cartridge for 40 l/min.

![Parts and connections of `reducing_valve`](diagrams/fluid_power.valves.reducing_valve.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `P` | `foundation.isothermal_liquid.isothermal_liquid` | P |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `T` | `foundation.isothermal_liquid.isothermal_liquid` | T |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that the liquid loses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `p_set` | `60` | `bar` | Pressure of A above T at which the way from P is closed |
| `p_range` | `5` | `bar` | Range of pressure for the whole way of the spool |
| `p_gap` | `3` | `bar` | Pressure above p\_set from which A is relieved |
| `area` | `30` | `mm^2` | Area of each way when fully open |
| `tau` | `2` | `ms` | Time constant of the spool |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Part | Component | Meaning |
| --- | --- | --- |
| `supply` | `fluid_power.valves.path` |  |
| `relief` | `fluid_power.valves.path` |  |
| `closer` | `fluid_power.valves.pilot` |  |
| `opener` | `fluid_power.valves.pilot` |  |

Equations:

```scape
connections
    connect(P, supply.A);
    connect(supply.B, A, relief.A, closer.X, opener.X);
    connect(relief.B, T, closer.Y, closer.Z, opener.Y, opener.Z);
    connect(closer.s, supply.s);
    connect(opener.s, relief.s);
end

equations
    assert(p_set > p_range, 'p_set must be greater than p_range');
    assert(p_gap >= {0, 'Pa'}, 'p_gap must be 0 Pa or more');
    heat == supply.heat + relief.heat;
end
```

## `relief_valve`

Relief valve with a moving poppet
Opens where the pressure of A above B exceeds a limit, a little later than the pressure rises.

**Assumptions:** a spring holds the poppet, which needs some time but has no mass that swings. It
has no hysteresis. The valve holds no liquid.

**Equations:** tau dy/dt = (dp - p\_set)/p\_range - y, with the first term held between 0 and 1;
mass flow = y times that of foundation.fluid.liquid\_orifice.
Energy: all pressure that is lost becomes heat, which leaves the network.
Limits: with a tiny volume in front of it the pressure swings for a while, as it does in a real
circuit that is too stiff.
The default values are typical of a cartridge for 60 l/min.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that the liquid loses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `area` | `30` | `mm^2` | Area when fully open |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |
| `p_set` | `200` | `bar` | Pressure of A above B at which it begins to open |
| `p_range` | `20` | `bar` | Further pressure until it is fully open |
| `tau` | `1` | `ms` | Time constant of the poppet |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `dp` | `0` | `Pa` | Pressure of A above B |
| `y` | `0` |  | Position of the poppet |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | It does not move any more |
| `leaking` |  |  | Dirt or wear leaves a gap, also if it is closed |
| `leaking.gap` | `0.02` |  | Share of the area that is always open |
| `clogged` |  |  | Dirt narrows the way |
| `clogged.left` | `0.2` |  | Area that is left, as a share |
| `weak_spring` |  |  | The spring lost a part of its force |
| `weak_spring.part` | `0.8` |  | Opening pressure that is left, as a share |

Equations from `foundation.isothermal_liquid.branch`:

```scape
branches
  mdot : A.mdot -> B.mdot;
end

equations
  dp == A.p - B.p;
end
```

Equations from `fluid_power.valves.restriction`:

```scape
intermediates
    share = 1;
    [rho, softness] = foundation.isothermal_liquid.density((A.p + B.p) / 2, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
    work_A = fluid_power.liquids.specific_work(A.p, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
    work_B = fluid_power.liquids.specific_work(B.p, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
end

equations
    assert(area > {0, 'm^2'} && area < port_area, 'area must be above 0 m^2 and below port_area');
    assert(Cd > 0, 'Cd must be greater than 0');
    assert(Re_critical > 0, 'Re_critical must be greater than 0');
    mdot == share * foundation.fluid.liquid_orifice(dp, rho, A.nu_atm, area, port_area, Cd, Re_critical);
    heat == mdot * (work_A - work_B);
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
    assert(p_set >= {0, 'Pa'}, 'p_set must be 0 Pa or more');
    assert(p_range > {0, 'Pa'}, 'p_range must be greater than 0 Pa');
    assert(tau > {0, 's'}, 'tau must be greater than 0 s');
    tau * der(y) == fluid_power.valves.ramp((dp - p_set) / p_range) - y;
end

faults
    fault weak_spring
        % The spring lost a part of its force
        parameters
            part = 0.8;  % Opening pressure that is left, as a share
        end
        changes
            p_set = p_set * (1 - (1 - part) * severity);
        end
        equations
            assert(part >= 0 && part <= 1, 'part must be between 0 and 1');
        end
    end
end
```

## `sequence_valve`

Sequence valve
Opens the way from A to B once the pressure at A has reached a limit, for example when a first
cylinder has arrived. Unlike a relief valve, it measures the pressure against its drain Y, so the
pressure behind it does not matter. Liquid returns from B to A through a check valve.

**Assumptions:** a spring holds the poppet, which needs some time but has no mass that swings. It has no
hysteresis. The valve holds no liquid, and what the drain takes is left out.

**Equations:** with the pressure p of A above Y, the way opens in proportion between p\_set and
p\_set + p\_range and follows with the time constant tau. The flow is the open share times that
of foundation.fluid.liquid\_orifice. The check valve is fluid\_power.valves.check\_valve.
Energy: all pressure that is lost becomes heat, which leaves the network.
Limits: liquid between closed valves needs a chamber.
The default values are typical of a cartridge for 40 l/min.

![Parts and connections of `sequence_valve`](diagrams/fluid_power.valves.sequence_valve.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |
| `Y` | `foundation.isothermal_liquid.isothermal_liquid` | Y |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that the liquid loses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `p_set` | `80` | `bar` | Pressure of A above Y at which it begins to open |
| `p_range` | `8` | `bar` | Further pressure until it is fully open |
| `area` | `30` | `mm^2` | Area when fully open, also of the check valve |
| `tau` | `2` | `ms` | Time constant of the poppet |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Part | Component | Meaning |
| --- | --- | --- |
| `main` | `fluid_power.valves.path` |  |
| `back` | [`fluid_power.valves.check_valve`](fluid_power.valves.md#check_valve) |  |
| `opener` | `fluid_power.valves.pilot` |  |

Equations:

```scape
connections
    connect(A, main.A, back.B, opener.X);
    connect(B, main.B, back.A);
    connect(Y, opener.Y, opener.Z);
    connect(opener.s, main.s);
end

equations
    assert(p_set > {0, 'Pa'}, 'p_set must be greater than 0 Pa');
    heat == main.heat + back.heat;
end
```

## `soft_step`

A smooth step from 0 at x = 0 to 1 at x = 1

```scape
share = soft_step(x)
```

## `throttle`

Adjustable throttle
An opening that a signal sets from closed to fully open.

**Assumptions:** sharp edges, so that the viscosity matters only for tiny flows. The throttle holds no
liquid.

**Equations:** mass flow = s times that of foundation.fluid.liquid\_orifice. With
area = fluid\_power.data\_sheets.area\_from\_kv(Kv), or area\_from\_cv(Cv), it has this flow coefficient when open.
Energy: all pressure that is lost becomes heat, which leaves the network.
Limits: it is tight if s is 0; then liquid behind it needs a chamber.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Share of the area that is open, s |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that the liquid loses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `area` | `30` | `mm^2` | Area when fully open |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `dp` | `0` | `Pa` | Pressure of A above B |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | It does not move any more |
| `leaking` |  |  | Dirt or wear leaves a gap, also if it is closed |
| `leaking.gap` | `0.02` |  | Share of the area that is always open |
| `clogged` |  |  | Dirt narrows the way |
| `clogged.left` | `0.2` |  | Area that is left, as a share |

Equations from `foundation.isothermal_liquid.branch`:

```scape
branches
  mdot : A.mdot -> B.mdot;
end

equations
  dp == A.p - B.p;
end
```

Equations from `fluid_power.valves.restriction`:

```scape
intermediates
    share = 1;
    [rho, softness] = foundation.isothermal_liquid.density((A.p + B.p) / 2, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
    work_A = fluid_power.liquids.specific_work(A.p, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
    work_B = fluid_power.liquids.specific_work(B.p, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
end

equations
    assert(area > {0, 'm^2'} && area < port_area, 'area must be above 0 m^2 and below port_area');
    assert(Cd > 0, 'Cd must be greater than 0');
    assert(Re_critical > 0, 'Re_critical must be greater than 0');
    mdot == share * foundation.fluid.liquid_orifice(dp, rho, A.nu_atm, area, port_area, Cd, Re_critical);
    heat == mdot * (work_A - work_B);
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

## `throttle_check_valve`

Throttle with a check valve
Throttles the flow from A to B, and lets liquid pass freely from B to A.

**Assumptions:** those of fluid\_power.valves.throttle and fluid\_power.valves.check\_valve, which lie side by side.

**Equations:** those of the two parts; the flows add up.
Energy: all pressure that is lost becomes heat, which leaves the network.
The default values are typical of a valve of size 6.

![Parts and connections of `throttle_check_valve`](diagrams/fluid_power.valves.throttle_check_valve.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Share of the throttle that is open, s |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that the liquid loses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `area` | `5` | `mm^2` | Area of the throttle when fully open |
| `area_check` | `30` | `mm^2` | Area of the check valve when open |
| `dp_crack` | `0.5` | `bar` | Pressure of B above A at which the check valve begins to open |
| `dp_open` | `2` | `bar` | Pressure of B above A at which it is fully open |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |

| Part | Component | Meaning |
| --- | --- | --- |
| `throttle` | [`fluid_power.valves.throttle`](fluid_power.valves.md#throttle) |  |
| `check` | [`fluid_power.valves.check_valve`](fluid_power.valves.md#check_valve) |  |

Equations:

```scape
connections
    connect(A, throttle.A, check.B);
    connect(B, throttle.B, check.A);
    connect(s, throttle.s);
end

equations
    heat == throttle.heat + check.heat;
end
```

## `valve_2_2`

Directional valve with two ports and two positions
Closes or opens the way between A and B. Liquid can pass in both directions.

**Assumptions:** the way through the valve acts like a sharp opening, whose area grows in proportion to the
way of the spool or poppet. The forces of the flow are left out. The valve holds no liquid.

**Equations:** open share = (s - overlap)/(1 - overlap) between 0 and 1, with 1 - s instead of s for a valve that is normally
open; mass flow = share times that of foundation.fluid.liquid\_orifice. area comes from a
point of a data sheet with fluid\_power.data\_sheets.area\_from\_flow.
Energy: all pressure that is lost becomes heat, which leaves the network.
Limits: put a chamber or a pipe at each port that can be shut off, because liquid there has no
pressure of its own.
The default values are typical of a seat valve of size 6, which is tight.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Position of the spool, s |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that the liquid loses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `area` | `30` | `mm^2` | Area when fully open |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |
| `normally_open` | `false` | `true or false` | Is it open at rest? |
| `overlap` | `0.1` |  | Share of the stroke before it opens |
| `leak` | `0` |  | Share of the area that leaks when closed |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `dp` | `0` | `Pa` | Pressure of A above B |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | It does not move any more |
| `leaking` |  |  | Dirt or wear leaves a gap, also if it is closed |
| `leaking.gap` | `0.02` |  | Share of the area that is always open |
| `clogged` |  |  | Dirt narrows the way |
| `clogged.left` | `0.2` |  | Area that is left, as a share |

Equations from `foundation.isothermal_liquid.branch`:

```scape
branches
  mdot : A.mdot -> B.mdot;
end

equations
  dp == A.p - B.p;
end
```

Equations from `fluid_power.valves.restriction`:

```scape
intermediates
    share = 1;
    [rho, softness] = foundation.isothermal_liquid.density((A.p + B.p) / 2, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
    work_A = fluid_power.liquids.specific_work(A.p, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
    work_B = fluid_power.liquids.specific_work(B.p, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
end

equations
    assert(area > {0, 'm^2'} && area < port_area, 'area must be above 0 m^2 and below port_area');
    assert(Cd > 0, 'Cd must be greater than 0');
    assert(Re_critical > 0, 'Re_critical must be greater than 0');
    mdot == share * foundation.fluid.liquid_orifice(dp, rho, A.nu_atm, area, port_area, Cd, Re_critical);
    heat == mdot * (work_A - work_B);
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
    assert(overlap >= 0 && overlap < 1, 'overlap must be at least 0 and below 1');
    assert(leak >= 0 && leak < 1, 'leak must be at least 0 and below 1');
end
```

## `valve_3_2`

Directional valve with three ports and two positions
At rest, s = 0, the port A is joined with the tank at T. Switched, s = 1, the pump at P feeds
A. A valve that is normally open does it the other way round.

**Assumptions:** the ways through the valve act like sharp openings, whose area grows in proportion to the way of
the spool. The forces of the flow on the spool are left out. The valve holds no liquid.

**Equations:** the edges open and close around s = 0.5. overlap is the share of half the stroke in which
both ways are closed; if it is negative, both are partly open there. The flow follows from the open
share, the area and the pressure difference as foundation.fluid.liquid\_orifice says. area comes from a point
of a data sheet with fluid\_power.data\_sheets.area\_from\_flow.
Energy: all pressure that is lost becomes heat, which leaves the network.
Limits: put a chamber or a pipe at each port that can be shut off, because liquid there has no
pressure of its own.
The default values are typical of a valve of size 6.

![Parts and connections of `valve_3_2`](diagrams/fluid_power.valves.valve_3_2.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `P` | `foundation.isothermal_liquid.isothermal_liquid` | P |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `T` | `foundation.isothermal_liquid.isothermal_liquid` | T |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Position of the spool, s |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that the liquid loses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `normally_open` | `false` | `true or false` | Does P feed A at rest? |
| `area` | `30` | `mm^2` | Area of each way when fully open |
| `leak` | `1e-4` |  | Share of the area that leaks when closed |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |
| `overlap` | `0.1` |  | Share of the stroke before an edge opens; negative if it is open in the middle |

| Part | Component | Meaning |
| --- | --- | --- |
| `edges` | `fluid_power.valves.spool_edges` |  |
| `pa` | `fluid_power.valves.path` |  |
| `at` | `fluid_power.valves.path` |  |

Equations:

```scape
connections
    connect(s, edges.s);
    connect(P, pa.A);
    connect(pa.B, A, at.A);
    connect(at.B, T);
end

if normally_open
    connections
        connect(edges.pb, pa.s);
        connect(edges.bt, at.s);
    end
else
    connections
        connect(edges.pa, pa.s);
        connect(edges.at, at.s);
    end
end

equations
    heat == pa.heat + at.heat;
end
```

## `valve_4_2`

Directional valve with four ports and two positions
At rest, s = 0, the pump at P feeds B, and A returns to the tank at T. Switched, s = 1, P feeds A and B
returns.

**Assumptions:** the ways through the valve act like sharp openings, whose area grows in proportion to the way of
the spool. The forces of the flow on the spool are left out. The valve holds no liquid.

**Equations:** the edges open and close around s = 0.5. overlap is the share of half the stroke in which
all ways are closed; if it is negative, all are partly open there. The flow follows from the open
share, the area and the pressure difference as foundation.fluid.liquid\_orifice says. area comes from a point
of a data sheet with fluid\_power.data\_sheets.area\_from\_flow.
Energy: all pressure that is lost becomes heat, which leaves the network.
Limits: put a chamber or a pipe at each port that can be shut off, because liquid there has no
pressure of its own.
The default values are typical of a valve of size 6.

![Parts and connections of `valve_4_2`](diagrams/fluid_power.valves.valve_4_2.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `P` | `foundation.isothermal_liquid.isothermal_liquid` | P |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |
| `T` | `foundation.isothermal_liquid.isothermal_liquid` | T |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Position of the spool, s |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that the liquid loses, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `area` | `30` | `mm^2` | Area of each way when fully open |
| `leak` | `1e-4` |  | Share of the area that leaks when closed |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `Cd` | `0.64` |  | Discharge coefficient |
| `Re_critical` | `150` |  | Reynolds number at which the flow turns laminar |
| `overlap` | `0.1` |  | Share of the stroke before an edge opens; negative if it is open in the middle |

| Part | Component | Meaning |
| --- | --- | --- |
| `edges` | `fluid_power.valves.spool_edges` |  |
| `pa` | `fluid_power.valves.path` |  |
| `pb` | `fluid_power.valves.path` |  |
| `at` | `fluid_power.valves.path` |  |
| `bt` | `fluid_power.valves.path` |  |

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
end

equations
    heat == pa.heat + pb.heat + at.heat + bt.heat;
end
```

## `valve_4_3`

Directional valve with four ports and three positions
With s = 1 the pump at P feeds A, and B returns to the tank at T; with s = -1 it is the other way
round. In the middle, `middle` says what is joined. Positions between them throttle, as in a
proportional valve.

**Assumptions:** the ways through the valve act like sharp openings, whose area grows in proportion to the way of
the spool. The forces of the flow on the spool are left out. The valve holds no liquid.

**Equations:** each way opens from the share overlap of the stroke on. The ways of the middle position
close in proportion until the edges begin to open. The flow through a way follows from its
share, the area and the pressure difference as foundation.fluid.liquid\_orifice says. area comes from a point
of a data sheet with fluid\_power.data\_sheets.area\_from\_flow.
Energy: all pressure that is lost becomes heat, which leaves the network.
Limits: put a chamber or a pipe at each port that can be shut off, because liquid there has no
pressure of its own.
The default values are typical of a valve of size 6.

![Parts and connections of `valve_4_3`](diagrams/fluid_power.valves.valve_4_3.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `P` | `foundation.isothermal_liquid.isothermal_liquid` | P |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |
| `T` | `foundation.isothermal_liquid.isothermal_liquid` | T |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | Position of the spool, s |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that the liquid loses, heat |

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
| `pa` | `fluid_power.valves.path` |  |
| `pb` | `fluid_power.valves.path` |  |
| `at` | `fluid_power.valves.path` |  |
| `bt` | `fluid_power.valves.path` |  |
| `pt` | `fluid_power.valves.path` |  |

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

equations
    heat == pa.heat + pb.heat + at.heat + bt.heat + pt.heat;
end
```
