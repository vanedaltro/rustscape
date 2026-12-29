//! Shows that fractions give out no energy, or changes them until they do not.
//!
//! The largest gain over all frequencies is found from the eigenvalues of a
//! Hamiltonian matrix (Boyd and Balakrishnan 1990; Bruinsma and Steinbuch 1990).
//! Where it is above one, residues change as little as possible, measured by the
//! energy of the difference in time (Grivet-Talocia 2004).

use rustscape_analysis::eigenvalues;
use rustscape_solve::Complex;

use crate::fit::{Fractions, basis, residue};
use crate::least::Triangle;
use crate::matrix::{Gain, Matrix, ZERO, number};

/// The largest gain that is allowed. Its distance from one is far more than the
/// rounding of a gain, so nothing that is above one can pass.
const LEVEL: f64 = 1.0 - 1e-7;

/// Changes residues until no gain is above one. Gives up if that takes long, or as
/// soon as they are not `good` any more.
pub(crate) fn enforce(
    mut own: Fractions,
    symmetric: bool,
    good: impl Fn(&Fractions) -> bool,
) -> Option<Fractions> {
    for _ in 0..60 {
        let peaks = violations(&own)?;
        let worst = peaks.iter().map(|peak| peak.1.size).fold(0.0, f64::max);
        // A last step by a common factor costs no more than this.
        if worst < 1.0 + 1e-5 {
            let factor = if worst > LEVEL { (LEVEL - 2e-7) / worst } else { 1.0 };
            own.direct = own.direct.scaled(factor);
            own.residues = own.residues.into_iter().map(|own| own.scaled(factor)).collect();
            if symmetric {
                // The mean with the exchanged matrix has no larger gain.
                own.direct = own.direct.symmetric();
                own.residues = own.residues.iter().map(Matrix::symmetric).collect();
            }
            return violations(&own)?.is_empty().then_some(own);
        }
        change(&mut own, &peaks);
        if !good(&own) {
            return None;
        }
    }
    None
}

/// The frequencies between which the largest gain can cross `level`, from small to
/// large. There can be some too many, but none too few.
fn crossings(own: &Fractions, level: f64) -> Option<Vec<f64>> {
    let (count, ports) = (own.order(), own.direct.rows());
    let states = count * ports;
    // With R = D'D - g^2 and S = DD' - g^2, the matrix is
    // [A - B R^-1 D' C, -g B R^-1 B'; g C' S^-1 C, -A' + C' D R^-1 B'].
    let direct = &own.direct;
    let square = Matrix::diagonal(&vec![Complex::from(level * level); ports]);
    let one = Matrix::diagonal(&vec![Complex::from(1.0); ports]);
    let inner = direct.transpose().times(direct).minus(&square).solve(&one)?;
    let outer = direct.times(&direct.transpose()).minus(&square).solve(&one)?;
    let mut a = Matrix::zeros(states, states);
    let mut b = Matrix::zeros(states, ports);
    let mut c = Matrix::zeros(ports, states);
    for j in 0..ports {
        let mut at = j * count;
        for (pole, residues) in own.poles.iter().zip(&own.residues) {
            let pair = pole.im > 0.0;
            a[(at, at)] = Complex::from(pole.re);
            b[(at, j)] = Complex::from(if pair { 2.0 } else { 1.0 });
            for i in 0..ports {
                c[(i, at)] = Complex::from(residues[(i, j)].re);
            }
            if pair {
                a[(at + 1, at + 1)] = Complex::from(pole.re);
                a[(at, at + 1)] = Complex::from(pole.im);
                a[(at + 1, at)] = Complex::from(-pole.im);
                for i in 0..ports {
                    c[(i, at + 1)] = Complex::from(residues[(i, j)].im);
                }
            }
            at += if pair { 2 } else { 1 };
        }
    }
    let scaled = b.times(&inner);
    let corner = a.minus(&scaled.times(&direct.transpose()).times(&c));
    let right = scaled.times(&b.transpose()).scaled(-level);
    let below = c.transpose().times(&outer).times(&c).scaled(level);
    let mut all = rustscape_analysis::Matrix::zeros(2 * states, 2 * states);
    for i in 0..states {
        for j in 0..states {
            all[(i, j)] = corner[(i, j)].re;
            all[(i, states + j)] = right[(i, j)].re;
            all[(states + i, j)] = below[(i, j)].re;
            all[(states + i, states + j)] = -corner[(j, i)].re;
        }
    }
    let mut found: Vec<f64> = eigenvalues(&all)?
        .into_iter()
        .filter(|own| own.im >= 0.0 && own.re.abs() <= 1e-6 * (1.0 + own.im))
        .map(|own| own.im)
        .collect();
    found.sort_by(f64::total_cmp);
    Some(found)
}

