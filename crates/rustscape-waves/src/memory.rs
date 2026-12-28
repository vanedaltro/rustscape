//! The memory of water as equations with a few states.

use rustscape_ir::Diagnostic;

use crate::coefficients::{Coefficients, damaged};
use crate::fit;
use crate::kernel::Kernel;
use crate::numbers::{Complex, Matrix, real, solve};
use crate::{Finding, Kind, unusable};

/// How a memory is fitted.
#[derive(Debug, Clone, PartialEq)]
pub struct FitOptions {
    /// The wanted error, as a part of the whole. See [`Errors::worst`].
    pub error: f64,
    /// The most states for motions that depend on each other.
    pub most_states: usize,
    /// Fits a table with findings such as false bands as it is.
    pub accept: bool,
    /// Takes the added mass at infinite frequency from the file, and does not
    /// fit it.
    pub keep_infinite: bool,
}

impl Default for FitOptions {
    fn default() -> Self {
        Self { error: 0.01, most_states: 24, accept: false, keep_infinite: false }
    }
}

/// How far a [`Memory`] is from the table that it was made from.
///
/// If the matrices of the table are not symmetric, the memory has the mean of
/// each two values that should be the same. Solvers of different kinds err to
/// different sides, so this mean is better than either. All errors but
/// [`Self::skew`] are differences to it. They are
/// parts of the largest damping of the motions, so 0.01 is one percent.
///
/// Added mass is multiplied by the frequency to compare it with damping, but by
/// at most the frequency with the most damping: above it, the mass of the body
/// resists more and more, and a difference counts less.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Errors {
    /// The root of the mean square of the differences in the damping, divided by
    /// that of the damping.
    pub mean: f64,
    /// The largest difference of the damping.
    pub damping: f64,
    /// The largest difference of the added mass. In water the damping decides
    /// about the added mass, up to a constant. What a table has in other ways, and
    /// many do near their ends, stays here with any memory.
    pub added_mass: f64,
    /// The largest difference to the [`Kernel`], divided by its largest value.
    pub kernel: f64,
    /// The largest difference between two values of the damping that should be the
    /// same, because the force of one motion on another is the same the other way
    /// round.
    pub skew: f64,
}

/// Equations for the force that water keeps from earlier motion.
///
/// With the velocities `v` of its motions and the states `x`,
///
/// ```text
/// dx/dt = A*x + B*v        force = -transpose(B)*x
/// ```
///
/// This holds together with the [added mass at infinite
/// frequency](Self::added_mass_infinite). `x*x/2` is energy in joules.
/// The sum of `A` and its transposed matrix is a diagonal matrix without a
/// positive element, so this energy never grows by more than the bodies put
/// in: the memory is passive at all frequencies and for all motions together,
/// whatever the fit has found. [`Self::is_passive`] checks it.
#[derive(Debug, Clone, PartialEq)]
pub struct Memory {
    /// The motions, as rows of the coefficients.
    pub places: Vec<usize>,
    /// The matrix `A` in 1/s.
    pub state: Matrix,
    /// The matrix `B`, with a column for each motion.
    pub input: Matrix,
    /// The added mass at infinite frequency that belongs to it.
    pub added_mass_infinite: Matrix,
    /// How good it is.
    pub errors: Errors,
    /// Whether the wanted error was reached.
    pub reached: bool,
}

impl Errors {
    /// The larger one of [`Self::mean`] and [`Self::kernel`], which a fit makes
    /// small.
    #[must_use]
    pub fn worst(&self) -> f64 {
        self.mean.max(self.kernel)
    }
}

impl Memory {
    /// Fits a memory to the damping and the added mass of some motions. It gets
    /// as many states as the wanted error needs. Motions that do not act on each
    /// other get states of their own, and those that cause no waves get none.
    ///
    /// # Errors
    /// Fails if the table has values that no body can have, unless
    /// [`FitOptions::accept`] is set, and if arguments have no meaning.
    pub fn fit(
        coefficients: &Coefficients,
        places: &[usize],
        options: &FitOptions,
    ) -> Result<Self, Diagnostic> {
        let size = 6 * coefficients.bodies.len();
        let twice = |k: usize| places[..k].contains(&places[k]);
        if places.is_empty() || places.iter().any(|own| *own >= size) {
            return Err(unusable("a memory needs motions that the coefficients have"));
        }
        if (0..places.len()).any(twice) {
            return Err(unusable("a motion is there twice"));
        }
        if !(options.error > 0.0 && options.error < 1.0) || options.most_states < 2 {
            return Err(unusable("the wanted error is between 0 and 1, with at least two states"));
        }
        if coefficients.frequencies.len() < 5 {
            return Err(unusable("a memory needs at least five frequencies"));
        }
        let bad = [Kind::NotFinite, Kind::NegativeDamping, Kind::FalseBand, Kind::GivesEnergy];
        let findings = coefficients.check();
        let own = |own: &&Finding| places.contains(&own.row) && bad.contains(&own.kind);
        let mut found = findings.iter().filter(own);
        let wrong = if options.accept {
            found.find(|own| own.kind == Kind::NotFinite)
        } else {
            found.next()
        };
        if let Some(finding) = wrong {
            return Err(Diagnostic::error("invalid-coefficients", finding.text.clone())
                .help("replace such bands first, or accept them if they do no harm"));
        }
        if options.keep_infinite && coefficients.added_mass_infinite.is_none() {
            return Err(unusable("the file has no added mass at infinite frequency"));
        }
        let mut own = fit::fit(coefficients, places, options);
        own.errors = own.compare(coefficients);
        own.reached = own.errors.worst() <= options.error;
        let finite = |own: &Matrix| own.values().iter().all(|own| own.is_finite());
        if !(own.is_passive() && finite(&own.added_mass_infinite) && own.errors.worst().is_finite())
        {
            return Err(damaged(
                "the values of the table are too large or too different to follow",
            ));
        }
        Ok(own)
    }

