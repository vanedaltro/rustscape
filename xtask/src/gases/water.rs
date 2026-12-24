//! Water: its vapour as an ideal gas, its liquid, and the pressure at which
//! both are in balance.
//!
//! - Heat capacity of the ideal gas: IAPWS R6-95(2018), table 1.
//! - Saturation from the triple point on: W. Wagner and A. Pruss, J. Phys. Chem.
//!   Ref. Data 22, 783 (1993), which is IAPWS SR1-86(1992).
//! - Saturation over supercooled water: D. M. Murphy and T. Koop, Q. J. R.
//!   Meteorol. Soc. 131, 1539 (2005), equation 10.
//! - Viscosity and conductivity at low density: IAPWS R12-08 and R15-11.

/// Specific gas constant in J/(kg*K).
pub const R: f64 = 461.518_05;

const CRITICAL: f64 = 647.096;
const TRIPLE: f64 = 273.16;

/// Specific enthalpy of the vapour, as an ideal gas that has the enthalpy of
/// the saturated vapour, 2500.9 kJ/kg, at the triple point.
pub fn vapour_enthalpy(temperature: f64) -> f64 {
    2_500_900.0 + R * (ideal_enthalpy(temperature) - ideal_enthalpy(TRIPLE))
}

/// Specific heat of the vapour at constant pressure.
pub fn vapour_heat_capacity(temperature: f64) -> f64 {
    let terms = OSCILLATORS.iter().map(|(n, gamma)| {
        let x = gamma * CRITICAL / temperature;
        n * x * x * x.exp() / x.exp_m1().powi(2)
    });
    R * (4.006_32 + terms.sum::<f64>())
}

const OSCILLATORS: [(f64, f64); 5] = [
    (0.012_436, 1.287_289_67),
    (0.973_15, 3.537_342_22),
    (1.279_50, 7.740_737_08),
    (0.969_56, 9.244_377_96),
    (0.248_73, 27.507_510_5),
];

fn ideal_enthalpy(temperature: f64) -> f64 {
    let terms = OSCILLATORS.iter().map(|(n, gamma)| {
        let scale = gamma * CRITICAL;
        n * scale / (scale / temperature).exp_m1()
    });
    4.006_32 * temperature + terms.sum::<f64>()
}

/// Pressure of saturated vapour over liquid water.
pub fn saturation_pressure(temperature: f64) -> f64 {
    if temperature < TRIPLE {
        let t = temperature;
        let bend = (0.0415 * (t - 218.8)).tanh();
        let first = 54.842_763 - 6_763.22 / t - 4.210 * t.ln() + 0.000_367 * t;
        return (first + bend * (53.878 - 1_331.22 / t - 9.445_23 * t.ln() + 0.014_025 * t)).exp();
    }
    saturation(temperature).0
}

/// Pressure over liquid water and its slope over the temperature.
fn saturation(temperature: f64) -> (f64, f64) {
    let theta = 1.0 - temperature / CRITICAL;
    let terms = [
        (-7.859_517_83, 1.0),
        (1.844_082_59, 1.5),
        (-11.786_649_7, 3.0),
        (22.680_741_1, 3.5),
        (-15.961_871_9, 4.0),
        (1.801_225_02, 7.5),
    ];
    let sum: f64 = terms.iter().map(|(a, n)| a * theta.powf(*n)).sum();
    let slope: f64 = terms.iter().map(|(a, n)| a * n * theta.powf(n - 1.0)).sum();
    let pressure = 22.064e6 * (CRITICAL / temperature * sum).exp();
    (pressure, -pressure / temperature * (CRITICAL / temperature * sum + slope))
}

/// Specific enthalpy of the liquid at saturation. Below the triple point it
/// goes on with the specific heat at 0 degC, 4220 J/(kg*K).
pub fn liquid_enthalpy(temperature: f64) -> f64 {
    if temperature < TRIPLE {
        return 0.6 + 4_220.0 * (temperature - TRIPLE);
    }
    let theta = temperature / CRITICAL;
    let powers = [
        (-5.651_349_98e-8, -19.0),
        (2_690.666_31, 1.0),
        (127.287_297, 4.5),
        (-135.003_439, 5.0),
        (0.981_825_814, 54.5),
    ];
    let alpha: f64 = powers.iter().map(|(d, n)| d * theta.powf(*n)).sum();
    1_000.0 * (alpha - 1_135.905_627_715)
        + temperature / liquid_density(temperature) * saturation(temperature).1
}

fn liquid_density(temperature: f64) -> f64 {
    let root = (1.0 - temperature / CRITICAL).cbrt();
    let powers = [
        (1.992_740_64, 1),
        (1.099_653_42, 2),
        (-0.510_839_303, 5),
        (-1.754_934_79, 16),
        (-45.517_035_2, 43),
        (-6.746_944_50e5, 110),
    ];
    322.0 * (1.0 + powers.iter().map(|(b, n)| b * root.powi(*n)).sum::<f64>())
}

/// Viscosity of the vapour at low density.
pub fn vapour_viscosity(temperature: f64) -> f64 {
    let t = temperature / CRITICAL;
    let sum = 1.677_52 + 2.204_62 / t + 0.636_656_4 / t.powi(2) - 0.241_605 / t.powi(3);
    1e-4 * t.sqrt() / sum
}

/// Thermal conductivity of the vapour at low density.
pub fn vapour_conductivity(temperature: f64) -> f64 {
    let t = temperature / CRITICAL;
    let sum = 2.443_221e-3 + 1.323_095e-2 / t + 6.770_357e-3 / t.powi(2) - 3.454_586e-3 / t.powi(3)
        + 4.096_266e-4 / t.powi(4);
    1e-3 * t.sqrt() / sum
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(found: f64, expected: f64, tolerance: f64) {
        assert!((found / expected - 1.0).abs() < tolerance, "{found} instead of {expected}");
    }

    /// The values for checking programs in IAPWS SR1-86(1992), and below the
    /// triple point that of Murphy and Koop for supercooled water.
    #[test]
    fn saturation_agrees_with_the_published_values() {
        close(saturation_pressure(273.16), 611.657, 1e-5);
        close(saturation_pressure(373.124_3), 101_325.0, 2e-5);
        close(liquid_density(373.124_3), 958.365, 1e-5);
        close(liquid_enthalpy(373.124_3), 419.05e3, 1e-4);
        close(saturation_pressure(240.0), 37.667, 1e-4);
    }

    /// `CoolProp` 8.1.0 at 1 Pa
    #[test]
    fn vapour_agrees_with_another_program() {
        close(vapour_heat_capacity(300.0), 1_864.850_4, 1e-4);
        close(vapour_heat_capacity(450.0), 1_927.237_3, 1e-4);
        close(vapour_viscosity(300.0), 9.768_41e-6, 1e-3);
        close(vapour_viscosity(450.0), 1.531_294e-5, 1e-3);
        close(vapour_conductivity(300.0), 0.018_562_86, 1e-3);
        close(vapour_conductivity(450.0), 0.030_944_93, 1e-3);
    }
}