/// The places where the gain is above [`LEVEL`], with the highest in each part of the
/// frequencies. Between two crossings, the gain is on one side of the level.
fn violations(own: &Fractions) -> Option<Vec<(f64, Gain)>> {
    let gain = |place: f64| own.at(place).gain();
    if own.poles.is_empty() {
        let gain = own.direct.gain();
        return Some(if gain.size > LEVEL { vec![(0.0, gain)] } else { Vec::new() });
    }
    let mut edges = vec![0.0];
    edges.extend(crossings(own, LEVEL)?);
    let last = edges[edges.len() - 1];
    // Behind the last crossing the gain goes to that of the constant part.
    edges.push(2.0 * last + 1.0);
    let mut peaks = Vec::new();
    for pair in edges.windows(2) {
        let (low, high) = (pair[0], pair[1]);
        let middle = f64::midpoint(low, high);
        if gain(middle).size <= LEVEL && gain(low).size <= LEVEL {
            continue;
        }
        peaks.push(highest(&gain, low, high));
    }
    Some(peaks.into_iter().filter(|peak| peak.1.size > LEVEL).collect())
}

/// The highest gain between two frequencies, from points and then by thirds.
fn highest(gain: &impl Fn(f64) -> Gain, low: f64, high: f64) -> (f64, Gain) {
    const POINTS: usize = 24;
    let at = |k: usize| low + (high - low) * number(k) / number(POINTS);
    let mut best = (low, gain(low));
    let mut place = 0;
    for k in 1..=POINTS {
        let own = gain(at(k));
        if own.size > best.1.size {
            best = (at(k), own);
            place = k;
        }
    }
    let (mut from, mut to) = (at(place.saturating_sub(1)), at((place + 1).min(POINTS)));
    for _ in 0..25 {
        let (a, b) = (from + (to - from) / 3.0, to - (to - from) / 3.0);
        let (x, y) = (gain(a), gain(b));
        if x.size > y.size {
            to = b;
            if x.size > best.1.size {
                best = (a, x);
            }
        } else {
            from = a;
            if y.size > best.1.size {
                best = (b, y);
            }
        }
    }
    best
}

/// The energy in time of each product of two basis fractions.
fn energies(poles: &[Complex]) -> Vec<Vec<f64>> {
    let j = Complex::new(0.0, 1.0);
    let mut parts: Vec<Vec<(Complex, Complex)>> = Vec::new();
    for pole in poles {
        let one = Complex::from(1.0);
        if pole.im > 0.0 {
            parts.push(vec![(one, *pole), (one, pole.conj())]);
            parts.push(vec![(j, *pole), (-j, pole.conj())]);
        } else {
            parts.push(vec![(one, *pole)]);
        }
    }
    let product = |x: &[(Complex, Complex)], y: &[(Complex, Complex)]| {
        let mut sum = ZERO;
        for (a, p) in x {
            for (b, q) in y {
                sum -= *a * b.conj() / (*p + q.conj());
            }
        }
        sum.re
    };
    parts.iter().map(|x| parts.iter().map(|y| product(x, y)).collect()).collect()
}

/// The triangle `L` with `L L' = own`, for a matrix that may be close to singular.
fn triangle(own: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let count = own.len();
    let mut l = vec![vec![0.0; count]; count];
    for j in 0..count {
        let rest = own[j][j] - l[j].iter().map(|x| x * x).sum::<f64>();
        let root = rest.max(1e-12 * own[j][j]).sqrt();
        for i in j..count {
            let sum: f64 = l[i].iter().zip(&l[j]).map(|(a, b)| a * b).sum();
            l[i][j] = if i == j { root } else { (own[i][j] - sum) / root };
        }
    }
    l
}

/// The least change that brings all peaks below one, to first order.
fn change(own: &mut Fractions, peaks: &[(f64, Gain)]) {
    let ports = own.direct.rows();
    let l = triangle(&energies(&own.poles));
    let count = l.len();
    // For each peak, the slope of the gain by every number, in terms of numbers
    // whose squares add up to the energy.
    let mut slopes = Vec::new();
    let mut steps = Vec::new();
    for (place, gain) in peaks {
        let basis = basis(&own.poles, Complex::new(0.0, *place));
        let mut row = Vec::with_capacity(ports * ports * count);
        for out in &gain.output {
            for into in &gain.input {
                let factor = out.conj() * *into;
                let mut part: Vec<f64> = basis.iter().map(|own| (factor * *own).re).collect();
                for k in 0..count {
                    let sum: f64 = (0..k).map(|j| l[k][j] * part[j]).sum();
                    part[k] = (part[k] - sum) / l[k][k];
                }
                row.extend(part);
            }
        }
        slopes.push(row);
        steps.push(-(1.02 * (gain.size - 1.0) + 2e-6));
    }
    // The shortest solution is a sum of the slopes.
    let mixed: Vec<Vec<f64>> = slopes
        .iter()
        .map(|a| slopes.iter().map(|b| a.iter().zip(b).map(|(x, y)| x * y).sum()).collect())
        .collect();
    let factors = Triangle::new(mixed).solve(steps);
    let mut numbers = vec![0.0; ports * ports * count];
    for (factor, row) in factors.iter().zip(&slopes) {
        numbers.iter_mut().zip(row).for_each(|(sum, own)| *sum += factor * own);
    }
    for i in 0..ports {
        for j in 0..ports {
            let mut part = numbers[(i * ports + j) * count..][..count].to_vec();
            for k in (0..count).rev() {
                let sum: f64 = (k + 1..count).map(|m| l[m][k] * part[m]).sum();
                part[k] = (part[k] - sum) / l[k][k];
            }
            for (matrix, value) in own.residues.iter_mut().zip(residue(&own.poles, &part)) {
                matrix[(i, j)] += value;
            }
        }
    }
}
