//! Carbon dioxide as an ideal gas.
//!
//! Heat capacity: R. Span and W. Wagner, J. Phys. Chem. Ref. Data 25, 1509
//! (1996). Viscosity at low density: A. Fenghour, W. A. Wakeham and V. Vesovic,
//! J. Phys. Chem. Ref. Data 27, 31 (1998). Conductivity at low density: M. L. Huber
//! et al., J. Phys. Chem. Ref. Data 45, 013102 (2016).

/// Specific gas constant in J/(kg*K).
pub const R: f64 = 188.924_1;

const CRITICAL: f64 = 304.128_2;

const OSCILLATORS: [(f64, f64); 5] = [
    (1.994_270_42, 3.151_63),
    (0.621_052_475, 6.111_90),
    (0.411_952_928, 6.777_08),
    (1.040_289_22, 11.323_84),
    (0.083_276_775_3, 27.087_92),
];

/// Specific enthalpy with its zero at 0 degC.
pub fn enthalpy(temperature: f64) -> f64 {
    let content = |t: f64| {
        let terms = OSCILLATORS.iter().map(|(a, theta)| {
            let scale = theta * CRITICAL;
            a * scale / (scale / t).exp_m1()
        });
        3.5 * t + terms.sum::<f64>()
    };
    R * (content(temperature) - content(273.15))
}

/// Specific heat at constant pressure.
pub fn heat_capacity(temperature: f64) -> f64 {
    let terms = OSCILLATORS.iter().map(|(a, theta)| {
        let x = theta * CRITICAL / temperature;
        a * x * x * x.exp() / x.exp_m1().powi(2)
    });
    R * (3.5 + terms.sum::<f64>())
}

pub fn viscosity(temperature: f64) -> f64 {
    let log = (temperature / 251.196).ln();
    let powers = [0.235_156, -0.491_266, 5.211_155e-2, 5.347_906e-2, -1.537_102e-2];
    let integral = powers.iter().rev().fold(0.0, |sum, a| sum * log + a).exp();
    1.006_97e-6 * temperature.sqrt() / integral
}

pub fn conductivity(temperature: f64) -> f64 {
    let t = temperature / CRITICAL;
    let powers = [1.518_743_07e-2, 2.806_740_40e-2, 2.285_641_90e-2, -7.416_242_10e-3];
    let sum: f64 = (0_i32..).zip(powers).map(|(k, l)| l * t.powi(-k)).sum();
    1e-3 * t.sqrt() / sum
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `CoolProp` 8.1.0 at 1 Pa. Its viscosity has another source.
    #[test]
    fn the_gas_agrees_with_another_program() {
        let cases = [
            (300.0, 845.846_08, 1.499_38e-5, 0.016_719_18),
            (450.0, 978.646_05, 2.180_94e-5, 0.028_751_81),
        ];
        for (t, cp, mu, k) in cases {
            assert!((heat_capacity(t) / cp - 1.0).abs() < 1e-5);
            assert!((viscosity(t) / mu - 1.0).abs() < 0.01);
            assert!((conductivity(t) / k - 1.0).abs() < 1e-3);
            let slope = (enthalpy(t + 0.5) - enthalpy(t - 0.5)) / cp;
            assert!((slope - 1.0).abs() < 1e-4, "{slope}");
        }
    }
}
