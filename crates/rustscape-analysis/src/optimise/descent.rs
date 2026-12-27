//! The search with derivatives, for parameters that change continuously.
//!
//! Every step solves a quadratic problem: a model of the goal, whose curvature is
//! learnt from the slopes on the way, with straight lines for the limits (Han
//! 1977, Powell 1978). A step counts if it makes a sum of the goal and all
//! violations smaller. If the straight limits conflict, their violation is made
//! small instead (Fletcher 1985). A goal that is the largest of several numbers
//! is one more unknown above all of them, so its kinks do no harm.
//!
//! All parameters are places in their range, from 0 to 1.

use super::quadratic::{AtLeast, factor, lowest};
use crate::decompose::dot;

/// What was computed for a design: numbers, and the slopes of each by the
/// continuous parameters.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Point {
    pub values: Vec<f64>,
    pub slopes: Vec<Vec<f64>>,
}

/// What came of computing a design.
#[derive(Debug, Clone)]
pub(crate) enum Trial {
    Done(Point),
    Failed,
    Stopped,
}

/// A sum of the numbers of a point with factors.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Row {
    pub terms: Vec<(usize, f64)>,
    pub constant: f64,
}

impl Row {
    pub fn value(&self, point: &Point) -> f64 {
        self.terms.iter().fold(self.constant, |sum, (k, factor)| sum + factor * point.values[*k])
    }

    pub fn slope(&self, point: &Point, count: usize) -> Vec<f64> {
        let mut sum = vec![0.0; count];
        for (k, factor) in &self.terms {
            sum.iter_mut().zip(&point.slopes[*k]).for_each(|(own, slope)| *own += factor * slope);
        }
        sum
    }
}

/// What is searched for.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Task {
    /// The largest of these becomes as small as possible.
    pub goals: Vec<Row>,
    /// None of these may be above zero. Each is relative to its typical size.
    pub limits: Vec<Row>,
    /// How far each limit may be above zero nevertheless.
    pub tolerances: Vec<f64>,
}

impl Task {
    pub fn goal(&self, point: &Point) -> f64 {
        self.goals.iter().map(|row| row.value(point)).fold(f64::NEG_INFINITY, f64::max)
    }

    /// The largest violation beyond the tolerance of a limit, or zero.
    pub fn violation(&self, point: &Point) -> f64 {
        let over = |(row, tolerance): (&Row, &f64)| {
            let value = row.value(point);
            if value <= *tolerance { 0.0 } else { value }
        };
        self.limits.iter().zip(&self.tolerances).map(over).fold(0.0, f64::max)
    }

    /// The task to come as close as possible to keeping all limits.
    pub fn closest(&self) -> Self {
        Self { goals: self.limits.clone(), limits: Vec::new(), tolerances: Vec::new() }
    }
}

/// Why a search from one place ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    /// Nothing near is better.
    Settled,
    /// The slopes promise something better, but there is none: a kink or a jump.
    Stuck,
    /// The number of runs was used up.
    Exhausted,
    /// Somebody stopped it.
    Stopped,
}

/// Where a search from one place ended.
#[derive(Debug, Clone)]
pub(crate) struct Descent {
    pub place: Vec<f64>,
    pub point: Point,
    pub end: End,
    /// How much the goal falls for each unit by which a limit is relaxed.
    pub forces: Vec<f64>,
    /// How much each number that the goal is the largest of counts. Their sum is
    /// one.
    pub weights: Vec<f64>,
}

/// When a search ends.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Rules {
    /// The search ends when parameters change by less than this part of their
    /// range.
    pub tolerance: f64,
    /// About how exact computed numbers are, relative to their size.
    pub precision: f64,
    /// The most designs to compute.
    pub trials: usize,
}

/// The first and largest step, as a part of the range of a parameter.
const FIRST: f64 = 0.25;

/// A slope that is small compared with that at the begin of a search.
const FLAT: f64 = 1e-2;

/// How much a violation may cost at most, relative to the goal.
const DEAREST: f64 = 1e8;

/// Linear and quadratic parts of the task at one place.
struct Model {
    goals: Vec<f64>,
    goal_slopes: Vec<Vec<f64>>,
    limits: Vec<f64>,
    limit_slopes: Vec<Vec<f64>>,
}

struct Step {
    way: Vec<f64>,
    forces: Vec<f64>,
    weights: Vec<f64>,
    /// Whether the straight limits could not all be kept.
    elastic: bool,
}

