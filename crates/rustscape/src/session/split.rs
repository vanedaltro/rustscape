//! Models in pieces with steps of their own.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use super::{CompileOptions, CompiledModel, Model, Options, Outcome, Results};
use crate::Diagnostic;
use crate::results::{Recording, Results as Recorded, Selection};
use crate::solver::{Pieces, Progress, Simulator};
use rustscape_ir::Passage;

/// A model in pieces that meet only at couplers, such as
/// `foundation.electrical.couplers.wave_line`.
#[derive(Debug, Clone)]
pub struct SplitModel {
    pieces: Vec<CompiledModel>,
    /// All variables in the order of the whole model.
    order: Arc<Vec<String>>,
    passages: Vec<Passage>,
    bypassed: Vec<String>,
}

/// The largest error of a coupler during a run.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct CouplerError {
    /// The hierarchical name of the coupler.
    pub coupler: String,
    /// How much of what enters at one end did not leave at the other, or how far the
    /// values at its two ends differed, in the SI unit of its variables whose
    /// names begin with `gap_`. Zero for a line in which waves travel, whose equations
    /// are exact.
    pub error: f64,
    /// The largest value of the same kind at its ends.
    pub largest: f64,
}

/// What a run in pieces took, and how large its error is.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct SplitReport {
    /// Steps of each piece.
    pub steps: Vec<u64>,
    /// The number of unknowns of each piece.
    pub unknowns: Vec<usize>,
    /// How long the pieces go on before they exchange values, in seconds.
    pub window: f64,
    /// One entry for each coupler.
    pub couplers: Vec<CouplerError>,
    /// Couplers and delays that separate nothing; see [`SplitModel::idle`].
    pub idle: Vec<String>,
}

/// A run of a model in pieces.
pub struct SplitSimulation {
    model: SplitModel,
    options: Options,
    pieces: Pieces,
    recording: Recording,
    /// What each piece recorded, or nothing if nobody wants its variables.
    stores: Vec<Option<Recorded>>,
    started: bool,
}

/// Where the error of a coupler can be read.
struct Gauge {
    coupler: String,
    /// Piece and name of its variables.
    gaps: Vec<(usize, String)>,
    sizes: Vec<(usize, String)>,
}

impl Gauge {
    /// What the pieces saw at the ends of all their steps. The times of the exchanges
    /// alone would not do: a signal that repeats with them always looks the same there.
    fn read(&self, runs: &[Simulator]) -> CouplerError {
        let most = |list: &[(usize, String)]| {
            let values = list.iter().filter_map(|(piece, name)| runs[*piece].peak(name));
            values.fold(0.0, f64::max)
        };
        CouplerError {
            coupler: self.coupler.clone(),
            error: most(&self.gaps),
            largest: most(&self.sizes),
        }
    }
}

fn refuse(text: &str) -> Diagnostic {
    Diagnostic::error("cannot-split", text)
}

impl Model {
    /// Splits the model at the couplers in it. Each piece then has steps of its own,
    /// and several pieces can be computed at the same time.
    ///
    /// # Errors
    ///
    /// Fails if there is no coupler, if the parts on both sides of all of them are also
    /// connected in another way, or if a piece cannot be compiled. Phasors are refused,
    /// because a piece alone cannot tell what alternates in the others, and so are chosen
    /// faults, whose record would be lost.
    pub fn split(&self, options: &CompileOptions) -> Outcome<SplitModel> {
        if options.phasor.is_some() {
            return Err(refuse("a run with phasors cannot be split into pieces").into());
        }
        if !self.chosen_faults().is_empty() {
            return Err(refuse("a model with chosen faults cannot be split into pieces").into());
        }
        let division = self.equations().divide()?;
        if division.passages.is_empty() {
            let message = match division.bypassed.first() {
                None => refuse("the model has no coupler at which it could be split").help(
                    "put one of `foundation.electrical.couplers`, `split_spring`, `split_mass` \
                     or `split_volume` between its parts",
                ),
                Some(name) => refuse(&format!(
                    "the parts of the model on both sides of `{name}` are also connected in \
                     another way"
                ))
                .help("a signal, a sensor or a second branch can connect them"),
            };
            return Err(message.into());
        }
        let source = self.parts().1;
        let mut pieces = Vec::new();
        for piece in division.pieces {
            pieces.push(Self::from_parts(piece, Arc::clone(&source)).compile(options)?);
        }
        let order = self.equations().variables.iter().map(|own| own.name.clone()).collect();
        Ok(SplitModel {
            pieces,
            order: Arc::new(order),
            passages: division.passages,
            bypassed: division.bypassed,
        })
    }
}

