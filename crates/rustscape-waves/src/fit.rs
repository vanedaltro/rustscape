//! Finds a [`Memory`] whose damping and added mass are those of a table.
//!
//! The states are of two kinds. Those of the first kind lose energy with the
//! rates `a*a`, and only they feel the bodies. Those of the second kind lose
//! none, and a matrix `N` joins the two kinds as springs join masses:
//!
//! ```text
//! A = | -diag(a*a)  -transpose(N) |      B = | transpose(N)*Y |
//!     |  N               0        |          |       0        |
//! ```
//!
//! The energy of such a system falls by the losses only, for all values of `a`,
//! `N` and `Y`: this is what makes a fit passive, and no condition has to be
//! kept while it runs. It also has the same force of one motion on another in
//! both directions, and its damping is zero at frequency zero, as that of water
//! is. `N` is a triangle, since other elements would describe the same systems
//! again.
//!
//! The fit begins with one pair of states and adds the pair that explains most
//! of what is left, until the error is small enough. After each step all values
//! are improved together by the method of Levenberg and Marquardt.

use crate::coefficients::Coefficients;
use crate::memory::{Errors, FitOptions, Memory};
use crate::numbers::{Complex, Matrix, eigen, real, solve};

/// The most frequencies that a fit looks at.
const POINTS: usize = 100;
/// The weight of the added mass. The damping alone decides about the memory of
/// real water, and the two contradict each other in many tables by some
/// percent, for which the damping is the better source.
const TRUST: f64 = 0.2;
/// The number of frequencies above the table.
const ABOVE: usize = 16;
/// Motions that act on each other by less than this part are fitted apart.
const APART: f64 = 1e-3;

pub(crate) fn fit(coefficients: &Coefficients, places: &[usize], options: &FitOptions) -> Memory {
    let moving = coefficients.moving();
    let scale = coefficients.scales();
    let last = coefficients.frequencies.len() - 1;
    let mut infinite = coefficients
        .added_mass_infinite
        .as_ref()
        .map_or_else(|| coefficients.added_mass[last].pick(places), |own| own.pick(places));
    let mut parts = Vec::new();
    for group in groups(coefficients, places, &moving, &scale) {
        let own: Vec<usize> = group.iter().map(|k| places[*k]).collect();
        let part = search(coefficients, &own, &scale, options);
        for (i, a) in group.iter().enumerate() {
            for (j, b) in group.iter().enumerate() {
                infinite[(*a, *b)] = part.added_mass_infinite[(i, j)];
            }
        }
        parts.push((group, part));
    }
    let count = parts.iter().map(|own| own.1.states()).sum();
    let (mut state, mut input) = (Matrix::zeros(count, count), Matrix::zeros(count, places.len()));
    let mut start = 0;
    for (group, part) in parts {
        for i in 0..part.states() {
            for j in 0..part.states() {
                state[(start + i, start + j)] = part.state[(i, j)];
            }
            for (j, column) in group.iter().enumerate() {
                input[(start + i, *column)] = part.input[(i, j)];
            }
        }
        start += part.states();
    }
    Memory {
        places: places.to_vec(),
        state,
        input,
        added_mass_infinite: infinite.symmetric(),
        errors: Errors::default(),
        reached: false,
    }
}

/// Motions that act on each other, as numbers in the list of places.
fn groups(
    coefficients: &Coefficients,
    places: &[usize],
    moving: &[usize],
    scale: &[f64],
) -> Vec<Vec<usize>> {
    let act = |a: usize, b: usize| {
        let limit = APART * (scale[a] * scale[b]).sqrt();
        let more = |own: &Matrix| own[(a, b)].abs().max(own[(b, a)].abs()) > limit;
        coefficients.damping.iter().any(more)
    };
    let mut left: Vec<usize> = (0..places.len()).filter(|k| moving.contains(&places[*k])).collect();
    let mut own = Vec::new();
    while let Some(first) = left.first().copied() {
        left.remove(0);
        let mut group = vec![first];
        let mut next = 0;
        while next < group.len() {
            let from = group[next];
            let (near, far) = left.iter().partition(|k| act(places[from], places[**k]));
            group.extend::<Vec<usize>>(near);
            left = far;
            next += 1;
        }
        group.sort_unstable();
        own.push(group);
    }
    own
}