struct Search<'a> {
    task: &'a Task,
    rules: Rules,
    /// How many designs were computed.
    trials: usize,
    /// Factor that makes goals comparable with violations.
    scale: f64,
    curvature: Vec<Vec<f64>>,
    /// Whether the curvature is only a guess.
    fresh: bool,
    /// What a violation of each limit costs.
    costs: Vec<f64>,
    radius: f64,
}

impl Model {
    fn new(task: &Task, point: &Point, scale: f64, count: usize) -> Self {
        let slope = |row: &Row| row.slope(point, count);
        let scaled = |row: &Row| slope(row).iter().map(|value| value * scale).collect();
        Self {
            goals: task.goals.iter().map(|row| scale * row.value(point)).collect(),
            goal_slopes: task.goals.iter().map(scaled).collect(),
            limits: task.limits.iter().map(|row| row.value(point)).collect(),
            limit_slopes: task.limits.iter().map(slope).collect(),
        }
    }

    fn goal(&self) -> f64 {
        self.goals.iter().copied().fold(f64::NEG_INFINITY, f64::max)
    }

    /// The goal with the cost of all violations.
    fn cost(&self, costs: &[f64]) -> f64 {
        self.limits
            .iter()
            .zip(costs)
            .fold(self.goal(), |sum, (value, cost)| sum + cost * value.max(0.0))
    }

    /// What the straight lines promise after a step.
    fn promised(&self, way: &[f64], costs: &[f64]) -> f64 {
        let goal = self.goals.iter().zip(&self.goal_slopes);
        let goal = goal.map(|(own, slope)| own + dot(slope, way)).fold(f64::NEG_INFINITY, f64::max);
        let limits = self.limits.iter().zip(&self.limit_slopes).zip(costs);
        limits.fold(goal, |sum, ((own, slope), cost)| sum + cost * (own + dot(slope, way)).max(0.0))
    }

    /// The slope of the goal with the forces of the limits.
    fn slope(&self, step: &Step) -> Vec<f64> {
        let mut sum = vec![0.0; step.way.len()];
        let goals = self.goal_slopes.iter().zip(&step.weights);
        for (slope, factor) in goals.chain(self.limit_slopes.iter().zip(&step.forces)) {
            sum.iter_mut().zip(slope).for_each(|(own, value)| *own += factor * value);
        }
        sum
    }
}

fn identity(count: usize, factor: f64) -> Vec<Vec<f64>> {
    (0..count).map(|a| (0..count).map(|b| if a == b { factor } else { 0.0 }).collect()).collect()
}

fn largest(list: &[f64]) -> f64 {
    list.iter().fold(0.0, |most, value| most.max(value.abs()))
}

