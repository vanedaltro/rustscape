//! How long waves are.

/// The number of radians that a wave has for each metre, from its angular
/// frequency, the depth of the water, which may be infinite, and gravity.
///
/// It solves `w^2 = g*k*tanh(k*h)` to the last digits.
#[must_use]
pub fn wave_number(frequency: f64, depth: f64, gravity: f64) -> f64 {
    let deep = frequency * frequency / gravity;
    let target = deep * depth;
    // The hyperbolic tangent is one from here on, to the last digit.
    if target > 20.0 || target == 0.0 || !target.is_finite() {
        return deep;
    }
    // The estimate of Eckart (1952) is within five percent.
    let mut x = target / libm::tanh(target).sqrt();
    for _ in 0..20 {
        let slope = libm::tanh(x);
        let step = (x * slope - target) / (slope + x * (1.0 - slope * slope));
        x -= step;
        if step.abs() <= f64::EPSILON * x {
            break;
        }
    }
    x / depth
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_equation_holds_to_the_last_digits() {
        for step in 0..4000 {
            let frequency = 0.005 * f64::from(step + 1);
            for depth in [0.1, 2.0, 10.9, 50.0, 300.0, 1e5] {
                let k = wave_number(frequency, depth, 9.81);
                let back = 9.81 * k * libm::tanh(k * depth);
                let error = back / (frequency * frequency) - 1.0;
                assert!(error.abs() < 1e-15, "{frequency} {depth} {error}");
            }
        }
    }

    #[test]
    fn limits() {
        assert_eq!(wave_number(2.0, f64::INFINITY, 10.0), 0.4);
        // In shallow water, all waves have the speed sqrt(g*h).
        let k = wave_number(1e-4, 1.0, 10.0);
        assert!((1e-4 / k / 10.0_f64.sqrt() - 1.0).abs() < 1e-9);
        assert_eq!(wave_number(0.0, 5.0, 10.0), 0.0);
        // The published example of a wave of 10 s in 10 m of water: 92.3 m long.
        let long = 2.0 * std::f64::consts::PI / wave_number(0.2 * std::f64::consts::PI, 10.0, 9.81);
        assert!((long - 92.3).abs() < 0.1, "{long}");
    }
}
