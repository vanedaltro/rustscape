//! The refrigerant R134a, 1,1,1,2-tetrafluoroethane.
//!
//! - Thermodynamic properties: R. Tillner-Roth and H. D. Baehr, J. Phys. Chem.
//!   Ref. Data 23, 657 (1994). The enthalpy of the saturated liquid at 0 degC is
//!   200 kJ/kg.
//! - Viscosity: M. L. Huber, A. Laesecke and R. A. Perkins, Ind. Eng. Chem. Res.
//!   42, 3163 (2003).
//! - Thermal conductivity: M. O. `McLinden`, S. A. Klein and R. A. Perkins, Int. J.
//!   Refrig. 23, 43 (2000), without the critical enhancement.

use super::equation::{Fluid, Term, powers};
use super::jet::Jet;

pub const FLUID: Fluid = Fluid {
    critical_temperature: T_C,
    critical_pressure: 4.059_28e6,
    critical_density: RHO_C,
    gas_constant: 8.314_471 / MOLAR_MASS,
    ideal,
    residual,
    viscosity,
    conductivity,
};

const T_C: f64 = 374.18;
const RHO_C: f64 = 508.0;
const MOLAR_MASS: f64 = 0.102_032;

const TERMS: [Term; 21] = [
    (0.558_681_7e-1, 2.0, -0.5, 0),
    (0.498_223_0, 1.0, 0.0, 0),
    (0.245_869_8e-1, 3.0, 0.0, 0),
    (0.857_014_5e-3, 6.0, 0.0, 0),
    (0.478_858_4e-3, 6.0, 1.5, 0),
    (-0.180_080_8e1, 1.0, 1.5, 0),
    (0.267_164_1, 1.0, 2.0, 0),
    (-0.478_165_2e-1, 2.0, 2.0, 0),
    (0.142_398_7e-1, 5.0, 1.0, 1),
    (0.332_406_2, 2.0, 3.0, 1),
    (-0.748_590_7e-2, 2.0, 5.0, 1),
    (0.101_726_3e-3, 4.0, 1.0, 2),
    (-0.518_456_7, 1.0, 5.0, 2),
    (-0.869_228_8e-1, 4.0, 5.0, 2),
    (0.205_714_4, 1.0, 6.0, 2),
    (-0.500_045_7e-2, 2.0, 10.0, 2),
    (0.460_326_2e-3, 4.0, 10.0, 2),
    (-0.349_783_6e-2, 1.0, 10.0, 3),
    (0.699_503_8e-2, 5.0, 18.0, 3),
    (-0.145_218_4e-1, 3.0, 22.0, 3),
    (-0.128_545_8e-3, 10.0, 50.0, 4),
];

fn ideal(d: Jet, t: Jet) -> Jet {
    d.ln()
        + t * 9.047_135
        + t.ln() * -1.629_789
        + t.power(-0.5) * -9.723_916
        + t.power(-0.75) * -3.927_170
        + -1.019_535
}

fn residual(d: Jet, t: Jet) -> Jet {
    powers(&TERMS, d, t)
}

fn viscosity(density: f64, temperature: f64) -> f64 {
    /// Factors and exponents of the second viscosity coefficient.
    const SECOND: [(f64, f64); 9] = [
        (-0.195_728_81e2, 0.0),
        (0.219_739_99e3, -0.25),
        (-0.101_532_26e4, -0.5),
        (0.247_101_25e4, -0.75),
        (-0.337_517_17e4, -1.0),
        (0.249_165_97e4, -1.25),
        (-0.787_260_86e3, -1.5),
        (0.140_854_55e2, -2.5),
        (-0.346_641_58, -5.5),
    ];
    const MASS: f64 = 102.031;
    // Diameter of a molecule in nm, and its cube times Avogadro's number in
    // m^3/mol.
    const DIAMETER: f64 = 0.468_93;
    const VOLUME: f64 = 6.022_141_29e-4 * DIAMETER * DIAMETER * DIAMETER;
    let warm = temperature / 299.363;
    let log = warm.ln();
    let collisions = (0.355_404 - 0.464_337 * log + 0.257_353e-1 * log * log).exp();
    let dilute = 0.021_357e-6 * (MASS * temperature).sqrt() / (DIAMETER * DIAMETER * collisions);
    let second: f64 = SECOND.iter().map(|(factor, power)| factor * warm.powf(*power)).sum();
    let moles = density / (MASS * 1e-3);
    let (t, d) = (temperature / 374.21, density / 511.9);
    let closest = 3.163_695_636 / (1.0 - 0.890_173_375e-1 * t + 0.100_035_295 * t * t);
    let square =
        0.356_029_549e-3 / t.powi(6) + 0.211_101_816e-2 / (t * t) + 0.139_601_415e-1 / t.sqrt()
            - 0.456_435_020e-2 * t * t;
    let dense = -0.206_900_719e-1 * d + square * d * d - 0.351_593_275e-2 * d.powi(3)
        + 0.214_763_320 * (1.0 / (closest - d) - 1.0 / closest);
    dilute * (1.0 + second * VOLUME * moles) + 1e-3 * dense
}

fn conductivity(density: f64, temperature: f64) -> f64 {
    let d = density / 515.249_9;
    let dense = d * (1.836_526 + d * (5.126_143 + d * (-1.436_883 + d * 0.626_144_1)));
    -0.010_524_8 + 8.009_82e-5 * temperature + 2.055e-3 * dense
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fluids::close;

    const SATURATION: [(f64, f64, f64, f64, f64, f64); 2] = [
        (273.15, 292_803.182_339, 1_294.777_020_66, 14.428_201_407, 200_000.0, 398_603.465_102),
        (
            333.15,
            1_681_784.218_3,
            1_052.862_158_94,
            87.379_446_329,
            287_504.706_012,
            426_629.648_686,
        ),
    ];

    const TRANSPORT: [(f64, f64, f64, f64); 3] = [
        (300.0, 22.908_715_76, 1.179_699_3e-5, 0.013_772_138),
        (250.0, 1_370.353_126, 3.669_963_2e-4, 0.102_986_75),
        (350.0, 39.927_060_18, 1.393_557e-5, 0.017_990_178),
    ];

    /// Saturation at 0 degC and 60 degC, against `CoolProp` 8.1.0: pressure,
    /// densities, enthalpies, and the reference state.
    #[test]
    fn saturation() {
        for (temperature, pressure, below, above, liquid, vapour) in SATURATION {
            let guess = |density: f64| FLUID.state(density, temperature * 1.001);
            let (l, v) =
                FLUID.saturated(pressure, &guess(below * 1.01), &guess(above * 0.99)).unwrap();
            close(l.temperature, temperature, 1e-7);
            close(l.density, below, 1e-6);
            close(v.density, above, 1e-6);
            close(l.energy + pressure / l.density, liquid, 1e-6);
            close(v.energy + pressure / v.density, vapour, 1e-6);
        }
    }

    /// Viscosity and conductivity against `CoolProp` 8.1.0. Its conductivity has
    /// the critical enhancement, which is small at these states.
    #[test]
    fn transport() {
        for (temperature, density, mu, k) in TRANSPORT {
            close(viscosity(density, temperature), mu, 3e-5);
            close(conductivity(density, temperature), k, 8e-3);
        }
    }
}
