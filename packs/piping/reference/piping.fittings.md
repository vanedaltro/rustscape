<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# piping.fittings

## `bend`

Bend
A smooth round bend in a pipe.

**Assumptions:** turbulent flow, a straight pipe behind the bend, and no liquid in it. The pressures at the ports are total ones.

**Equations:** dp = K rho/2 v \|v\| plus the friction along the middle line, foundation.fluid.wall\_friction. K comes from the angle and the radius, see
piping.data\_sheets.bend\_loss.
Mass: passes on all of it.
Energy: passes on all of it, so the liquid becomes warmer as its pressure falls.
Limits: it holds for Reynolds numbers above about 100 000 and smooth walls; in small pipes the loss can be twice as large.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `1` | `mm` | Distance over which heat is conducted between the ports |
| `diameter` | `25` | `mm` | Inner diameter of the pipe |
| `angle` | `90` | `deg` | Angle by which the flow turns |
| `radius` | `37.5` | `mm` | Radius of the middle line |
| `roughness` | `15e-6` | `m` | Height of the roughness |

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
equations
    assert(diameter > {0, 'm'}, 'diameter must be greater than 0 m');
    assert(roughness >= {0, 'm'} && roughness < diameter / 2, 'roughness must be at least 0 m and below half the diameter');
    dp == piping.fittings.loss(K, mdot, rho, nu, area, diameter) ...
        + foundation.fluid.wall_friction(mdot, rho, rho * nu, angle * radius, area, diameter, roughness, 64, 2000, 4000);
end
```

## `elevation`

Difference in height
Joins parts at different heights. B lies above A by rise. Networks know no heights, so put it wherever the weight of the liquid matters.

**Assumptions:** the liquid in between has the mean density of both ends, and the part holds none and has no friction.

**Equations:** p\_A - p\_B = rho gravity rise.
Mass: passes on all of it.
Energy: the liquid gives the work mdot gravity rise to its weight, which counts as lost here and comes back where the liquid goes down.
Limits: the water of the pipe beside it does not take part. For a flow by warmth alone, put one element into the warm and one into the cold pipe, each connected
at both ends to volumes with the temperature of its pipe.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `1` | `mm` | Distance over which heat is conducted between the ports |
| `rise` | `3` | `m` | Height of B above A |
| `gravity` | `9.80665` | `m/s^2` | Acceleration of gravity |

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
equations
    assert(gravity >= {0, 'm/s^2'}, 'gravity must be 0 m/s^2 or more');
    dp == rho * gravity * rise;
end
```

## `fitting`

Fitting with a loss coefficient
Any part of a pipe that costs pressure, such as an inlet, a strainer or several bends together.

**Assumptions:** the flow is turbulent, and the fitting holds no liquid. The pressures at the ports are total ones, as in resting liquid.

**Equations:** dp = K rho/2 v \|v\|, where v is the mean speed in the pipe.
Mass: passes on all of it.
Energy: passes on all of it, so the liquid becomes warmer as its pressure falls.
Limits: below a Reynolds number of some thousand, real coefficients are larger. Those of fittings close to each other do not simply add up.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `1` | `mm` | Distance over which heat is conducted between the ports |
| `K` | `0.5` |  | Loss coefficient |
| `diameter` | `25` | `mm` | Inner diameter of the pipe |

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
equations
    assert(K > 0, 'K must be greater than 0');
    assert(diameter > {0, 'm'}, 'diameter must be greater than 0 m');
    dp == piping.fittings.loss(K, mdot, rho, nu, area, diameter);
end
```

## `loss`

Pressure loss of a fitting from its loss coefficient

**Equations:** dp = K rho/2 v \|v\| with v = mdot/(rho area). Below a Reynolds number of about 50 the loss goes over to a proportional law.

```scape
dp = loss(K, mdot, rho, nu, area, diameter)
```

## `sudden_change`

Sudden change of area
A step from a pipe with diameter\_A to one with diameter\_B.

**Assumptions:** turbulent flow, sharp edges, and no liquid in the step. The pressures at the ports are total ones, so that the speed in the pipes
shows only through the loss. The static pressure that a gauge shows is lower by rho v^2/2.

**Equations:** dp = K rho/2 v \|v\|, where v is the speed in the narrow pipe and r = area of the narrow pipe/area of the wide one. A widening flow
has K = (1 - r)^2 (Borda and Carnot), and a narrowing one K = (1 - r)^0.75/2 (I. E. Idelchik).
Mass: passes on all of it.
Energy: passes on all of it, so the liquid becomes warmer as its pressure falls.
Limits: it holds for Reynolds numbers above about 10 000 in the narrow pipe.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |
| `port_distance` | `1` | `mm` | Distance over which heat is conducted between the ports |
| `diameter_A` | `25` | `mm` | Inner diameter at A |
| `diameter_B` | `50` | `mm` | Inner diameter at B |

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
equations
    assert(diameter_A > {0, 'm'} && diameter_B > {0, 'm'}, 'diameter_A and diameter_B must be greater than 0 m');
    assert(ratio < 0.999, 'diameter_A and diameter_B must differ');
    dp == piping.fittings.loss((K_forward + K_backward) / 2, mdot, rho, nu, area, narrow) + (K_forward - K_backward) * mdot^2 / (4 * rho * area^2);
end
```

