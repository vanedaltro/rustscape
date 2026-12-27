//! Which designs are computed, and which of them is the best.

use super::descent::{Descent, End, Point, Rules, Task, Trial, descend};
use super::population::{Archive, as_float, evolve, neighbours, scatter};
use crate::random::Draws;
use crate::sweep::{SweepOptions, in_parallel};

/// What values a parameter can have. A design has a place for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Axis {
    /// Any place from 0 to 1.
    Range,
    /// One of so many places with an order: 0, 1, 2 and so on.
    Steps(usize),
    /// One of so many things without an order.
    Kinds(usize),
}

impl Axis {
    pub fn count(self) -> usize {
        match self {
            Self::Range => 1,
            Self::Steps(count) | Self::Kinds(count) => count,
        }
    }
}

/// Whatever computes designs.
pub(crate) trait Bench: Sync {
    /// Computes a design, with slopes by all places with a range if asked for.
    /// `thread` tells designs apart that are computed at the same time.
    fn compute(&self, place: &[f64], slopes: bool, thread: usize) -> Trial;
}

/// How good a design is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Score {
    /// The largest violation of a limit relative to its size, or zero.
    pub violation: f64,
    pub goal: f64,
}

impl Score {
    pub const FAILED: Self = Self { violation: f64::INFINITY, goal: f64::INFINITY };

    pub fn is_better(&self, other: &Self) -> bool {
        if self.violation == other.violation {
            return self.goal < other.goal;
        }
        self.violation < other.violation
    }

    pub fn is_kept(&self) -> bool {
        self.violation == 0.0
    }

    /// Whether it is better by more than rounding.
    pub fn is_clearly_better(&self, other: &Self) -> bool {
        // Any design is better than one that failed.
        let less = |a: f64, b: f64| if b.is_finite() { a < b - 1e-9 * b.abs() } else { a < b };
        if self.violation == other.violation {
            return less(self.goal, other.goal);
        }
        less(self.violation, other.violation)
    }

    /// Whether both are equally good for all purposes. `size` is the typical size
    /// of a goal.
    fn is_like(&self, other: &Self, size: f64) -> bool {
        let near = |a: f64, b: f64, size: f64| (a - b).abs() <= SAME * size;
        self.is_kept() == other.is_kept()
            && near(self.violation, other.violation, other.violation)
            && (!other.is_kept() || near(self.goal, other.goal, size))
    }
}

/// A design that was computed without slopes.
#[derive(Debug, Clone)]
pub(crate) struct Record {
    pub place: Vec<f64>,
    pub score: Score,
    /// The values of all limits, which are kept below their tolerance.
    pub limits: Vec<f64>,
}

/// What to search for and how.
pub(crate) struct Plan<'a> {
    pub axes: Vec<Axis>,
    pub task: Task,
    pub bench: &'a dyn Bench,
    /// Whether slopes can be asked for.
    pub smooth: bool,
    /// Designs to begin with.
    pub seeds: Vec<Vec<f64>>,
    pub starts: usize,
    pub seed: u64,
    /// Up to so many combinations are all computed.
    pub combinations: usize,
    /// How single searches end. `trials` is for all of them together.
    pub rules: Rules,
    pub sweep: SweepOptions,
}

/// How much of all possible designs was seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Seen {
    /// Every one of so many combinations was computed.
    All(usize),
    /// For each of so many combinations the best continuous parameters were
    /// searched.
    Each(usize),
    /// Only some of them.
    Some,
}

/// A place where a search ended.
#[derive(Debug, Clone)]
pub(crate) struct Candidate {
    pub place: Vec<f64>,
    pub score: Score,
    pub end: End,
    /// The search with slopes that ended here, and whether it only looked for the
    /// design that comes closest to keeping the limits.
    pub descent: Option<(Descent, bool)>,
}

/// What a search has found.
pub(crate) struct Solution {
    /// The places where searches ended, the best one first.
    pub candidates: Vec<Candidate>,
    /// How many searches there were, and how many of them ended at a design as
    /// good as the best one.
    pub searches: usize,
    pub reached: usize,
    pub seen: Seen,
    /// Designs that were computed without slopes.
    pub records: Vec<Record>,
    /// Whether slopes did not lead to the best place, so that it was searched
    /// without them.
    pub bent: bool,
}