impl Search<'_> {
    /// Solves the quadratic problem at a place. `limits` are the values that the
    /// straight limits begin with.
    fn step(&self, place: &[f64], model: &Model, limits: &[f64]) -> Option<Step> {
        let exact = self.solve(place, model, limits, None);
        // Forces above the highest cost are as good as a conflict.
        if let Some(step) = exact.filter(|step| largest(&step.forces) <= DEAREST) {
            return Some(step);
        }
        let mut price = 10.0 * largest(&self.costs).max(1.0);
        let mut found = self.solve(place, model, limits, Some(price));
        loop {
            let over = |step: &Step| {
                let straight = limits.iter().zip(&model.limit_slopes);
                straight.map(|(own, slope)| own + dot(slope, &step.way)).fold(0.0, f64::max)
            };
            let before = found.as_ref().map(over)?;
            if price >= DEAREST || before <= 1e-9 {
                return found;
            }
            price *= 10.0;
            let next = self.solve(place, model, limits, Some(price));
            let gain = next.as_ref().map_or(0.0, |next| before - over(next));
            if gain <= 1e-3 * before {
                return found;
            }
            found = next;
        }
    }

    /// The same with exact limits, or with a price for each unit of a violation.
    fn solve(
        &self,
        place: &[f64],
        model: &Model,
        limits: &[f64],
        price: Option<f64>,
    ) -> Option<Step> {
        let count = place.len();
        let roof = model.goals.len() > 1;
        let extra = usize::from(roof);
        let slack = if price.is_some() { limits.len() } else { 0 };
        let size = count + extra + slack;
        // A little curvature for the additional unknowns makes the problem
        // regular. Its effect vanishes with the length of the steps.
        let mut lower = vec![vec![0.0; size]; size];
        for (own, row) in lower.iter_mut().zip(factor(&self.curvature)?) {
            own[..count].copy_from_slice(&row);
        }
        let mut slope = vec![0.0; size];
        if roof {
            lower[count][count] = 1e-3;
            slope[count] = 1.0;
        } else {
            slope[..count].copy_from_slice(&model.goal_slopes[0]);
        }
        for k in count + extra..size {
            let price = price.unwrap_or(0.0);
            lower[k][k] = price.sqrt();
            slope[k] = price;
        }
        let mut rows = Vec::new();
        let mut add = |entries: &[(usize, f64)], own: Option<&[f64]>, bound: f64| {
            let mut row = vec![0.0; size];
            if let Some(own) = own {
                row.iter_mut().zip(own).for_each(|(row, value)| *row = -value);
            }
            for (k, value) in entries {
                row[*k] = *value;
            }
            rows.push(AtLeast { row, bound });
        };
        for (k, (own, slope)) in limits.iter().zip(&model.limit_slopes).enumerate() {
            let entry = [(count + extra + k, 1.0)];
            add(if slack > 0 { &entry } else { &[] }, Some(slope), *own);
        }
        let top = model.goal();
        if roof {
            for (own, slope) in model.goals.iter().zip(&model.goal_slopes) {
                add(&[(count, 1.0)], Some(slope), own - top);
            }
        }
        for (k, own) in place.iter().enumerate() {
            add(&[(k, 1.0)], None, (-own).max(-self.radius));
            add(&[(k, -1.0)], None, (own - 1.0).max(-self.radius));
        }
        for k in count + extra..size {
            add(&[(k, 1.0)], None, 0.0);
        }
        let found = lowest(&lower, &slope, &rows)?;
        let (forces, others) = found.forces.split_at(limits.len());
        Some(Step {
            way: found.place[..count].to_vec(),
            forces: forces.to_vec(),
            weights: if roof { others[..model.goals.len()].to_vec() } else { vec![1.0] },
            elastic: slack > 0,
        })
    }

    /// Learns the curvature from a step and how the slope changed on it, with the
    /// correction of Powell (1978) that keeps it positive.
    fn learn(&mut self, way: &[f64], change: &[f64]) {
        let (gain, length) = (dot(way, change), dot(way, way));
        if length == 0.0 {
            return;
        }
        if self.fresh && gain > 0.0 {
            let factor = (dot(change, change) / gain).clamp(1e-6, 1e10);
            self.curvature = identity(way.len(), factor);
        }
        self.fresh = false;
        let bent: Vec<f64> = self.curvature.iter().map(|row| dot(row, way)).collect();
        let own = dot(way, &bent);
        let part = if gain >= 0.2 * own { 1.0 } else { 0.8 * own / (own - gain) };
        let change: Vec<f64> =
            change.iter().zip(&bent).map(|(new, old)| part * new + (1.0 - part) * old).collect();
        let gain = dot(way, &change);
        if !(gain > 0.0 && own > 0.0) {
            return;
        }
        for (a, row) in self.curvature.iter_mut().enumerate() {
            for (b, entry) in row.iter_mut().enumerate() {
                *entry += change[a] * change[b] / gain - bent[a] * bent[b] / own;
            }
        }
        if factor(&self.curvature).is_none() {
            self.forget();
        }
    }

    fn forget(&mut self) {
        let count = self.curvature.len();
        self.curvature = identity(count, 1.0);
        self.fresh = true;
    }

    /// Whether steps are short only because of the curvature that was learnt, which
    /// limits with great forces can make far too large. Without it, the slopes
    /// still lead away from the place.
    fn is_misled(&mut self, place: &[f64], model: &Model) -> bool {
        if self.fresh {
            return false;
        }
        let learnt = std::mem::replace(&mut self.curvature, identity(place.len(), 1.0));
        let plain = self.solve(place, model, &model.limits, None);
        self.curvature = learnt;
        plain.is_some_and(|step| largest(&step.way) > 100.0 * self.rules.tolerance)
    }

    /// Forgets what was learnt on the way to a place, but not the place.
    fn begin_again(&mut self) {
        self.forget();
        self.costs.fill(0.0);
        self.radius = self.radius.max(FLAT);
    }

    /// Raises the cost of violations above the forces of the limits.
    fn price(&mut self, step: &Step) {
        for (cost, force) in self.costs.iter_mut().zip(&step.forces) {
            let own = 1.5 * force;
            *cost = own.max(f64::midpoint(*cost, own));
        }
    }
}

