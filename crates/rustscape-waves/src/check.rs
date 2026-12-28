//! Finds values that no body can have.

use std::fmt;
use std::ops::Range;

use rustscape_ir::Diagnostic;

use crate::coefficients::{Coefficients, mix as between};
use crate::numbers::{Complex, Matrix, eigen, real};
use crate::unusable;

/// Differences below this part of the largest value are not reported.
const NOISE: f64 = 0.01;
/// How far from its transposed one a matrix may be.
const SKEW: f64 = 0.02;
/// How much damping may be left at the ends of the table.
const REST: f64 = 0.05;
/// Motions with less than this part of the largest damping of their kind of the
/// same body cause no waves, such as the yaw of a round body.
const STILL: f64 = 1e-4;
/// The same for all bodies together. A small body beside a large one makes small
/// waves, but its own motion depends on them.
const NOTHING: f64 = 1e-6;
/// The widest false band, as a part of its frequency to each side.
const WIDEST: f64 = 0.12;

/// A range of frequencies in rad/s.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    /// The lowest frequency.
    pub from: f64,
    /// The highest frequency.
    pub to: f64,
}

/// What is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    /// A value is infinite or not a number.
    NotFinite,
    /// The damping of a motion is below zero, so the water would give energy.
    NegativeDamping,
    /// The damping of several motions together would give energy.
    GivesEnergy,
    /// The values jump in a narrow band and go on as before after it. The usual
    /// cause are the irregular frequencies of the method of the solver.
    FalseBand,
    /// The damping has not fallen to zero at the last frequency.
    EndsEarly,
    /// The damping is not yet close to zero at the first frequency.
    BeginsLate,
    /// The force of one motion on another is not the same the other way round.
    NotSymmetric,
}

/// One thing that is wrong with coefficients.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    /// What it is.
    pub kind: Kind,
    /// The row: six for each body.
    pub row: usize,
    /// The column.
    pub column: usize,
    /// Where.
    pub band: Band,
    /// How large it is, as a part of the largest value.
    pub size: f64,
    /// The sentence that says all this with the names of body and motion.
    pub text: String,
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// Coefficients in which bands were replaced.
#[derive(Debug, Clone, PartialEq)]
pub struct Repair {
    /// The coefficients after it.
    pub coefficients: Coefficients,
    /// What was replaced.
    pub replaced: Vec<Finding>,
    /// What is still wrong, and cannot be repaired.
    pub left: Vec<Finding>,
}

impl Coefficients {
    /// Reports what is wrong with the coefficients. It changes nothing.
    #[must_use]
    pub fn check(&self) -> Vec<Finding> {
        let mut own = Vec::new();
        self.check_finite(&mut own);
        let moving = self.moving();
        let scale = self.scales();
        for place in &moving {
            self.check_motion(*place, scale[*place], &mut own);
        }
        self.check_pairs(&moving, &scale, &mut own);
        self.check_energy(&moving, &scale, &mut own);
        own
    }

    /// The largest damping of each motion.
    pub(crate) fn scales(&self) -> Vec<f64> {
        let largest = |place: usize| {
            Self::series(&self.damping, place, place)
                .into_iter()
                .filter(|own| own.is_finite())
                .fold(0.0, |most: f64, own| most.max(own.abs()))
        };
        (0..6 * self.bodies.len()).map(largest).collect()
    }

    /// The frequency at which some motions together have the most damping.
    pub(crate) fn pace(&self, places: &[usize]) -> f64 {
        let scale = self.scales();
        let sum = |k: usize| -> f64 {
            let part =
                |own: &usize| self.damping[k][(*own, *own)] / scale[*own].max(f64::MIN_POSITIVE);
            places.iter().map(part).sum()
        };
        let most = (0..self.frequencies.len()).max_by(|a, b| sum(*a).total_cmp(&sum(*b)));
        most.map_or(1.0, |k| self.frequencies[k])
    }