/// Goals that differ by less than this part of their size count as the same, and
/// so do places that differ by less than this part of each range.
const SAME: f64 = 1e-4;

/// The most and the fewest designs for one search with slopes.
const MOST_TRIALS: usize = 400;
const FEWEST_TRIALS: usize = 30;

/// About how many designs a search with slopes takes, to compare its cost with
/// that of combinations.
const USUAL_TRIALS: usize = 50;

/// How many other places are tried if a search cannot begin where it should.
const RETRIES: usize = 20;

impl Plan<'_> {
    /// The number of combinations of all parameters without a range.
    pub fn choices(&self) -> usize {
        self.axes.iter().fold(1, |count, axis| count.saturating_mul(axis.count()))
    }

    fn has_range(&self) -> bool {
        self.axes.contains(&Axis::Range)
    }

    /// The combination with a number, of which the last parameter changes fastest.
    /// Places with a range stay as they are.
    fn choose(&self, place: &mut [f64], mut number: usize) {
        for (own, axis) in place.iter_mut().zip(&self.axes).rev() {
            if *axis != Axis::Range {
                *own = as_float(number % axis.count());
                number /= axis.count();
            }
        }
    }

    fn record(&self, place: &[f64], point: &Point) -> Record {
        let limits = self.task.limits.iter().map(|row| row.value(point)).collect();
        Record { place: place.to_vec(), score: self.score(point), limits }
    }

    pub fn score(&self, point: &Point) -> Score {
        Score { violation: self.task.violation(point), goal: self.task.goal(point) }
    }

    /// Computes designs on all threads. Those that failed or were not computed
    /// give nothing.
    pub fn compute_all(&self, places: &[&Vec<f64>]) -> Vec<Option<Record>> {
        let mut found = in_parallel(places.len(), &self.sweep, |index, thread| {
            let place = places[index];
            Some((
                index,
                match self.bench.compute(place, false, thread) {
                    Trial::Done(point) => Some(self.record(place, &point)),
                    _ => None,
                },
            ))
        });
        found.sort_by_key(|(index, _)| *index);
        found.into_iter().map(|(_, record)| record).collect()
    }

    /// Searches for the best design. There is no candidate if no design could be
    /// computed.
    pub fn solve(&self) -> Solution {
        let choices = self.choices();
        let ranged = self.has_range();
        if !ranged && choices <= self.combinations {
            return self.enumerate(choices);
        }
        let cost = choices.saturating_mul(self.starts).saturating_mul(USUAL_TRIALS);
        if self.smooth && ranged && (choices == 1 || cost <= self.combinations) {
            return self.descents(choices);
        }
        self.populations(Vec::new(), false)
    }

    /// Computes every combination.
    fn enumerate(&self, choices: usize) -> Solution {
        let mut places = vec![vec![0.0; self.axes.len()]; choices];
        for (number, place) in places.iter_mut().enumerate() {
            self.choose(place, number);
        }
        let mut archive = Archive::default();
        archive.compute(self, &places);
        let stopped = self.sweep.stop.is_stopped();
        let best = archive.best().map(|best| Candidate {
            place: best.place.clone(),
            score: best.score,
            end: if stopped { End::Stopped } else { End::Settled },
            descent: None,
        });
        Solution {
            candidates: best.into_iter().collect(),
            searches: 1,
            reached: 1,
            seen: if stopped { Seen::Some } else { Seen::All(choices) },
            records: archive.records,
            bent: false,
        }
    }

    /// Searches with slopes from several starts, for each combination.
    fn descents(&self, choices: usize) -> Solution {
        let searches = choices * self.starts;
        let trials = (self.rules.trials / searches).clamp(FEWEST_TRIALS, MOST_TRIALS);
        let found = in_parallel(searches, &self.sweep, |index, thread| {
            let (choice, start) = (index / self.starts, index % self.starts);
            let mut draws = Draws::new(self.seed, start as u64);
            let mut first = match self.seeds.get(start) {
                Some(seed) => seed.clone(),
                None => scatter(&self.axes, &mut draws),
            };
            if choices > 1 {
                self.choose(&mut first, choice);
            }
            // Nothing at all would end the thread.
            Some((index, self.approach(first, Some(&mut draws), trials, thread)))
        });
        let candidates = in_order(found);
        // The kinks of the best place matter, and those of others do not.
        let bent = candidates.iter().fold(None, |best: Option<&Candidate>, own| match best {
            Some(best) if !own.score.is_better(&best.score) => Some(best),
            _ => Some(own),
        });
        if bent.is_some_and(|best| best.end == End::Stuck) {
            return self.populations(candidates, true);
        }
        let stopped = self.sweep.stop.is_stopped();
        let seen = if choices > 1 && !stopped { Seen::Each(choices) } else { Seen::Some };
        ranked(candidates, (searches, seen), Vec::new(), false)
    }

    /// Searches with slopes from one place, whose combination stays. If limits
    /// cannot be kept from there, it looks for a place that keeps them.
    fn approach(
        &self,
        first: Vec<f64>,
        draws: Option<&mut Draws>,
        trials: usize,
        thread: usize,
    ) -> Option<Candidate> {
        let free: Vec<usize> =
            (0..self.axes.len()).filter(|k| self.axes[*k] == Axis::Range).collect();
        let mut start = first;
        let mut begin = self.bench.compute(&start, true, thread);
        if let Some(draws) = draws {
            for _ in 0..RETRIES {
                if !matches!(begin, Trial::Failed) {
                    break;
                }
                let other = scatter(&self.axes, draws);
                start = self.fill(&start, &free.iter().map(|k| other[*k]).collect::<Vec<_>>());
                begin = self.bench.compute(&start, true, thread);
            }
        }
        let Trial::Done(point) = begin else { return None };
        let mut left = trials;
        let mut search = |task: &Task, place: Vec<f64>, point: Point| {
            self.descend_at(task, &start, (place, point), &mut left, thread)
        };
        let own: Vec<f64> = free.iter().map(|k| start[*k]).collect();
        let mut found = search(&self.task, own, point);
        let mut closest = false;
        let lost = |found: &Descent| {
            self.task.violation(&found.point) > 0.0
                && !matches!(found.end, End::Stopped | End::Exhausted)
        };
        if lost(&found) {
            let near = search(&self.task.closest(), found.place.clone(), found.point.clone());
            if self.task.violation(&near.point) > 0.0 {
                (found, closest) = (near, true);
            } else {
                found = search(&self.task, near.place, near.point);
            }
        }
        Some(Candidate {
            place: self.fill(&start, &found.place),
            score: self.score(&found.point),
            end: found.end,
            descent: Some((found, closest)),
        })
    }

    /// Searches with slopes from places of the parameters with a range, while the
    /// others stay as in `whole`.
    pub fn descend_at(
        &self,
        task: &Task,
        whole: &[f64],
        first: (Vec<f64>, Point),
        trials: &mut usize,
        thread: usize,
    ) -> Descent {
        let rules = Rules { trials: *trials, ..self.rules };
        descend(task, first, rules, &mut |own| {
            *trials = trials.saturating_sub(1);
            self.bench.compute(&self.fill(whole, own), true, thread)
        })
    }

    /// A design with new places for the parameters with a range.
    pub fn fill(&self, whole: &[f64], own: &[f64]) -> Vec<f64> {
        let mut place = whole.to_vec();
        let ranged = place.iter_mut().zip(&self.axes).filter(|(_, axis)| **axis == Axis::Range);
        ranged.zip(own).for_each(|((place, _), value)| *place = *value);
        place
    }

    /// Searches with populations, which also get the places where searches with
    /// slopes ended. What they find is improved with slopes if there are any.
    fn populations(&self, mut candidates: Vec<Candidate>, bent: bool) -> Solution {
        let count = self.starts.div_ceil(4);
        let mut seeds: Vec<Vec<f64>> = candidates.iter().map(|own| own.place.clone()).collect();
        seeds.extend(self.seeds.iter().cloned());
        let earlier = candidates.len();
        let mut archive = Archive::default();
        for number in 0..count {
            let own = if number == 0 { &seeds[..] } else { &[] };
            let trials = self.rules.trials / count;
            let Some(evolved) = evolve(self, number as u64, own, trials, &mut archive) else {
                break;
            };
            if evolved.score == Score::FAILED {
                continue;
            }
            let end = if evolved.settled { End::Settled } else { End::Exhausted };
            let (place, score) = (evolved.place, evolved.score);
            let own = Candidate { place, score, end, descent: None };
            candidates.push(self.improve(own, &mut archive));
        }
        if self.sweep.stop.is_stopped()
            && let Some(best) = archive.best()
        {
            let (place, score) = (best.place.clone(), best.score);
            candidates.push(Candidate { place, score, end: End::Stopped, descent: None });
        }
        // Searches with slopes before them count only as a begin.
        let searches = if earlier > 0 { candidates.len() } else { count };
        ranked(candidates, (searches, Seen::Some), archive.records, bent)
    }

    /// Looks around the best design of a population.
    fn improve(&self, mut best: Candidate, archive: &mut Archive) -> Candidate {
        if !self.has_range() {
            loop {
                let near = neighbours(&self.axes, &best.place, true);
                let Some(scores) = archive.compute(self, &near) else { return best };
                let before = best.score;
                for (place, score) in near.into_iter().zip(scores) {
                    if score.is_better(&best.score) {
                        (best.place, best.score) = (place, score);
                    }
                }
                if best.score == before {
                    return best;
                }
            }
        }
        if !self.smooth {
            return best;
        }
        // Another combination can be better with other continuous parameters.
        for _ in 0..10 {
            let mut near = vec![best.place.clone()];
            near.extend(neighbours(&self.axes, &best.place, false));
            let found = in_parallel(near.len(), &self.sweep, |index, thread| {
                let place = near[index].clone();
                Some((index, self.approach(place, None, USUAL_TRIALS, thread)))
            });
            let before = best.score;
            for own in in_order(found) {
                // At a kink, a search with slopes says less than the population.
                if own.score.is_better(&best.score) {
                    let end = if own.end == End::Stuck { best.end } else { own.end };
                    best = Candidate { end, ..own };
                }
            }
            if !best.score.is_clearly_better(&before) || self.sweep.stop.is_stopped() {
                break;
            }
        }
        best
    }
}

