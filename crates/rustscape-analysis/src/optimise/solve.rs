//! From a question about a design to its answer.

use rustscape_solve::poll;

use super::answer::{
    Coverage, Ending, FoundDesign, FoundGoal, FoundLimit, FoundParameter, MOST_NEIGHBOURS,
    Neighbour, Optimum, RangeEnd,
};
use super::descent::{Descent, End, Point, Row, Rules, Task};
use super::models::{Models, PRECISION, Shown, Workshop, number};
use super::population::as_float;
use super::problem::{DesignProblem, DesignValues, OptimiseOptions};
use super::search::{Axis, Candidate, Plan, Record, Score, Seen, Solution, decisive};
use crate::sensitivity::{from_pairs, remembers};
use crate::sweep::{Stop, SweepOptions};
use crate::{Outcome, error, warning};

/// A design with the numbers of its ordinary runs.
struct Chosen {
    place: Vec<f64>,
    shown: Shown,
    end: End,
    /// The last search with slopes that ended here, and whether it only looked for
    /// the design that comes closest to keeping the limits.
    descent: Option<(Descent, bool)>,
}

/// The most combinations that are all computed, whatever the options say. They
/// are kept in memory, and more would take days.
const MOST_COMBINATIONS: usize = 1_000_000;

/// How often a design is corrected for the difference between the runs of the
/// search and ordinary ones.
const CORRECTIONS: usize = 3;

/// The most designs for one correction.
const CORRECTION: usize = 40;

/// A limit decides if relaxing it by its own size improves the goal by more than
/// this part of what the parameters can do.
const WEAK: f64 = 1e-6;

/// A limit is part of a conflict if it has more than this part of the forces.
const LIGHT: f64 = 1e-3;

/// The force of a limit that decides only because another choice from a list
/// would be better without it.
const SHOWN: f64 = f64::MIN_POSITIVE;

/// How much better a design has to be to show that a limit decides, relative to
/// the goal. Below this, it may be chance.
const CLEARLY: f64 = 1e-6;

/// Finds the best design, or a curve of compromises for two goals, with all
/// limits kept. The answer says what decides it and how sure it is.
///
/// Parameters with a range are searched with exact derivatives from several
/// starts. Whole numbers, lists and parts are all computed if there are few
/// combinations. Otherwise, and where derivatives mislead, a population of designs
/// is improved. The answer is the same for every number of threads.
///
/// # Errors
///
/// Fails if the question makes no sense, if no design at all could be computed, if
/// the search was stopped before the first design was, or if this thread was
/// interrupted, as by [`interruptible`](rustscape_solve::interruptible).
pub fn optimise(
    workshop: &dyn Workshop,
    problem: &DesignProblem,
    options: &OptimiseOptions,
) -> Outcome<Optimum> {
    solve(&Models::new(workshop, problem, options)?, options)
}

/// Finds the answer for models that are ready. The options are theirs.
pub(super) fn solve(models: &Models, options: &OptimiseOptions) -> Outcome<Optimum> {
    let asked = Asked { models, options };
    let found = if models.problem.goals.len() == 2 { asked.curve() } else { asked.single() };
    // This is no early end that somebody wants a design from.
    poll(0.0)?;
    found
}

struct Asked<'a> {
    models: &'a Models<'a>,
    options: &'a OptimiseOptions,
}