    /// The motions that cause waves.
    pub(crate) fn moving(&self) -> Vec<usize> {
        let scale = self.scales();
        // Forces and moments have different units.
        let most = |body: Option<usize>, turns: bool| {
            let own = scale.iter().enumerate().filter(|(place, _)| {
                (place % 6 >= 3) == turns && body.is_none_or(|own| own == place / 6)
            });
            own.fold(0.0, |most: f64, own| most.max(*own.1))
        };
        (0..scale.len())
            .filter(|place| {
                let turns = place % 6 >= 3;
                let limit = most(Some(place / 6), turns) * STILL;
                scale[*place] > limit.max(most(None, turns) * NOTHING)
            })
            .collect()
    }

    fn band(&self, from: usize, to: usize) -> Band {
        Band { from: self.frequencies[from], to: self.frequencies[to] }
    }

    fn check_finite(&self, own: &mut Vec<Finding>) {
        let count = 6 * self.bodies.len();
        for row in 0..count {
            let tables = [&self.added_mass, &self.damping];
            let wrong = |k: usize| {
                let table = |own: &&Vec<Matrix>| own[k].row(row).iter().all(|own| own.is_finite());
                let wave = |own: &Vec<Vec<Complex>>| {
                    own[row][k].re.is_finite() && own[row][k].im.is_finite()
                };
                !(tables.iter().all(table) && self.excitation.iter().all(wave))
            };
            for (from, to) in runs(self.frequencies.len(), 0, wrong) {
                let band = self.band(from, to);
                let text = format!("{}: values {} are not numbers", self.name(row), band.words());
                own.push(Finding {
                    kind: Kind::NotFinite,
                    row,
                    column: row,
                    band,
                    size: 1.0,
                    text,
                });
            }
        }
    }

    fn check_motion(&self, place: usize, scale: f64, own: &mut Vec<Finding>) {
        let damping = Self::series(&self.damping, place, place);
        let mass = Self::series(&self.added_mass, place, place);
        let name = self.name(place);
        let mut add = |kind, band: Band, size: f64, text: String| {
            own.push(Finding { kind, row: place, column: place, band, size, text });
        };
        for (from, to) in runs(damping.len(), 2, |k| damping[k] < -1e-3 * scale) {
            let band = self.band(from, to);
            let size = damping[from..=to].iter().fold(0.0, |most: f64, own| most.max(-own)) / scale;
            let text = format!(
                "{name}: the damping is below zero {} (down to {:.1} % of its largest value)",
                band.words(),
                -100.0 * size
            );
            add(Kind::NegativeDamping, band, size, text);
        }
        // Values that are not numbers have their own finding.
        let good: Vec<usize> =
            (0..mass.len()).filter(|k| mass[*k].is_finite() && damping[*k].is_finite()).collect();
        let pick = |list: &[f64]| -> Vec<f64> { good.iter().map(|k| list[*k]).collect() };
        let places = pick(&self.frequencies);
        let mut bands = false_bands(&places, &pick(&damping));
        bands.extend(false_bands(&places, &pick(&mass)));
        let bands =
            bands.into_iter().map(|(from, to, size)| (good[from], good[to], size)).collect();
        for (from, to, size) in joined(bands) {
            let band = self.band(from, to);
            let text = format!(
                "{name}: a false band {}: the values leave the curve beside it by up to \
                 {:.1} % of the largest one, as they do near an irregular frequency",
                band.words(),
                100.0 * size
            );
            add(Kind::FalseBand, band, size, text);
        }
        let end = self.frequencies.len() - 1;
        let last = damping[end].abs() / scale;
        if last > REST {
            let text = format!(
                "{name}: the table ends too early: at its last frequency {:.3} rad/s the damping \
                 still has {:.1} % of its largest value",
                self.frequencies[end],
                100.0 * last
            );
            add(Kind::EndsEarly, self.band(end, end), last, text);
        }
        let first = damping[0].abs() / scale;
        if first > REST {
            let text = format!(
                "{name}: the table begins too late: at its first frequency {:.3} rad/s the damping \
                 already has {:.1} % of its largest value",
                self.frequencies[0],
                100.0 * first
            );
            add(Kind::BeginsLate, self.band(0, 0), first, text);
        }
    }

