//! Energy accounting: where the energy of a run comes from and where it goes.
//!
//! The power into a component is the sum, over its ports, of each flow times
//! the across variable there. It is integrated during the run from the solver's
//! own interpolation between steps, which is at least as accurate as the steps.
//!
//! When something hits a stop or is connected suddenly, speeds or voltages jump.
//! The energy exchanged is then the impulse times the mean of the values before
//! and after. If the solver cannot tell the impulse, it warns, and the accounts
//! leave this moment out.
//!
//! Only flows that give a power in watts take part, for example current times
//! voltage. Mass flow times pressure is not a power, nor is heat flow times
//! temperature. [`EnergyReport::left_out`] lists such flows. Energy that a
//! component turns into heat therefore counts as dissipated, even if a thermal
//! port carries it on.
//!
//! In a model with amplitudes, the power is the mean over a period, and the
//! square of an offset that decays counts in full.

mod audit;
mod offset;
pub(crate) mod ports;
mod report;
mod split;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use rustscape_compile::{CompiledModel, EnergyPlan};
use rustscape_ir::{ComponentId, Diagnostic, EnergyKind, ExprId, Library, Origin};
use rustscape_solve::tape::{Inputs, Tape};
use rustscape_solve::{Sample, Simulator};

pub use audit::Audit;
pub use ports::LeftOut;
pub use report::{EnergyAccount, EnergyReport};

use crate::names::{error, unknown};
use offset::{Pulsations, Waves};
use ports::{Crossing, Flow, Ports, owner};
use split::{Split, rates, symbols_in};

/// What is added up for each component, by position.
#[derive(Debug, Clone, Copy)]
enum Slot {
    /// Energy received through the ports.
    Absorbed,
    /// Size of all energy that passed the ports in either direction.
    Exchanged,
    /// Increase of the stored energy.
    Stored,
    /// Energy lost in steps with a loss.
    Lost,
    /// Energy that came from nowhere in steps with a gain.
    Gained,
    /// The least energy received up to any moment.
    Lowest,
    /// Moments at which the split was not possible.
    Unknown,
    /// Difference to the loss that was declared, step by step.
    Mismatch,
    /// Size of all changes of the declared store and all declared losses.
    Varied,
    /// Largest size of the declared store. Not a sum.
    Level,
    /// The declared store at the end of the last step. Not a sum.
    Held,
    /// Whether there was a last step.
    Begun,
}

/// Number of slots. The last ones have what the oscillations of the power and of
/// the stored energy had added at the end of the last step, and whether there
/// was one. After the slots of all components follows the mark of the meter.
const SLOTS: usize = 12 + offset::ENDS;

/// How much of what is declared may be missing before it is doubted.
const DOUBTFUL: f64 = 0.01;

/// The same relative to all energy that passed the ports, because the errors of
/// the solver grow with it.
const UNCERTAIN: f64 = 1e-4;

/// The same relative to the largest amount that is stored: the solver keeps the
/// states of a full store at rest only up to its tolerance.
const RESTLESS: f64 = 1e-6;

pub(crate) type Function = Arc<dyn Fn(&[f64]) -> f64 + Send + Sync>;

/// A function of some variables that a user declared.
#[derive(Clone)]
pub(crate) struct Rule {
    symbols: Vec<usize>,
    function: Function,
}

impl Rule {
    /// Looks up the variables by name.
    pub(crate) fn new(
        names: &BTreeMap<String, usize>,
        variables: &[&str],
        function: Function,
    ) -> Result<Self, Diagnostic> {
        let find = |name: &&str| {
            let known = names.keys().map(String::as_str);
            names.get(*name).copied().ok_or_else(|| unknown("there is no variable", name, known))
        };
        let symbols = variables.iter().map(find).collect::<Result<_, _>>()?;
        Ok(Self { symbols, function })
    }

    pub(crate) fn evaluate(&self, sample: &Sample) -> f64 {
        let values: Vec<f64> = self.symbols.iter().map(|k| sample.values[*k]).collect();
        (self.function)(&values)
    }
}

/// What a user or the model says about a component.
#[derive(Clone)]
enum Claim {
    Rule(Rule),
    Term(Arc<Term>),
    Sum(Vec<Self>),
}

