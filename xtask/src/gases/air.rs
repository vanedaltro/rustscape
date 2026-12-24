//! Dry air.
//!
//! Equation of state: E. W. Lemmon, R. T Jacobsen, S. G. Penoncello and D. G.
//! Friend, J. Phys. Chem. Ref. Data 29, 331 (2000), equations 24 to 26 with
//! tables 12 and 13. Viscosity and thermal conductivity: K. Kadoya, N. Matsunaga
//! and A. Nagashima, J. Phys. Chem. Ref. Data 14, 947 (1985), equations 3 and 5
//! with tables 7 and 11.

/// Specific gas constant in J/(kg*K), from the values of Lemmon et al.
pub const R: f64 = 8.314_51 / 28.958_6e-3;

/// Temperature in K and density in mol/m^3 by which the equation is reduced.
const REDUCING: (f64, f64) = (132.631_2, 10_447.7);

/// Molar mass in kg/mol.
const MOLAR_MASS: f64 = 28.958_6e-3;

/// Coefficient and exponents of density, temperature and exponential function.
const RESIDUAL: [(f64, i32, f64, i32); 19] = [
    (0.118_160_747_229, 1, 0.0, 0),
    (0.713_116_392_079, 1, 0.33, 0),
    (-1.618_241_920_67, 1, 1.01, 0),
    (0.071_414_017_897_1, 2, 0.0, 0),
    (-0.086_542_139_664_6, 3, 0.0, 0),
    (0.134_211_176_704, 3, 0.15, 0),
    (0.011_262_670_421_8, 4, 0.0, 0),
    (-0.042_053_322_884_2, 4, 0.2, 0),
    (0.034_900_843_198_2, 4, 0.35, 0),
    (0.000_164_957_183_186, 6, 1.35, 0),
    (-0.101_365_037_912, 1, 1.6, 1),
    (-0.173_813_690_970, 3, 0.8, 1),
    (-0.047_210_318_373_1, 5, 0.95, 1),
    (-0.012_252_355_425_3, 6, 1.25, 1),
    (-0.146_629_609_713, 1, 3.6, 2),
    (-0.031_605_587_982_1, 3, 6.0, 2),
    (0.000_233_594_806_142, 11, 3.25, 2),
    (0.014_828_789_197_8, 1, 3.5, 3),
    (-0.009_387_828_846_67, 3, 15.0, 3),
];

/// A part of the reduced Helmholtz energy `f` with reduced density `d` and
/// reciprocal reduced temperature `t`: f, `d*f_d`, `d^2*f_dd`, `t*f_t`, `t^2*f_tt` and
/// `d*t*f_dt`.
#[derive(Default)]
struct Part {
    f: f64,
    d: f64,
    dd: f64,
    t: f64,
    tt: f64,
    dt: f64,
}

fn residual(density: f64, tau: f64) -> Part {
    let mut sum = Part::default();
    for (n, i, j, l) in RESIDUAL {
        let w = if l == 0 { 0.0 } else { density.powi(l) };
        let term = n * density.powi(i) * tau.powf(j) * (-w).exp();
        let (i, l) = (f64::from(i), f64::from(l));
        let u = i - l * w;
        sum.f += term;
        sum.d += term * u;
        sum.dd += term * (u * (u - 1.0) - l * l * w);
        sum.t += term * j;
        sum.tt += term * j * (j - 1.0);
        sum.dt += term * u * j;
    }
    sum
}

/// The part of the ideal gas without the logarithm of the density.
fn ideal(tau: f64) -> Part {
    let mut sum = Part {
        f: 2.490_888_032 * tau.ln(),
        t: 2.490_888_032,
        tt: -2.490_888_032,
        ..Part::default()
    };
    let powers = [
        (6.057_194e-8, -3.0),
        (-2.102_747_69e-5, -2.0),
        (-1.588_607_16e-4, -1.0),
        (-13.841_928_076, 0.0),
        (17.275_266_575, 1.0),
        (-1.953_634_2e-4, 1.5),
    ];
    for (n, j) in powers {
        let term = n * tau.powf(j);
        sum.f += term;
        sum.t += term * j;
        sum.tt += term * j * (j - 1.0);
    }
    for (n, scale) in [(0.791_309_509, 25.363_65), (0.212_236_768, 16.907_41)] {
        let x: f64 = scale * tau;
        let e = x.exp_m1();
        sum.f += n * (-(-x).exp_m1()).ln();
        sum.t += n * x / e;
        sum.tt -= n * x * x * (e + 1.0) / (e * e);
    }
    let (n, x) = (-0.197_938_904, 87.312_79 * tau);
    let g = 2.0 / 3.0 * (-x).exp();
    sum.f += n * (x + g.ln_1p());
    sum.t += n * x / (1.0 + g);
    sum.tt += n * x * x * g / ((1.0 + g) * (1.0 + g));
    sum
}