/// What the fit should give, in units in which all numbers are close to one.
struct Target {
    width: usize,
    /// The unit of frequency.
    pace: f64,
    /// The units of the motions.
    units: Vec<f64>,
    frequencies: Vec<f64>,
    /// The root of the weight of the damping and of the added mass.
    weights: Vec<[f64; 2]>,
    /// Damping, and added mass times frequency.
    values: Vec<Vec<Complex>>,
    /// The square of all of them with their weights.
    whole: f64,
    keep: bool,
}

impl Target {
    fn new(own: &Coefficients, places: &[usize], scale: &[f64], keep: bool) -> Self {
        let width = places.len();
        let units: Vec<f64> = places.iter().map(|k| scale[*k].sqrt()).collect();
        let table = &own.frequencies;
        let picked = pick(table);
        let pace = own.pace(places);
        let zero = Matrix::zeros(width, width);
        let limit = match &own.added_mass_infinite {
            Some(own) if keep => own.pick(places),
            _ => zero,
        };
        let (mut frequencies, mut weights, mut values) = (Vec::new(), Vec::new(), Vec::new());
        for (index, k) in picked.iter().enumerate() {
            let before = table[picked[index.saturating_sub(1)]];
            let after = table[picked[(index + 1).min(picked.len() - 1)]];
            let weight = (0.5 * (after - before) / pace).sqrt();
            let damping = own.damping[*k].pick(places).symmetric();
            let mass = own.added_mass[*k].pick(places).symmetric();
            let mut list = Vec::new();
            for i in 0..width {
                for j in 0..=i {
                    let part = 1.0 / (units[i] * units[j]);
                    let more = (mass[(i, j)] - limit[(i, j)]) * table[*k] * part;
                    list.push(Complex::new(damping[(i, j)] * part, more));
                }
            }
            frequencies.push(table[*k] / pace);
            weights.push([weight, TRUST * weight * (pace / table[*k]).min(1.0)]);
            values.push(list);
        }
        // Above the table the damping goes on to fall. Without this, a fit could
        // do there what it likes.
        let (last, end) = (values[values.len() - 1].clone(), frequencies[frequencies.len() - 1]);
        for k in 1..=ABOVE {
            let factor = libm::exp2(2.5 * real(k) / real(ABOVE));
            let fall = 1.0 / (factor * factor * factor);
            frequencies.push(end * factor);
            weights.push([(0.05 * end * factor).sqrt(), 0.0]);
            values.push(last.iter().map(|own| Complex::new(own.re * fall, 0.0)).collect());
        }
        let mut target =
            Self { width, pace, units, frequencies, weights, values, whole: 0.0, keep };
        let all: Vec<Vec<Complex>> = target.values.clone();
        target.whole = target.flat(&all, true).iter().map(|own| own * own).sum();
        target
    }

    /// Values for each frequency as one list with weights. The part of the added
    /// mass that is the same at all frequencies is taken out.
    fn flat(&self, all: &[Vec<Complex>], free: bool) -> Vec<f64> {
        let pairs = self.width * (self.width + 1) / 2;
        let points = self.frequencies.len();
        let mut own = vec![0.0; 2 * points * pairs];
        let mut pair = 0;
        for i in 0..self.width {
            for j in 0..=i {
                let twice = if i == j { 1.0 } else { std::f64::consts::SQRT_2 };
                let place = 2 * points * pair;
                let (mut along, mut size) = (0.0, 0.0);
                for k in 0..points {
                    let line = self.weights[k][1] * self.frequencies[k];
                    let value = all[k][pair].im * self.weights[k][1];
                    own[place + 2 * k] = twice * all[k][pair].re * self.weights[k][0];
                    own[place + 2 * k + 1] = twice * value;
                    along += line * value;
                    size += line * line;
                }
                if free && !self.keep {
                    let factor = twice * along / size;
                    for k in 0..points {
                        own[place + 2 * k + 1] -= factor * self.weights[k][1] * self.frequencies[k];
                    }
                }
                pair += 1;
            }
        }
        own
    }

    /// The memory in the units of the file.
    fn memory(&self, shape: &Shape, coefficients: &Coefficients, places: &[usize]) -> Memory {
        let (state, feel) = shape.matrices();
        let mut input = Matrix::zeros(feel.rows(), self.width);
        for i in 0..feel.rows() {
            for j in 0..self.width {
                input[(i, j)] = feel[(i, j)] * self.pace.sqrt() * self.units[j];
            }
        }
        let infinite = match &coefficients.added_mass_infinite {
            Some(own) if self.keep => own.pick(places),
            _ => {
                let mut own = self.rest(shape);
                for i in 0..self.width {
                    for j in 0..self.width {
                        own[(i, j)] *= self.units[i] * self.units[j];
                    }
                }
                own
            }
        };
        let mut own = Memory {
            places: places.to_vec(),
            state: state.scaled(self.pace),
            input,
            added_mass_infinite: infinite.symmetric(),
            errors: Errors::default(),
            reached: false,
        };
        own.errors = own.compare(coefficients);
        own
    }