/// The rate of change of a value at one sample of a step. The solver
/// interpolates with polynomials of degree five at most, and the six samples of a
/// step determine such a polynomial.
///
/// A step can be so short that rounding gives samples the same time. Only the
/// first of them counts, or the last at the end of the step.
fn rate(samples: &[Sample], position: usize, value: impl Fn(usize) -> f64) -> f64 {
    let here = samples[position].time;
    let end = samples.len() - 1;
    let distinct = |k: &usize| {
        let time = samples[*k].time;
        *k == end || time < samples[end].time && samples[..*k].iter().all(|own| own.time < time)
    };
    let places: Vec<usize> = (0..=end).filter(distinct).collect();
    // The derivative of the polynomial through all samples, by Lagrange.
    let weight = |own: usize| {
        let others = |skipped: usize| {
            let rest = places.iter().filter(move |k| **k != own && **k != skipped);
            rest.map(|k| samples[*k].time)
        };
        let base: f64 = others(own).map(|time| samples[own].time - time).product();
        let slopes = places.iter().filter(|k| **k != own);
        let slopes = slopes.map(|k| others(*k).map(|time| here - time).product::<f64>());
        slopes.sum::<f64>() / base
    };
    // Differences keep a constant from leaving anything but zero.
    let present = value(position);
    let change = |k: &usize| value(*k) - present;
    places.iter().filter(|k| **k != position).map(|k| weight(*k) * change(k)).sum()
}

impl Claim {
    /// The value at one sample of a step.
    fn evaluate(&self, samples: &[Sample], position: usize) -> f64 {
        let sample = &samples[position];
        match self {
            Self::Rule(rule) => rule.evaluate(sample),
            Self::Sum(terms) => terms.iter().map(|term| term.evaluate(samples, position)).sum(),
            Self::Term(term) => term.evaluate(samples, position)[0],
        }
    }

    /// What oscillates of a store at each sample of a step, if anything does.
    fn waves(&self, samples: &[Sample]) -> Option<Vec<Waves>> {
        match self {
            Self::Sum(terms) => {
                let add = |mut sum: Vec<Waves>, more: Vec<Waves>| {
                    let pairs = sum.iter_mut().flatten().flatten();
                    pairs.zip(more.iter().flatten().flatten()).for_each(|(a, b)| *a += b);
                    sum
                };
                terms.iter().filter_map(|term| term.waves(samples)).reduce(add)
            }
            Self::Term(term) if term.alternates => {
                let at = |position| {
                    let found = term.evaluate(samples, position);
                    [[found[1], found[2]], [found[3], found[4]]]
                };
                Some((0..samples.len()).map(at).collect())
            }
            Self::Rule(_) | Self::Term(_) => None,
        }
    }
}

/// An expression of the model.
struct Term {
    /// Its value, and what oscillates of it if it `alternates`.
    tape: Tape,
    alternates: bool,
    /// The symbols of which it needs the rates.
    rates: Vec<usize>,
}

impl Term {
    fn evaluate(&self, samples: &[Sample], position: usize) -> Vec<f64> {
        let sample = &samples[position];
        let mut symbols = Cow::Borrowed(sample.values);
        if !self.rates.is_empty() {
            let own = |symbol: &usize| rate(samples, position, |k| samples[k].values[*symbol]);
            symbols.to_mut().extend(self.rates.iter().map(own));
        }
        let inputs = Inputs {
            time: sample.time,
            symbols: &symbols,
            parameters: sample.parameters,
            fixed: &[],
            host: sample.host,
        };
        let (mut work, mut results) = (Vec::new(), Vec::new());
        self.tape.run(&inputs, &mut work, &mut results);
        results
    }
}

/// What each component of a model says itself: the energy it stores, the power
/// it loses, and where this is written.
struct Statements<'m> {
    model: &'m CompiledModel,
    owners: BTreeMap<&'m str, Vec<&'m EnergyPlan>>,
}

impl<'m> Statements<'m> {
    fn new(model: &'m CompiledModel) -> Self {
        let mut owners: BTreeMap<&str, Vec<&EnergyPlan>> = BTreeMap::new();
        for plan in &model.runtime().energies {
            owners.entry(plan.owner.as_str()).or_default().push(plan);
        }
        Self { model, owners }
    }

