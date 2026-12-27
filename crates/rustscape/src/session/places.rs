//! Proposes places where a model could be split.

use std::fmt;

use super::{CompileOptions, Model, Options, Outcome};
use crate::Diagnostic;
use crate::results::Results as Recorded;
use rustscape_ir::{Origin, Parts};

/// The error at which the delay of a proposed coupler aims, relative to the largest
/// flow through it.
const AIM: f64 = 0.01;
/// By how much the reported error of a coupler can exceed the first estimate.
const RESERVE: f64 = 1.5;
/// What a step costs beside the unknowns, as if there were so many more of them. This
/// and the two next numbers were measured with chains of up to 4,000 unknowns.
const FIXED_COST: f64 = 30.0;
/// How much more a step of a piece costs than the same unknowns in one piece.
const PIECE_COST: f64 = 1.3;
/// What an exchange costs, in steps of one unknown.
const EXCHANGE_COST: f64 = 75.0;
/// Gains below this are not worth the error.
const WORTH: f64 = 1.1;

/// A component of the library that a coupler can stand for.
struct Kind {
    /// The end of the path of its file.
    file: &'static str,
    /// A variable that only this component declares.
    state: &'static str,
    /// What flows through it.
    flow: &'static str,
    coupler: &'static str,
}

const KINDS: [Kind; 3] = [
    Kind {
        file: "foundation/electrical/elements/inductor.scape",
        state: "i_L",
        flow: "i",
        coupler: "foundation.electrical.couplers.split_inductor",
    },
    Kind {
        file: "foundation/mechanical/translational/spring.scape",
        state: "x",
        flow: "f",
        coupler: "foundation.mechanical.translational.split_spring",
    },
    Kind {
        file: "foundation/mechanical/rotational/spring.scape",
        state: "phi",
        flow: "t",
        coupler: "foundation.mechanical.rotational.split_spring",
    },
];

/// A component that a coupler could replace.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SplitPlace {
    /// The hierarchical name of the component.
    pub component: String,
    /// The coupler that can stand for it. It has no losses, so that a resistance of
    /// the component needs a component of its own.
    pub coupler: String,
    /// A delay in seconds with which the error should be about one percent.
    pub delay_time: f64,
    /// The error to expect from it, in the SI unit of the flow through the component.
    pub error: f64,
    /// The largest flow through the component during the run.
    pub largest: f64,
    /// Which share of the network lies on each side.
    pub shares: [f64; 2],
    /// How many times faster the run would be with this coupler alone.
    pub gain: f64,
}

/// Places where a model could be split. Nothing is split by proposing them.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SplitPlaces {
    /// All places, the best first.
    pub places: Vec<SplitPlace>,
    /// Components that should be replaced together, or none if nothing is to be gained.
    pub together: Vec<String>,
    /// How many times faster the run would then be.
    pub gain: f64,
    /// The number of threads that this assumes.
    pub threads: usize,
    /// Why there is nothing to gain, if so.
    pub reason: Option<String>,
}

/// The work of a run, as far as it is known.
struct Work {
    unknowns: f64,
    steps: f64,
    length: f64,
    threads: usize,
}

impl Work {
    /// How many times faster pieces of these sizes are than the whole network.
    fn gain(&self, sizes: &[usize], delay: f64) -> f64 {
        let total: usize = sizes.iter().sum();
        let windows = self.length / delay;
        let steps = self.steps.max(windows);
        let mut costs: Vec<f64> = sizes
            .iter()
            .map(|size| {
                let share = ratio(*size, total);
                PIECE_COST * (share * self.unknowns + FIXED_COST) * steps
            })
            .collect();
        costs.sort_by(|a, b| b.total_cmp(a));
        // Each thread takes the largest piece that is left.
        let mut busy = vec![0.0_f64; self.threads.max(1)];
        for cost in costs {
            if let Some(least) = busy.iter_mut().min_by(|a, b| a.total_cmp(b)) {
                *least += cost;
            }
        }
        let longest = busy.into_iter().fold(0.0, f64::max);
        (self.unknowns + FIXED_COST) * self.steps / (longest + EXCHANGE_COST * windows)
    }
}

fn ratio(part: usize, total: usize) -> f64 {
    let number = |k: usize| f64::from(u32::try_from(k).unwrap_or(u32::MAX));
    number(part) / number(total.max(1))
}

/// Rounds down to two digits.
fn rounded(value: f64) -> f64 {
    let digit = 10.0_f64.powf(value.log10().floor() - 1.0);
    let down = (value / digit + 1e-9).floor() * digit;
    // The nearest number that is written with two digits.
    format!("{down:.1e}").parse().unwrap_or(down)
}