/// What came out of all searches that could begin.
fn in_order(mut found: Vec<(usize, Option<Candidate>)>) -> Vec<Candidate> {
    found.sort_by_key(|(index, _)| *index);
    found.into_iter().filter_map(|(_, own)| own).collect()
}

/// Puts the best candidate first. Equally good ones stay in their order.
fn ranked(
    mut candidates: Vec<Candidate>,
    (searches, seen): (usize, Seen),
    records: Vec<Record>,
    bent: bool,
) -> Solution {
    let order = |a: &Candidate, b: &Candidate| {
        let violation = a.score.violation.total_cmp(&b.score.violation);
        violation.then(a.score.goal.total_cmp(&b.score.goal))
    };
    candidates.sort_by(order);
    let reached = candidates.first().map_or(0, |best| {
        let kept = candidates.iter().filter(|own| own.score.is_kept());
        let spread =
            kept.fold(0.0_f64, |most, own| most.max((own.score.goal - best.score.goal).abs()));
        let size = if best.score.goal == 0.0 { spread } else { best.score.goal.abs() };
        // A goal of about zero has no size, but its place has.
        let is_there = |own: &Candidate| {
            let near = |(a, b): (&f64, &f64)| (a - b).abs() <= SAME;
            own.score.is_kept() == best.score.is_kept()
                && own.place.iter().zip(&best.place).all(near)
        };
        let same = |own: &&Candidate| own.score.is_like(&best.score, size) || is_there(own);
        candidates.iter().filter(same).count()
    });
    Solution { candidates, searches, reached, seen, records, bent }
}