/// Properties in SI units.
pub struct Air {
    pub pressure: f64,
    pub temperature: f64,
    pub density: f64,
    pub enthalpy: f64,
    pub entropy: f64,
    pub heat_capacity: f64,
    pub speed_of_sound: f64,
    pub viscosity: f64,
    pub conductivity: f64,
}

impl Air {
    /// pressure / (density * R * temperature)
    pub fn compressibility(&self) -> f64 {
        self.pressure / (self.density * R * self.temperature)
    }

    /// The entropy without the part that the pressure has in an ideal gas. It is
    /// the entropy of an ideal gas at 1 atm.
    pub fn reduced_entropy(&self) -> f64 {
        self.entropy + R * (self.pressure / 101_325.0).ln()
    }

    /// The exponent k of the change p * v^k = constant without heat exchange.
    pub fn isentropic_exponent(&self) -> f64 {
        self.speed_of_sound.powi(2) * self.density / self.pressure
    }
}

/// Air above its critical temperature.
pub fn at(pressure: f64, temperature: f64) -> Air {
    let tau = REDUCING.0 / temperature;
    let reducing = REDUCING.1 * MOLAR_MASS;
    let guess = pressure / (reducing * R * temperature);
    let mut d = guess;
    for _ in 0..50 {
        let part = residual(d, tau);
        let step = (d * (1.0 + part.d) - guess) / (1.0 + 2.0 * part.d + part.dd);
        d -= step;
        if step.abs() <= 1e-15 * d {
            break;
        }
    }
    let (real, ideal) = (residual(d, tau), ideal(tau));
    let slope = 1.0 + 2.0 * real.d + real.dd;
    let coupling = 1.0 + real.d - real.dt;
    let isochoric = -(ideal.tt + real.tt);
    let density = d * reducing;
    let (viscosity, conductivity) = transport(density, temperature);
    Air {
        pressure,
        temperature,
        density,
        enthalpy: R * temperature * (1.0 + real.d + ideal.t + real.t),
        entropy: R * (ideal.t + real.t - ideal.f - d.ln() - real.f),
        heat_capacity: R * (isochoric + coupling * coupling / slope),
        speed_of_sound: (R * temperature * (slope + coupling * coupling / isochoric)).sqrt(),
        viscosity,
        conductivity,
    }
}

/// Viscosity in Pa*s and thermal conductivity in W/(m*K).
fn transport(density: f64, temperature: f64) -> (f64, f64) {
    let (t, d) = (temperature / 132.5, density / 314.3);
    let series = |first: f64, root: f64, powers: [f64; 5]| {
        let sum: f64 = (0_i32..).zip(powers).map(|(k, a)| a * t.powi(-k)).sum();
        first * t + root * t.sqrt() + sum
    };
    let excess = |powers: &[f64]| powers.iter().rev().fold(0.0, |sum, b| (sum + b) * d);
    let viscosity =
        series(0.128_517, 2.606_61, [-1.0, -0.709_661, 0.662_534, -0.197_846, 0.007_701_47])
            + excess(&[0.465_601, 1.264_69, -0.511_425, 0.274_6]);
    let conductivity =
        series(0.239_503, 0.006_497_68, [1.0, -1.926_15, 2.003_83, -1.075_53, 0.229_414])
            + excess(&[0.402_287, 0.356_603, -0.163_159, 0.138_059, -0.020_172_5]);
    (6.160_9e-6 * viscosity, 25.977_8e-3 * conductivity)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `CoolProp` 8.1.0, converted to the molar mass of the paper.
    #[test]
    fn the_equation_of_state_agrees_with_another_program() {
        for (p, t, expected) in AIR {
            let air = at(p, t);
            let found = [air.density, air.heat_capacity, air.speed_of_sound];
            for (found, expected) in found.iter().zip(expected) {
                assert!((found / expected - 1.0).abs() < 1e-5, "{found} {expected}");
            }
            // Another equation, so within the uncertainty of both
            assert!((air.viscosity / expected[3] - 1.0).abs() < 0.01, "{}", air.viscosity);
            assert!((air.conductivity / expected[4] - 1.0).abs() < 0.02, "{}", air.conductivity);
        }
    }

    const AIR: [(f64, f64, [f64; 5]); 3] = [
        (1e5, 300.0, [1.161_324_52, 1_006.591_398, 347.359_64, 1.853_715e-5, 0.026_384_05]),
        (5e6, 250.0, [72.478_730_1, 1_137.328_934, 321.547_304, 1.714_415e-5, 0.025_222_58]),
        (1e7, 800.0, [42.002_383_3, 1_113.468_444, 580.826_942, 3.803_787e-5, 0.058_518_97]),
    ];
}
