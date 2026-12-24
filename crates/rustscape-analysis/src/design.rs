//! Which parameter values a study tries.

use rustscape_compile::CompiledModel;
use rustscape_ir::Diagnostic;

use crate::experiment::check_name;
use crate::random::{Distribution, Draws};
use crate::{Outcome, error};

/// The most samples in one study. All of them are kept until it ends, also
/// those that are left out when it is stopped.
pub const MOST_SAMPLES: usize = 1_000_000;

#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Grid(Vec<Vec<f64>>),
    List(Vec<Vec<f64>>),
    Random { seed: u64, count: usize, distributions: Vec<Distribution> },
}

/// The samples of a study: values for some adjustable parameters and inputs, in
/// SI units.
#[derive(Debug, Clone, PartialEq)]
pub struct Design {
    names: Vec<String>,
    kind: Kind,
}

impl Design {
    /// Every combination of the given values. The last parameter changes
    /// fastest.
    #[must_use]
    pub fn grid(axes: &[(&str, &[f64])]) -> Self {
        Self {
            names: axes.iter().map(|(name, _)| (*name).to_owned()).collect(),
            kind: Kind::Grid(axes.iter().map(|(_, values)| values.to_vec()).collect()),
        }
    }

    /// The given combinations, each with one value for each name.
    #[must_use]
    pub fn list(names: &[&str], rows: Vec<Vec<f64>>) -> Self {
        Self {
            names: names.iter().map(|name| (*name).to_owned()).collect(),
            kind: Kind::List(rows),
        }
    }

    /// Independent random values. Sample `k` depends only on the seed, on `k`
    /// and on the position of the parameter; see [`Draws`].
    #[must_use]
    pub fn random(seed: u64, count: usize, parameters: &[(&str, Distribution)]) -> Self {
        Self {
            names: parameters.iter().map(|(name, _)| (*name).to_owned()).collect(),
            kind: Kind::Random {
                seed,
                count,
                distributions: parameters.iter().map(|(_, own)| *own).collect(),
            },
        }
    }

    /// The names of the parameters and inputs.
    #[must_use]
    pub fn names(&self) -> &[String] {
        &self.names
    }

    /// Number of samples. Combinations that cannot be counted are as many as
    /// the largest number.
    #[must_use]
    pub fn len(&self) -> usize {
        match &self.kind {
            Kind::Grid(axes) => {
                axes.iter().fold(1, |count: usize, values| count.saturating_mul(values.len()))
            }
            Kind::List(rows) => rows.len(),
            Kind::Random { count, .. } => *count,
        }
    }

    /// Whether there are no samples.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// The values of a sample, in the order of the names, or `None` if there is
    /// no such sample.
    #[must_use]
    pub fn sample(&self, index: usize) -> Option<Vec<f64>> {
        if index >= self.len() {
            return None;
        }
        Some(match &self.kind {
            Kind::Grid(axes) => {
                let mut rest = index;
                let mut values = vec![0.0; axes.len()];
                for (value, axis) in values.iter_mut().zip(axes).rev() {
                    *value = axis[rest % axis.len()];
                    rest /= axis.len();
                }
                values
            }
            Kind::List(rows) => rows[index].clone(),
            Kind::Random { seed, distributions, .. } => {
                let mut draws = Draws::new(*seed, index as u64);
                distributions.iter().map(|own| draws.value(own)).collect()
            }
        })
    }

    /// Checks names, numbers of values and distributions.
    pub(crate) fn check(&self, model: &CompiledModel) -> Outcome<()> {
        let mut errors = Vec::new();
        for (k, name) in self.names.iter().enumerate() {
            errors.extend(check_name(model, name).err());
            if self.names[..k].contains(name) {
                errors.push(error(format!("`{name}` is varied more than once")));
            }
        }
        match &self.kind {
            Kind::Grid(_) => {}
            Kind::List(rows) => {
                let wrong = rows.iter().position(|row| row.len() != self.names.len());
                if let Some(row) = wrong {
                    let (count, wanted) = (rows[row].len(), self.names.len());
                    let text = format!("sample {row} has {count} values instead of {wanted}");
                    errors.push(error(text));
                }
            }
            Kind::Random { distributions, .. } => {
                let own = self.names.iter().zip(distributions);
                errors.extend(own.filter_map(|(name, own)| own.check(name).err()));
            }
        }
        if self.len() > MOST_SAMPLES {
            let (own, most) = (self.len(), MOST_SAMPLES);
            let text = format!("a study can have at most {most} samples, not {own}");
            let help = "divide it into several, such as random ones with different seeds";
            errors.push(Diagnostic::error("invalid-argument", text).help(help));
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }
}