    fn check_pairs(&self, moving: &[usize], scale: &[f64], own: &mut Vec<Finding>) {
        let mass: Vec<f64> = (0..scale.len())
            .map(|k| {
                let list = Self::series(&self.added_mass, k, k);
                list.iter().fold(0.0, |most: f64, own| most.max(own.abs()))
            })
            .collect();
        for (index, row) in moving.iter().enumerate() {
            for column in &moving[..index] {
                let part = |list: &[Matrix], scale: &[f64], k: usize| {
                    let gap = list[k][(*row, *column)] - list[k][(*column, *row)];
                    gap.abs() / (scale[*row] * scale[*column]).sqrt()
                };
                let size =
                    |k: usize| part(&self.added_mass, &mass, k).max(part(&self.damping, scale, k));
                let found = runs(self.frequencies.len(), usize::MAX, |k| size(k) > SKEW);
                for (from, to) in found {
                    let band = self.band(from, to);
                    let most = (from..=to).map(size).fold(0.0, f64::max);
                    let text = format!(
                        "{} and {}: the matrices are not symmetric {}: the two values \
                         differ by up to {:.1} %",
                        self.name(*column),
                        self.name(*row),
                        band.words(),
                        100.0 * most
                    );
                    own.push(Finding {
                        kind: Kind::NotSymmetric,
                        row: *row,
                        column: *column,
                        band,
                        size: most,
                        text,
                    });
                }
            }
        }
    }

    /// Damping matrices whose motions are each good, but not together.
    fn check_energy(&self, moving: &[usize], scale: &[f64], own: &mut Vec<Finding>) {
        let count = moving.len();
        let worst: Vec<(f64, usize)> = self
            .damping
            .iter()
            .map(|table| {
                let mut part = Matrix::zeros(count, count);
                for (i, a) in moving.iter().enumerate() {
                    for (j, b) in moving.iter().enumerate() {
                        part[(i, j)] = f64::midpoint(table[(*a, *b)], table[(*b, *a)])
                            / (scale[*a] * scale[*b]).sqrt();
                    }
                }
                let (values, vectors) = eigen(&part);
                let least = (0..count).min_by(|a, b| values[*a].total_cmp(&values[*b]));
                let Some(least) = least else { return (0.0, 0) };
                let size = |k: &usize| vectors[(*k, least)].abs();
                let most = (0..count).max_by(|a, b| size(a).total_cmp(&size(b)));
                (-values[least], moving[most.unwrap_or(0)])
            })
            .collect();
        for (from, to) in runs(worst.len(), 0, |k| worst[k].0 > SKEW) {
            let band = self.band(from, to);
            let (size, place) =
                worst[from..=to].iter().fold((0.0, 0), |a, b| if b.0 > a.0 { *b } else { a });
            // Motions that give out energy alone have their own findings.
            let known = |frequency: &f64| {
                own.iter().any(|own| {
                    own.kind == Kind::NegativeDamping
                        && (own.band.from..=own.band.to).contains(frequency)
                })
            };
            if self.frequencies[from..=to].iter().all(known) {
                continue;
            }
            let text = format!(
                "{} together with other motions: the damping gives out energy {} (by up \
                 to {:.1} % of its largest value)",
                self.name(place),
                band.words(),
                100.0 * size
            );
            own.push(Finding {
                kind: Kind::GivesEnergy,
                row: place,
                column: place,
                band,
                size,
                text,
            });
        }
    }