    /// The store and the loss of a component, if it states both.
    fn take(&mut self, path: &str) -> Option<([Claim; 2], Origin)> {
        let plans = self.owners.remove(path)?;
        let [stored, lost] = [EnergyKind::Stored, EnergyKind::Lost].map(|kind| {
            let own = plans.iter().filter(|plan| plan.kind == kind);
            own.map(|plan| self.claim(plan)).collect::<Vec<Claim>>()
        });
        let both = !stored.is_empty() && !lost.is_empty();
        both.then(|| ([Claim::Sum(stored), Claim::Sum(lost)], plans[0].origin.clone()))
    }

    /// Each term numbers its rates anew, so it has a tape of its own.
    fn claim(&self, plan: &EnergyPlan) -> Claim {
        let (graph, parameters) = (self.model.graph(), self.model.adjustable().len());
        let symbols = self.model.symbol_count() + plan.rates.len();
        let wanted: Vec<ExprId> = std::iter::once(plan.value).chain(plan.waves.clone()).collect();
        let tape = Tape::new(graph, &wanted, symbols, parameters, &[]);
        let rates = plan.rates.iter().map(|symbol| symbol.index()).collect();
        Claim::Term(Arc::new(Term { tape, alternates: !plan.waves.is_empty(), rates }))
    }
}

/// A component with ports.
#[derive(Clone)]
struct Part {
    path: String,
    origin: Origin,
    flows: Vec<Flow>,
    crossings: Vec<Crossing>,
    split: Arc<Split>,
    /// In radians per second, if the model has amplitudes.
    speed: f64,
    stored: Option<Claim>,
    lost: Option<Claim>,
    /// Where the model says what it stores and loses.
    stated: Option<Origin>,
}

/// Measures the energy that each component exchanges during a run.
///
/// The accounts tell three things apart: energy a component *supplied*, energy
/// it *stored*, and energy it *dissipated*. What a component stores is found
/// from its equations by asking what it would give back if time ran backwards.
/// If that has no answer, [`EnergyMeter::stores`] can supply it; otherwise its
/// energy is reported as unresolved.
///
/// A component can also say itself what it stores and loses, in Scape with
/// `Energy = stored` and `Energy = lost`, or with
/// [`ComponentBuilder::stores`](rustscape_ir::ComponentBuilder::stores). This is
/// used instead, and [`EnergyMeter::doubts`] tells if the equations disagree.
#[derive(Clone)]
pub struct EnergyMeter {
    /// Tells the totals of this meter from those of others.
    mark: f64,
    /// The name of the model, which stands for the outermost component.
    model: String,
    names: Arc<BTreeMap<String, usize>>,
    parts: Vec<Part>,
    left_out: Vec<LeftOut>,
    /// Components that say something about their energy, but have no ports that
    /// carry power.
    idle: Vec<(String, Origin)>,
}

/// A number that no other meter has.
pub(crate) fn new_mark() -> f64 {
    static COUNT: AtomicU32 = AtomicU32::new(1);
    f64::from(COUNT.fetch_add(1, Ordering::Relaxed))
}

