//! The default oil of the package, written out again.

use crate::ATM;

const RHO: f64 = 870.0;
const BETA: f64 = 1.5e9;
const NU: f64 = 46e-6;
const AIR: f64 = 0.005;

/// Density at an absolute pressure: oil with a constant bulk modulus, and bubbles that
/// follow p v^1.4.
pub fn density(p: f64) -> f64 {
    let ratio = AIR / (1.0 - AIR);
    let volume = (-(p - ATM) / BETA).exp() + ratio * (ATM / p).powf(1.0 / 1.4);
    (RHO + ratio * 1.2) / volume
}

/// Change of the density with the pressure.
pub fn slope(p: f64) -> f64 {
    let h = 1e-4 * p;
    (density(p + h) - density(p - h)) / (2.0 * h)
}

/// Work that a mass needs between two pressures: the integral of dp/density over the
/// logarithm of the pressure, by Simpson's rule.
pub fn work(from: f64, to: f64) -> f64 {
    let (a, b) = (from.ln(), to.ln());
    let h = (b - a) / 2000.0;
    let f = |k: u32| {
        let p = (a + h * f64::from(k)).exp();
        p / density(p)
    };
    let inner: f64 = (1..2000).map(|k| f(k) * if k % 2 == 1 { 4.0 } else { 2.0 }).sum();
    h / 3.0 * (f(0) + inner + f(2000))
}

/// Mass flow through an opening from one absolute pressure to another, after Bernoulli
/// with a coefficient of 0.64, ports of 10 cm^2 and a laminar part below a Reynolds number of 150.
pub fn opening(area: f64, from: f64, to: f64) -> f64 {
    let rho = density(f64::midpoint(from, to));
    let speed = 1.0 - (area / 1e-3).powi(2);
    let bore = (4.0 * area / std::f64::consts::PI).sqrt();
    let turning = rho / 2.0 * speed * (150.0 * NU / (0.64 * bore)).powi(2);
    let dp = from - to;
    0.64 * area * (2.0 * rho / speed).sqrt() * dp / (dp * dp + turning * turning).powf(0.25)
}