impl Asked<'_> {
    /// How to search for a task. `share` is the number of searches that divide the
    /// runs among them.
    fn plan(&self, task: Task, seeds: Vec<Vec<f64>>, share: usize) -> Plan<'_> {
        let models = self.models;
        let trials = self.options.runs / models.cases.len() / share;
        let precision = models.pattern.settings.relative_tolerance * PRECISION;
        Plan {
            axes: models.axes.clone(),
            task,
            bench: models,
            smooth: models.is_smooth(),
            seeds,
            starts: self.options.starts,
            seed: self.options.seed,
            combinations: self.combinations(),
            rules: Rules {
                tolerance: self.options.tolerance,
                precision: precision.max(1e-14),
                trials: trials.max(1),
            },
            sweep: SweepOptions {
                threads: self.options.threads,
                progress: None,
                stop: self.options.stop.clone(),
            },
        }
    }

    /// Up to so many combinations are all computed.
    fn combinations(&self) -> usize {
        self.options.combinations.min(MOST_COMBINATIONS)
    }

    fn is_stopped(&self) -> bool {
        self.options.stop.is_stopped()
    }

    /// The best design for one goal.
    fn single(&self) -> Outcome<Optimum> {
        let plan = self.plan(self.models.task.clone(), vec![self.models.seed.clone()], 1);
        let mut solution = plan.solve();
        self.add_reported(&plan, &mut solution);
        let chosen = self.choose(&plan, &solution)?;
        let mut design = self.describe(&chosen, &solution, &plan.task, true);
        let conflict = if design.kept { Vec::new() } else { self.conflict(&chosen, &solution) };
        if !design.kept {
            // Limits that cannot be kept do not decide between designs.
            design.limits.iter_mut().for_each(|own| (own.decides, own.price) = (false, None));
        }
        Ok(self.finish(vec![design], conflict, &solution, chosen.end))
    }

    /// If a search was stopped, the best design that the program was told of can be
    /// better than the places where the searches were then.
    fn add_reported(&self, plan: &Plan, solution: &mut Solution) {
        if !self.is_stopped() {
            return;
        }
        let Some(place) = self.models.best_so_far() else { return };
        let Some(Some(shown)) =
            self.models.show(std::slice::from_ref(&place), false, &Stop::default()).pop()
        else {
            return;
        };
        let score = plan.score(&shown.point);
        if solution.candidates.first().is_none_or(|best| score.is_better(&best.score)) {
            let own = Candidate { place, score, end: End::Stopped, descent: None };
            solution.candidates.insert(0, own);
        }
    }

    /// The best candidate whose ordinary runs work and keep the limits.
    fn choose(&self, plan: &Plan, solution: &Solution) -> Outcome<Chosen> {
        let mut spare = None;
        for own in &solution.candidates {
            let Some(chosen) = self.correct(plan, own) else { continue };
            let score = plan.score(&chosen.shown.point);
            if score.is_kept() || !own.score.is_kept() {
                return Ok(chosen);
            }
            spare.get_or_insert(chosen);
        }
        if let Some(chosen) = spare {
            return Ok(chosen);
        }
        let (_, _, failures) = self.models.account();
        if self.is_stopped() {
            return Err(vec![error("the search was stopped before a design was computed")]);
        }
        let mut errors = vec![
            error("no design could be computed: every run failed")
                .help("check the ranges of the parameters, and begin from a design that works"),
        ];
        errors.extend(failures.into_iter().next().into_iter().flat_map(|own| own.errors));
        Err(errors)
    }

    /// Computes a candidate with the settings of the user. These runs differ a
    /// little from the more precise ones of the search. If a limit is not kept
    /// because of that, the search goes on with the limit moved by the difference.
    fn correct(&self, plan: &Plan, own: &Candidate) -> Option<Chosen> {
        let show = |place: &[f64]| {
            self.models.show(&[place.to_vec()], false, &Stop::default()).pop().flatten()
        };
        let shown = show(&own.place)?;
        let (place, end) = (own.place.clone(), own.end);
        let mut chosen = Chosen { place, shown, end, descent: own.descent.clone() };
        for _ in 0..CORRECTIONS {
            let Some((descent, false)) = &chosen.descent else { break };
            let kept = plan.task.violation(&chosen.shown.point) == 0.0;
            if kept || !own.score.is_kept() || self.is_stopped() {
                break;
            }
            let mut task = plan.task.clone();
            for row in &mut task.limits {
                let shift = row.value(&chosen.shown.point) - row.value(&descent.point);
                row.constant += shift.max(0.0);
            }
            let first = (descent.place.clone(), descent.point.clone());
            let mut trials = CORRECTION;
            let next = plan.descend_at(&task, &chosen.place, first, &mut trials, 0);
            let place = plan.fill(&chosen.place, &next.place);
            let Some(shown) = show(&place) else { break };
            if plan.task.violation(&shown.point) >= plan.task.violation(&chosen.shown.point) {
                break;
            }
            chosen = Chosen { place, shown, end: chosen.end, descent: Some((next, false)) };
        }
        Some(chosen)
    }

    /// The positions of limits in the question that conflict.
    fn conflict(&self, chosen: &Chosen, solution: &Solution) -> Vec<usize> {
        let several = matches!(solution.seen, Seen::Each(_));
        let mut found = Vec::new();
        // The limits that hold a design back where it comes closest to all of them.
        let mut add = |descent: &Descent| {
            let heavy = descent.weights.iter().enumerate().filter(|(_, weight)| **weight > LIGHT);
            found.extend(heavy.filter_map(|(k, _)| self.models.bounds[k].limit));
        };
        if let Some((descent, true)) = &chosen.descent {
            add(descent);
            // Each combination has its own conflict.
            for own in solution.candidates.iter().filter(|_| several) {
                if let Some((descent, true)) = &own.descent {
                    add(descent);
                }
            }
        } else {
            let own = self.record(chosen);
            let mut records = solution.records.clone();
            records.push(own);
            let list = decisive(&records, &self.tolerances(), CLEARLY);
            found.extend(list.into_iter().filter_map(|k| self.models.bounds[k].limit));
        }
        found.sort_unstable();
        found.dedup();
        found
    }

    /// The tolerances of the limits in the question.
    fn tolerances(&self) -> Vec<f64> {
        self.models.task.tolerances.clone()
    }

    fn record(&self, chosen: &Chosen) -> Record {
        record(&self.models.task, &chosen.place, &chosen.shown.point)
    }

    /// Designs of which none is better than another in both goals.
    fn curve(&self) -> Outcome<Optimum> {
        let models = self.models;
        let choices: usize = models.axes.iter().fold(1, |count, axis| match axis {
            Axis::Range => usize::MAX,
            Axis::Steps(own) | Axis::Kinds(own) => count.saturating_mul(*own),
        });
        if choices <= self.combinations() {
            return self.exact_curve();
        }
        let points = self.options.points;
        // Both ends are searched twice.
        let share = points + 4;
        let other = self.second();
        let seeds = vec![models.seed.clone()];
        let plan = self.plan(models.task.clone(), seeds.clone(), share);
        let mut solution = plan.solve();
        self.add_reported(&plan, &mut solution);
        let first = self.choose(&plan, &solution)?;
        if plan.task.violation(&first.shown.point) > 0.0 || self.is_stopped() {
            let design = self.describe(&first, &solution, &plan.task, false);
            let conflict = if design.kept { Vec::new() } else { self.conflict(&first, &solution) };
            return Ok(self.finish(vec![design], conflict, &solution, first.end));
        }
        // The other end of the curve.
        let task = Task { goals: other.clone(), ..models.task.clone() };
        let seeds = vec![first.place.clone(), models.seed.clone()];
        let far = self.plan(task.clone(), seeds, share);
        let far = self.choose(&far, &far.solve());
        let mut found = vec![(first, models.task.clone())];
        if let Ok(last) = far {
            let goal = |own: &Chosen| highest(&other, &own.shown.point);
            let (mut last, mut last_task) = (last, task);
            if goal(&found[0].0) > goal(&last) {
                // Many designs can be the best for one goal alone. Of those, the
                // one that is best for the other goal is on the curve.
                let (first, _) = &found[0];
                let nearer = self.tightened(first, &last, (&models.task.goals, &other), share);
                let further = self.tightened(&last, first, (&other, &models.task.goals), share);
                if let Some(nearer) = nearer {
                    found[0] = nearer;
                }
                (last, last_task) = further.unwrap_or((last, last_task));
            }
            let (from, to) = (goal(&found[0].0), goal(&last));
            if from > to {
                for k in 1..points - 1 {
                    if self.is_stopped() {
                        break;
                    }
                    let bound = from + (to - from) * as_float(k) / as_float(points - 1);
                    let task = capped(&models.task, &other, bound, from - to);
                    let before = found.last().map(|(own, _)| own.place.clone());
                    let seeds = before.into_iter().chain([last.place.clone()]).collect();
                    let plan = self.plan(task.clone(), seeds, share);
                    if let Ok(own) = self.choose(&plan, &plan.solve()) {
                        found.push((own, task));
                    }
                }
                found.push((last, last_task));
            }
        }
        let kept = |(own, _): &(Chosen, Task)| models.task.violation(&own.shown.point) == 0.0;
        found.retain(kept);
        let place =
            |own: &Chosen| (models.task.goal(&own.shown.point), highest(&other, &own.shown.point));
        let kept = compromises(&found.iter().map(|(own, _)| place(own)).collect::<Vec<_>>());
        let designs = kept.iter().map(|k| {
            let (own, task) = &found[*k];
            self.describe(own, &solution, task, false)
        });
        let designs = designs.collect();
        Ok(self.finish(designs, Vec::new(), &solution, found[kept[0]].0.end))
    }

    /// Of all designs that are as good as `best` for one goal, the one that is the
    /// best for the other goal, if it is clearly better there. `end` is the best
    /// for the other goal alone; the distances from it are the sizes of both.
    fn tightened(
        &self,
        best: &Chosen,
        end: &Chosen,
        (kept, other): (&[Row], &[Row]),
        share: usize,
    ) -> Option<(Chosen, Task)> {
        let own = |rows: &[Row], chosen: &Chosen| highest(rows, &chosen.shown.point);
        let goal = own(kept, best);
        let (size, gain) = (own(kept, end) - goal, own(other, best) - own(other, end));
        if !(size > 0.0 && gain > 0.0) || self.is_stopped() {
            return None;
        }
        let base = Task { goals: other.to_vec(), ..self.models.task.clone() };
        let mut task = capped(&base, kept, goal, size);
        let count = base.limits.len();
        task.tolerances[count..].fill(EQUAL);
        let plan = self.plan(task.clone(), vec![best.place.clone()], share);
        let found = self.choose(&plan, &plan.solve()).ok()?;
        let better = base.violation(&found.shown.point) == 0.0
            && own(kept, &found) <= goal + 1e-4 * size
            && own(other, &found) < own(other, best) - 1e-3 * gain;
        better.then_some((found, task))
    }

    /// The curve of compromises among all combinations.
    fn exact_curve(&self) -> Outcome<Optimum> {
        let models = self.models;
        let mut task = models.task.clone();
        let other = self.second();
        // Limits without an end only note their values.
        let count = task.limits.len();
        task.limits.extend(other);
        task.tolerances.resize(task.limits.len(), f64::INFINITY);
        let plan = self.plan(task, vec![models.seed.clone()], 1);
        let mut solution = plan.solve();
        let best = self.choose(&plan, &solution)?;
        let kept: Vec<&Record> =
            solution.records.iter().filter(|own| own.score.is_kept()).collect();
        let goals = |own: &&Record| {
            let other = own.limits[count..].iter().copied().fold(f64::NEG_INFINITY, f64::max);
            (own.score.goal, other)
        };
        let list = compromises(&kept.iter().map(goals).collect::<Vec<_>>());
        let places: Vec<Vec<f64>> = list.iter().map(|k| kept[*k].place.clone()).collect();
        solution.records.iter_mut().for_each(|own| own.limits.truncate(count));
        if places.is_empty() {
            let design = self.describe(&best, &solution, &models.task, false);
            let conflict = self.conflict(&best, &solution);
            return Ok(self.finish(vec![design], conflict, &solution, best.end));
        }
        let shown = models.show(&places, false, &Stop::default());
        let designs = places.into_iter().zip(shown).filter_map(|(place, shown)| {
            let own = Chosen { place, shown: shown?, end: best.end, descent: None };
            Some(self.describe(&own, &solution, &models.task, false))
        });
        let designs: Vec<FoundDesign> = designs.collect();
        if designs.is_empty() {
            // The program was interrupted meanwhile.
            poll(0.0)?;
            return Err(vec![error("the designs could not be computed again")]);
        }
        Ok(self.finish(designs, Vec::new(), &solution, best.end))
    }

    /// The numbers of which the largest is the second goal.
    fn second(&self) -> Vec<Row> {
        self.models.goal_rows(1).into_iter().map(|(_, row)| row).collect()
    }

    fn finish(
        &self,
        designs: Vec<FoundDesign>,
        conflict: Vec<usize>,
        solution: &Solution,
        end: End,
    ) -> Optimum {
        let (runs, failed, failures) = self.models.account();
        let coverage = match solution.seen {
            Seen::All(count) => Coverage::All(count),
            Seen::Each(count) => Coverage::Each(count),
            Seen::Some => Coverage::Searched,
        };
        let ending = match (end, coverage) {
            _ if self.is_stopped() => Ending::Stopped,
            (_, Coverage::All(_)) => Ending::Complete,
            (End::Exhausted, _) => Ending::RunsUsed,
            _ => Ending::Settled,
        };
        let mut notes = Vec::new();
        if solution.bent {
            let text = "derivatives did not lead to the best design, so it was searched without";
            notes.push(warning(text).help("a goal or a limit has a kink or jumps there"));
        }
        if self.models.is_smooth() && remembers(&self.models.pattern) {
            notes.push(from_pairs());
        }
        if solution.candidates.len() < solution.searches && ending != Ending::Stopped {
            let lost = solution.searches - solution.candidates.len();
            let text =
                format!("{lost} of {} searches found no design that works", solution.searches);
            notes.push(warning(text));
        }
        let never = |own: &FoundDesign| own.goals.iter().any(|goal| goal.value.is_none());
        if designs.iter().any(never) {
            notes.push(warning("a goal is a time that never comes in any design that was found"));
        }
        if !designs[0].kept && conflict.is_empty() && !designs.iter().any(never) {
            let text = "the design misses a limit in an ordinary run, but not in more precise ones";
            notes.push(warning(text).help("use a smaller tolerance for the runs"));
        }
        Optimum {
            designs,
            conflict,
            ending,
            coverage,
            starts: solution.searches,
            reached: solution.reached,
            runs,
            failed,
            failures,
            notes,
        }
    }
}