impl EnergyMeter {
    /// Finds the ports of all components of a model.
    #[must_use]
    pub fn new(model: &CompiledModel) -> Self {
        let Ports { flows, mut crossings, origins, left_out } = Ports::find(model);
        let source = model.model();
        let variables: std::collections::HashSet<&str> =
            source.variables.iter().map(|variable| variable.name.as_str()).collect();
        let mut equations: BTreeMap<&str, Vec<ExprId>> = BTreeMap::new();
        for (row, residual) in model.residuals().into_iter().enumerate() {
            let Some(equation) = model.equation_behind(row) else { continue };
            // The balance of the flows at a point says nothing about a part.
            if matches!(equation.origin, Origin::Generated { .. }) {
                continue;
            }
            // Equations of an operator are named after its result.
            let name = equation.owner.as_str();
            let path = if variables.contains(name) { owner(name) } else { name };
            equations.entry(path).or_default().push(residual);
        }
        let rates = rates(model);
        let speed = model.phasors().map_or(0.0, |phasors| TAU * phasors.frequency());
        let mut statements = Statements::new(model);
        let mut parts = Vec::with_capacity(flows.len());
        for (path, flows) in flows {
            let origin = origins[&path].clone();
            let crossings = crossings.remove(&path).unwrap_or_default();
            if let Some(([stored, lost], place)) = statements.take(&path) {
                let split = Arc::new(Split::Unknown);
                let (stored, lost, stated) = (Some(stored), Some(lost), Some(place));
                parts.push(Part {
                    path,
                    origin,
                    flows,
                    crossings,
                    split,
                    speed,
                    stored,
                    lost,
                    stated,
                });
                continue;
            }
            let mut own = equations.get(path.as_str()).cloned().unwrap_or_default();
            // Equations of a domain, such as that between position and speed,
            // hold at the ports of the component. They matter if it uses what
            // they integrate, as a spring uses the positions of its ends.
            let points: BTreeSet<String> = flows
                .iter()
                .map(|flow| {
                    let symbol = model.symbol_info(model.symbol_at(flow.across));
                    owner(ports::whole(model, symbol.variable).0).to_owned()
                })
                .collect();
            let shared = points.iter().filter_map(|p| equations.get(p.as_str())).flatten();
            let shared: Vec<ExprId> = shared.copied().collect();
            let used = symbols_in(model.graph(), &own);
            let derived = symbols_in(model.graph(), &shared);
            if derived.iter().filter_map(|symbol| rates.get(symbol)).any(|base| used.contains(base))
            {
                own.extend(shared);
            }
            let split = Arc::new(Split::new(model, &rates, &own, (&flows, &crossings)));
            let (stored, lost, stated) = (None, None, None);
            parts.push(Part { path, origin, flows, crossings, split, speed, stored, lost, stated });
        }
        let idle = statements.owners.into_iter();
        let names = (0..model.symbol_count()).map(|k| (model.name(model.symbol_at(k)), k));
        Self {
            mark: new_mark(),
            model: source.name.clone(),
            names: Arc::new(names.collect()),
            parts,
            left_out,
            idle: idle.map(|(path, own)| (path.to_owned(), own[0].origin.clone())).collect(),
        }
    }

    /// Adds the names of domains to the list of flows that were left out. The
    /// model must have been made from this component.
    #[must_use]
    pub fn name_domains(mut self, library: &Library, root: ComponentId) -> Self {
        let mut ports = Ports { left_out: self.left_out, ..Ports::default() };
        ports.name_domains(library, root);
        self.left_out = ports.left_out;
        self
    }

    /// Declares the energy in joules that a component stores, as a function of
    /// some variables in SI units. It is used instead of what the equations
    /// say. The meter must be attached after this.
    ///
    /// # Errors
    ///
    /// Fails if there is no such component with a port that carries power, or
    /// no such variable.
    pub fn stores(
        &mut self,
        component: &str,
        variables: &[&str],
        energy: impl Fn(&[f64]) -> f64 + Send + Sync + 'static,
    ) -> Result<(), Diagnostic> {
        let rule = Rule::new(&self.names, variables, Arc::new(energy))?;
        self.part(component)?.stored = Some(Claim::Rule(rule));
        self.mark = new_mark();
        Ok(())
    }

    /// Declares the power in watts that a component dissipates, as a function
    /// of some variables in SI units. Reports then compare it with what is
    /// missing from the energy that the component received. The meter must be
    /// attached after this.
    ///
    /// # Errors
    ///
    /// Fails like [`EnergyMeter::stores`].
    pub fn dissipates(
        &mut self,
        component: &str,
        variables: &[&str],
        power: impl Fn(&[f64]) -> f64 + Send + Sync + 'static,
    ) -> Result<(), Diagnostic> {
        let rule = Rule::new(&self.names, variables, Arc::new(power))?;
        self.part(component)?.lost = Some(Claim::Rule(rule));
        self.mark = new_mark();
        Ok(())
    }

    /// Finds a component; the outermost goes by the name of the model.
    fn part(&mut self, component: &str) -> Result<&mut Part, Diagnostic> {
        let path = if component == self.model { "" } else { component };
        let Some(position) = self.parts.iter().position(|part| part.path == path) else {
            let known = self.parts.iter().map(|part| part.path.as_str());
            return Err(unknown("no port carries power into", component, known));
        };
        Ok(&mut self.parts[position])
    }