    /// The added mass at infinite frequency that fits best.
    fn rest(&self, shape: &Shape) -> Matrix {
        let model = shape.values(self);
        let mut own = Matrix::zeros(self.width, self.width);
        let mut pair = 0;
        for i in 0..self.width {
            for j in 0..=i {
                let (mut along, mut size) = (0.0, 0.0);
                for (k, frequency) in self.frequencies.iter().enumerate() {
                    let weight = self.weights[k][1] * self.weights[k][1];
                    along += weight * frequency * (self.values[k][pair].im - model[k][pair].im);
                    size += weight * frequency * frequency;
                }
                own[(i, j)] = along / size / self.pace;
                own[(j, i)] = own[(i, j)];
                pair += 1;
            }
        }
        own
    }
}

/// Places in the table with about equal steps, all of them if they are few.
fn pick(table: &[f64]) -> Vec<usize> {
    let last = table.len() - 1;
    if table.len() <= POINTS {
        return (0..table.len()).collect();
    }
    let step = (table[last] - table[0]) / real(POINTS - 1);
    let mut own = vec![0];
    for k in 1..last {
        if table[k] - table[own[own.len() - 1]] >= step * (1.0 - 1e-9) {
            own.push(k);
        }
    }
    own.push(last);
    own
}

/// The values that the fit changes.
#[derive(Clone)]
struct Shape {
    width: usize,
    /// The roots of the losses.
    loss: Vec<f64>,
    /// The lower triangle of `N`, row by row.
    join: Vec<Vec<f64>>,
    /// The matrix `Y`, row by row.
    feel: Vec<Vec<f64>>,
}

impl Shape {
    fn pairs(&self) -> usize {
        self.loss.len()
    }

    fn matrices(&self) -> (Matrix, Matrix) {
        let half = self.pairs();
        let (mut state, mut input) =
            (Matrix::zeros(2 * half, 2 * half), Matrix::zeros(2 * half, self.width));
        for k in 0..half {
            state[(k, k)] = -(self.loss[k] * self.loss[k]);
        }
        for (q, row) in self.join.iter().enumerate() {
            for (p, own) in row.iter().enumerate() {
                state[(half + q, p)] = *own;
                state[(p, half + q)] = -*own;
                for j in 0..self.width {
                    input[(p, j)] += own * self.feel[q][j];
                }
            }
        }
        (state, input)
    }

    fn values(&self, target: &Target) -> Vec<Vec<Complex>> {
        let (state, input) = self.matrices();
        let one = |frequency: &f64| {
            let states = solve(&state, &input, *frequency);
            self.force(&states, &input)
        };
        target.frequencies.iter().map(one).collect()
    }

    fn force(&self, states: &[Complex], input: &Matrix) -> Vec<Complex> {
        let mut own = Vec::new();
        for i in 0..self.width {
            for j in 0..=i {
                own.push((0..self.pairs()).fold(Complex::ZERO, |sum, p| {
                    sum + states[p * self.width + j].times(input[(p, i)])
                }));
            }
        }
        own
    }

    fn list(&self) -> Vec<f64> {
        let rows = self.join.iter().chain(&self.feel).flatten();
        self.loss.iter().chain(rows).copied().collect()
    }

    fn set(&mut self, list: &[f64]) {
        let own = self.loss.iter_mut().chain(self.join.iter_mut().flatten());
        for (to, from) in own.chain(self.feel.iter_mut().flatten()).zip(list) {
            *to = *from;
        }
    }

    fn residual(&self, target: &Target) -> Vec<f64> {
        let mut own = self.values(target);
        for (own, wanted) in own.iter_mut().flatten().zip(target.values.iter().flatten()) {
            *own = *own - *wanted;
        }
        target.flat(&own, true)
    }

