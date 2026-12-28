<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# piping.air

## `damper`

Damper
A disc in a round duct. The signal s goes from 0 for closed to 1 for fully open, in proportion to its angle.

**Assumptions:** turbulent flow much slower than sound, and no gas in the damper. The pressures at the ports are total ones.

**Equations:** dp = K rho/2 v \|v\| with K = K\_open + what the angle adds, from the measurements of J. Weisbach in piping.valves.shut\_off\_share.
The closed damper lets the share leak pass of what flows when it is open.
Mass: passes on all of it.
Energy: passes on all of it.
Limits: dampers with several blades have other values.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.gas.gas` | A |
| `B` | `foundation.gas.gas` | B |

| Input | Unit | Meaning |
| --- | --- | --- |
| `s` |  | s |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `pi * diameter^2 / 4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `diameter` | `160` | `mm` | Inner diameter of the duct |
| `K_open` | `0.2` |  | Loss coefficient when fully open |
| `leak` | `0.005` |  | Share of the largest flow that passes the closed damper |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the gas |
| `dp` | `0` | `Pa` | Pressure of A above B |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `stuck` |  |  | The disc does not turn any more |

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

Equations:

```scape
intermediates
    free = piping.valves.shut_off_share(piping.valves.shut_off_kind.butterfly, s);
    share = leak + (1 - leak) * free / sqrt(1 + (K_open - 1) * free^2) * sqrt(K_open);
end

equations
    assert(diameter > {0, 'm'}, 'diameter must be greater than 0 m');
    assert(K_open > 0, 'K_open must be greater than 0');
    assert(leak > 0 && leak < 1, 'leak must be between 0 and 1');
    dp == piping.fittings.loss(K_open, mdot / share, rho, mu / rho, port_area, diameter);
end

faults
    fault stuck
        % The disc does not turn any more
        changes
            free = frozen(free);
        end
    end
end
```

## `duct`

Rectangular duct
A duct of sheet metal for air, which exchanges heat with its surroundings at H through its walls.

**Assumptions:** those of foundation.gas.elements.pipe, with the hydraulic diameter 2 width height/(width + height). The walls take up no heat.

**Equations:** those of foundation.gas.elements.pipe. In laminar flow the friction factor times the Reynolds number is that of R. K. Shah and A. L. London for a rectangle.
Each segment exchanges heat with H through U times its share of the walls, besides the heat transfer in the air of the duct.
Mass: stores the gas in it.
Energy: stores that of the gas.
Limits: the leaks of real ducts are left out. For a round duct take foundation.gas.elements.pipe.
The default values are typical of a duct in a house, with thin insulation.