impl Model {
    /// Runs the model once in one piece, and proposes components that a coupler could
    /// replace, with the gain and the error to expect. These are inductors and springs of
    /// the foundation library that are the only connection between two parts of the model;
    /// places that would need several couplers at once are not found.
    ///
    /// The gain is an estimate from the sizes of the parts, the number of steps and the
    /// delay. It can be larger if one part alone needs the short steps. `threads` of the
    /// options is the number of pieces at the same time, or zero for all processors.
    ///
    /// # Errors
    ///
    /// Fails if the model cannot be compiled or run.
    pub fn places_to_split(
        &self,
        compiling: &CompileOptions,
        options: &Options,
    ) -> Outcome<SplitPlaces> {
        let threads = options.processors();
        if options.stop <= 0.0 {
            let text = "places to split are found with a run, which must be longer than 0 s";
            return Err(Diagnostic::error("invalid-setting", text).into());
        }
        let found = self.replaceable();
        let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
        let parts = self.equations().parts_between(&names);
        if parts.links.is_empty() {
            let reason = match parts.looped.len() {
                0 => "it has no inductor or spring of the foundation library between two parts \
                      of the network"
                    .to_owned(),
                count => format!(
                    "none of its {count} inductors and springs is the only connection between \
                     two parts of the network"
                ),
            };
            return Ok(SplitPlaces::none(threads, reason));
        }
        let kind = |name: &str| found.iter().find(|own| own.0 == name).map(|own| own.1);
        let flows: Vec<(String, &Kind)> = parts
            .links
            .iter()
            .filter_map(|(name, _)| kind(name).map(|kind| (format!("{name}.{}", kind.flow), kind)))
            .collect();
        let record = flows.iter().map(|(flow, _)| flow.clone()).collect();
        let compiled = self.compile(compiling)?;
        let mut run = compiled.simulate(&Options {
            record,
            without: Vec::new(),
            interval: None,
            events: false,
            energy: false,
            profile: false,
            ..options.clone()
        })?;
        let begin = run.time();
        run.run()?;
        let work = Work {
            unknowns: ratio(compiled.unknowns(), 1),
            steps: ratio(usize::try_from(run.inner().statistics().steps).unwrap_or(1).max(1), 1),
            length: run.time() - begin,
            threads,
        };
        let results = run.results();
        let mut places = Vec::new();
        for (k, (flow, kind)) in flows.iter().enumerate() {
            let (largest, slope) = extremes(results.inner(), 1 + results.index(flow)?)?;
            let mut split = vec![false; flows.len()];
            split[k] = true;
            // Nothing flows, or nothing changes: any delay is good enough.
            let delay = AIM * largest / (RESERVE * slope);
            let delay = if delay.is_finite() { delay } else { f64::INFINITY };
            let delay_time = rounded(delay.min(work.length / 50.0));
            let [a, b] = shares(&parts, k);
            places.push(SplitPlace {
                component: parts.links[k].0.clone(),
                coupler: kind.coupler.to_owned(),
                delay_time,
                error: RESERVE * slope * delay_time,
                largest,
                shares: [a, b],
                gain: work.gain(&parts.pieces(&split), delay_time),
            });
        }
        Ok(choose(&parts, places, &work))
    }

    /// Components that a coupler can stand for.
    fn replaceable(&self) -> Vec<(String, &'static Kind)> {
        let mut found = Vec::new();
        for own in &self.equations().variables {
            let Some((component, name)) = own.name.rsplit_once('.') else { continue };
            let Origin::Source { file, .. } = &own.origin else { continue };
            let kind = KINDS.iter().find(|kind| kind.state == name && file.ends_with(kind.file));
            found.extend(kind.map(|kind| (component.to_owned(), kind)));
        }
        found
    }
}

/// The largest value and the largest slope of a recorded column.
fn extremes(results: &Recorded, column: usize) -> Result<(f64, f64), Diagnostic> {
    let (mut largest, mut steepest) = (0.0_f64, 0.0_f64);
    let mut last: Option<(f64, f64)> = None;
    let mut start = 0;
    while start < results.rows() {
        // Older values can be in a file.
        let range = start..results.rows().min(start + 65_536);
        start = range.end;
        let times = results.read(0, range.clone())?;
        for (time, value) in times.into_iter().zip(results.read(column, range)?) {
            largest = largest.max(value.abs());
            if let Some((before, own)) = last.filter(|(before, _)| time > *before) {
                steepest = steepest.max(((value - own) / (time - before)).abs());
            }
            last = Some((time, value));
        }
    }
    Ok((largest, steepest))
}

/// The share of the variables on each side of a link, if the model is split only there.
fn shares(parts: &Parts, link: usize) -> [f64; 2] {
    let mut split = vec![false; parts.links.len()];
    split[link] = true;
    let sizes = parts.pieces_at(&split, parts.links[link].1);
    let total = sizes[0] + sizes[1];
    sizes.map(|size| ratio(size, total))
}