fn moved(place: &[f64], way: &[f64], part: f64) -> Vec<f64> {
    place.iter().zip(way).map(|(own, step)| (own + part * step).clamp(0.0, 1.0)).collect()
}

/// What came of a step.
enum Walk {
    /// It led to a better place. The number is the part of the step that was made.
    Taken(Vec<f64>, Point, f64),
    /// There is nothing better on the way.
    Nothing,
    Halt(End),
}

impl Search<'_> {
    /// Looks along a step for a place that brings a part of what is promised.
    fn walk(
        &mut self,
        place: &[f64],
        model: &Model,
        step: &Step,
        gain: f64,
        compute: &mut dyn FnMut(&[f64]) -> Trial,
    ) -> Walk {
        let before = model.cost(&self.costs);
        let mut part = 1.0;
        for attempt in 0..12 {
            let next = moved(place, &step.way, part);
            let new = match self.attempt(&next, compute) {
                Ok(new) => new,
                Err(Some(end)) => return Walk::Halt(end),
                Err(None) => {
                    part *= 0.25;
                    continue;
                }
            };
            let there = Model::new(self.task, &new, self.scale, place.len());
            let cost = there.cost(&self.costs);
            if cost <= before - 1e-4 * part * gain {
                return Walk::Taken(next, new, part);
            }
            // The limits may be curved. A second step from their new values
            // brings the place back to them.
            if attempt == 0 && largest(&step.forces) > 0.0 {
                let straight = there.limits.iter().zip(&model.limit_slopes);
                let bent: Vec<f64> =
                    straight.map(|(own, slope)| own - dot(slope, &step.way)).collect();
                if let Some(second) = self.solve(place, model, &bent, None) {
                    let next = moved(place, &second.way, 1.0);
                    match self.attempt(&next, compute) {
                        Ok(new) => {
                            let there = Model::new(self.task, &new, self.scale, place.len());
                            if there.cost(&self.costs) <= before - 1e-4 * gain {
                                return Walk::Taken(next, new, 1.0);
                            }
                        }
                        Err(Some(end)) => return Walk::Halt(end),
                        Err(None) => {}
                    }
                }
            }
            // The lowest place of a parabola through what is known.
            let fall = part * gain;
            let own = fall / (2.0 * (cost - before + fall));
            part *= if own.is_finite() { own.clamp(0.1, 0.5) } else { 0.25 };
            if part * largest(&step.way) <= 0.1 * self.rules.tolerance {
                break;
            }
        }
        Walk::Nothing
    }

    /// Computes a design. Without one, there is a reason to end, or it failed.
    fn attempt(
        &mut self,
        place: &[f64],
        compute: &mut dyn FnMut(&[f64]) -> Trial,
    ) -> Result<Point, Option<End>> {
        if self.trials >= self.rules.trials {
            return Err(Some(End::Exhausted));
        }
        self.trials += 1;
        match compute(place) {
            Trial::Done(point) => Ok(point),
            Trial::Failed => Err(None),
            Trial::Stopped => Err(Some(End::Stopped)),
        }
    }

    /// Whether the search ends before a step.
    fn is_done(&self, step: &Step, gain: f64, noise: f64) -> Option<End> {
        let (length, tolerance) = (largest(&step.way), self.rules.tolerance);
        if self.radius <= tolerance {
            return Some(if gain <= 10.0 * noise { End::Settled } else { End::Stuck });
        }
        if length > tolerance {
            return None;
        }
        // Where the goal still falls steeply but steps are short, the slope has
        // jumped, or a few more steps make it flat.
        let bent: Vec<f64> = self.curvature.iter().map(|row| dot(row, &step.way)).collect();
        if largest(&bent) <= FLAT || gain <= noise {
            return Some(End::Settled);
        }
        (length <= 1e-3 * tolerance).then_some(End::Stuck)
    }
}

/// Factor that makes the goal of a task comparable with violations, from its
/// slopes at the first place.
fn scale(task: &Task, point: &Point, count: usize) -> f64 {
    let steepest = task.goals.iter().map(|row| largest(&row.slope(point, count)));
    let steepest = steepest.fold(0.0, f64::max);
    let height = task.goal(point).abs();
    let size = if steepest > 1e-9 * height { steepest } else { height };
    if size > 0.0 { size.recip() } else { 1.0 }
}

