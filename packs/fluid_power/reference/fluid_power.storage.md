<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# fluid\_power.storage

## `accumulator`

Accumulator charged with gas
A vessel with a bladder. Liquid that enters at A presses the gas behind it together, which gives it back
later. Slow changes leave the gas at the temperature of its surroundings, and in quick ones it keeps its heat.

**Assumptions:** the gas is perfect, and the bladder has neither mass nor strength. Heat passes with one time
constant. The neck does not throttle; put a fluid\_power.valves.throttle in front of the port for that.

**Equations:** with the mass m of the gas, p V = m R T and m c\_v dT/dt = -p dV/dt + m c\_v (T\_environment - T)/tau.
So p V^kappa stays the same for changes much faster than tau, and p V for much slower ones. The liquid fills
V\_gas - V besides dead\_volume. When all liquid is out, the bladder rests on the valve of the port, a stop with
the stiffness 1/softness.
Energy: stores that of the gas, m c\_v T, and a little in the resting bladder; heat is what the gas gives to its
surroundings.
Limits: above p\_max it only gives a warning, and does not burst. Nitrogen above 200 bar is stiffer than a perfect gas. tau is typically 10 s to 100 s and grows
with the size.
The default values are typical of a bladder accumulator of 4 l.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Heat from the gas to its surroundings, heat |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `V_gas` | `4` | `l` | Volume of the gas without liquid |
| `p_gas` | `90` | `bar` | Absolute pressure of the gas then, at T\_environment |
| `kappa` | `1.4` |  | Isentropic exponent of the gas |
| `tau` | `30` | `s` | Time constant of the exchange of heat |
| `T_environment` | `293.15` | `K` | Temperature of the surroundings |
| `V_start` | `0` | `l` | Volume of liquid at the start, with the gas at T\_environment |
| `dead_volume` | `50` | `ml` | Volume of liquid that stays when it is empty |
| `p_max` | `330` | `bar` | Highest absolute pressure that is permitted |
| `softness` | `0.05` | `ml/bar` | Volume by which the resting bladder gives way for each pressure |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `V_liquid` | `V_start` | `l` | Volume of liquid that entered |
| `T` | `T_environment` | `K` | Temperature of the gas |
| `p` | `101325` | `Pa` | Pressure of the liquid |
| `p_inside` | `p_gas` | `bar` | Pressure of the gas |
| `mdot` | `0` | `kg/s` | Mass flow into the accumulator |
| `mass` | `1` | `kg` | Mass of the liquid |
| `rate` | `0` | `m^3/s` | Volume flow into the accumulator |

Equations:

