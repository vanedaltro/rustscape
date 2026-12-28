<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# piping.pipes

## `buried_pipe`

Buried pipe
A pipe in the ground, with insulation. H is the surface of the ground.

**Assumptions:** those of insulated\_pipe. The ground is the same everywhere, and its heat flow is that of a steady state.

**Equations:** for a length of one, the resistance is that of the layers in insulated\_pipe and acosh(2 depth/d\_3)/(2 pi k\_ground) of the ground, which is exact for a
round pipe with one temperature at a depth below a surface with one temperature.
Mass: stores the liquid.
Energy: stores that of liquid and wall, but not the heat in the ground. Friction warms the liquid.
Limits: the ground follows the weather only after weeks. Give H a mean temperature of the season instead of that of the air. Pipes side by side warm each other, which is
left out.
The default values are typical of a pipe of a small network for district heat in moist soil.

![Parts and connections of `buried_pipe`](diagrams/piping.pipes.buried_pipe.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |
| `H` | `foundation.thermal.thermal` | H |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `length` | `20` | `m` | Length |
| `diameter` | `25` | `mm` | Inner diameter |
| `wall` | `2` | `mm` | Thickness of the wall of the pipe |
| `roughness` | `15e-6` | `m` | Height of the roughness of the wall |
| `k_wall` | `50` | `W/(m*K)` | Conductivity of the wall |
| `rho_wall` | `7850` | `kg/m^3` | Density of the wall |
| `c_wall` | `450` | `J/(kg*K)` | Specific heat of the wall |
| `insulation` | `20` | `mm` | Thickness of the insulation, or 0 |
| `k_insulation` | `0.035` | `W/(m*K)` | Conductivity of the insulation |
| `segments` | `5` |  | Number of segments |
| `p_start` | `101325` | `Pa` | Pressure at the start |
| `T_start` | `293.15` | `K` | Temperature of liquid and wall at the start |
| `depth` | `0.8` | `m` | Depth of the middle of the pipe |
| `k_ground` | `1.5` | `W/(m*K)` | Conductivity of the ground |

| Part | Component | Meaning |
| --- | --- | --- |
| `core` | `foundation.thermal_liquid.pipe_core` |  |

Equations from `piping.pipes.wrapped_pipe`:

```scape
for k = 1:segments
    components(ExternalAccess = observe)
        steel(k) = foundation.thermal.elements.mass(mass = rho_wall * pi / 4 * (outside^2 - diameter^2) * length / segments, sp_heat = c_wall, T.value = T_start);
        layer(k) = foundation.thermal.elements.resistance(resistance = resistance_length * segments / length);
    end
    connections
        connect(core.W(k), steel(k).M, layer(k).A);
        connect(layer(k).B, H);
    end
end

connections
    connect(A, core.A);
    connect(core.B, B);
end

equations
    assert(wall > {0, 'm'}, 'wall must be greater than 0 m');
    assert(insulation >= {0, 'm'}, 'insulation must be 0 m or more');
    assert(k_wall > {0, 'W/(m*K)'} && k_insulation > {0, 'W/(m*K)'}, 'k_wall and k_insulation must be greater than 0 W/(m*K)');
    assert(rho_wall > {0, 'kg/m^3'} && c_wall > {0, 'J/(kg*K)'}, 'rho_wall and c_wall must be greater than 0');
end
```

Equations:

```scape
equations
    assert(depth > hull / 2, 'depth must be greater than half the outer diameter');
    assert(k_ground > {0, 'W/(m*K)'}, 'k_ground must be greater than 0 W/(m*K)');
end
```

## `insulated_pipe`

Insulated pipe
A pipe with a wall and a layer of insulation, which gives off heat to the air at H.

**Assumptions:** those of foundation.thermal\_liquid.elements.pipe for the flow, and heat that passes only straight through the layers. The wall takes up heat, the
insulation does not.

**Equations:** for a length of one, the resistance between wall and air is ln(d\_2/d\_1)/(2 pi k\_wall) + ln(d\_3/d\_2)/(2 pi k\_insulation) + 1/(pi d\_3 h\_outside)
with the diameters d\_1 of the pipe inside, d\_2 of the wall and d\_3 of the insulation. The liquid gives its heat to the wall as in
foundation.fluid.wall\_heat\_transfer.
Mass: stores the liquid.
Energy: stores that of liquid and wall. Friction warms the liquid.
Limits: more segments follow the temperature along the pipe better. h\_outside holds convection and radiation together, about 10 W/(m^2 K) in still air.
The default values are typical of a steel pipe of one inch in a cellar.

![Parts and connections of `insulated_pipe`](diagrams/piping.pipes.insulated_pipe.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |
| `H` | `foundation.thermal.thermal` | H |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `length` | `20` | `m` | Length |
| `diameter` | `25` | `mm` | Inner diameter |
| `wall` | `2` | `mm` | Thickness of the wall of the pipe |
| `roughness` | `15e-6` | `m` | Height of the roughness of the wall |
| `k_wall` | `50` | `W/(m*K)` | Conductivity of the wall |
| `rho_wall` | `7850` | `kg/m^3` | Density of the wall |
| `c_wall` | `450` | `J/(kg*K)` | Specific heat of the wall |
| `insulation` | `20` | `mm` | Thickness of the insulation, or 0 |
| `k_insulation` | `0.035` | `W/(m*K)` | Conductivity of the insulation |
| `segments` | `5` |  | Number of segments |
| `p_start` | `101325` | `Pa` | Pressure at the start |
| `T_start` | `293.15` | `K` | Temperature of liquid and wall at the start |
| `h_outside` | `10` | `W/(m^2*K)` | Heat transfer to the air |

| Part | Component | Meaning |
| --- | --- | --- |
| `core` | `foundation.thermal_liquid.pipe_core` |  |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `wet` |  |  | Water in the insulation makes it conduct better |
| `wet.factor` | `4` |  | Conductivity relative to that before |

Equations from `piping.pipes.wrapped_pipe`:

```scape
for k = 1:segments
    components(ExternalAccess = observe)
        steel(k) = foundation.thermal.elements.mass(mass = rho_wall * pi / 4 * (outside^2 - diameter^2) * length / segments, sp_heat = c_wall, T.value = T_start);
        layer(k) = foundation.thermal.elements.resistance(resistance = resistance_length * segments / length);
    end
    connections
        connect(core.W(k), steel(k).M, layer(k).A);
        connect(layer(k).B, H);
    end
end

connections
    connect(A, core.A);
    connect(core.B, B);
end

equations
    assert(wall > {0, 'm'}, 'wall must be greater than 0 m');
    assert(insulation >= {0, 'm'}, 'insulation must be 0 m or more');
    assert(k_wall > {0, 'W/(m*K)'} && k_insulation > {0, 'W/(m*K)'}, 'k_wall and k_insulation must be greater than 0 W/(m*K)');
    assert(rho_wall > {0, 'kg/m^3'} && c_wall > {0, 'J/(kg*K)'}, 'rho_wall and c_wall must be greater than 0');
end
```

Equations:

```scape
equations
    assert(h_outside > {0, 'W/(m^2*K)'}, 'h_outside must be greater than 0 W/(m^2*K)');
end

faults
    fault wet
        % Water in the insulation makes it conduct better
        parameters
            factor = 4;  % Conductivity relative to that before
        end
        changes
            k_insulation = k_insulation * (1 + (factor - 1) * severity);
        end
        equations
            assert(factor > 0, 'factor must be greater than 0');
        end
    end
end
```

## `wave_pipe`

Long pipe with pressure waves
A pipe in which a change of the flow at one end arrives at the other as a wave, for water hammer.

**Assumptions:** the waves keep their shape, and the friction acts at both ends, half at each. The liquid in the pipe is well mixed and has one temperature.

**Equations:** with Z = c/area, p\_A - Z m\_A = p\_B + Z m\_B a time length/c ago, and the same with A and B exchanged, where m are the mass flows into the pipe
(the method of characteristics, E. B. Wylie and V. L. Streeter). A flow that stops at once raises the pressure by rho c dv (N. Joukowsky). The friction is that
of foundation.fluid.wall\_friction.
Mass: stores what has entered less what has left.
Energy: stores the mass times u. Friction warms the liquid.
Limits: take several pipes in series where the friction is large compared with the waves or where temperatures travel. Where the pressure falls to
that of vapour the column breaks, which this part does not follow; the run stops before, at the lowest pressure of the liquid. Warmth does not raise the pressure of a closed pipe.
The default values are typical of a steel main of 1 km. piping.data\_sheets.wave\_speed finds c from the wall of the pipe.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.thermal_liquid.thermal_liquid` | A |
| `B` | `foundation.thermal_liquid.thermal_liquid` | B |
| `H` | `foundation.thermal.thermal` | H |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `length` | `1` | `km` | Length |
| `diameter` | `0.2` | `m` | Inner diameter |
| `c` | `1200` | `m/s` | Speed of the waves |
| `roughness` | `5e-5` | `m` | Height of the roughness of the wall |
| `p_start` | `5e5` | `Pa` | Pressure at the middle at the start |
| `mdot_start` | `0` | `kg/s` | Mass flow from A to B at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `m_A` | `mdot_start` | `kg/s` | Mass flow into A |
| `m_B` | `-mdot_start` | `kg/s` | Mass flow into B |
| `Phi_A` | `0` | `W` | Energy flow into A |
| `Phi_B` | `0` | `W` | Energy flow into B |
| `Q` | `0` | `W` | Heat flow into the liquid |
| `T` | `T_start` | `K` | Temperature |
| `mass` | `{1000, 'kg/m^3'} * area * length` | `kg` | Mass of the liquid |
| `end_A` | `p_start` | `Pa` | Pressure of the wave at A |
| `end_B` | `p_start` | `Pa` | Pressure of the wave at B |
| `came_A` | `p_start` | `Pa` | What arrives at A |
| `came_B` | `p_start` | `Pa` | What arrives at B |

Equations:

```scape
branches
    m_A : A.mdot -> *;
    m_B : B.mdot -> *;
    Phi_A : A.Phi -> *;
    Phi_B : B.Phi -> *;
    Q : H.Q -> *;
end

intermediates
    rho = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.rho_TLU, T, p_start);
    nu = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.nu_TLU, T, p_start);
    k = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.k_TLU, T, p_start);
    cp = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.cp_TLU, T, p_start);
    u = foundation.thermal_liquid.property(A.T_TLU, A.p_TLU, A.u_TLU, T, p_start);
    conductance = k * area / (length / 2);
    coefficient = foundation.fluid.wall_heat_transfer((m_A - m_B) / 2, rho * nu, k, cp, area, diameter, roughness, 3.66, 2000, 4000);