fn record(task: &Task, place: &[f64], point: &Point) -> Record {
    Record {
        place: place.to_vec(),
        score: Score { violation: task.violation(point), goal: task.goal(point) },
        limits: task.limits.iter().map(|row| row.value(point)).collect(),
    }
}

fn highest(rows: &[Row], point: &Point) -> f64 {
    rows.iter().map(|row| row.value(point)).fold(f64::NEG_INFINITY, f64::max)
}

/// A task whose other goal must not be above a value.
fn capped(task: &Task, other: &[Row], bound: f64, size: f64) -> Task {
    let mut task = task.clone();
    for row in other {
        let terms = row.terms.iter().map(|(k, factor)| (*k, factor / size)).collect();
        task.limits.push(Row { terms, constant: (row.constant - bound) / size });
        task.tolerances.push(1e-6);
    }
    task
}

/// The pairs of which none is at least as good as another in both numbers, in the
/// order of the first number. Of equal pairs, the first one stays.
fn compromises(pairs: &[(f64, f64)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..pairs.len()).collect();
    order.sort_by(|a, b| {
        let ((a, second), (b, other)) = (pairs[*a], pairs[*b]);
        a.total_cmp(&b).then(second.total_cmp(&other))
    });
    let mut lowest = f64::INFINITY;
    order.retain(|k| {
        let better = pairs[*k].1 < lowest;
        lowest = lowest.min(pairs[*k].1);
        better
    });
    order
}