## `tee`

Tee
A straight run from A to B with a branch C at right angles. What it costs depends on where the flow comes from and how it divides.

**Assumptions:** turbulent flow, straight pipes before and behind, and no liquid in the tee. Both ends of the run are alike, and the branch is as wide as the run or
narrower. The pressures at the ports are total ones.

**Equations:** with the share q of the whole flow that goes through C, the area a of the branch over that of the run and the radius r of the edge over the diameter,
A. Gardel (1957) measured for a flow that divides, relative to rho v^2/2 of the whole flow: 0.03 (1 - q)^2 + 0.35 q^2 - 0.2 q (1 - q) for the run and
0.95 (1 - q)^2 + K\_1 q^2 + 0.4 q (1 - q) (1 + a)/a for the branch, with K\_1 = (1 + (0.4 - 0.1 a)/a^2) (1 - 0.9 sqrt(r/a)). For a flow that joins it is
0.03 (1 - q)^2 + (0.62 - sqrt(r) + 0.38 (1 - a)) q^2 + (2 - a) q (1 - q) for the run and -0.92 (1 - q)^2 + K\_2 q^2 + (2 - a) q (1 - q) for
the branch, with K\_2 = 1.2 - sqrt(r) + 0.8 (1/a^2 - 1). A negative value means that the faster flow drags the slower one.
If the whole flow is in C, the loss between C and an end is that at q = 1, less 0.3 (1 - v^2/v\_whole^2), where v is the speed in that end and v\_whole that
of the whole flow in the run. That is the 0.3 (v/v\_C)^2 of a welded tee with equal areas by I. E. Idelchik.
The eddies in the tee follow a change of the flow with the time constant t\_settle: at the start, each leg only has a loss coefficient of 0.5.
Mass: passes on all of it.
Energy: passes on all of it, and flows that join mix completely. The losses warm the liquid.
Limits: values for tees differ by 0.1 to 0.2 from one book to the next. Where one flow is below some percent of the whole, the part goes from one pattern to the next.

![Parts and connections of `tee`](diagrams/piping.fittings.tee.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |
| `C` | `foundation.thermal_liquid.thermal_liquid` | C |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `diameter` | `25` | `mm` | Inner diameter of the run |
| `branch_diameter` | `25` | `mm` | Inner diameter of the branch |
| `rounding` | `0` |  | Radius of the edge over the diameter of the run |
| `t_settle` | `50` | `ms` | Time constant with which the losses follow the flows |

| Part | Component | Meaning |
| --- | --- | --- |
| `way_A` | `piping.fittings.way` | at(1, 1) |
| `way_B` | `piping.fittings.way` | at(3, 1) |
| `way_C` | `piping.fittings.way` | at(2, 2) |
| `middle` | `piping.fittings.tee_middle` | at(2, 1) |

Equations:

```scape
connections
    connect(A, way_A.A);
    connect(B, way_B.A);
    connect(C, way_C.A);
    connect(way_A.B, way_B.B, way_C.B);
    connect(way_A.M, middle.m_A);
    connect(way_A.D, middle.rho_A);
    connect(middle.fall_A, way_A.fall);
    connect(way_B.M, middle.m_B);
    connect(way_B.D, middle.rho_B);
    connect(middle.fall_B, way_B.fall);
    connect(way_C.M, middle.m_C);
    connect(way_C.D, middle.rho_C);
    connect(middle.fall_C, way_C.fall);
end

equations
    assert(diameter > {0, 'm'}, 'diameter must be greater than 0 m');
    assert(branch_diameter > {0, 'm'} && branch_diameter <= diameter, 'branch_diameter must be above 0 m and at most diameter');
    assert(t_settle > {0, 's'}, 't_settle must be greater than 0 s');
    assert(rounding >= 0 && rounding <= 0.15, 'rounding must be between 0 and 0.15');
    assert(rounding <= ratio, 'rounding must be at most the ratio of the areas');
end
```

## `tee_losses`

Losses in a tee, in units of 1/(2 rho area^2) with the area of the run
m\_A, m\_B and m\_C are the mass flows into the tee, A and B the ends of the run and C the branch at right angles to it. a is the area of the branch over that
of the run, and r the radius of the edge over the diameter of the run. The results are the total pressures at the ports above that of the leg with the
whole flow.
There are six patterns of flow, and each is a quadratic form in the flows. Their weights go from one to the next where a flow changes its sign.

```scape
[fall_A, fall_B, fall_C] = tee_losses(m_A, m_B, m_C, a, r, small)
```