    /// Starts measuring in a simulator of the model. The accounts begin at zero
    /// now, and again when the run is started. This replaces any other tally of
    /// the simulator and does not affect its steps.
    ///
    /// # Errors
    ///
    /// Fails if the simulator runs another model.
    pub fn attach(&self, simulator: &mut Simulator) -> Result<(), Diagnostic> {
        let model = simulator.model();
        let same = model.model().name == self.model && model.symbol_count() == self.names.len();
        if !same {
            return Err(error("the energy meter was made for another model"));
        }
        let (parts, own) = (self.parts.clone(), self.mark);
        let tally = move |samples: &[Sample<'_>], totals: &mut [f64]| {
            for (part, totals) in parts.iter().zip(totals.as_chunks_mut::<SLOTS>().0) {
                part.add(samples, totals);
            }
            if let Some(mark) = totals.last_mut() {
                // Totals of another meter can come from a snapshot.
                *mark = if *mark == 0.0 || *mark == own { own } else { f64::NAN };
            }
        };
        simulator.set_tally(SLOTS * self.parts.len() + 1, Arc::new(tally));
        Ok(())
    }

    /// The accounts of a run so far.
    ///
    /// # Errors
    ///
    /// Fails if this meter is not attached to the simulator, or got another
    /// declaration since then.
    pub fn report(&self, simulator: &Simulator) -> Result<EnergyReport, Diagnostic> {
        let totals = simulator.totals();
        let own = |mark: &f64| *mark == 0.0 || *mark == self.mark;
        if totals.len() != SLOTS * self.parts.len() + 1 || !totals.last().is_some_and(own) {
            return Err(error("this energy meter is not attached to the simulator")
                .help("attach it before the run, after all declarations"));
        }
        let accounts = self.parts.iter().zip(totals.as_chunks::<SLOTS>().0);
        let accounts = accounts.map(|(part, totals)| part.account(&self.model, totals)).collect();
        Ok(EnergyReport { model: self.model.clone(), accounts, left_out: self.left_out.clone() })
    }
}

impl EnergyMeter {
    /// Warnings about components whose statements or declarations of what they
    /// store and lose do not agree with their equations in the run so far.
    ///
    /// Together they must explain what passed the ports in every step, apart
    /// from the errors of the solver. There is a warning if more is missing than
    /// 1 % of the changes that are declared plus 0.01 % of all energy that
    /// passed the ports plus a millionth of the most that was stored, plus what
    /// the solver may get wrong: in each step twice its relative tolerance of
    /// that store. With a large tolerance and many steps, only large mistakes are
    /// found. Nobody knows the errors of a run with fixed steps, which gets
    /// warnings only about values that are infinite or not a number. A mistake
    /// that made no difference in this run is not found.
    /// There is no warning about a simulator that this meter does not measure.
    #[must_use]
    pub fn doubts(&self, simulator: &Simulator) -> Vec<Diagnostic> {
        let Ok(report) = self.report(simulator) else { return Vec::new() };
        let totals = simulator.totals().as_chunks::<SLOTS>().0;
        let mut doubts = Vec::new();
        // The energy of a store goes with the square of its state, so that a
        // relative error of the state counts twice.
        let settings = simulator.settings();
        #[expect(clippy::cast_precision_loss, reason = "a count of steps is far below 2^53")]
        let steps = simulator.statistics().steps as f64;
        let allowed = if settings.fixed_step.is_some() {
            f64::INFINITY
        } else {
            2.0 * settings.relative_tolerance * steps
        };
        for ((part, account), totals) in self.parts.iter().zip(&report.accounts).zip(totals) {
            let Some(mismatch) = account.mismatch else { continue };
            let level = totals[Slot::Level as usize];
            let limit = DOUBTFUL * totals[Slot::Varied as usize]
                + UNCERTAIN * account.exchanged
                + RESTLESS * level
                + if allowed.is_finite() { allowed * level } else { f64::INFINITY };
            // Also doubtful if something is infinite or not a number.
            if mismatch.is_finite() && mismatch <= limit {
                continue;
            }
            let name = &account.component;
            let (text, help) = if mismatch.is_finite() {
                let text = format!(
                    "what `{name}` says about its energy does not agree with its equations: \
                     {mismatch:.4e} J of the {:.4e} J that passed its ports are not explained",
                    account.exchanged
                );
                let help = "what enters at the ports must be the increase of what is stored plus \
                            what is lost; if it is, the steps of the solver are too coarse, so \
                            lower the tolerance";
                (text, help)
            } else {
                let text = format!(
                    "what `{name}` says about its energy was infinite or not a number at some time"
                );
                (text, "look for a division by zero or a root of something negative")
            };
            let place = part.stated.as_ref().unwrap_or(&part.origin);
            let doubt = Diagnostic::warning("energy-mismatch", text);
            doubts.push(doubt.at(place, "said here").help(help));
        }
        for (path, origin) in &self.idle {
            let name = if path.is_empty() { &self.model } else { path };
            let text = format!(
                "`{name}` says what it does with energy, but has no port of its own that carries \
                 power"
            );
            doubts.push(
                Diagnostic::warning("energy-unused", text)
                    .at(origin, "has no effect")
                    .help("say it in the parts with these ports; heat takes no part"),
            );
        }
        doubts
    }
}

