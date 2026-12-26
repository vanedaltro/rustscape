<!-- Made by `rustscape doc`. Change the source of the package instead. -->

# fluid\_power.liquids

## `oil`

Hydraulic oil
Makes the liquid of the network that it is connected to a mineral oil of the class ISO VG 46
at 40 degC. Without it, a network contains water.

**Assumptions:** the temperature is constant, and undissolved air stays undissolved.

**Equations:** those of foundation.isothermal\_liquid.utilities.properties.
Energy: none passes through it.
The default values are typical of such an oil with 0.5 % of its volume as air bubbles, which
follow fast changes without exchange of heat.

| Node | Domain | Meaning |
| --- | --- | --- |
| `A` | `foundation.isothermal_liquid.isothermal_liquid` | A |

| Parameter | Default | Unit | Meaning |
| --- | --- | --- | --- |
| `rho_L_atm` | `870` | `kg/m^3` | Density of the liquid at p\_atm |
| `beta_L_atm` | `1.5e9` | `Pa` | Bulk modulus of the liquid at p\_atm |
| `beta_gain` | `0` |  | Increase of the bulk modulus with pressure |
| `nu_atm` | `46` | `mm^2/s` | Kinematic viscosity |
| `air_fraction` | `0.005` |  | Volume of gas in the whole volume at p\_atm |
| `rho_g_atm` | `1.2` | `kg/m^3` | Density of the gas at p\_atm |
| `polytropic_index` | `1.4` |  | Polytropic index of the gas |
| `p_atm` | `101325` | `Pa` | Pressure at which the values hold |
| `p_min` | `100` | `Pa` | Lowest pressure of the range |
| `range_check` | `foundation.enum.range_check.error` | `foundation.enum.range_check`: `error`, `warn`, `limit` | What happens below p\_min |

Equations from `foundation.isothermal_liquid.utilities.properties`:

```scape
equations
  assert(rho_L_atm > {0, 'kg/m^3'}, 'rho_L_atm must be greater than 0 kg/m^3');
  assert(beta_L_atm > {0, 'Pa'}, 'beta_L_atm must be greater than 0 Pa');
  assert(beta_gain >= 0, 'beta_gain must be 0 or greater');
  assert(nu_atm > {0, 'm^2/s'}, 'nu_atm must be greater than 0 m^2/s');
  assert(air_fraction >= 0 && air_fraction < 1, 'air_fraction must be at least 0 and below 1');
  assert(rho_g_atm > {0, 'kg/m^3'}, 'rho_g_atm must be greater than 0 kg/m^3');
  assert(polytropic_index >= 1, 'polytropic_index must be 1 or greater');
  assert(p_min > {0, 'Pa'} && p_min <= p_atm, 'p_min must be above 0 Pa and not above p_atm');
end
```

## `specific_work`

Work that a mass of liquid can do
The integral of dp/density from p\_atm to p, for the liquid of foundation.isothermal\_liquid.density.
Without friction, a machine needs exactly this work to bring a mass of the liquid to the pressure p.
A mass flow times the difference of this work is therefore the power that an element
takes out of the liquid, however compressible the liquid is. For a stiff liquid it is
close to the volume flow times the pressure difference.
It is the variable `w` of every port of the domain foundation.isothermal\_liquid.isothermal\_liquid.

```scape
work = specific_work(p, p_atm, rho_L_atm, beta_L_atm, beta_gain, air_fraction, rho_g_atm, polytropic_index)
```