/// What is known about a design besides its own runs.
struct Around {
    /// The slopes of all numbers by the places of parameters with a range.
    slopes: Option<Point>,
    /// For each parameter, designs in which only it differs.
    others: Vec<Vec<(Vec<f64>, Option<Shown>)>>,
}

impl Asked<'_> {
    /// Computes what is needed to explain a design.
    fn look_around(&self, chosen: &Chosen, neighbours: bool) -> Around {
        let models = self.models;
        let ranged = models.axes.contains(&Axis::Range);
        let slopes = match &chosen.descent {
            Some((descent, _)) => Some(descent.point.clone()),
            None if self.is_stopped() || !ranged => None,
            None if models.is_smooth() => {
                let own = [chosen.place.clone()];
                models.show(&own, true, &self.options.stop).pop().flatten().map(|own| own.point)
            }
            None => self.differences(chosen),
        };
        let mut others: Vec<Vec<(Vec<f64>, Option<Shown>)>> = vec![Vec::new(); models.axes.len()];
        if !neighbours || self.is_stopped() {
            return Around { slopes, others };
        }
        let mut places = Vec::new();
        for (k, axis) in models.axes.iter().enumerate() {
            let own = chosen.place[k];
            let near: Vec<f64> = match axis {
                Axis::Range => Vec::new(),
                Axis::Steps(count) => [own - 1.0, own + 1.0]
                    .into_iter()
                    .filter(|place| *place >= 0.0 && *place < as_float(*count))
                    .collect(),
                Axis::Kinds(count) => {
                    let all = (0..*count).map(as_float).filter(|place| *place != own);
                    all.take(MOST_NEIGHBOURS).collect()
                }
            };
            for value in near {
                let mut place = chosen.place.clone();
                place[k] = value;
                places.push((k, place));
            }
        }
        let list: Vec<Vec<f64>> = places.iter().map(|(_, place)| place.clone()).collect();
        let shown = models.show(&list, false, &self.options.stop);
        if self.is_stopped() {
            return Around { slopes, others };
        }
        for ((k, place), shown) in places.into_iter().zip(shown) {
            others[k].push((place, shown));
        }
        Around { slopes, others }
    }

    /// Slopes from designs nearby, for functions of the program.
    fn differences(&self, chosen: &Chosen) -> Option<Point> {
        let axes = self.models.axes.iter().enumerate();
        let ranged: Vec<usize> =
            axes.filter(|(_, axis)| **axis == Axis::Range).map(|(k, _)| k).collect();
        let mut places = Vec::new();
        for k in &ranged {
            for step in [-NEARBY, NEARBY] {
                let mut place = chosen.place.clone();
                place[*k] = (place[*k] + step).clamp(0.0, 1.0);
                places.push(place);
            }
        }
        let shown: Option<Vec<Shown>> =
            self.models.show(&places, false, &self.options.stop).into_iter().collect();
        let shown = shown.filter(|list| list.len() == places.len())?;
        let values = chosen.shown.point.values.clone();
        let slope = |row: usize, column: usize| {
            let (a, b) = (2 * column, 2 * column + 1);
            let width = places[b][ranged[column]] - places[a][ranged[column]];
            (shown[b].point.values[row] - shown[a].point.values[row]) / width
        };
        let slopes = (0..values.len())
            .map(|row| (0..ranged.len()).map(|column| slope(row, column)).collect())
            .collect();
        Some(Point { values, slopes })
    }

    /// Everything about a design. `task` is what it is the best for.
    fn describe(
        &self,
        chosen: &Chosen,
        solution: &Solution,
        task: &Task,
        neighbours: bool,
    ) -> FoundDesign {
        let around = self.look_around(chosen, neighbours);
        let goals: Vec<FoundGoal> = (0..self.models.problem.goals.len())
            .map(|goal| self.goal(goal, &chosen.shown))
            .collect();
        let limits = self.limits(chosen, solution, task, &around);
        FoundDesign {
            parameters: self.parameters(chosen, &goals, &around),
            kept: limits.iter().all(|own| own.kept) && goals.iter().all(|own| own.value.is_some()),
            goals,
            limits,
        }
    }

    /// A goal of a design.
    fn goal(&self, goal: usize, shown: &Shown) -> FoundGoal {
        let models = self.models;
        let measure = &models.problem.goals[goal].measure;
        let reading = |case: usize| models.reading(shown, case, measure);
        let (case, value) = models.goal(goal, shown);
        FoundGoal { value, case, readings: (0..models.cases.len()).map(reading).collect() }
    }

    fn parameters(
        &self,
        chosen: &Chosen,
        goals: &[FoundGoal],
        around: &Around,
    ) -> Vec<FoundParameter> {
        let models = self.models;
        let values = models.values(&chosen.place);
        let scales = models.scales(&chosen.place);
        let mut column = 0;
        let mut found = Vec::new();
        for (k, own) in models.problem.parameters.iter().enumerate() {
            let part = |place: f64| match &own.values {
                DesignValues::Parts(parts) => Some(parts[number(place)].name.clone()),
                _ => None,
            };
            let mut slopes = Vec::new();
            if models.axes[k] == Axis::Range {
                // A time that never comes is no number that could change.
                let known = goals.iter().all(|own| own.value.is_some());
                if let Some(point) = around.slopes.as_ref().filter(|_| known) {
                    slopes = (0..goals.len())
                        .map(|goal| {
                            let sign = if models.problem.goals[goal].large { -1.0 } else { 1.0 };
                            let (_, row) = models.deciding(goal, &chosen.shown.point);
                            sign * row.slope(point, scales.len())[column] / scales[column]
                        })
                        .collect();
                }
                column += 1;
            }
            let neighbours = around.others[k].iter().map(|(place, shown)| {
                let goals = shown.as_ref().and_then(|shown| {
                    (0..goals.len()).map(|goal| self.goal(goal, shown).value).collect()
                });
                let kept = |shown: &Shown| models.task.violation(&shown.point) == 0.0;
                Neighbour {
                    value: models.values(place)[k],
                    part: part(place[k]),
                    goals: goals.unwrap_or_default(),
                    kept: shown.as_ref().is_some_and(kept),
                }
            });
            let unit = match own.values {
                DesignValues::Parts(_) => String::new(),
                _ => models.unit(&own.name),
            };
            found.push(FoundParameter {
                name: own.name.clone(),
                unit,
                value: values[k],
                part: part(chosen.place[k]),
                at: self.range_end(k, chosen.place[k]),
                slopes,
                neighbours: neighbours.collect(),
            });
        }
        found
    }

    /// The end of a range at which a parameter is.
    fn range_end(&self, parameter: usize, place: f64) -> Option<RangeEnd> {
        let near = 10.0 * self.options.tolerance;
        let (last, near) = match (self.models.axes[parameter], &self.models.problem.parameters) {
            (Axis::Range, _) => (1.0, near),
            (Axis::Steps(count), list)
                if matches!(list[parameter].values, DesignValues::Whole(..)) =>
            {
                (as_float(count - 1), 0.0)
            }
            _ => return None,
        };
        if place <= near {
            Some(RangeEnd::Lower)
        } else if place >= last - near {
            Some(RangeEnd::Upper)
        } else {
            None
        }
    }

    fn limits(
        &self,
        chosen: &Chosen,
        solution: &Solution,
        task: &Task,
        around: &Around,
    ) -> Vec<FoundLimit> {
        let models = self.models;
        let (forces, known) = self.forces(chosen, solution, task, around);
        let mut found = Vec::new();
        for (position, own) in models.problem.limits.iter().enumerate() {
            let reading = |case: usize| models.reading(&chosen.shown, case, &own.measure);
            let mine = models.bounds.iter().enumerate();
            let mine: Vec<_> = mine.filter(|(_, bound)| bound.limit == Some(position)).collect();
            // How far each number is from its bound, relative to its size.
            let far = |k: usize| -models.task.limits[k].value(&chosen.shown.point);
            let mut closest = mine[0].0;
            for (k, _) in &mine {
                if far(*k) < far(closest) {
                    closest = *k;
                }
            }
            let bound = models.bounds[closest];
            let known_time = reading(bound.case).value.is_some();
            let price = mine.iter().map(|(k, bound)| {
                let force = forces[*k] / bound.size;
                if bound.upper { -force } else { force }
            });
            let sign = if models.problem.goals[0].large { -1.0 } else { 1.0 };
            let price: f64 = price.sum::<f64>() * sign;
            // If only another choice from a list shows that it decides, a little
            // more room brings nothing, and nobody knows how much would.
            let strongest = mine.iter().map(|(k, _)| forces[*k]).fold(0.0, f64::max);
            let is_known = known && strongest != SHOWN;
            found.push(FoundLimit {
                text: own.to_string(),
                readings: (0..models.cases.len()).map(reading).collect(),
                kept: mine.iter().all(|(k, _)| -far(*k) <= models.task.tolerances[*k]),
                case: bound.case,
                margin: known_time.then(|| far(closest) * bound.size),
                decides: mine.iter().any(|(k, _)| forces[*k] > 0.0),
                price: (is_known && models.task.goals == task.goals).then_some(price + 0.0),
            });
        }
        found
    }

    /// How much the goal falls for each unit by which a limit is relaxed, and
    /// whether that is known. If not, limits that decide have a force of one.
    fn forces(
        &self,
        chosen: &Chosen,
        solution: &Solution,
        task: &Task,
        around: &Around,
    ) -> (Vec<f64>, bool) {
        let count = self.models.bounds.len();
        let mut forces = vec![0.0; count];
        let known = if let Some((descent, false)) = &chosen.descent {
            let steepest = task.goals.iter().flat_map(|row| {
                let slope = row.slope(&descent.point, self.models.scales(&chosen.place).len());
                slope.into_iter().map(f64::abs)
            });
            let least = WEAK * steepest.fold(0.0, f64::max);
            for (own, force) in forces.iter_mut().zip(&descent.forces) {
                *own = if *force > least { *force } else { 0.0 };
            }
            true
        } else {
            false
        };
        // Better designs that miss a limit show that it decides.
        let mut records: Vec<Record> = Vec::new();
        if !known && task.goals == self.models.task.goals && task.limits.len() == count {
            records.extend(solution.records.iter().cloned());
        }
        let near = around.others.iter().flatten();
        for (place, shown) in near.filter_map(|(place, shown)| Some((place, shown.as_ref()?))) {
            records.push(record(&self.models.task, place, &shown.point));
        }
        if !records.is_empty() {
            records.push(self.record(chosen));
            for k in decisive(&records, &self.tolerances(), CLEARLY) {
                if forces[k] == 0.0 {
                    forces[k] = if known { SHOWN } else { 1.0 };
                }
            }
        }
        (forces, known)
    }
}

/// How much worse a goal may become for the other one at an end of a curve, as a
/// part of its range on the curve. At a smooth end, the other goal gains by the
/// root of this, which must stay small.
const EQUAL: f64 = 1e-9;

/// How far designs are away that give slopes of functions of the program.
const NEARBY: f64 = 1e-3;