/// The limits without which there would be a better design among the records, or
/// a design at all if there is none. None of them can be left out. `margin` is a
/// part of the goal that does not count as better.
pub(crate) fn decisive(records: &[Record], tolerances: &[f64], margin: f64) -> Vec<usize> {
    let best = |kept: &[usize]| {
        let keeps = |own: &&Record| kept.iter().all(|k| own.limits[*k] <= tolerances[*k]);
        records.iter().filter(keeps).map(|own| own.score.goal).fold(f64::INFINITY, f64::min)
    };
    let mut kept: Vec<usize> = (0..tolerances.len()).collect();
    let goal = best(&kept);
    let limit = if goal.is_finite() { goal - margin * goal.abs() } else { goal };
    for k in 0..tolerances.len() {
        let fewer: Vec<usize> = kept.iter().copied().filter(|own| *own != k).collect();
        if best(&fewer) >= limit {
            kept = fewer;
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::super::descent::tests::{differenced, plain};
    use super::*;

    /// Computes designs with a formula of their real values.
    struct Formula {
        ranges: Vec<(f64, f64)>,
        numbers: fn(&[f64]) -> Vec<f64>,
    }

    impl Bench for Formula {
        fn compute(&self, place: &[f64], slopes: bool, _: usize) -> Trial {
            let real = |place: &[f64]| {
                let pairs = place.iter().zip(&self.ranges);
                (self.numbers)(&pairs.map(|(z, (low, step))| low + z * step).collect::<Vec<_>>())
            };
            if !slopes {
                return Trial::Done(Point { values: real(place), slopes: Vec::new() });
            }
            let mut point = differenced(&real, place);
            // Only the last two parameters have a range in these tests.
            for row in &mut point.slopes {
                row.drain(..place.len() - 2);
            }
            Trial::Done(point)
        }
    }

    fn plan<'a>(bench: &'a Formula, axes: &[Axis], threads: usize) -> Plan<'a> {
        let count = bench.numbers_of(axes).len();
        Plan {
            axes: axes.to_vec(),
            task: plain(count),
            bench,
            smooth: axes.contains(&Axis::Range),
            seeds: Vec::new(),
            starts: 8,
            seed: 1,
            combinations: 10_000,
            rules: Rules { tolerance: 1e-7, precision: 1e-12, trials: 40_000 },
            sweep: SweepOptions { threads, ..SweepOptions::default() },
        }
    }

    impl Formula {
        fn numbers_of(&self, axes: &[Axis]) -> Vec<f64> {
            let first = vec![0.0; axes.len()];
            match self.compute(&first, false, 0) {
                Trial::Done(point) => point.values,
                _ => Vec::new(),
            }
        }

        fn real(&self, place: &[f64]) -> Vec<f64> {
            place.iter().zip(&self.ranges).map(|(z, (low, step))| low + z * step).collect()
        }
    }

    /// Four gears with 12 to 60 teeth for a ratio of 1 to 6.931 (Sandgren 1990).
    /// There are 5.8 million combinations, of which the best is known.
    #[test]
    fn a_published_train_of_gears_is_found_among_millions() {
        let bench = Formula {
            ranges: vec![(12.0, 1.0); 4],
            numbers: |x| {
                let error = 1.0 / 6.931 - x[0] * x[1] / (x[2] * x[3]);
                vec![error * error]
            },
        };
        let mut plan = plan(&bench, &[Axis::Steps(49); 4], 4);
        (plan.starts, plan.rules.trials) = (100, 400_000);
        let found = plan.solve();
        let best = &found.candidates[0];
        assert!((best.score.goal - 2.700_857e-12).abs() < 1e-17, "{:e}", best.score.goal);
        let teeth = bench.real(&best.place);
        assert_eq!((teeth[0] * teeth[1], teeth[2] * teeth[3]), (304.0, 2107.0));
        assert_eq!(found.seen, Seen::Some);
    }

    /// The vessel for pressure of Kannan and Kramer (1994): two thicknesses in
    /// steps of 1/16 inch, a radius and a length.
    #[test]
    fn a_published_problem_with_steps_and_ranges_is_solved() {
        let bench = Formula {
            ranges: vec![(0.0625, 0.0625), (0.0625, 0.0625), (10.0, 190.0), (10.0, 190.0)],
            numbers: |x| {
                let (shell, head, r, l) = (x[0], x[1], x[2], x[3]);
                let cost = 0.6224 * shell * r * l
                    + 1.7781 * head * r * r
                    + 3.1661 * shell * shell * l
                    + 19.84 * shell * shell * r;
                let volume = std::f64::consts::PI * r * r * (l + 4.0 / 3.0 * r);
                vec![
                    cost,
                    0.0193 * r - shell,
                    0.00954 * r - head,
                    (1_296_000.0 - volume) / 1_296_000.0,
                    l / 240.0 - 1.0,
                ]
            },
        };
        let axes = [Axis::Steps(99), Axis::Steps(99), Axis::Range, Axis::Range];
        let solve = |threads: usize| plan(&bench, &axes, threads).solve();
        let found = solve(4);
        let best = &found.candidates[0];
        let real = bench.real(&best.place);
        assert!((best.score.goal / 6059.7143 - 1.0).abs() < 1e-6, "{real:?} {}", best.score.goal);
        assert_eq!((real[0], real[1]), (0.8125, 0.4375));
        assert!((real[2] / 42.098_446 - 1.0).abs() < 1e-5, "{real:?}");
        assert!((real[3] / 176.636_596 - 1.0).abs() < 1e-4, "{real:?}");
        let again = solve(1);
        assert_eq!(again.candidates[0].place, best.place);
        assert_eq!(again.reached, found.reached);
    }

    #[test]
    fn a_goal_of_zero_is_reached_from_all_starts() {
        // Every start ends at another tiny number.
        let bench = Formula {
            ranges: vec![(-10.0, 20.0); 2],
            numbers: |x| vec![(x[0] - 3.0).powi(2) + 2.0 * (x[1] - 1.0).powi(2)],
        };
        let found = plan(&bench, &[Axis::Range; 2], 2).solve();
        assert_eq!((found.reached, found.searches), (8, 8), "{:?}", found.candidates);
    }

    #[test]
    fn a_first_design_that_works_is_clearly_better() {
        let good = Score { violation: 2.0, goal: 1.0 };
        assert!(good.is_clearly_better(&Score::FAILED) && !Score::FAILED.is_clearly_better(&good));
        assert!(!Score::FAILED.is_clearly_better(&Score::FAILED));
    }

    #[test]
    fn many_combinations_are_told_apart_quickly() {
        let bench = Formula { ranges: vec![(0.0, 1.0); 2], numbers: |x| vec![x[0] - x[1]] };
        let mut many = plan(&bench, &[Axis::Steps(500); 2], 2);
        many.combinations = 250_000;
        // Comparing each with each other one would take minutes.
        let begin = std::time::Instant::now();
        let found = many.solve();
        assert_eq!(found.seen, Seen::All(250_000));
        assert_eq!(found.candidates[0].place, [0.0, 499.0]);
        assert!(begin.elapsed().as_secs() < 20, "{:?}", begin.elapsed());
    }

    #[test]
    fn a_small_problem_is_computed_completely() {
        let bench = Formula {
            ranges: vec![(1.0, 1.0); 3],
            numbers: |x| {
                let wish = (x[0] * x[1] - 21.3).abs() + 0.01 * x[2];
                vec![wish, x[0] - 6.0, 4.0 - x[2], x[1] - 100.0]
            },
        };
        let axes = [Axis::Steps(9), Axis::Kinds(9), Axis::Steps(9)];
        let whole = plan(&bench, &axes, 3).solve();
        assert_eq!((whole.seen, whole.records.len()), (Seen::All(729), 729));
        let best = &whole.candidates[0];
        assert_eq!(bench.real(&best.place), [3.0, 7.0, 4.0]);
        // Without the second limit, the last number would be smaller. The others
        // do not matter.
        assert_eq!(decisive(&whole.records, &[1e-9; 3], 0.0), [1]);

        // A population finds the same.
        let mut few = plan(&bench, &axes, 3);
        few.combinations = 100;
        let searched = few.solve();
        assert_eq!((searched.seen, &searched.candidates[0].place), (Seen::Some, &best.place));
    }
}