    /// How the residual changes with each value, in the order of the list.
    fn slopes(&self, target: &Target) -> Vec<Vec<f64>> {
        let (half, width) = (self.pairs(), self.width);
        let (state, input) = self.matrices();
        let points: Vec<Vec<Complex>> =
            target.frequencies.iter().map(|own| solve(&state, &input, *own)).collect();
        // The force of two rows of states on each other, for each pair.
        let cross = |x: &[Complex], a: usize, b: usize, factor: f64| -> Vec<Complex> {
            let mut own = Vec::new();
            for i in 0..width {
                for j in 0..=i {
                    own.push((x[a * width + i] * x[b * width + j]).times(factor));
                }
            }
            own
        };
        let add = |own: &mut Vec<Complex>, more: Vec<Complex>| {
            for (own, more) in own.iter_mut().zip(more) {
                *own = *own + more;
            }
        };
        // The change of one element of the input matrix.
        let feel = |x: &[Complex], p: usize, column: usize, factor: f64| -> Vec<Complex> {
            let mut own = Vec::new();
            for i in 0..width {
                for j in 0..=i {
                    let mut sum = Complex::ZERO;
                    if i == column {
                        sum = sum + x[p * width + j];
                    }
                    if j == column {
                        sum = sum + x[p * width + i];
                    }
                    own.push(sum.times(factor));
                }
            }
            own
        };
        let mut own = Vec::new();
        for (p, loss) in self.loss.iter().enumerate() {
            let all: Vec<_> = points.iter().map(|x| cross(x, p, p, -2.0 * loss)).collect();
            own.push(target.flat(&all, true));
        }
        for (q, row) in self.feel.iter().enumerate() {
            for p in 0..=q {
                let one = |x: &Vec<Complex>| {
                    let mut sum = cross(x, half + q, p, -1.0);
                    add(&mut sum, cross(x, p, half + q, -1.0));
                    for (j, factor) in row.iter().enumerate() {
                        add(&mut sum, feel(x, p, j, *factor));
                    }
                    sum
                };
                let all: Vec<_> = points.iter().map(one).collect();
                own.push(target.flat(&all, true));
            }
        }
        for (q, row) in self.join.iter().enumerate() {
            for j in 0..width {
                let one = |x: &Vec<Complex>| {
                    let mut sum = vec![Complex::ZERO; width * (width + 1) / 2];
                    for (p, factor) in row[..=q].iter().enumerate() {
                        add(&mut sum, feel(x, p, j, *factor));
                    }
                    sum
                };
                let all: Vec<_> = points.iter().map(one).collect();
                own.push(target.flat(&all, true));
            }
        }
        own
    }
}

fn square(list: &[f64]) -> f64 {
    list.iter().map(|own| own * own).sum()
}

/// Fits motions that act on each other, with more and more states.
fn search(
    coefficients: &Coefficients,
    places: &[usize],
    scale: &[f64],
    options: &FitOptions,
) -> Memory {
    let target = Target::new(coefficients, places, scale, options.keep_infinite);
    let mut own = Shape { width: target.width, loss: vec![], join: vec![], feel: vec![] };
    let wanted = options.error * options.error * target.whole;
    let mut all: Vec<Memory> = Vec::new();
    loop {
        grow(&mut own, &target);
        improve(&mut own, &target, wanted);
        let memory = target.memory(&own, coefficients, places);
        let good = memory.errors.worst() <= options.error;
        all.push(memory);
        // A table with noise, or whose damping and added mass contradict each
        // other, has a rest that no number of states can explain.
        let stuck = all.len() > 4
            && all[all.len() - 1].errors.worst() > 0.9 * all[all.len() - 5].errors.worst();
        if good || stuck || 2 * own.pairs() + 2 > options.most_states {
            break;
        }
    }
    let best = all.iter().map(|own| own.errors.worst()).fold(f64::INFINITY, f64::min);
    // Of those that are about as good as the best one, the smallest.
    let limit = (1.1 * best).max(options.error);
    let place = all.iter().position(|own| own.errors.worst() <= limit).unwrap_or(0);
    all.swap_remove(place)
}

