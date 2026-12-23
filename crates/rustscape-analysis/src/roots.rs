//! Poles and zeros.

use rustscape_solve::Complex;

use crate::eigen::{Rows, balance, eigenvalues, reflect_columns, reflect_rows, reflection};
use crate::linear::Linear;
use crate::precise::{Double, Real};
use crate::{Outcome, error};

/// A direct influence this much smaller than the others is only rounding.
const NOTHING: f64 = 1e-11;

/// A system with one input and one output.
struct Channelled {
    a: Rows<Double>,
    b: Vec<Double>,
    c: Vec<Double>,
    d: Double,
}

fn size(values: &[Double]) -> f64 {
    values.iter().map(|value| value.to_f64().powi(2)).sum::<f64>().sqrt()
}

impl Channelled {
    /// Scales the states such that rows and columns are about equally large.
    fn balance(&mut self) {
        let factors = balance(&mut self.a);
        for ((b, c), factor) in self.b.iter_mut().zip(&mut self.c).zip(factors) {
            *b = *b * Double::from(1.0 / factor);
            *c = *c * Double::from(factor);
        }
    }

    /// A matrix whose eigenvalues are the zeros, or `None` if the output does not depend on the input.
    ///
    /// While there is no direct influence, holding the output at zero fixes
    /// one combination of the states. Without it a smaller system remains, in
    /// which the rate of that combination takes the place of the output (Emami-
    /// Naeini and Van Dooren 1982).
    fn zeros(mut self) -> Option<Rows<Double>> {
        loop {
            self.balance();
            let count = self.a.len();
            let norm = self.a.iter().map(|row| size(row)).fold(0.0, f64::max);
            let through = if norm > 0.0 { size(&self.b) * size(&self.c) / norm } else { 0.0 };
            if !self.d.is_zero() && self.d.to_f64().abs() > NOTHING * through {
                for (row, b) in self.a.iter_mut().zip(&self.b) {
                    let factor = *b / self.d;
                    for (value, c) in row.iter_mut().zip(&self.c) {
                        *value = *value - factor * *c;
                    }
                }
                return Some(self.a);
            }
            if count == 0 || self.c.iter().all(|value| value.is_zero()) {
                return None;
            }
            // Turn the states such that the output is a multiple of the first.
            if let Some(mirror) = reflection(&self.c) {
                reflect_rows(&mut self.a, 0, &mirror, 0..count);
                reflect_columns(&mut self.a, 0, &mirror, 0..count);
                let mut b: Rows<Double> = self.b.iter().map(|value| vec![*value]).collect();
                reflect_rows(&mut b, 0, &mirror, 0..1);
                let before = size(&self.b);
                self.b = b.into_iter().map(|row| row[0]).collect();
                self.b.iter_mut().filter(|b| b.to_f64().abs() <= 1e-14 * before).for_each(|b| {
                    *b = Double::default();
                });
            }
            let first = self.a.remove(0);
            self.d = self.b.remove(0);
            self.c = first[1..].to_vec();
            let largest = size(&first);
            self.c.iter_mut().filter(|c| c.to_f64().abs() <= 1e-14 * largest).for_each(|c| {
                *c = Double::default();
            });
            self.a.iter_mut().for_each(|row| {
                row.remove(0);
            });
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
            b: precise.b[0].iter().map(|row| row[input]).collect(),
            c: precise.c[output].clone(),
            d: precise.d[0][output][input],
            a: precise.a,
        };
        let zeros = system.zeros().ok_or_else(|| {
            vec![error(format!("`{}` does not depend on `{}`", to.name, from.name))]
        })?;
        eigenvalues(&zeros).ok_or_else(no_convergence)
    }
}
