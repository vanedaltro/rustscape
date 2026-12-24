<!-- Made from the library by `cargo xtask library update`. Change the library instead. -->

# Isothermal liquid parts

Liquids whose temperature does not matter, as in hydraulics.

- Pressures are absolute, and flows are mass flows. A flow is positive from `A` to `B`.
- Every network needs something that stores liquid, such as a chamber, because a liquid has no reference pressure of its own.
- A network contains water at 20 degC unless `utilities.properties` is connected to it.
- Pressure times mass flow is not a power, so energy accounts leave these ports out. `FluidMeter` accounts for the mass.

## `foundation.isothermal_liquid`

### `isothermal_liquid`

**Isothermal liquid.** A liquid of constant temperature that may contain some undissolved gas. Connected ports have one absolute pressure, and the mass flows into a junction add up to zero. Pressure times mass flow is not a power. The values describe water at 20 degC until \`foundation.isothermal\_liquid.utilities.properties\` in the same network gives others.

| Variable | Kind | Unit |
|---|---|---|
| `p` | potential |  |
| `mdot` | flow |  |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `rho_L_atm` | `998.21` | `kg/m^3` | Density of the liquid at p\_atm |
| `beta_L_atm` | `2.179e9` | `Pa` | Bulk modulus of the liquid at p\_atm |
| `beta_gain` | `0` |  | Increase of the bulk modulus with pressure |
| `nu_atm` | `1.0034e-6` | `m^2/s` | Kinematic viscosity |
| `air_fraction` | `0` |  | Volume of gas in the whole volume at p\_atm |
| `rho_g_atm` | `1.2` | `kg/m^3` | Density of the gas at p\_atm |
| `polytropic_index` | `1` |  | Polytropic index of the gas |
| `p_atm` | `101325` | `Pa` | Pressure at which the values hold |
| `p_min` | `100` | `Pa` | Lowest pressure of the range |
| `properties_range_check` | `1` |  | 1 stops outside the range, 2 warns, 3 does neither |

## `foundation.isothermal_liquid.elements`

### `elements.constant_volume_chamber`

**Constant volume chamber.** A rigid vessel full of liquid. More liquid in the same volume raises the pressure.

**Assumptions:** the walls are rigid, the pressure is the same everywhere in the chamber, and the liquid keeps its temperature.

**Equations:** mass = volume \* density(p); mass flow at A = volume \* derivative of the density by the pressure \* rate of the pressure. Mass: stores volume \* density(p).

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `volume` | `1e-3` | `m^3` | Volume |

Example: [Two vessels that share their pressure](#two-vessels-that-share-their-pressure)

### `elements.flow_resistance`

**Flow resistance.** A pressure loss given by one measured point. It grows with the square of the flow, and in proportion to it near zero.

**Assumptions:** the loss does not depend on the density, and the liquid in the element is part of the volumes next to it.

**Equations:** dp = K \* mdot \* sqrt(mdot^2 + (laminar\_fraction \* mdot\_nominal)^2), with K such that delta\_p\_nominal belongs to mdot\_nominal. Mass: passes on all of it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid` |
| `B` | node | `foundation.isothermal_liquid.isothermal_liquid` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `mdot_nominal` | `0.1` | `kg/s` | Mass flow of the known point |
| `delta_p_nominal` | `1e4` | `Pa` | Pressure loss of the known point |
| `laminar_fraction` | `0.01` |  | Share of mdot\_nominal below which the loss is linear |

Example: [Two vessels that share their pressure](#two-vessels-that-share-their-pressure)

## `foundation.isothermal_liquid.utilities`

### `utilities.properties`

**Isothermal liquid properties.** Sets the liquid of the network that it is connected to. Other networks keep theirs.

**Assumptions:** the temperature is constant, and undissolved gas stays undissolved.

**Equations:** none; see \`foundation.isothermal\_liquid.density\`. Mass: none passes through it.

| Port | Kind | Domain or unit |
|---|---|---|
| `A` | node | `foundation.isothermal_liquid.isothermal_liquid(rho_L_atm = rho_L_atm, ...
        beta_L_atm = beta_L_atm, beta_gain = beta_gain, nu_atm = nu_atm, ...
        air_fraction = air_fraction, rho_g_atm = rho_g_atm, ...
        polytropic_index = polytropic_index, p_atm = p_atm, p_min = p_min, ...
        properties_range_check = double(range_check))` |

| Parameter | Default | Unit | Meaning |
|---|---|---|---|
| `rho_L_atm` | `998.21` | `kg/m^3` | Density of the liquid at p\_atm |
| `beta_L_atm` | `2.179e9` | `Pa` | Bulk modulus of the liquid at p\_atm |
| `beta_gain` | `0` |  | Increase of the bulk modulus with pressure |
| `nu_atm` | `1.0034e-6` | `m^2/s` | Kinematic viscosity |
| `air_fraction` | `0` |  | Volume of gas in the whole volume at p\_atm |
| `rho_g_atm` | `1.2` | `kg/m^3` | Density of the gas at p\_atm |
| `polytropic_index` | `1` |  | Polytropic index of the gas |
| `p_atm` | `101325` | `Pa` | Pressure at which the values hold |
| `p_min` | `100` | `Pa` | Lowest pressure of the range |
| `range_check` | `foundation.enum.range_check.error` |  | What happens below p\_min |

Example: [Two vessels that share their pressure](#two-vessels-that-share-their-pressure)

## Examples

### Two vessels that share their pressure

```scape
import foundation.isothermal_liquid.elements.*;

component connected_vessels
% Two vessels that share their pressure
% Both hold water without gas, whose bulk modulus is constant. The density is then
% an exponential function of the pressure, and its mean is kept. The final pressure
% is above the mean of both by their difference squared over eight times the bulk
% modulus.
  components
    high = constant_volume_chamber(p.value = {3, 'bar'});
    low = constant_volume_chamber(p.value = {1, 'bar'});
    pipe = flow_resistance;
    water = foundation.isothermal_liquid.utilities.properties;
  end
  connections
    connect(high.A, pipe.A, water.A);
    connect(pipe.B, low.A);
  end
end
```

After 1 s, `high.p` is 200002.29 Pa and `low.p` is 200002.29 Pa.