    /// Replaces the bands of findings by straight lines between the values
    /// beside them: added mass, damping and wave forces of the motion of each
    /// finding. If a band reaches to an end of the table, the frequencies there
    /// are left out, for all motions. Only [`Kind::NotFinite`],
    /// [`Kind::NegativeDamping`] and [`Kind::FalseBand`] can be repaired.
    ///
    /// The values in a band are lost, so the solver should compute them again if
    /// that is possible.
    ///
    /// # Errors
    /// Fails if fewer than two frequencies are left.
    pub fn repair(&self, findings: &[Finding]) -> Result<Repair, Diagnostic> {
        let mut own = self.clone();
        let line = [Kind::NotFinite, Kind::NegativeDamping, Kind::FalseBand];
        let (replaced, left): (Vec<_>, Vec<_>) =
            findings.iter().cloned().partition(|own| line.contains(&own.kind));
        let count = self.frequencies.len();
        let (mut first, mut last) = (0, count);
        for finding in &replaced {
            // Bands that touch each other are one gap.
            let (mut from, mut to) = (finding.band.from, finding.band.to);
            loop {
                let old = (from, to);
                for other in replaced.iter().filter(|own| own.row == finding.row) {
                    if other.band.from <= to && from <= other.band.to {
                        (from, to) = (from.min(other.band.from), to.max(other.band.to));
                    }
                }
                #[allow(clippy::float_cmp)]
                if old == (from, to) {
                    break;
                }
            }
            let before = self.frequencies.partition_point(|own| *own < from);
            let after = self.frequencies.partition_point(|own| *own <= to);
            if before == 0 {
                first = first.max(after);
            } else if after == count {
                last = last.min(before);
            } else {
                own.draw_line(self, finding.row, before - 1, after);
            }
        }
        if first + 2 > last {
            return Err(unusable("the table has too few good frequencies to repair it"));
        }
        Ok(Repair { coefficients: own.cut(first..last), replaced, left })
    }

    /// The same with some of the frequencies only.
    fn cut(mut self, range: Range<usize>) -> Self {
        self.frequencies = self.frequencies[range.clone()].to_vec();
        self.added_mass = self.added_mass[range.clone()].to_vec();
        self.damping = self.damping[range.clone()].to_vec();
        let forces = self.excitation.iter_mut().chain(self.froude_krylov.iter_mut().flatten());
        for row in forces.flatten() {
            *row = row[range.clone()].to_vec();
        }
        self
    }

    /// The same table without the frequencies above one.
    ///
    /// # Errors
    /// Fails if fewer than two frequencies are left.
    pub fn until(&self, frequency: f64) -> Result<Self, Diagnostic> {
        match self.frequencies.partition_point(|own| *own <= frequency) {
            0 | 1 => Err(unusable("the table needs at least two frequencies")),
            count => Ok(self.clone().cut(0..count)),
        }
    }

    fn draw_line(&mut self, old: &Self, row: usize, before: usize, after: usize) {
        let list = &old.frequencies;
        for k in before + 1..after {
            let part = (list[k] - list[before]) / (list[after] - list[before]);
            let mix = |a: f64, b: f64| a * (1.0 - part) + b * part;
            for (new, list) in
                [(&mut self.added_mass, &old.added_mass), (&mut self.damping, &old.damping)]
            {
                for other in 0..6 * old.bodies.len() {
                    for at in [(row, other), (other, row)] {
                        new[k][at] = mix(list[before][at], list[after][at]);
                    }
                }
            }
            for heading in 0..old.directions.len() {
                // The way of the wave to the body turns the force quickly.
                let way = |k: usize| old.way(row / 6, list[k], old.directions[heading]);
                let forces = &old.excitation[heading][row];
                let [a, b] = [before, after].map(|k| forces[k] * Complex::polar(1.0, way(k)));
                let own = between(a, b, part, old.turn(row / 6, heading, before, after));
                self.excitation[heading][row][k] = own * Complex::polar(1.0, -way(k));
            }
        }
    }
}

impl Band {
    fn words(&self) -> String {
        if self.from < self.to {
            format!("between {:.3} and {:.3} rad/s", self.from, self.to)
        } else {
            format!("at {:.3} rad/s", self.from)
        }
    }
}

