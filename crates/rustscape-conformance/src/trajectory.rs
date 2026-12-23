//! Sampled signals over time.

use std::collections::BTreeMap;
use std::path::Path;

/// Which value to use where a signal jumps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    /// The value just before the jump.
    Before,
    /// The value just after the jump.
    After,
}

/// Signals sharing one time axis.
///
/// Time never decreases. A repeated time marks a jump: the first entry holds
/// the value before it and the last entry the value after it.
#[derive(Debug, Clone, PartialEq)]
pub struct Trajectories {
    time: Vec<f64>,
    signals: BTreeMap<String, Vec<f64>>,
}

impl Trajectories {
    /// Builds trajectories after checking lengths and time order.
    ///
    /// # Errors
    ///
    /// Returns a message if there are no samples, time decreases or is not
    /// finite, or a signal has the wrong length.
    pub fn new(time: Vec<f64>, signals: BTreeMap<String, Vec<f64>>) -> Result<Self, String> {
        if time.is_empty() {
            return Err("there are no samples".to_owned());
        }
        if time.iter().any(|t| !t.is_finite()) {
            return Err("time contains a value that is not finite".to_owned());
        }
        if let Some((earlier, later)) = time.iter().zip(&time[1..]).find(|(a, b)| b < a) {
            return Err(format!("time decreases from {earlier} to {later}"));
        }
        for (name, values) in &signals {
            if values.len() != time.len() {
                return Err(format!(
                    "signal `{name}` has {} values for {} times",
                    values.len(),
                    time.len()
                ));
            }
        }
        Ok(Self { time, signals })
    }

    /// Reads a CSV file whose first column is `time` and whose other columns
    /// are signals.
    ///
    /// # Errors
    ///
    /// Returns a message if the file is unreadable or malformed.
    pub fn read_csv(path: &Path) -> Result<Self, String> {
        let context = |error: &dyn std::fmt::Display| format!("{}: {error}", path.display());
        let mut reader = csv::ReaderBuilder::new()
            .trim(csv::Trim::All)
            .from_path(path)
            .map_err(|e| context(&e))?;
        let names: Vec<String> =
            reader.headers().map_err(|e| context(&e))?.iter().map(str::to_owned).collect();
        if names.first().map(String::as_str) != Some("time") {
            return Err(context(&"the first column must be `time`"));
        }
        let mut columns = vec![Vec::new(); names.len()];
        for record in reader.records() {
            let record = record.map_err(|e| context(&e))?;
            for (column, text) in columns.iter_mut().zip(&record) {
                column.push(
                    text.parse::<f64>()
                        .map_err(|_| context(&format!("`{text}` is not a number")))?,
                );
            }
        }
        let time = columns.remove(0);
        let mut signals = BTreeMap::new();
        for (name, values) in names.into_iter().skip(1).zip(columns) {
            if signals.insert(name.clone(), values).is_some() {
                return Err(context(&format!("signal `{name}` appears twice")));
            }
        }
        Self::new(time, signals).map_err(|e| context(&e))
    }

    /// The time of each sample.
    #[must_use]
    pub fn time(&self) -> &[f64] {
        &self.time
    }

    /// All signals by name.
    #[must_use]
    pub fn signals(&self) -> &BTreeMap<String, Vec<f64>> {
        &self.signals
    }

    /// Interpolates a signal linearly, or returns `None` outside its range or
    /// when the signal does not exist.
    #[must_use]
    pub fn value(&self, signal: &str, t: f64, side: Side) -> Option<f64> {
        let values = self.signals.get(signal)?;
        let first = self.time.partition_point(|&x| x < t);
        let after = self.time.partition_point(|&x| x <= t);
        if first < after {
            return Some(values[if side == Side::Before { first } else { after - 1 }]);
        }
        if first == 0 || first == self.time.len() {
            return None;
        }
        let (t0, t1) = (self.time[first - 1], self.time[first]);
        let (v0, v1) = (values[first - 1], values[first]);
        Some(v0 + (v1 - v0) * ((t - t0) / (t1 - t0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step() -> Trajectories {
        let values = BTreeMap::from([("x".to_owned(), vec![0.0, 2.0, 10.0, 10.0])]);
        Trajectories::new(vec![0.0, 1.0, 1.0, 2.0], values).unwrap()
    }

    #[test]
    fn interpolates_between_samples() {
        assert_eq!(step().value("x", 0.25, Side::After), Some(0.5));
        assert_eq!(step().value("x", 1.5, Side::Before), Some(10.0));
    }

    #[test]
    fn keeps_both_sides_of_a_jump() {
        assert_eq!(step().value("x", 1.0, Side::Before), Some(2.0));
        assert_eq!(step().value("x", 1.0, Side::After), Some(10.0));
    }

    #[test]
    fn does_not_extrapolate() {
        assert_eq!(step().value("x", -0.1, Side::After), None);
        assert_eq!(step().value("x", 2.1, Side::After), None);
        assert_eq!(step().value("y", 1.0, Side::After), None);
    }

    #[test]
    fn rejects_inconsistent_data() {
        let one = |n: usize| BTreeMap::from([("x".to_owned(), vec![0.0; n])]);
        assert!(Trajectories::new(vec![], one(0)).is_err());
        assert!(Trajectories::new(vec![1.0, 0.0], one(2)).is_err());
        assert!(Trajectories::new(vec![0.0, f64::NAN], one(2)).is_err());
        assert!(Trajectories::new(vec![0.0, 1.0], one(3)).is_err());
    }
}