impl SplitModel {
    /// The pieces.
    #[must_use]
    pub fn pieces(&self) -> &[CompiledModel] {
        &self.pieces
    }

    /// The couplers between pieces.
    #[must_use]
    pub fn couplers(&self) -> Vec<&str> {
        let names: BTreeSet<&str> = self.passages.iter().map(|own| own.coupler.as_str()).collect();
        names.into_iter().collect()
    }

    /// Couplers and delays that separate nothing, because their sides are also
    /// connected in another way.
    #[must_use]
    pub fn idle(&self) -> &[String] {
        &self.bypassed
    }

    /// Prepares a run. `threads` of the options is the number of pieces that are
    /// computed at the same time.
    ///
    /// # Errors
    ///
    /// Fails if an option makes no sense, or cannot be used with pieces: these need an
    /// `interval`, because each has its own steps, and keep no accounts of energy and no
    /// profile.
    pub fn simulate(&self, options: &Options) -> Outcome<SplitSimulation> {
        options.check()?;
        if options.interval.is_none() || options.events {
            let text = "the pieces of a model have steps of their own, so that values can only be \
                        recorded at multiples of an interval";
            return Err(refuse(text).help("choose the option `interval` without `events`").into());
        }
        if options.energy || options.profile {
            return Err(refuse("a run in pieces keeps no accounts of energy and no profile").into());
        }
        let names: Vec<Vec<String>> = self.pieces.iter().map(shown).collect();
        let all: Vec<&str> = names.iter().flatten().map(String::as_str).collect();
        let chosen = options.selection().choose(&all).map_err(|own| self.explain(own))?;
        let chosen: BTreeSet<&str> = chosen.into_iter().collect();
        let recording = options.recording(std::iter::empty());
        let gauges = self.gauges();
        let (mut runs, mut stores) = (Vec::new(), Vec::new());
        for (piece, names) in self.pieces.iter().zip(&names) {
            let made = Simulator::new(Arc::clone(piece.inner()), options.settings());
            let mut run = made.map_err(|own| self.explain(own))?;
            let peaks = gauges.iter().flat_map(|own| own.gaps.iter().chain(&own.sizes));
            let peaks: Vec<&str> = peaks.map(|own| own.1.as_str()).collect();
            run.follow_peaks(&peaks);
            let own: Vec<&str> =
                names.iter().map(String::as_str).filter(|name| chosen.contains(name)).collect();
            let store = if own.is_empty() {
                None
            } else {
                let recording = recording.clone().selecting(Selection::new(&own));
                Some(recording.attach(&mut run).map_err(|own| self.explain(own))?)
            };
            runs.push(run);
            stores.push(store);
        }
        let pieces = Pieces::new(runs, &self.passages).map_err(|own| self.explain(own))?;
        Ok(SplitSimulation {
            model: self.clone(),
            options: options.clone(),
            pieces,
            recording,
            stores,
            started: false,
        })
    }

    fn explain(&self, errors: Vec<Diagnostic>) -> super::Error {
        self.pieces[0].explain(errors)
    }

    fn gauges(&self) -> Vec<Gauge> {
        let mut gauges: BTreeMap<&str, Gauge> = BTreeMap::new();
        for name in self.couplers() {
            let coupler = name.to_owned();
            let (gaps, sizes) = (Vec::new(), Vec::new());
            gauges.insert(name, Gauge { coupler, gaps, sizes });
        }
        for (k, piece) in self.pieces.iter().enumerate() {
            for name in shown(piece) {
                let Some((owner, own)) = name.rsplit_once('.') else { continue };
                let Some(gauge) = gauges.get_mut(owner) else { continue };
                if own.starts_with("gap_") {
                    gauge.gaps.push((k, name));
                } else if own.starts_with("late_") {
                    gauge.sizes.push((k, name));
                }
            }
        }
        gauges.into_values().collect()
    }
}

/// The names of everything that a piece computes, without internal ones.
fn shown(piece: &CompiledModel) -> Vec<String> {
    piece.variables().into_iter().map(|own| own.name).collect()
}