end

intermediates(Access = private, Energy = stored)
    contents = mass * u;
end

intermediates(Access = private, Energy = lost)
    warmth = -Q;
end

equations(Initial = true)
    mass == rho * area * length;
end

equations
    assert(length > {0, 'm'}, 'length must be greater than 0 m');
    assert(diameter > {0, 'm'}, 'diameter must be greater than 0 m');
    assert(c > {0, 'm/s'}, 'c must be greater than 0 m/s');
    assert(roughness >= {0, 'm'} && roughness < diameter / 2, 'roughness must be at least 0 m and below half the diameter');
    came_A == delay(end_B + Z * m_B, way, History = p_start - Z * mdot_start);
    came_B == delay(end_A + Z * m_A, way, History = p_start + Z * mdot_start);
    end_A == came_A + Z * m_A;
    end_B == came_B + Z * m_B;
    A.p == end_A + foundation.fluid.wall_friction(m_A, rho, rho * nu, length / 2, area, diameter, roughness, 64, 2000, 4000);
    B.p == end_B + foundation.fluid.wall_friction(m_B, rho, rho * nu, length / 2, area, diameter, roughness, 64, 2000, 4000);
    der(mass) == m_A + m_B;
    Q == coefficient * pi * diameter * length * (H.T - T);
    let
        out_A = foundation.thermal_liquid.enthalpy(A.T_TLU, A.p_TLU, A.rho_TLU, A.u_TLU, T, A.p);
        out_B = foundation.thermal_liquid.enthalpy(A.T_TLU, A.p_TLU, A.rho_TLU, A.u_TLU, T, B.p);
        in_A = foundation.thermal_liquid.enthalpy(A.T_TLU, A.p_TLU, A.rho_TLU, A.u_TLU, A.T, A.p);
        in_B = foundation.thermal_liquid.enthalpy(A.T_TLU, A.p_TLU, A.rho_TLU, A.u_TLU, B.T, B.p);
    in
        Phi_A == foundation.fluid.stream(m_A, in_A, out_A, conductance / cp, conductance * (A.T - T));
        Phi_B == foundation.fluid.stream(m_B, in_B, out_B, conductance / cp, conductance * (B.T - T));
    end
    Phi_A + Phi_B + Q == (m_A + m_B) * u + mass * foundation.thermal_liquid.rate(A.T_TLU, A.p_TLU, A.u_TLU, T, p_start, der(T), {0, 'Pa/s'});
end
```
