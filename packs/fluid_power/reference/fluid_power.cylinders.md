<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# fluid\_power.cylinders

## `cushion`

Open share of the way out of a chamber whose piston comes near its end
At a distance of `length` a plunger begins to close the way, until only share\_closed of it is
left at the end. A check valve opens the way for a flow into the chamber, from the pressure
difference 0 on until dp\_open.

```scape
share = cushion(distance, length, share_closed, dp, dp_open)
```

## `cylinder`

Cylinder with friction, leak and cushions
Pressure at A pushes the rod R out against the case C, and pressure at B pulls it in. Before each end a
cushion throttles the liquid that leaves, so that the piston arrives gently.

**Assumptions:** the piston and the rod have no mass; connect a mass to R. The walls are rigid. The friction
does not depend on the pressure.

**Equations:** two chambers of foundation.isothermal\_liquid.elements.translational\_mechanical\_converter and a smooth
stop at both ends. The friction is that of foundation.mechanical.translational.friction, a smooth function of the speed
or, with model = foundation.enum.friction\_model.modechart, one that holds the rod at rest. The leak is
leak times the pressure difference of the chambers. Each port is an opening of area\_port. Within
cushion\_length of the end, its area for the liquid that leaves falls to cushion\_share by the polynomial
3 x^2 - 2 x^3. A check valve lets liquid in freely.
Energy: stores what the liquid takes up in its elasticity; heat is the power of friction, leak and
ports, without that of the stops.
Limits: a stop gives way a little under load.
Above p\_max it only gives a warning. A loaded rod creeps with the smooth friction, and one that comes to rest needs very many steps with tight
tolerances; the friction with a mode chart cures both.
The default values are typical of a cylinder with a bore of 50 mm.

![Parts and connections of `cylinder`](diagrams/fluid_power.cylinders.cylinder.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |
| `R` | `foundation.mechanical.translational.translational` | R |
| `C` | `foundation.mechanical.translational.translational` | C |

| Output | Unit | Meaning |
| --- | --- | --- |
| `x` | `m` | Position of the rod, x |
| `heat` | `W` | Power that friction, leak and ports take, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `bore` | `50` | `mm` | Diameter of the piston |
| `rod` | `28` | `mm` | Diameter of the rod |
| `stroke` | `0.3` | `m` | Distance between the ends |
| `dead_volume` | `30` | `ml` | Volume left on each side at its end, with its line |
| `F_static` | `150` | `N` | Friction at rest |
| `F_sliding` | `100` | `N` | Friction of a slow piston |
| `v_static` | `5` | `mm/s` | Speed at which the friction is largest (smooth) |
| `viscous` | `200` | `N*s/m` | Friction that grows with the speed |
| `model` | `foundation.enum.friction_model.smooth` | `foundation.enum.friction_model`: `smooth`, `modechart` | Behaviour of the friction at rest |
| `leak` | `0` | `ml/(s*bar)` | Flow past the piston for each pressure difference |
| `area_port` | `50` | `mm^2` | Area of each port |
| `line_area` | `1e-3` | `m^2` | Area of the flow in the lines before the ports |
| `cushion_length` | `20` | `mm` | Way before each end on which the cushion works |
| `cushion_share` | `0.02` |  | Share of the area of the port that is left at the end; 1 is no cushion |
| `p_environment` | `101325` | `Pa` | Pressure around the rod |
| `p_max` | `250` | `bar` | Highest absolute pressure in the chambers that is permitted |
| `stiffness` | `1e8` | `N/m` | Stiffness of the ends |
| `damping` | `1e5` | `N*s/m` | Damping of the ends |
| `p_A_start` | `101325` | `Pa` | Pressure on the side of A at the start |
| `p_B_start` | `101325` | `Pa` | Pressure on the side of B at the start |
| `x_start` | `0` | `m` | Position at the start, 0 with the rod in |
| `area_A` | `pi * bore^2 / 4` | `m^2` | Area of the piston on the side of A |
| `area_B` | `pi * (bore^2 - rod^2) / 4` | `m^2` | Area on the side of B |

| Part | Component | Meaning |
| --- | --- | --- |
| `body` | `foundation.isothermal_liquid.elements.double_acting_cylinder` | at(2, 2) |
| `port_A` | `fluid_power.cylinders.cushioned_port` | at(1, 1) |
| `port_B` | `fluid_power.cylinders.cushioned_port` | at(1, 3) |
| `gap` | `fluid_power.cylinders.piston_leak` | at(2, 3) |
| `rub` | `foundation.mechanical.translational.friction` | at(3, 2) |
| `way` | `foundation.mechanical.sensors.translational_motion` | at(3, 1) |

Equations:

```scape
connections
    connect(A, port_A.A);
    connect(B, port_B.A);
    connect(port_A.B, body.A, gap.A);
    connect(port_B.B, body.B, gap.B);
    connect(R, body.R, rub.R, way.R);
    connect(C, body.C, rub.C, way.C);
    connect(way.P, port_A.x, port_B.x, x);
end

equations
    assert(rod > {0, 'm'} && rod < bore, 'rod must be above 0 m and below bore');
    assert(F_sliding >= {0, 'N'} && F_static >= F_sliding, 'F_sliding must be 0 N or more, and F_static not less');
    assert(leak >= {0, 'm^3/(s*Pa)'}, 'leak must be 0 or more');
    assert(area_port > {0, 'm^2'} && area_port < line_area, 'area_port must be above 0 m^2 and below line_area');
    assert(cushion_length > {0, 'm'} && cushion_length < stroke / 2, 'cushion_length must be above 0 m and below half of stroke');
    assert(cushion_share > 0 && cushion_share <= 1, 'cushion_share must be above 0 and at most 1');
    assert(p_max > {0, 'Pa'}, 'p_max must be greater than 0 Pa');
    assert(max(port_A.B.p, port_B.B.p) <= p_max, 'the pressure in the cylinder is above p_max', Action = simscape.enum.assert.action.warn);
    heat == port_A.heat + port_B.heat + gap.heat + rub.f * rub.v;
end
```
