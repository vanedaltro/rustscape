<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Gas parts

Gases that carry mass and energy.

- Pressures and temperatures are absolute. Flows are positive from `A` to `B`.
- The energy flow `Phi` is the enthalpy that the gas carries plus the heat it conducts. It is itself a power. `FluidMeter` accounts for mass and energy.
- Every network needs something that stores gas, such as a chamber.
- A network contains dry air as a perfect gas unless `utilities.properties` is connected to it.

## `foundation.gas`

### `gas`

**Gas.** A gas with an absolute pressure and a temperature. The mass flows and the energy flows into a junction add up to zero. An energy flow is the enthalpy that the gas carries plus the heat it conducts; it is itself a power, and pressure times mass flow is not one. The values describe dry air as a perfect gas until \`foundation.gas.utilities.properties\` in the same network gives others.

| Variable | Kind | Unit |
|---|---|---|
| `p` | potential |  |
| `T` | potential |  |
| `mdot` | flow |  |
| `Phi` | flow |  |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `R_gas` | `287.117` | `J/(kg*K)` | Specific gas constant |
| `T_ref` | `293.15` | `K` | Temperature at which the values hold |
| `h_ref` | `293.4e3` | `J/kg` | Specific enthalpy at T\_ref |
| `cp_ref` | `1004.7` | `J/(kg*K)` | Specific heat at constant pressure |
| `mu_ref` | `18.57e-6` | `Pa*s` | Dynamic viscosity |
| `k_ref` | `26.23e-3` | `W/(m*K)` | Thermal conductivity |
| `T_min` | `200` | `K` | Lowest temperature of the range |
| `T_max` | `1000` | `K` | Highest temperature of the range |
| `p_min` | `1e3` | `Pa` | Lowest pressure of the range |
| `p_max` | `2e6` | `Pa` | Highest pressure of the range |
| `properties_range_check` | `1` |  | 1 stops outside the range, 2 warns, 3 does neither |

## `foundation.gas.elements`

### `elements.constant_volume_chamber`

**Constant volume chamber.** A rigid vessel full of gas, whose wall can take up or give off heat.

**Assumptions:** perfect gas; pressure and temperature are the same everywhere in the chamber; the speed of the gas in it is negligible.

**Equations:** mass = p \* volume / (R\_gas \* T); energy = mass \* (h - R\_gas \* T); rate of the mass = mass flow at A; rate of the energy = energy flow at A + heat flow at H. Mass: stores p \* volume / (R\_gas \* T). Energy: stores mass \* (h - R\_gas \* T).

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `H` | node | `foundation.thermal.thermal` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `volume` | `1e-3` | `m^3` | Volume |

Example: [Two bottles that share their gas](#two-bottles-that-share-their-gas)

### `elements.flow_resistance`

**Flow resistance.** A pressure loss given by one measured point. It grows with the square of the flow, and in proportion to it near zero.

**Assumptions:** the loss does not depend on the density, the flow is far from the speed of sound, no heat enters, and the gas in the element is part of the volumes next to it.

**Equations:** dp = K \* mdot \* sqrt(mdot^2 + (laminar\_fraction \* mdot\_nominal)^2), with K such that delta\_p\_nominal belongs to mdot\_nominal; the energy flow is the mass flow times the enthalpy upstream, and heat conduction near zero flow. Mass: passes on all of it. Energy: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas` |
| `B` | node | `foundation.gas.gas` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `area` | `1e-4` | `m^2` | Area of the flow at the ports |
| `length` | `0.1` | `m` | Distance over which heat is conducted between the ports |
| `mdot_nominal` | `1e-3` | `kg/s` | Mass flow of the known point |
| `delta_p_nominal` | `1e4` | `Pa` | Pressure loss of the known point |
| `laminar_fraction` | `0.01` |  | Share of mdot\_nominal below which the loss is linear |

Example: [Two bottles that share their gas](#two-bottles-that-share-their-gas)

## `foundation.gas.utilities`

### `utilities.properties`

**Gas properties.** Sets the perfect gas of the network that it is connected to. Other networks keep theirs.

**Assumptions:** specific heat, viscosity and conductivity are constant.

**Equations:** p = density \* R\_gas \* T; h = h\_ref + cp\_ref \* (T - T\_ref). Mass: none passes through it. Energy: none passes through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.gas.gas(R_gas = R_gas, T_ref = T_ref, h_ref = h_ref, cp_ref = cp_ref, ...
        mu_ref = mu_ref, k_ref = k_ref, T_min = T_min, T_max = T_max, p_min = p_min, ...
        p_max = p_max, properties_range_check = double(range_check))` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `R_gas` | `287.117` | `J/(kg*K)` | Specific gas constant |
| `T_ref` | `293.15` | `K` | Temperature at which the values hold |
| `h_ref` | `293.4e3` | `J/kg` | Specific enthalpy at T\_ref |
| `cp_ref` | `1004.7` | `J/(kg*K)` | Specific heat at constant pressure |
| `mu_ref` | `18.57e-6` | `Pa*s` | Dynamic viscosity |
| `k_ref` | `26.23e-3` | `W/(m*K)` | Thermal conductivity |
| `T_min` | `200` | `K` | Lowest temperature of the range |
| `T_max` | `1000` | `K` | Highest temperature of the range |
| `p_min` | `1e3` | `Pa` | Lowest pressure of the range |
| `p_max` | `2e6` | `Pa` | Highest pressure of the range |
| `range_check` | `foundation.enum.range_check.error` |  | What happens outside the range |

Example: [Two bottles that share their gas](#two-bottles-that-share-their-gas)

## Examples

### Two bottles that share their gas

```scape
import foundation.gas.elements.*;

component filled_bottles
% Two bottles that share their gas
% A full bottle is connected to one of the same size that holds air at 1 bar. The
% final pressure is the mean of both, because no heat enters.
  components
    full = constant_volume_chamber(p.value = {3, 'bar'});
    empty = constant_volume_chamber(p.value = {1, 'bar'});
    valve = flow_resistance;
    air = foundation.gas.utilities.properties;
  end
  connections
    connect(full.A, valve.A, air.A);
    connect(valve.B, empty.A);
  end
end
```

After 30 s, `full.p` is 200000 Pa and `empty.p` is 200000 Pa.