/// Adds the pair of states that explains most of what is left.
fn grow(own: &mut Shape, target: &Target) {
    let width = own.width;
    let left = own.residual(target);
    let points = target.frequencies.len();
    let last = points - ABOVE - 1;
    let (from, to) = (target.frequencies[0].max(0.05), target.frequencies[last]);
    let mut best = (0.0, 1.0, 1.0, vec![0.5; width]);
    for step in 0..24 {
        let place = from * libm::pow(to / from, real(step) / 23.0);
        for loss in [0.05, 0.15, 0.4, 1.0, 2.0] {
            // The response i*w/(place^2 - w^2 + i*w*loss*place) of a pair.
            let one = |w: &f64| {
                let below = Complex::new(place * place - w * w, w * loss * place);
                let value = Complex::new(0.0, *w) * below.inverse();
                vec![value; width * (width + 1) / 2]
            };
            let all: Vec<_> = target.frequencies.iter().map(one).collect();
            let shape = target.flat(&all, true);
            let size = square(&shape[..2 * points]);
            let mut along = Matrix::zeros(width, width);
            let mut pair = 0;
            for i in 0..width {
                for j in 0..=i {
                    let range = 2 * points * pair..2 * points * (pair + 1);
                    let sum: f64 =
                        shape[range.clone()].iter().zip(&left[range]).map(|(a, b)| a * b).sum();
                    // Both have the factor of the root of two.
                    along[(i, j)] = if i == j { -sum } else { -0.5 * sum };
                    along[(j, i)] = along[(i, j)];
                    pair += 1;
                }
            }
            let (values, vectors) = eigen(&along);
            for (k, value) in values.iter().enumerate() {
                let gain = value * value / size;
                if *value > 0.0 && gain > best.0 {
                    let root = (value / size).sqrt();
                    let feel = (0..width).map(|i| vectors[(i, k)] * root).collect();
                    best = (gain, place, loss * place, feel);
                }
            }
        }
    }
    let (_, place, loss, feel) = best;
    let mut row = vec![0.0; own.pairs()];
    row.push(place);
    own.loss.push(loss.sqrt());
    own.join.push(row);
    own.feel.push(feel.iter().map(|own| own / place).collect());
}

/// Improves all values together, and gives the square of what is left.
fn improve(own: &mut Shape, target: &Target, wanted: f64) -> f64 {
    let mut left = own.residual(target);
    let mut size = square(&left);
    let mut brake = 1e-3;
    for _ in 0..200 {
        let slopes = own.slopes(target);
        let count = slopes.len();
        let mut normal = Matrix::zeros(count, count);
        let mut down = vec![0.0; count];
        for i in 0..count {
            for j in 0..=i {
                let sum: f64 = slopes[i].iter().zip(&slopes[j]).map(|(a, b)| a * b).sum();
                normal[(i, j)] = sum;
                normal[(j, i)] = sum;
            }
            down[i] = -slopes[i].iter().zip(&left).map(|(a, b)| a * b).sum::<f64>();
        }
        let list = own.list();
        let most = (0..count).fold(0.0, |most: f64, k| most.max(normal[(k, k)]));
        let mut better = false;
        while brake < 1e8 {
            let mut braked = normal.clone();
            for k in 0..count {
                braked[(k, k)] += brake * normal[(k, k)].max(1e-6 * most);
            }
            if let Some(step) = definite(&braked, &down) {
                let mut next = own.clone();
                let moved: Vec<f64> = list.iter().zip(&step).map(|(a, b)| a + b).collect();
                next.set(&moved);
                let rest = next.residual(target);
                let now = square(&rest);
                if now < size {
                    better = now < size * (1.0 - 1e-4);
                    (*own, left, size) = (next, rest, now);
                    brake = (brake * 0.2).max(1e-12);
                    break;
                }
            }
            brake *= 5.0;
        }
        if !better || size <= 0.5 * wanted {
            break;
        }
    }
    size
}

/// Solves equations with a symmetric positive matrix.
fn definite(matrix: &Matrix, right: &[f64]) -> Option<Vec<f64>> {
    let count = right.len();
    let mut lower = Matrix::zeros(count, count);
    for i in 0..count {
        for j in 0..=i {
            let sum: f64 = lower.row(i)[..j].iter().zip(lower.row(j)).map(|(a, b)| a * b).sum();
            let rest = matrix[(i, j)] - sum;
            if i > j {
                lower[(i, j)] = rest / lower[(j, j)];
            } else if rest > 0.0 && rest.is_finite() {
                lower[(i, i)] = rest.sqrt();
            } else {
                return None;
            }
        }
    }
    let mut own = right.to_vec();
    for i in 0..count {
        let sum: f64 = (0..i).map(|j| lower[(i, j)] * own[j]).sum();
        own[i] = (own[i] - sum) / lower[(i, i)];
    }
    for i in (0..count).rev() {
        let sum: f64 = (i + 1..count).map(|j| lower[(j, i)] * own[j]).sum();
        own[i] = (own[i] - sum) / lower[(i, i)];
    }
    Some(own)
}