    /// The number of states.
    #[must_use]
    pub fn states(&self) -> usize {
        self.state.rows()
    }

    /// Whether the matrices prove that it gives out no energy.
    #[must_use]
    pub fn is_passive(&self) -> bool {
        let count = self.states();
        let finite = |own: &Matrix| own.values().iter().all(|own| own.is_finite());
        let good = |i: usize, j: usize| {
            #[allow(clippy::float_cmp)]
            if i == j {
                self.state[(i, i)] <= 0.0
            } else {
                self.state[(i, j)] == -self.state[(j, i)]
            }
        };
        finite(&self.state)
            && finite(&self.input)
            && (0..count).all(|i| (0..count).all(|j| good(i, j)))
    }

    /// The damping and the added mass at a frequency.
    #[must_use]
    pub fn at(&self, frequency: f64) -> (Matrix, Matrix) {
        let count = self.places.len();
        let (mut damping, mut mass) =
            (Matrix::zeros(count, count), self.added_mass_infinite.clone());
        let own = solve(&self.state, &self.input, frequency);
        for i in 0..count {
            for j in 0..count {
                let value = (0..self.states()).fold(Complex::ZERO, |sum, k| {
                    sum + own[k * count + j].times(self.input[(k, i)])
                });
                damping[(i, j)] = value.re;
                mass[(i, j)] += value.im / frequency;
            }
        }
        (damping, mass)
    }

    /// The force after a short push at times with a step: what [`Kernel`] gives
    /// for the table.
    #[must_use]
    pub fn response(&self, step: f64, count: usize) -> Vec<Matrix> {
        let grow = exponential(&self.state.scaled(step));
        let mut states = self.input.clone();
        let mut own = Vec::with_capacity(count);
        for _ in 0..count {
            own.push(self.input.transposed().product(&states));
            states = grow.product(&states);
        }
        own
    }

    pub(crate) fn compare(&self, coefficients: &Coefficients) -> Errors {
        let scale = coefficients.scales();
        // Motions that cause no waves have no error either.
        let moving = coefficients.moving();
        let size = |k: &usize| if moving.contains(k) { scale[*k] } else { f64::INFINITY };
        let scale: Vec<f64> = self.places.iter().map(size).collect();
        let count = self.places.len();
        let mut own = Errors::default();
        let (mut sum, mut whole) = (0.0, 0.0);
        let list = &coefficients.frequencies;
        let pace = coefficients.pace(&self.places);
        for (k, frequency) in list.iter().enumerate() {
            let weight = 0.5 * (list[(k + 1).min(list.len() - 1)] - list[k.saturating_sub(1)]);
            let (damping, mass) = self.at(*frequency);
            let table = [&coefficients.damping[k], &coefficients.added_mass[k]]
                .map(|own| own.pick(&self.places));
            let means = table.each_ref().map(Matrix::symmetric);
            for i in 0..count {
                for j in 0..count {
                    let part = 1.0 / (scale[i] * scale[j]).sqrt();
                    let [b, a] = means.each_ref().map(|own| own[(i, j)]);
                    let less = part * (damping[(i, j)] - b);
                    let more = part * (mass[(i, j)] - a) * frequency.min(pace);
                    sum += weight * less * less;
                    whole += weight * part * part * b * b;
                    own.damping = own.damping.max(less.abs());
                    own.added_mass = own.added_mass.max(more.abs());
                    own.skew = own.skew.max(part * (table[0][(i, j)] - table[0][(j, i)]).abs());
                }
            }
        }
        own.mean = if whole > 0.0 { (sum / whole).sqrt() } else { 0.0 };
        own.kernel = self.compare_kernel(coefficients, &scale);
        own
    }

    fn compare_kernel(&self, coefficients: &Coefficients, scale: &[f64]) -> f64 {
        // From much less than the shortest wave to several of the longest strong
        // ones.
        let last = coefficients.frequencies.last().copied().unwrap_or(1.0);
        let (step, count) = (0.5 / last, 400);
        let kernel = Kernel::new(coefficients, &self.places);
        let (mut most, mut worst) = (0.0_f64, 0.0_f64);
        for (k, own) in self.response(step, count).iter().enumerate() {
            let table = kernel.at(real(k) * step).symmetric();
            for i in 0..scale.len() {
                for j in 0..scale.len() {
                    let part = 1.0 / (scale[i] * scale[j]).sqrt();
                    most = most.max((table[(i, j)] * part).abs());
                    worst = worst.max((table[(i, j)] - own[(i, j)]).abs() * part);
                }
            }
        }
        if most > 0.0 { worst / most } else { 0.0 }
    }
}

/// The matrix `exp(own)`.
fn exponential(own: &Matrix) -> Matrix {
    let count = own.rows();
    let size = own.largest() * real(count);
    let halves = if size > 0.25 { libm::ceil(libm::log2(size / 0.25)) } else { 0.0 };
    let own = own.scaled(libm::exp2(-halves));
    let mut sum = Matrix::zeros(count, count);
    for k in 0..count {
        sum[(k, k)] = 1.0;
    }
    let mut term = sum.clone();
    for k in 1..=14 {
        term = term.product(&own).scaled(1.0 / real(k));
        sum.add(&term, 1.0);
    }
    let mut left = halves;
    while left > 0.0 {
        sum = sum.product(&sum);
        left -= 1.0;
    }
    sum
}
