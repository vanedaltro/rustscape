//! Means of powers, their sums over a year, and how sure they are.

use super::as_float;
use crate::session::question::chance_of_ratio;

/// The mean power of a state in watts.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct MeanPower {
    /// The mean over all seas.
    pub mean: f64,
    /// The standard deviation of the means of single seas, if there are several.
    pub deviation: Option<f64>,
    /// The true mean of all possible seas is within so much of `mean` with a probability
    /// of 95 %, by the distribution of Student. Known only with several seas.
    pub margin: Option<f64>,
    /// How many seas there were.
    pub seas: usize,
    /// How much the mean of the second half of the time differs from that of the first,
    /// on average. In regular waves this says whether the motion had settled.
    pub change: f64,
}

/// The factor for the distribution of Student within which 95 % lie.
fn student(freedom: f64) -> f64 {
    let (mut low, mut high) = (1.9, 13.0);
    for _ in 0..60 {
        let middle = f64::midpoint(low, high);
        if chance_of_ratio(middle * middle, 1.0, freedom) > 0.05 {
            low = middle;
        } else {
            high = middle;
        }
    }
    f64::midpoint(low, high)
}

impl MeanPower {
    /// From the means of each sea over all of the time and over its second half.
    pub(super) fn of(runs: &[[f64; 2]]) -> Self {
        let count = as_float(runs.len());
        let mean = runs.iter().map(|own| own[0]).sum::<f64>() / count;
        let change = runs.iter().map(|[whole, second]| 2.0 * (second - whole)).sum::<f64>() / count;
        let deviation = (runs.len() > 1).then(|| {
            let squares = runs.iter().map(|own| (own[0] - mean) * (own[0] - mean));
            (squares.sum::<f64>() / (count - 1.0)).sqrt()
        });
        let margin = deviation.map(|own| student(count - 1.0) * own / count.sqrt());
        Self { mean, deviation, margin, seas: runs.len(), change }
    }

    /// Whether a motion in regular waves had not settled.
    pub(super) fn is_moving(&self) -> bool {
        self.change.abs() > 0.01 * self.mean.abs()
    }

    /// The square of the standard error of the mean, and its degrees of freedom.
    fn error(&self) -> Option<(f64, f64)> {
        let count = as_float(self.seas);
        self.deviation.map(|own| (own * own / count, count - 1.0))
    }
}

/// The energy of a year.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct YearEnergy {
    /// The sum of the mean power times the hours, in Wh.
    pub watt_hours: f64,
    /// The hours of the states in the sum.
    pub hours: f64,
    /// The true sum is within so many Wh with a probability of 95 %, as far as the seas
    /// decide. The states count as independent (Welch and Satterthwaite). It says
    /// nothing about errors of the model or of the table.
    pub margin: Option<f64>,
}

impl YearEnergy {
    pub(super) fn of(states: impl Iterator<Item = (f64, MeanPower)>) -> Self {
        let mut own = Self { watt_hours: 0.0, hours: 0.0, margin: None };
        let (mut squares, mut parts, mut is_known) = (0.0, 0.0, true);
        for (hours, power) in states {
            own.watt_hours += hours * power.mean;
            own.hours += hours;
            match power.error() {
                Some((square, freedom)) => {
                    let square = square * hours * hours;
                    squares += square;
                    parts += square * square / freedom;
                }
                None => is_known = false,
            }
        }
        if is_known && own.hours > 0.0 {
            let factor = if parts > 0.0 { student(squares * squares / parts) } else { 0.0 };
            own.margin = Some(factor * squares.sqrt());
        }
        own
    }

    /// The mean power over the hours of the states, in watts.
    #[must_use]
    pub fn mean_power(&self) -> f64 {
        if self.hours > 0.0 { self.watt_hours / self.hours } else { 0.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::{MeanPower, YearEnergy, student};

    #[test]
    fn margins_are_those_of_published_tables() {
        for (freedom, expected) in
            [(1.0, 12.7062), (2.0, 4.3027), (4.0, 2.7764), (9.0, 2.2622), (120.0, 1.9799)]
        {
            assert!((student(freedom) - expected).abs() < 1e-4, "{freedom}: {}", student(freedom));
        }
        let own = MeanPower::of(&[[1.0, 1.0], [2.0, 2.5], [3.0, 3.0]]);
        assert!((own.mean - 2.0).abs() < 1e-15 && own.deviation == Some(1.0));
        assert!((own.margin.unwrap() - 4.3027 / 3.0_f64.sqrt()).abs() < 1e-4);
        assert!((own.change - 1.0 / 3.0).abs() < 1e-15);
    }

    #[test]
    fn a_year_with_one_uncertain_state_has_its_margin() {
        let own = MeanPower::of(&[[1.0, 1.0], [2.0, 2.0], [3.0, 3.0]]);
        let sure = MeanPower::of(&[[5.0, 5.0], [5.0, 5.0]]);
        let sum = YearEnergy::of([(100.0, own), (10.0, sure)].into_iter());
        assert!((sum.watt_hours - 250.0).abs() < 1e-12);
        assert!((sum.margin.unwrap() - 100.0 * own.margin.unwrap()).abs() < 1e-6);
        let alone = MeanPower::of(&[[1.0, 1.0]]);
        assert_eq!(YearEnergy::of([(100.0, own), (1.0, alone)].into_iter()).margin, None);
    }
}