/// Searches for the best place near `first`, which was computed already.
pub(crate) fn descend(
    task: &Task,
    first: (Vec<f64>, Point),
    rules: Rules,
    compute: &mut dyn FnMut(&[f64]) -> Trial,
) -> Descent {
    let (mut place, mut point) = first;
    let count = place.len();
    let mut search = Search {
        task,
        rules,
        trials: 0,
        scale: scale(task, &point, count),
        curvature: identity(count, 1.0),
        fresh: true,
        costs: vec![0.0; task.limits.len()],
        radius: FIRST,
    };
    let least = 10.0 * rules.tolerance;
    let mut disappointed = false;
    let (mut forces, mut weights) = (vec![0.0; task.limits.len()], vec![1.0; task.goals.len()]);
    let end = loop {
        let model = Model::new(task, &point, search.scale, count);
        let Some(step) = search.step(&place, &model, &model.limits) else {
            break End::Stuck;
        };
        search.price(&step);
        if !step.elastic || forces.iter().all(|force| *force == 0.0) {
            forces = step.forces.iter().map(|force| force / search.scale).collect();
        }
        weights.clone_from(&step.weights);
        let before = model.cost(&search.costs);
        let gain = before - model.promised(&step.way, &search.costs);
        let length = largest(&step.way);
        let noise = rules.precision * before.abs().max(rules.precision);
        if let Some(end) = search.is_done(&step, gain, noise) {
            if disappointed || !search.is_misled(&place, &model) {
                break end;
            }
            disappointed = true;
            search.begin_again();
            continue;
        }
        let (next, new, part) = match search.walk(&place, &model, &step, gain, compute) {
            Walk::Taken(next, new, part) => (next, new, part),
            Walk::Halt(end) => break end,
            Walk::Nothing if gain <= 10.0 * noise => break End::Settled,
            Walk::Nothing if disappointed => break End::Stuck,
            Walk::Nothing => {
                // The curvature that was learnt may be wrong.
                disappointed = true;
                search.forget();
                search.radius = (0.1 * length).max(least).min(search.radius);
                continue;
            }
        };
        if part * length > least {
            disappointed = false;
        }
        let way: Vec<f64> = next.iter().zip(&place).map(|(new, old)| new - old).collect();
        let old = model.slope(&step);
        let there = Model::new(task, &new, search.scale, count).slope(&step);
        let change: Vec<f64> = there.iter().zip(&old).map(|(new, old)| new - old).collect();
        search.learn(&way, &change);
        if part >= 1.0 && length >= 0.99 * search.radius {
            search.radius = (2.0 * search.radius).min(1.0);
        } else if part < 0.3 {
            search.radius = (2.0 * part * length).max(least).min(search.radius);
        }
        (place, point) = (next, new);
    };
    Descent { place, point, end, forces, weights }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) const EXACT: Rules = Rules { tolerance: 1e-8, precision: 1e-14, trials: 1000 };

    /// A problem from the collection of Hock and Schittkowski, "Test Examples for
    /// Nonlinear Programming Codes" (1981), by its number there: ranges, a goal
    /// and limits that are not above zero.
    struct Known {
        name: &'static str,
        ranges: Vec<(f64, f64)>,
        start: Vec<f64>,
        /// The goal first.
        numbers: fn(&[f64]) -> Vec<f64>,
        best: Vec<f64>,
        goal: f64,
    }

    /// Slopes from differences, which are exact enough for smooth functions.
    pub(crate) fn differenced(numbers: &dyn Fn(&[f64]) -> Vec<f64>, place: &[f64]) -> Point {
        let values = numbers(place);
        let mut slopes = vec![vec![0.0; place.len()]; values.len()];
        let step = 1e-5;
        for column in 0..place.len() {
            let at = |part: f64| {
                let mut other = place.to_vec();
                other[column] += part * step;
                numbers(&other)
            };
            let (a, b, c, d) = (at(-2.0), at(-1.0), at(1.0), at(2.0));
            for (row, slope) in slopes.iter_mut().enumerate() {
                slope[column] = (8.0 * (c[row] - b[row]) - (d[row] - a[row])) / (12.0 * step);
            }
        }
        Point { values, slopes }
    }

    pub(crate) fn plain(count: usize) -> Task {
        let row = |k: usize| Row { terms: vec![(k, 1.0)], constant: 0.0 };
        let limits: Vec<Row> = (1..count).map(row).collect();
        Task { goals: vec![row(0)], tolerances: vec![1e-7; limits.len()], limits }
    }

    #[allow(clippy::too_many_lines)] // It is a list.
    fn known() -> Vec<Known> {
        let wide = |count: usize, range: (f64, f64)| vec![range; count];
        vec![
            Known {
                name: "35",
                ranges: wide(3, (0.0, 3.0)),
                start: vec![0.5; 3],
                numbers: |x| {
                    let goal = 9.0 - 8.0 * x[0] - 6.0 * x[1] - 4.0 * x[2]
                        + 2.0 * x[0] * x[0]
                        + 2.0 * x[1] * x[1]
                        + x[2] * x[2]
                        + 2.0 * x[0] * x[1]
                        + 2.0 * x[0] * x[2];
                    vec![goal, x[0] + x[1] + 2.0 * x[2] - 3.0]
                },
                best: vec![4.0 / 3.0, 7.0 / 9.0, 4.0 / 9.0],
                goal: 1.0 / 9.0,
            },
            Known {
                name: "43",
                ranges: wide(4, (-5.0, 5.0)),
                start: vec![0.0; 4],
                numbers: |x| {
                    let square = |k: usize| x[k] * x[k];
                    vec![
                        square(0) + square(1) + 2.0 * square(2) + square(3)
                            - 5.0 * x[0]
                            - 5.0 * x[1]
                            - 21.0 * x[2]
                            + 7.0 * x[3],
                        square(0) + square(1) + square(2) + square(3) + x[0] - x[1] + x[2]
                            - x[3]
                            - 8.0,
                        square(0) + 2.0 * square(1) + square(2) + 2.0 * square(3)
                            - x[0]
                            - x[3]
                            - 10.0,
                        2.0 * square(0) + square(1) + square(2) + 2.0 * x[0] - x[1] - x[3] - 5.0,
                    ]
                },
                best: vec![0.0, 1.0, 2.0, -1.0],
                goal: -44.0,
            },
            Known {
                name: "113",
                ranges: wide(10, (-20.0, 20.0)),
                start: vec![2.0, 3.0, 5.0, 5.0, 1.0, 2.0, 7.0, 3.0, 6.0, 10.0],
                numbers: |x| {
                    let square = |value: f64| value * value;
                    vec![
                        square(x[0]) + square(x[1]) + x[0] * x[1] - 14.0 * x[0] - 16.0 * x[1]
                            + square(x[2] - 10.0)
                            + 4.0 * square(x[3] - 5.0)
                            + square(x[4] - 3.0)
                            + 2.0 * square(x[5] - 1.0)
                            + 5.0 * square(x[6])
                            + 7.0 * square(x[7] - 11.0)
                            + 2.0 * square(x[8] - 10.0)
                            + square(x[9] - 7.0)
                            + 45.0,
                        (4.0 * x[0] + 5.0 * x[1] - 3.0 * x[6] + 9.0 * x[7] - 105.0) / 105.0,
                        10.0 * x[0] - 8.0 * x[1] - 17.0 * x[6] + 2.0 * x[7],
                        (-8.0 * x[0] + 2.0 * x[1] + 5.0 * x[8] - 2.0 * x[9] - 12.0) / 12.0,
                        (3.0 * square(x[0] - 2.0) + 4.0 * square(x[1] - 3.0) + 2.0 * square(x[2])
                            - 7.0 * x[3]
                            - 120.0)
                            / 120.0,
                        (5.0 * square(x[0]) + 8.0 * x[1] + square(x[2] - 6.0) - 2.0 * x[3] - 40.0)
                            / 40.0,
                        (0.5 * square(x[0] - 8.0) + 2.0 * square(x[1] - 4.0) + 3.0 * square(x[4])
                            - x[5]
                            - 30.0)
                            / 30.0,
                        square(x[0]) + 2.0 * square(x[1] - 2.0) - 2.0 * x[0] * x[1] + 14.0 * x[4]
                            - 6.0 * x[5],
                        -3.0 * x[0] + 6.0 * x[1] + 12.0 * square(x[8] - 8.0) - 7.0 * x[9],
                    ]
                },
                best: vec![
                    2.171_996,
                    2.363_683,
                    8.773_926,
                    5.095_984,
                    0.990_654_8,
                    1.430_574,
                    1.321_644,
                    9.828_726,
                    8.280_092,
                    8.375_927,
                ],
                goal: 24.306_209_1,
            },
            Known {
                name: "71",
                ranges: wide(4, (1.0, 5.0)),
                start: vec![1.0, 5.0, 5.0, 1.0],
                numbers: |x| {
                    let sum: f64 = x.iter().map(|x| x * x).sum();
                    let product: f64 = x.iter().product();
                    vec![
                        x[0] * x[3] * (x[0] + x[1] + x[2]) + x[2],
                        (25.0 - product) / 25.0,
                        (sum - 40.0) / 40.0,
                        (40.0 - sum) / 40.0,
                    ]
                },
                best: vec![1.0, 4.742_999_4, 3.821_150_3, 1.379_408_3],
                goal: 17.014_017_3,
            },
            Known {
                name: "76",
                ranges: wide(4, (0.0, 4.0)),
                start: vec![0.5; 4],
                numbers: |x| {
                    vec![
                        x[0] * x[0] + 0.5 * x[1] * x[1] + x[2] * x[2] + 0.5 * x[3] * x[3]
                            - x[0] * x[2]
                            + x[2] * x[3]
                            - x[0]
                            - 3.0 * x[1]
                            + x[2]
                            - x[3],
                        x[0] + 2.0 * x[1] + x[2] + x[3] - 5.0,
                        3.0 * x[0] + x[1] + 2.0 * x[2] - x[3] - 4.0,
                        1.5 - x[1] - 4.0 * x[2],
                    ]
                },
                best: vec![3.0 / 11.0, 23.0 / 11.0, 0.0, 6.0 / 11.0],
                goal: -4.681_818_18,
            },
            Known {
                name: "100",
                ranges: wide(7, (-10.0, 10.0)),
                start: vec![1.0, 2.0, 0.0, 4.0, 0.0, 1.0, 1.0],
                numbers: |x| {
                    let square = |value: f64| value * value;
                    vec![
                        square(x[0] - 10.0)
                            + 5.0 * square(x[1] - 12.0)
                            + square(square(x[2]))
                            + 3.0 * square(x[3] - 11.0)
                            + 10.0 * square(square(x[4]) * x[4])
                            + 7.0 * square(x[5])
                            + square(square(x[6]))
                            - 4.0 * x[5] * x[6]
                            - 10.0 * x[5]
                            - 8.0 * x[6],
                        (2.0 * square(x[0])
                            + 3.0 * square(square(x[1]))
                            + x[2]
                            + 4.0 * square(x[3])
                            + 5.0 * x[4]
                            - 127.0)
                            / 127.0,
                        (7.0 * x[0] + 3.0 * x[1] + 10.0 * square(x[2]) + x[3] - x[4] - 282.0)
                            / 282.0,
                        (23.0 * x[0] + square(x[1]) + 6.0 * square(x[5]) - 8.0 * x[6] - 196.0)
                            / 196.0,
                        4.0 * square(x[0]) + square(x[1]) - 3.0 * x[0] * x[1]
                            + 2.0 * square(x[2])
                            + 5.0 * x[5]
                            - 11.0 * x[6],
                    ]
                },
                best: vec![
                    2.330_499,
                    1.951_372,
                    -0.477_541_4,
                    4.365_726,
                    -0.624_487_0,
                    1.038_131,
                    1.594_227,
                ],
                goal: 680.630_057_3,
            },
        ]
    }

    #[test]
    fn published_problems_are_solved() {
        for own in known() {
            let real = |place: &[f64]| -> Vec<f64> {
                let pairs = place.iter().zip(&own.ranges);
                pairs.map(|(part, (low, high))| low + part * (high - low)).collect()
            };
            let numbers = |place: &[f64]| (own.numbers)(&real(place));
            let first: Vec<f64> = own
                .start
                .iter()
                .zip(&own.ranges)
                .map(|(x, (low, high))| (x - low) / (high - low))
                .collect();
            let task = plain(numbers(&first).len());
            let mut count = 0;
            let point = differenced(&numbers, &first);
            let found = descend(&task, (first, point), EXACT, &mut |place| {
                count += 1;
                Trial::Done(differenced(&numbers, place))
            });
            let goal = task.goal(&found.point);
            let name = own.name;
            assert_eq!(found.end, End::Settled, "problem {name}: {goal} after {count}");
            assert!((goal - own.goal).abs() <= 1e-6 * own.goal.abs(), "problem {name}: {goal}");
            assert!(task.violation(&found.point) == 0.0, "problem {name}");
            for (value, best) in real(&found.place).iter().zip(&own.best) {
                let error = (value - best).abs();
                assert!(error <= 1e-4 * best.abs().max(0.1), "problem {name}: {value}, {best}");
            }
            assert!(count <= 60, "problem {name} took {count} designs");
        }
    }

    #[test]
    fn a_place_where_the_largest_of_several_numbers_changes_is_found() {
        // The largest of three functions has a kink at its lowest place; this is
        // the first problem of Charalambous and Conn (1978).
        let numbers = |z: &[f64]| {
            let (a, b) = (4.0 * z[0], 4.0 * z[1]);
            vec![
                a * a + b * b * b * b,
                (2.0 - a) * (2.0 - a) + (2.0 - b) * (2.0 - b),
                2.0 * (b - a).exp(),
            ]
        };
        let row = |k: usize| Row { terms: vec![(k, 1.0)], constant: 0.0 };
        let goals = (0..3).map(row).collect();
        let task = Task { goals, limits: Vec::new(), tolerances: Vec::new() };
        let first = vec![0.25, 0.4];
        let point = differenced(&numbers, &first);
        let found = descend(&task, (first, point), EXACT, &mut |place| {
            Trial::Done(differenced(&numbers, place))
        });
        assert_eq!(found.end, End::Settled);
        assert!((task.goal(&found.point) - 1.952_224_5).abs() < 1e-6);
        assert!((4.0 * found.place[0] - 1.139_037_7).abs() < 1e-4, "{found:?}");
        assert!((4.0 * found.place[1] - 0.899_559_9).abs() < 1e-4, "{found:?}");
        assert!((found.weights.iter().sum::<f64>() - 1.0).abs() < 1e-3, "{:?}", found.weights);
        assert!(found.weights[2] < 1e-6, "{:?}", found.weights);
    }

    #[test]
    fn limits_that_conflict_lead_to_the_closest_place() {
        // One number may not be above 0.2 and not below 0.6.
        let numbers = |z: &[f64]| vec![z[1], z[0] - 0.2, 0.6 - z[0]];
        let task = plain(3).closest();
        let first = vec![0.9, 0.5];
        let point = differenced(&numbers, &first);
        let found = descend(&task, (first, point), EXACT, &mut |place| {
            Trial::Done(differenced(&numbers, place))
        });
        assert!((found.place[0] - 0.4).abs() < 1e-6, "{found:?}");
        assert!((task.goal(&found.point) - 0.2).abs() < 1e-6, "{found:?}");
        assert!(found.weights.iter().all(|weight| (weight - 0.5).abs() < 1e-3), "{found:?}");
    }

    #[test]
    fn designs_that_fail_are_avoided_and_a_kink_is_noticed() {
        // The square root does not exist beyond the best place.
        let numbers = |z: &[f64]| vec![-z[0]];
        let first = vec![0.1];
        let point = differenced(&numbers, &first);
        let task = plain(1);
        let mut failed = 0;
        let found = descend(&task, (first, point), EXACT, &mut |place| {
            if place[0] > 0.7 {
                failed += 1;
                return Trial::Failed;
            }
            Trial::Done(differenced(&numbers, place))
        });
        assert!(failed > 0 && found.place[0] > 0.69 && found.place[0] <= 0.7, "{found:?}");

        // The slope changes its sign without becoming small.
        let bent = |z: &[f64]| Point {
            values: vec![(z[0] - 0.3).abs() + 0.1 * z[0]],
            slopes: vec![vec![(z[0] - 0.3).signum() + 0.1]],
        };
        let first = vec![0.93];
        let point = bent(&first);
        let found = descend(&task, (first, point), EXACT, &mut |place| Trial::Done(bent(place)));
        assert_eq!(found.end, End::Stuck, "{found:?}");
    }

    /// Problem 6 of the same collection: a goal on a curve whose slopes are much
    /// steeper than its own. Steps back to the curve teach a curvature that would
    /// end the search far from the best place.
    #[test]
    fn a_steep_limit_does_not_end_a_search_early() {
        let numbers = |z: &[f64]| {
            let (a, b) = (20.0 * z[0] - 10.0, 20.0 * z[1] - 10.0);
            let away = 10.0 * (b - a * a);
            vec![(1.0 - a) * (1.0 - a), away, -away]
        };
        let task = plain(3);
        for first in [[0.44, 0.55], [0.1, 0.9], [0.9, 0.1], [0.35, 0.65], [0.02, 0.5]] {
            for tolerance in [1e-6, 1e-8] {
                let rules = Rules { tolerance, ..EXACT };
                let point = differenced(&numbers, &first);
                let found = descend(&task, (first.to_vec(), point), rules, &mut |place| {
                    Trial::Done(differenced(&numbers, place))
                });
                assert_eq!(found.end, End::Settled, "{first:?}");
                assert!((20.0 * found.place[0] - 11.0).abs() < 1e-3, "{first:?}: {found:?}");
            }
        }
    }
}
