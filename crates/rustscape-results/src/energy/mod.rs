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

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::TAU;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use rustscape_compile::CompiledModel;
use rustscape_ir::{ComponentId, Diagnostic, ExprId, Library, Origin};
use rustscape_solve::{Sample, Simulator};

pub use audit::Audit;
pub use ports::LeftOut;
pub use report::{EnergyAccount, EnergyReport};

use crate::names::{error, unknown};
use offset::Pulsations;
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
}

/// Number of slots. The last ones have what the oscillations of the power and of
/// the stored energy had added at the end of the last step, and whether there
/// was one. After the slots of all components follows the mark of the meter.
const SLOTS: usize = 8 + offset::ENDS;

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
    stored: Option<Rule>,
    lost: Option<Rule>,
}

/// Measures the energy that each component exchanges during a run.
///
/// The accounts tell three things apart: energy a component *supplied*, energy
/// it *stored*, and energy it *dissipated*. What a component stores is found
/// from its equations by asking what it would give back if time ran backwards.
/// If that has no answer, [`EnergyMeter::stores`] can supply it; otherwise its
/// energy is reported as unresolved.
#[derive(Clone)]
pub struct EnergyMeter {
    /// Tells the totals of this meter from those of others.
    mark: f64,
    /// The name of the model, which stands for the outermost component.
    model: String,
    names: Arc<BTreeMap<String, usize>>,
    parts: Vec<Part>,
    left_out: Vec<LeftOut>,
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
        let parts = flows.into_iter().map(|(path, flows)| {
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
            let crossings = crossings.remove(&path).unwrap_or_default();
            let split = Arc::new(Split::new(model, &rates, &own, (&flows, &crossings)));
            let origin = origins[&path].clone();
            Part { path, origin, flows, crossings, split, speed, stored: None, lost: None }
        });
        let names = (0..model.symbol_count()).map(|k| (model.name(model.symbol_at(k)), k));
        Self {
            mark: new_mark(),
            model: source.name.clone(),
            names: Arc::new(names.collect()),
            parts: parts.collect(),
            left_out,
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
        self.part(component)?.stored = Some(rule);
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
        self.part(component)?.lost = Some(rule);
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

impl std::fmt::Debug for EnergyMeter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let paths: Vec<&str> = self.parts.iter().map(|part| part.path.as_str()).collect();
        f.debug_struct("EnergyMeter")
            .field("components", &paths)
            .field("left_out", &self.left_out)
            .finish_non_exhaustive()
    }
}

impl Part {
    /// Adds one step to the totals of this component.
    fn add(&self, samples: &[Sample], totals: &mut [f64; SLOTS]) {
        let (mut absorbed, mut exchanged, mut stored, mut declared) = (0.0, 0.0, 0.0, 0.0);
        let mut pulsations = Pulsations::default();
        let jump = matches!(samples, [first, .., last] if first.time >= last.time);
        let inner = samples.iter().filter(|sample| sample.weight > 0.0);
        for (position, sample) in inner.enumerate() {
            let powers = self.flows.iter().map(|flow| flow.power(sample.values));
            let (power, size) = powers.fold((0.0, 0.0), |(sum, size), p| (sum + p, size + p.abs()));
            absorbed += sample.weight * power;
            let waves = offset::waves(&self.flows, &self.crossings, sample.values);
            exchanged += sample.weight * size;
            if let Some(rule) = &self.lost {
                declared += sample.weight * rule.evaluate(sample);
            }
            let mut kept = offset::Waves::default();
            match &*self.split {
                _ if self.stored.is_some() => {}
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
        let (_, ends) = totals.split_last_chunk_mut().expect("there are more slots");
        let [more, kept] = pulsations.offsets(samples, self.speed, ends);
        absorbed += more;
        stored += kept;
        if let (Some(rule), [first, .., last]) = (&self.stored, samples) {
            stored = rule.evaluate(last) - rule.evaluate(first);
        }
        let rest = absorbed - stored;
        totals[Slot::Absorbed as usize] += absorbed;
        totals[Slot::Exchanged as usize] += exchanged;
        totals[Slot::Stored as usize] += stored;
        totals[Slot::Lost as usize] += rest.max(0.0);
        totals[Slot::Gained as usize] += (-rest).max(0.0);
        totals[Slot::Lowest as usize] =
            totals[Slot::Lowest as usize].min(totals[Slot::Absorbed as usize]);
        // A declared power says nothing about a sudden loss.
        if self.lost.is_some() && !jump {
            totals[Slot::Mismatch as usize] += (rest - declared).abs();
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
