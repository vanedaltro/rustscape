//! Poles and zeros.

use rustscape_solve::Complex;

use crate::eigen::{Rows, balance, eigenvalues};
use crate::linear::Linear;
use crate::precise::{Double, Real};
use crate::{Outcome, error};

/// How many digits of an entry count: rounding of the equations changes it by
/// about this part.
const UNCERTAIN: f64 = 1e-14;

/// A number that knows how uncertain it is, so that what is left where terms
/// cancel can be told from a small but real influence.
#[derive(Debug, Clone, Copy, Default)]
struct Tracked {
    value: Double,
    error: f64,
}

impl Tracked {
    fn new(value: Double) -> Self {
        Self { value, error: UNCERTAIN * value.to_f64().abs() }
    }

    fn size(self) -> f64 {
        self.value.to_f64().abs()
    }

    fn is_zero(self) -> bool {
        self.size() <= self.error
    }

    fn scaled(self, factor: f64) -> Self {
        Self { value: self.value * Double::from(factor), error: self.error * factor }
    }

    fn plus(self, other: Self) -> Self {
        let sum = Self { value: self.value + other.value, error: self.error + other.error };
        if sum.is_zero() { Self::default() } else { sum }
    }

    fn times(self, other: Self) -> Self {
        let error =
            self.size() * other.error + self.error * other.size() + self.error * other.error;
        Self { value: self.value * other.value, error }
    }

    /// `-self / other`, for another number that is not zero.
    fn over(self, other: Self) -> Self {
        let value = -(self.value / other.value);
        let part = value.to_f64().abs() * other.error;
        Self { value, error: (self.error + part) / other.size() }
    }
}

/// A system with one input and one output.
struct Channelled {
    a: Vec<Vec<Tracked>>,
    b: Vec<Tracked>,
    c: Vec<Tracked>,
    d: Tracked,
}

impl Channelled {
    /// Scales the states such that rows and columns are about equally large.
    fn balance(&mut self) {
        let mut plain = self.plain();
        let factors = balance(&mut plain);
        for (row, by) in self.a.iter_mut().zip(&factors) {
            for (value, factor) in row.iter_mut().zip(&factors) {
                *value = value.scaled(*factor).scaled(1.0 / by);
            }
        }
        for ((b, c), factor) in self.b.iter_mut().zip(&mut self.c).zip(factors) {
            *b = b.scaled(1.0 / factor);
            *c = c.scaled(factor);
        }
    }

    fn plain(&self) -> Rows<Double> {
        self.a.iter().map(|row| row.iter().map(|value| value.value).collect()).collect()
    }

    /// A matrix whose eigenvalues are the zeros, or `None` if the output does not depend on the input.
    ///
    /// While there is no direct influence, holding the output at zero fixes
    /// one state in terms of the others. Without it a smaller system remains,
    /// in which the rate of the output takes the place of the output, as in
    /// the method of Emami-Naeini and Van Dooren (1982).
    fn zeros(mut self) -> Option<Rows<Double>> {
        loop {
            self.balance();
            if !self.d.is_zero() {
                for (row, b) in self.a.iter_mut().zip(&self.b) {
                    let factor = b.over(self.d);
                    for (value, c) in row.iter_mut().zip(&self.c) {
                        *value = value.plus(factor.times(*c));
                    }
                }
                return Some(self.plain());
            }
            // The state that the output shows most.
            let sizes = self.c.iter().map(|c| if c.is_zero() { 0.0 } else { c.size() });
            let shown = sizes.enumerate().max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
            let (shown, _) = shown.filter(|(_, size)| *size > 0.0)?;
            // The rate of the output.
            let rate = |of: &dyn Fn(usize) -> Tracked| {
                let terms = self.c.iter().enumerate().map(|(k, c)| c.times(of(k)));
                terms.fold(Tracked::default(), Tracked::plus)
            };
            let mut row: Vec<Tracked> =
                (0..self.c.len()).map(|column| rate(&|k| self.a[k][column])).collect();
            self.d = rate(&|k| self.b[k]);
            // Replace that state by the others, and leave it out.
            let factors: Vec<Tracked> = self.c.iter().map(|c| c.over(self.c[shown])).collect();
            self.a.push(std::mem::take(&mut row));
            for row in &mut self.a {
                let own = row[shown];
                for (value, factor) in row.iter_mut().zip(&factors) {
                    *value = value.plus(own.times(*factor));
                }
                row.remove(shown);
            }
            self.c = self.a.pop().unwrap_or_default();
            self.a.remove(shown);
            self.b.remove(shown);
        }
    }
}

fn no_convergence() -> Vec<rustscape_ir::Diagnostic> {
    vec![error("the eigenvalues were not found: the iteration does not converge")]
}

impl Linear {
    /// The poles in radians per second, from small to large.
    ///
    /// Each stands for a free motion `e^(s t)`. Independent parts of up to 100
    /// states are computed with twice the usual number of digits, so slow poles
    /// are right next to much faster ones.
    ///
    /// # Errors
    ///
    /// Fails if signals are delayed, which gives infinitely many poles, or the
    /// equations are singular at this point.
    pub fn poles(&self) -> Outcome<Vec<Complex>> {
        let reduced = self.reduced_states()?;
        eigenvalues(&reduced.solve()?.a).ok_or_else(no_convergence)
    }

    /// The zeros from one input to one output in radians per second, from small
    /// to large: the `s` at which an input `e^(s t)` leaves no trace in the
    /// output.
    ///
    /// Motions that the input cannot cause or the output does not show appear
    /// both here and among the poles.
    ///
    /// # Errors
    ///
    /// Fails if there is no such output or input, the output does not depend on
    /// the input, or there is no state-space form.
    pub fn zeros(&self, output: usize, input: usize) -> Outcome<Vec<Complex>> {
        let (Some(to), Some(from)) = (self.outputs.get(output), self.inputs.get(input)) else {
            let text = format!("there is no output {output} or no input {input}");
            return Err(vec![error(text)]);
        };
        let (precise, _) = self.proper()?;
        let system = Channelled {
            b: precise.b[0].iter().map(|row| Tracked::new(row[input])).collect(),
            c: precise.c[output].iter().copied().map(Tracked::new).collect(),
            d: Tracked::new(precise.d[0][output][input]),
            a: precise
                .a
                .into_iter()
                .map(|row| row.into_iter().map(Tracked::new).collect())
                .collect(),
        };
        let zeros = system.zeros().ok_or_else(|| {
            vec![error(format!("`{}` does not depend on `{}`", to.name, from.name))]
        })?;
        eigenvalues(&zeros).ok_or_else(no_convergence)
    }
}