```scape
branches
    mdot : A.mdot -> *;
end

intermediates(Access = private)
    [rho, density_slope] = foundation.isothermal_liquid.density(p, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
    % m c_v of the gas
    capacity = p_gas * V_gas / (T_environment * (kappa - 1));
    [missing, resting] = fluid_power.storage.rest(V_liquid, {1, 'ml'});
    warming = (p_inside * rate - heat) / capacity;
    % The rate of p, written out: the solver would otherwise keep p on its equation by corrections.
    p_rate = p_inside * (warming / T + rate / (V_gas - V_liquid)) + resting * rate / softness;
    pressed = nozc(max(-V_liquid / {1, 'ml'}, 0));
end

intermediates(Access = private, Energy = stored)
    gas = capacity * T;
    liquid = mass * A.w - (p - A.p_atm) * (dead_volume + V_liquid);
    % The liquid counts from p_atm, but the gas from zero.
    behind = -A.p_atm * V_liquid;
    % The integral of the pressure in the resting bladder, which begins over 1 ml
    bladder = {1, 'ml'}^2 / softness * (if nozc(pressed < 1), pressed^3 / 6 else (pressed^2 - pressed) / 2 + 1 / 6 end);
end

intermediates(Access = private, Energy = lost)
    given = heat;
end

equations
    assert(V_gas > {0, 'm^3'}, 'V_gas must be greater than 0 m^3');
    assert(p_gas > {0, 'Pa'}, 'p_gas must be greater than 0 Pa');
    assert(kappa > 1, 'kappa must be greater than 1');
    assert(tau > {0, 's'}, 'tau must be greater than 0 s');
    assert(T_environment > {0, 'K'}, 'T_environment must be greater than 0 K');
    assert(V_start >= {0, 'm^3'} && V_start < V_gas, 'V_start must be at least 0 m^3 and below V_gas');
    assert(dead_volume > {0, 'm^3'} && softness > {0, 'm^3/Pa'}, 'dead_volume and softness must be greater than 0');
    assert(dead_volume > softness * p_gas + {0.5, 'ml'}, ...
        'dead_volume must be greater than softness times p_gas and 0.5 ml, by which the resting bladder gives way');
    assert(p_max > p_gas, 'p_max must be greater than p_gas');
    assert(V_liquid < 0.98 * V_gas, 'the accumulator is full');
    assert(p <= p_max, 'the pressure in the accumulator is above p_max; a relief valve could limit it', Action = simscape.enum.assert.action.warn);
    p == A.p;
    p_inside * (V_gas - V_liquid) == p_gas * V_gas * T / T_environment;
    p == p_inside - missing / softness;
    mass == rho * (dead_volume + V_liquid);
    der(V_liquid) == rate;
    mdot == (dead_volume + V_liquid) * density_slope * p_rate + rho * rate;
    der(T) == warming;
    heat == capacity * (T - T_environment) / tau;
end
```

## `filter`

Filter with a bypass
Lets liquid pass from A to B through an element that loses pressure, the more the dirtier it is. If the loss
becomes too large, a bypass opens.

**Assumptions:** the pores throttle in proportion to viscosity and flow, and the housing with the square of the
flow. Dirt only makes the pores fewer. The filter holds no liquid.

**Equations:** with the flow relative to the nominal one, x, the loss of a clean element is
dp\_nominal (laminar\_share x + (1 - laminar\_share) x \|x\|). A signal clogging says which share of the pores is
blocked; the first term is divided by 1 - clogging. The bypass is a fluid\_power.valves.check\_valve that opens
between dp\_bypass and 1.5 dp\_bypass.
Energy: all pressure that is lost becomes heat, which leaves the network.
Limits: clogging is held at 0.99 at most.
The default values are typical of a return filter for 100 l/min.