impl std::fmt::Debug for EnergyMeter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let paths: Vec<&str> = self.parts.iter().map(|part| part.path.as_str()).collect();
        f.debug_struct("EnergyMeter")
            .field("components", &paths)
            .field("left_out", &self.left_out)
            .finish_non_exhaustive()
    }
}

/// What the oscillations had added at the end of the last step.
fn ends(totals: &mut [f64; SLOTS]) -> &mut [f64; offset::ENDS] {
    totals.split_last_chunk_mut().expect("there are more slots").1
}

impl Part {
    /// Adds one step to the totals of this component.
    fn add(&self, samples: &[Sample], totals: &mut [f64; SLOTS]) {
        let (mut absorbed, mut exchanged, mut stored, mut declared) = (0.0, 0.0, 0.0, 0.0);
        let (mut varied, mut rounding) = (0.0, 0.0);
        let mut pulsations = Pulsations::default();
        // What oscillates of a stated store, at each sample.
        let swings = self.stored.as_ref().filter(|_| self.speed != 0.0);
        let swings = swings.and_then(|store| store.waves(samples));
        let jump = matches!(samples, [first, .., last] if first.time >= last.time);
        let inner = samples.iter().enumerate().filter(|(_, sample)| sample.weight > 0.0);
        for (position, (place, sample)) in inner.enumerate() {
            let powers = self.flows.iter().map(|flow| flow.power(sample.values));
            let (power, size) = powers.fold((0.0, 0.0), |(sum, size), p| (sum + p, size + p.abs()));
            absorbed += sample.weight * power;
            let waves = offset::waves(&self.flows, &self.crossings, sample.values);
            exchanged += sample.weight * size;
            // A declared power says nothing about a sudden loss.
            if let Some(lost) = self.lost.as_ref().filter(|_| !jump) {
                let power = sample.weight * lost.evaluate(samples, place);
                declared += power;
                varied += power.abs();
            }
            let mut kept = offset::Waves::default();
            if let Some(swings) = swings.as_ref().filter(|_| !jump) {
                let rate = [0, 1].map(|harmonic| {
                    [0, 1].map(|part| rate(samples, place, |k| swings[k][harmonic][part]))
                });
                kept = offset::power(swings[place], rate, self.speed);
            }
            match &*self.split {
                // One moment without an answer leaves the whole run without one,
                // so there is no need to ask again.
                _ if self.stored.is_some() || totals[Slot::Unknown as usize] > 0.0 => {}
                Split::Memoryless => {}
                // What keeps its state in a jump, such as a stop that is hit,
                // stores nothing then.
                Split::Reversible(reversal) if jump && !reversal.moved(samples) => {}
                // Once in each step is often enough for the costly check.
                Split::Reversible(reversal) => {
                    let whole = (power, waves);
                    match reversal.stored(sample, whole, position == 0 && !jump) {
                        Some((power, waves)) => {
                            stored += sample.weight * power;
                            kept = waves;
                        }
                        None => totals[Slot::Unknown as usize] += 1.0,
                    }
                }
                Split::Unknown => totals[Slot::Unknown as usize] += 1.0,
            }
            pulsations.add(sample, [waves, kept]);
        }
        if let (Some(store), [_, .., _]) = (&self.stored, samples) {
            let (before, after) =
                (store.evaluate(samples, 0), store.evaluate(samples, samples.len() - 1));
            stored = after - before;
            // What oscillates counts here only if it jumps.
            let swing = |k: usize| {
                let own = swings.as_ref().map_or_else(Default::default, |own| own[k]);
                offset::now(own, self.speed, samples[k].time)
            };
            let swing = (swing(0), swing(samples.len() - 1));
            varied += stored.abs();
            let level = &mut totals[Slot::Level as usize];
            *level = level.max(before.abs()).max(after.abs());
            rounding = 4.0 * f64::EPSILON * (before.abs() + after.abs());
            // Between two steps, a signal or a discrete variable can change the
            // store without any motion of the states.
            if totals[Slot::Begun as usize] > 0.0 {
                let sudden = before + swing.0 - totals[Slot::Held as usize];
                totals[Slot::Stored as usize] += sudden;
                totals[Slot::Lost as usize] += (-sudden).max(0.0);
                totals[Slot::Gained as usize] += sudden.max(0.0);
            }
            totals[Slot::Held as usize] = after + swing.1;
            totals[Slot::Begun as usize] = 1.0;
        }
        // The means must agree by themselves, whatever an offset adds to them.
        let explained = stored + declared;
        let mean = absorbed;
        let [more, kept] = pulsations.offsets(samples, self.speed, ends(totals));
        absorbed += more;
        stored += kept;
        if jump && let Some(own) = &swings {
            let at = |k: usize| offset::now(own[k], self.speed, samples[k].time);
            stored += at(samples.len() - 1) - at(0);
        }
        let rest = absorbed - stored;
        totals[Slot::Absorbed as usize] += absorbed;
        totals[Slot::Exchanged as usize] += exchanged;
        totals[Slot::Stored as usize] += stored;
        totals[Slot::Lost as usize] += rest.max(0.0);
        totals[Slot::Gained as usize] += (-rest).max(0.0);
        totals[Slot::Lowest as usize] =
            totals[Slot::Lowest as usize].min(totals[Slot::Absorbed as usize]);
        if self.lost.is_some() && !jump {
            // Not a number must stay one.
            let missing = (mean - explained).abs();
            totals[Slot::Mismatch as usize] += if missing <= rounding { 0.0 } else { missing };
            totals[Slot::Varied as usize] += varied;
        }
    }