impl fmt::Debug for SplitSimulation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SplitSimulation")
            .field("pieces", &self.model.pieces.len())
            .field("time", &self.time())
            .field("options", &self.options)
            .finish_non_exhaustive()
    }
}

impl SplitSimulation {
    /// The model in pieces.
    #[must_use]
    pub fn model(&self) -> &SplitModel {
        &self.model
    }

    /// The time that all pieces have reached.
    #[must_use]
    pub fn time(&self) -> f64 {
        self.pieces.time()
    }

    /// The present value of a variable in SI units, or `None` if there is none of this
    /// name.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<f64> {
        self.pieces.runs().iter().find_map(|run| run.value(name))
    }

    /// Advances all pieces to a time in seconds, and starts them before if necessary.
    ///
    /// # Errors
    ///
    /// Fails if the equations of a piece cannot be solved, or if a coupler exceeds its
    /// limit. The message names the coupler.
    pub fn advance_to(&mut self, time: f64) -> Outcome<Progress> {
        let result = self.advance(time);
        result.map_err(|errors| self.model.explain(errors))
    }

    fn advance(&mut self, time: f64) -> Result<Progress, Vec<Diagnostic>> {
        let Self { pieces, stores, .. } = self;
        let record = |run: &mut Simulator, store: &mut Option<Recorded>, to| match store {
            Some(store) => store.advance(run, to),
            None => run.advance(to),
        };
        if !self.started {
            pieces.start(self.model.pieces[0].start())?;
            for (run, store) in pieces.runs_mut().iter_mut().zip(stores.iter_mut()) {
                let time = run.time();
                record(run, store, time)?;
            }
            self.started = true;
        }
        let threads = self.options.processors().min(stores.len());
        pieces.advance_with(time, threads, stores, record)
    }

    /// Advances to the `stop` time of the options.
    ///
    /// # Errors
    ///
    /// Fails like [`advance_to`](Self::advance_to).
    pub fn run(&mut self) -> Outcome<Progress> {
        self.advance_to(self.options.stop)
    }

    /// Everything that was recorded, as if the model had run in one piece.
    ///
    /// # Errors
    ///
    /// Fails if a temporary file cannot be read or written.
    pub fn results(&self) -> Outcome<Results> {
        let mut own = Vec::new();
        for store in self.stores.iter().flatten() {
            own.push(store.duplicate()?);
        }
        Ok(Results(Arc::new(Recorded::joined(&own, &self.recording, &self.model.order)?)))
    }

    /// Warnings of all pieces.
    #[must_use]
    pub fn warnings(&self) -> Vec<Diagnostic> {
        let runs = self.pieces.runs().iter().zip(&self.model.pieces);
        let each = |(run, model): (&Simulator, &CompiledModel)| {
            let lines = |own: &Diagnostic| model.source().with_line(own.clone());
            run.warnings().iter().map(lines).collect::<Vec<_>>()
        };
        runs.flat_map(each).collect()
    }

    /// The work of each piece and the error of each coupler so far.
    #[must_use]
    pub fn report(&self) -> SplitReport {
        let runs = self.pieces.runs();
        SplitReport {
            steps: runs.iter().map(|run| run.statistics().steps).collect(),
            unknowns: self.model.pieces.iter().map(CompiledModel::unknowns).collect(),
            window: self.pieces.window(),
            couplers: self.model.gauges().iter().map(|own| own.read(runs)).collect(),
            idle: self.model.bypassed.clone(),
        }
    }
}

impl fmt::Display for SplitReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "{} pieces that exchange values every {:.3e} s",
            self.steps.len(),
            self.window
        )?;
        for (k, (steps, unknowns)) in self.steps.iter().zip(&self.unknowns).enumerate() {
            writeln!(f, "  piece {}: {unknowns} unknowns, {steps} steps", k + 1)?;
        }
        writeln!(f, "largest error of each coupler, beside the tolerances of the solver")?;
        for own in &self.couplers {
            if own.largest == 0.0 {
                writeln!(f, "  {}: none", own.coupler)?;
                continue;
            }
            let share = 100.0 * own.error / own.largest;
            writeln!(
                f,
                "  {}: {:.3e} of {:.3e} ({share:.3} %)",
                own.coupler, own.error, own.largest
            )?;
        }
        if !self.idle.is_empty() {
            writeln!(f, "delays that separate nothing: {}", self.idle.join(", "))?;
        }
        Ok(())
    }
}