![Parts and connections of `filter`](diagrams/fluid_power.storage.filter.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |
| `B` | `foundation.isothermal_liquid.isothermal_liquid` | B |

| Input | Unit | Meaning |
| --- | --- | --- |
| `clogging` |  | Share of the pores that is blocked, dirt |

| Output | Unit | Meaning |
| --- | --- | --- |
| `heat` | `W` | Power that the liquid loses, heat |
| `alarm` |  | 1 while the loss is above dp\_alarm, alarm |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `q_nominal` | `100` | `lpm` | Flow of the known point |
| `dp_nominal` | `0.4` | `bar` | Loss of a clean element there |
| `nu_nominal` | `46` | `mm^2/s` | Kinematic viscosity there |
| `laminar_share` | `0.7` |  | Share of the pores in that loss |
| `dp_alarm` | `2.2` | `bar` | Loss at which the indicator shows |
| `dp_bypass` | `3` | `bar` | Loss at which the bypass begins to open |
| `area_bypass` | `150` | `mm^2` | Area of the bypass when open |
| `port_area` | `1e-3` | `m^2` | Area of the flow at the ports |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `dp` | `0` | `Pa` | Pressure of A above B |

| Part | Component | Meaning |
| --- | --- | --- |
| `bypass` | [`fluid_power.valves.check_valve`](fluid_power.valves.md#check_valve) |  |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `clogged` |  |  | Dirt blocks the pores |
| `clogged.share` | `0.9` |  | Share of the open pores that is blocked |

Equations from `foundation.isothermal_liquid.branch`:

```scape
branches
  mdot : A.mdot -> B.mdot;
end

equations
  dp == A.p - B.p;
end
```

Equations:

```scape
connections
    connect(A, bypass.A);
    connect(B, bypass.B);
end

intermediates(Access = private)
    [rho, softness] = foundation.isothermal_liquid.density((A.p + B.p) / 2, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
        A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
    x = mdot / (rho * q_nominal);
    blocked = nozc(min(max(clogging, 0), 0.99));
end

equations
    assert(q_nominal > {0, 'm^3/s'} && dp_nominal > {0, 'Pa'}, 'q_nominal and dp_nominal must be greater than 0');
    assert(nu_nominal > {0, 'm^2/s'}, 'nu_nominal must be greater than 0 m^2/s');
    assert(laminar_share > 0 && laminar_share <= 1, 'laminar_share must be above 0 and at most 1');
    assert(area_bypass > {0, 'm^2'} && area_bypass < port_area, 'area_bypass must be above 0 m^2 and below port_area');
    assert(dp_bypass > dp_alarm && dp_alarm > dp_nominal, 'dp_alarm must be above dp_nominal, and dp_bypass above dp_alarm');
    dp == dp_nominal * x * (laminar_share * A.nu_atm / nu_nominal / (1 - blocked) + (1 - laminar_share) * sqrt(x^2 + 1e-6));
    heat == mdot * (A.w - B.w) + bypass.heat;
    alarm == (if dp > dp_alarm, 1 else 0 end);
end

faults
    fault clogged
        % Dirt blocks the pores
        parameters
            share = 0.9;  % Share of the open pores that is blocked
        end
        changes
            blocked = nozc(min(blocked + (1 - blocked) * share * severity, 0.99));
        end
        equations
            assert(share >= 0 && share <= 1, 'share must be between 0 and 1');
        end
    end
end
```

## `rest`

How far a volume is below zero, blended in over `soft`
`share` is how fast `gone` grows as the volume falls, from 0 to 1.

```scape
[gone, share] = rest(volume, soft)
```

## `tank`

Tank with a level
An open tank from which a pump sucks and to which all liquid returns. All lines end below the surface.

**Assumptions:** the walls are upright, the liquid rests, and air passes freely, so the pressure above the surface
stays the same. All ports lie at the bottom, because a network knows no heights.

**Equations:** p = p\_environment + density gravity h at A, and mass = density area h.
Energy: stores density gravity area h^2/2, the weight of the liquid, and loses nothing.
Limits: the run stops if the tank runs dry or over.
The default values are typical of a small power unit with 40 l.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |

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

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `p` | `101325` | `Pa` | Pressure |
| `mdot` | `0` | `kg/s` | Mass flow into the volume |
| `mass` | `1` | `kg` | Mass of the liquid |
| `h` | `level_start` | `m` | Level |
| `rate` | `0` | `m/s` | Speed at which the level rises |

Equations from `foundation.isothermal_liquid.volume`:

```scape
branches
  mdot : A.mdot -> *;
end

intermediates
  space = {1e-3, 'm^3'};
  growth = {0, 'm^3/s'};
  [rho, softness] = foundation.isothermal_liquid.density(p, A.p_atm, A.rho_L_atm, A.beta_L_atm, ...
      A.beta_gain, A.air_fraction, A.rho_g_atm, A.polytropic_index);
  given = (p - A.p_atm)*space;
end

intermediates (Access = private, Energy = stored)
  % The work that came with the liquid, less what it has done by growing
  elastic = mass*A.w - given;
end

intermediates (Access = private, Energy = lost)
  none = {0, 'W'};
end

equations
  assert(space > {0, 'm^3'}, 'the volume of the liquid must stay above 0 m^3');
  p == A.p;
  mass == space*rho;
  mdot == space*softness*der(p) + rho*growth;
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
    der(h) == rate;
    p == p_environment + rho * gravity * h;
    level == h;
end
```