/// The first and last places of runs in which something is true. Runs with at
/// most `gap` places between them are one.
fn runs(count: usize, gap: usize, bad: impl Fn(usize) -> bool) -> Vec<(usize, usize)> {
    let mut own: Vec<(usize, usize)> = Vec::new();
    for k in (0..count).filter(|k| bad(*k)) {
        match own.last_mut() {
            Some(last) if k - last.1 - 1 <= gap => last.1 = k,
            _ => own.push((k, k)),
        }
    }
    own
}

fn joined(mut bands: Vec<(usize, usize, f64)>) -> Vec<(usize, usize, f64)> {
    bands.sort_by_key(|own| own.0);
    let mut own: Vec<(usize, usize, f64)> = Vec::new();
    for (from, to, size) in bands {
        match own.last_mut() {
            Some(last) if from <= last.1 + 1 => {
                last.1 = last.1.max(to);
                last.2 = last.2.max(size);
            }
            _ => own.push((from, to, size)),
        }
    }
    own
}

/// Bands in which a curve leaves its way and comes back, with how far.
///
/// The median of the values around each place shows where to look: it is close
/// to the value on a smooth curve, and does not follow a narrow band. A cubic
/// curve through values on both sides of the band then has to meet the others
/// there, and miss those inside. Waves that go to and fro between two bodies
/// also make a curve go up and down, but on both sides as well.
fn false_bands(places: &[f64], values: &[f64]) -> Vec<(usize, usize, f64)> {
    let most = values.iter().fold(0.0, |most: f64, own| most.max(own.abs()));
    let limit = NOISE * most;
    let away = |k: usize| {
        let half = WIDEST * places[k];
        let from = places.partition_point(|own| *own < places[k] - half);
        let to = places.partition_point(|own| *own <= places[k] + half);
        let side = (k - from).min(to - 1 - k);
        let mut near = values[k - side..=k + side].to_vec();
        near.sort_by(f64::total_cmp);
        if side < 2 { 0.0 } else { (values[k] - near[side]).abs() }
    };
    let mut own = Vec::new();
    for (from, to) in runs(values.len(), 2, |k| away(k) > 0.5 * limit) {
        let middle = f64::midpoint(places[from], places[to]);
        let first = places.partition_point(|own| *own < middle * (1.0 - WIDEST));
        let last = places.partition_point(|own| *own <= middle * (1.0 + WIDEST));
        let mut best: Option<(usize, usize, f64, f64)> = None;
        for left in first..=from {
            for right in to..last {
                let count = right - left + 1;
                let side = (count / 2).max(3);
                let (Some(start), end) = (left.checked_sub(side + 1), right + side + 1) else {
                    continue;
                };
                if end >= values.len() {
                    break;
                }
                let knots = [start, left - 1, right + 1, end];
                let miss = |k: usize| (values[k] - cubic(places, values, knots, places[k])).abs();
                let inside = (left..=right).map(miss).fold(0.0, f64::max);
                let outside = (start..left).chain(right + 1..end).map(miss).fold(0.0, f64::max);
                // The narrowest of the good ones.
                let score = (outside + 0.03 * inside) * real(count);
                if inside > limit
                    && outside < 0.15 * inside
                    && best.is_none_or(|own| score / inside < own.3)
                {
                    best = Some((left, right, inside, score / inside));
                }
            }
        }
        own.extend(best.map(|(left, right, size, _)| (left, right, size / most)));
    }
    own
}

/// The value of the cubic curve through four places.
fn cubic(places: &[f64], values: &[f64], knots: [usize; 4], at: f64) -> f64 {
    let term = |k: &usize| {
        let others = knots.iter().filter(|own| *own != k);
        let factor = |own: &usize| (at - places[*own]) / (places[*k] - places[*own]);
        values[*k] * others.map(factor).product::<f64>()
    };
    knots.iter().map(term).sum()
}