    fn account(&self, model: &str, totals: &[f64; SLOTS]) -> EnergyAccount {
        let total = |slot: Slot| totals[slot as usize];
        let absorbed = total(Slot::Absorbed);
        let resolved = total(Slot::Unknown) == 0.0;
        let (stored, rest) = if resolved {
            (total(Slot::Stored), absorbed - total(Slot::Stored))
        } else {
            (0.0, 0.0)
        };
        EnergyAccount {
            component: if self.path.is_empty() { model } else { &self.path }.to_owned(),
            absorbed,
            supplied: (-rest).max(0.0),
            stored,
            dissipated: rest.max(0.0),
            unresolved: if resolved { 0.0 } else { absorbed },
            exchanged: total(Slot::Exchanged),
            lost: if resolved { total(Slot::Lost) } else { 0.0 },
            gained: if resolved { total(Slot::Gained) } else { 0.0 },
            lowest: total(Slot::Lowest),
            mismatch: (resolved && self.lost.is_some()).then(|| total(Slot::Mismatch)),
            resolved,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Sample, rate};

    /// The rate of `3 t` at each of six samples in a step of some rounding units.
    fn rates(units: u32) -> Vec<f64> {
        let start = 1000.0_f64;
        let unit = start.next_up() - start;
        let places = [0.0, 0.07, 0.33, 0.67, 0.93, 1.0];
        let times = places.map(|place| start + place * f64::from(units) * unit);
        let values = times.map(|time| [3.0 * (time - start)]);
        let samples = times.iter().zip(&values);
        let samples: Vec<Sample> = samples
            .map(|(time, values)| Sample {
                time: *time,
                weight: 0.0,
                values,
                parameters: &[],
                host: None,
            })
            .collect();
        (0..samples.len()).map(|position| rate(&samples, position, |k| values[k][0])).collect()
    }

    #[test]
    fn a_rate_is_a_number_in_the_shortest_steps() {
        for units in [1, 2, 3, 4, 7, 16, 1 << 30] {
            for rate in rates(units) {
                assert!((rate - 3.0).abs() < 1e-9, "{rate} in {units} units");
            }
        }
    }
}