/// Finds the places that are best together: one after the other, each time the one that
/// gains most, or that divides the network most evenly if several gain the same.
fn choose(parts: &Parts, mut places: Vec<SplitPlace>, work: &Work) -> SplitPlaces {
    let mut split = vec![false; places.len()];
    let mut delay = f64::INFINITY;
    let (mut chosen, mut useful, mut gain) = (Vec::new(), 0, 1.0);
    while chosen.len() < places.len().min(2 * work.threads) {
        let mut best: Option<(usize, f64, f64)> = None;
        for k in (0..places.len()).filter(|k| !chosen.contains(k)) {
            split[k] = true;
            let sizes = parts.pieces(&split);
            split[k] = false;
            let with = work.gain(&sizes, delay.min(places[k].delay_time));
            let total = sizes.iter().sum();
            let uneven = sizes.iter().map(|size| ratio(*size, total).powi(2)).sum();
            let better = |(_, most, before): (usize, f64, f64)| {
                with > most * 1.02 || (with > most * 0.98 && uneven < before)
            };
            if best.is_none_or(better) {
                best = Some((k, with, uneven));
            }
        }
        let Some((k, with, _)) = best else { break };
        (split[k], delay) = (true, delay.min(places[k].delay_time));
        chosen.push(k);
        // A piece more may only gain together with the next one.
        if with > gain * WORTH {
            (gain, useful) = (with, chosen.len());
        }
    }
    let together: Vec<String> =
        chosen[..useful].iter().map(|k| places[*k].component.clone()).collect();
    places.sort_by(|a, b| b.gain.total_cmp(&a.gain));
    let reason = together.is_empty().then(|| no_gain(&places[0], work));
    SplitPlaces { places, together, gain, threads: work.threads, reason }
}

fn no_gain(best: &SplitPlace, work: &Work) -> String {
    let windows = work.length / best.delay_time;
    if work.threads < 2 {
        "with one thread, pieces only gain if one of them needs much shorter steps than a large \
         rest, which this estimate cannot see"
            .to_owned()
    } else if windows > work.steps {
        format!(
            "an error of one percent at the best place, `{}`, needs a delay of {:.1e} s, so that \
             the pieces would take {:.1} times as many steps",
            best.component,
            best.delay_time,
            windows / work.steps
        )
    } else if best.shares[0].max(best.shares[1]) > 0.75 {
        format!(
            "even at the best place, `{}`, {:.0} % of the network stay in one piece",
            best.component,
            100.0 * best.shares[0].max(best.shares[1])
        )
    } else {
        "the network is so small that exchanging values takes longer than its equations".to_owned()
    }
}

impl SplitPlaces {
    fn none(threads: usize, reason: String) -> Self {
        Self { places: Vec::new(), together: Vec::new(), gain: 1.0, threads, reason: Some(reason) }
    }
}

impl fmt::Display for SplitPlaces {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(reason) = &self.reason {
            writeln!(f, "splitting this model gains nothing: {reason}")?;
        } else {
            let names: Vec<String> = self.together.iter().map(|own| format!("`{own}`")).collect();
            writeln!(
                f,
                "expected to be {:.1} times as fast with {} threads, if split at {}",
                self.gain,
                self.threads,
                names.join(", ")
            )?;
        }
        if self.places.is_empty() {
            return Ok(());
        }
        writeln!(f, "places, each with its gain and error if it is the only one:")?;
        for own in self.places.iter().take(10) {
            let share = if own.largest > 0.0 { 100.0 * own.error / own.largest } else { 0.0 };
            writeln!(
                f,
                "  {}: {:.2} times as fast, {:.0} % and {:.0} % of the network, error {:.1e} of \
                 {:.1e} ({share:.1} %)\n    {}(delay_time = {:e})",
                own.component,
                own.gain,
                100.0 * own.shares[0],
                100.0 * own.shares[1],
                own.error,
                own.largest,
                own.coupler,
                own.delay_time
            )?;
        }
        if self.places.len() > 10 {
            writeln!(f, "  and {} more", self.places.len() - 10)?;
        }
        writeln!(f, "A coupler has no losses; a resistance needs a component of its own.")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delays_are_rounded_down() {
        assert!((rounded(4.79e-6) - 4.7e-6).abs() < 1e-12);
        assert!((rounded(1.0e-3) - 1.0e-3).abs() < 1e-9);
    }

    #[test]
    fn gain_needs_threads_and_large_pieces() {
        let work = |unknowns, threads| Work { unknowns, steps: 1e4, length: 1.0, threads };
        assert!(work(4000.0, 4).gain(&[1, 1, 1, 1], 1e-3) > 2.5);
        assert!(work(4000.0, 1).gain(&[1, 1, 1, 1], 1e-3) < 1.0);
        assert!(work(10.0, 4).gain(&[1, 1], 1e-4) < 1.0);
        assert!(work(4000.0, 4).gain(&[1, 1], 1e-6) < 0.1);
    }
}