![Parts and connections of `duct`](diagrams/piping.air.duct.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.gas.gas` | A |
| `B` | `foundation.gas.gas` | B |
| `H` | `foundation.thermal.thermal` | H |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `length` | `10` | `m` | Length |
| `width` | `0.3` | `m` | Width inside |
| `height` | `0.15` | `m` | Height inside |
| `roughness` | `1.5e-4` | `m` | Height of the roughness of the wall |
| `U` | `1.5` | `W/(m^2*K)` | Heat transfer from the inner side of the wall to H, with the air outside |
| `segments` | `3` |  | Number of segments |
| `p_start` | `101325` | `Pa` | Pressure at the start |
| `T_start` | `293.15` | `K` | Temperature at the start |

Equations:

```scape
for k = 1:segments
    components(ExternalAccess = observe)
        piece(k) = foundation.gas.elements.pipe(length = length / segments, diameter = 2 * width * height / (width + height), area = width * height, ...
            roughness = roughness, p_start = p_start, T_start = T_start, ...
            shape_factor = 96 * (1 - 1.3553 * slender + 1.9467 * slender^2 - 1.7012 * slender^3 + 0.9564 * slender^4 - 0.2537 * slender^5));
        wall(k) = foundation.thermal.elements.resistance(resistance = segments / (U * wall_area));
    end
    connections
        connect(piece(k).H, wall(k).A);
        connect(wall(k).B, H);
    end
end

for k = 1:segments - 1
    connections
        connect(piece(k).B, piece(k + 1).A);
    end
end

connections
    connect(A, piece(1).A);
    connect(piece(segments).B, B);
end

equations
    assert(length > {0, 'm'}, 'length must be greater than 0 m');
    assert(width > {0, 'm'} && height > {0, 'm'}, 'width and height must be greater than 0 m');
    assert(U > {0, 'W/(m^2*K)'}, 'U must be greater than 0 W/(m^2*K)');
    assert(segments >= 1 && segments == round(segments), 'segments must be a whole number from 1 on');
end
```

## `fan`

Fan
Moves air from A to B with its motor in the stream. The signal u is the speed as a share of the nominal one. The numbers are points of the curve of a data sheet.

**Assumptions:** the curve is a parabola and the power at the shaft a straight line. The fan holds no gas, and its speed n follows the signal with the time constant t\_run\_up. The pressures at the
ports are total ones.

**Equations:** with the volume flow V, p\_B - p\_A = (p\_0 n^2 + a n V - b V \|V\|) rho/rho\_nominal and shaft power = (P\_0 n^3 + c n^2 \|V\|) rho/rho\_nominal, from
the similarity laws and the points at n = 1. t\_run\_up dn/dt = u - n. The electric power is P = shaft power/efficiency. The losses warm the fan:
C\_fan dT/dt = P - (p\_B - p\_A) V - Q, and Q = K\_fan (T - T\_gas) goes to the gas that leaves.
Mass: passes on all of it.
Energy: gives the gas the electric power P, which it brings into the model, part of it through the metal, which stores C\_fan T.
Limits: a curve with a valley, where the fan stalls, is refused. At rest the fan is a resistance b V \|V\|. The density is the mean of both ports, which holds for
rises up to some thousand pascals.
The default values are typical of the ventilation of a house.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.gas.gas` | A |
| `B` | `foundation.gas.gas` | B |

| Input | Unit | Meaning |
| --- | --- | --- |
| `u` |  | u |

| Output | Unit | Meaning |
| --- | --- | --- |
| `V` | `m^3/s` | Volume flow, V |
| `P` | `W` | Electric power, P |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `0.03` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `flows` | `[0, 200, 400]` | `1 by 3 array m^3/hr` | Flows of the points of the curve |
| `rises` | `[250, 200, 60]` | `1 by 3 array Pa` | Rises of the total pressure at these flows |
| `powers` | `[12, 20, 28]` | `1 by 3 array W` | Powers at the shaft at these flows |
| `rho_nominal` | `1.2` | `kg/m^3` | Density at which the points hold |
| `efficiency` | `0.7` |  | Efficiency of the motor |
| `C_fan` | `1` | `kJ/K` | Heat capacity of the metal |
| `K_fan` | `5` | `W/K` | Conductance from the metal to the gas |
| `T_start` | `293.15` | `K` | Temperature of the metal at the start |
| `t_run_up` | `2` | `s` | Time constant of the speed |
| `speed_start` | `0` |  | Speed at the start, as a share of the nominal one |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the gas |
| `dp` | `0` | `Pa` | Pressure of A above B |
| `speed` | `speed_start` |  | Speed as a share of the nominal one |
| `T` | `T_start` | `K` | Temperature of the metal |
| `Q_A` | `0` | `W` | Heat from the metal to the gas at A |
| `Q_B` | `0` | `W` | Heat from the metal to the gas at B |

| Fault | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `dusty` |  |  | Dust on the blades takes a part of the pressure that the fan gives |
| `dusty.left` | `0.7` |  | Rise that is left, as a share |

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

Equations:

```scape
branches
    Q_A : * -> A.Phi;
    Q_B : * -> B.Phi;
end

intermediates
    [rise, load] = piping.pumps.impeller(speed, mdot / rho, p_0, p_slope, p_bend, P_0, P_slope, small);
    shaft_power = load * speed * rho / rho_nominal;
end

intermediates(Access = private)
    taken = shaft_power / efficiency;
    backwards = (1 - mdot / sqrt(mdot^2 + (rho_nominal * small)^2)) / 2;
end

intermediates(Access = private, Energy = stored)
    kept = C_fan * T;
end

intermediates(Access = private, Energy = lost)
    brought = -taken;
end

equations
    assert(rho_nominal > {0, 'kg/m^3'}, 'rho_nominal must be greater than 0 kg/m^3');
    assert(efficiency > 0 && efficiency <= 1, 'efficiency must be above 0 and at most 1');
    assert(all(flows .* rises < powers), 'a point of the curve gives the gas more power than the shaft has there');
    assert(t_run_up > {0, 's'}, 't_run_up must be greater than 0 s');
    assert(speed_start >= 0, 'speed_start must be 0 or more');
    t_run_up * der(speed) == nozc(max(u, 0)) - speed;
    dp == -rise * rho / rho_nominal;
    V == mdot / rho;
    assert(C_fan > {0, 'J/K'} && K_fan > {0, 'W/K'}, 'C_fan and K_fan must be greater than 0');
    C_fan * der(T) == taken + dp * mdot / rho - Q_A - Q_B;
    Q_A == K_fan * backwards * (T - A.T);
    Q_B == K_fan * (1 - backwards) * (T - B.T);
    P == taken;
end

faults
    fault dusty
        % Dust on the blades takes a part of the pressure that the fan gives
        parameters
            left = 0.7;  % Rise that is left, as a share
        end
        changes
            rise = rise - nozc(max(rise, {0, 'Pa'})) * (1 - left) * severity;
        end
        equations
            assert(left > 0 && left <= 1, 'left must be above 0 and at most 1');
        end
    end
end
```

## `fitting`

Fitting of a duct with a loss coefficient
Any part of a duct that costs pressure, such as a bend, a grille or a filter.

**Assumptions:** turbulent flow much slower than sound, and no gas in the fitting. The pressures at the ports are total ones.

**Equations:** dp = K rho/2 v \|v\|, where v is the mean speed in the duct.
Mass: passes on all of it.
Energy: passes on all of it.
Limits: piping.data\_sheets.bend\_loss gives K for bends. Those of fittings close to each other do not simply add up.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.gas.gas` | A |
| `B` | `foundation.gas.gas` | B |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `port_area` | `pi * diameter^2 / 4` | `m^2` | Area of the flow at the ports |
| `port_distance` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `K` | `0.5` |  | Loss coefficient |
| `diameter` | `160` | `mm` | Inner diameter of the duct |

| Variable | Start | Unit | Meaning |
| --- | --- | --- | --- |
| `mdot` | `0` | `kg/s` | Mass flow from A to B |
| `Phi` | `0` | `W` | Energy flow into A |
| `work` | `0` | `W` | Power given to the gas |
| `dp` | `0` | `Pa` | Pressure of A above B |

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

Equations:

```scape
equations
    assert(K > 0, 'K must be greater than 0');
    assert(diameter > {0, 'm'}, 'diameter must be greater than 0 m');
    dp == piping.fittings.loss(K, mdot, rho, mu / rho, port_area, diameter);
end
```

## `safety_valve`

Safety valve for gases
Opens at once and fully when the pressure at A is p\_set above that at B, and closes when it has fallen by a stated share.

**Assumptions:** the gas expands without friction or exchange of heat to the seat, and its speed is lost behind it. The valve holds no gas.

**Equations:** the mass flow is K\_dr times that of an ideal nozzle with the area of the seat, foundation.fluid.nozzle, which chokes at the speed of sound; ISO 4126-1 defines K\_dr like this.
The lift is that of piping.valves.safety\_valve.
Mass: passes on all of it.
Energy: passes on all of it.
Limits: it has no partial opening. In a small volume it opens and closes many times, which real valves do too.
The default values are typical of a vessel for compressed air.

![Parts and connections of `safety_valve`](diagrams/piping.air.safety_valve.svg)

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.gas.gas` | A |
| `B` | `foundation.gas.gas` | B |

| Output | Unit | Meaning |
| --- | --- | --- |
| `lift` |  | Opening from 0 to 1, lift |
| `count` |  | How often it has opened, count |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `p_set` | `10` | `bar` | Pressure difference at which it opens |
| `blowdown` | `0.1` |  | Share of p\_set by which the pressure falls until it closes |
| `seat_diameter` | `10` | `mm` | Diameter of the seat |
| `K_dr` | `0.7` |  | Certified coefficient of discharge |
| `t_open` | `20` | `ms` | Time constant of the plug |
| `leak` | `1e-7` |  | Share of the largest flow that passes the closed valve |

| Part | Component | Meaning |
| --- | --- | --- |
| `trip` | `piping.valves.trip` | at(1, 1) |
| `seat` | `piping.air.seat` | at(1, 0) |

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
    assert(leak > 0 && leak < 1, 'leak must be between 0 and 1');
end
```
