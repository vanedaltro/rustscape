//! Energy accounting: where the energy of a run comes from and where it goes.
//!
//! The power into a component is the sum over its ports of what each flow
//! carries. It is integrated during the run from the solver's own interpolation
//! between steps, which is at least as accurate as the steps.
//!
//! A flow carries energy in one of these ways:
//!
//! - It is itself a power, such as a flow of heat, or the energy flow of a fluid.
//!   The mass flow beside it then counts for nothing.
//! - Times the across variable it is a power, for example current times voltage.
//! - Its rate of change times the across variable is a power, as for magnetic flux
//!   and magnetomotive force. The units cannot tell this, so a domain must say it
//!   with [`FlowEnergy::Rate`](rustscape_ir::FlowEnergy::Rate).
//!
//! [`EnergyReport::left_out`] lists other flows. The mass flow of a fluid
//! without temperature is one: nothing tells how much energy it carries.
//!
//! Heat that a component gives off through a thermal port is not lost, because
//! it goes on to other parts. [`EnergyAccount::heat`] has it. What a reference
//! takes up leaves the model, so it is dissipated in the account of the component
//! that is the reference. If this has other flows too, one account has both.
//!
//! When something hits a stop or is connected suddenly, speeds or voltages jump.
//! The energy exchanged is then the impulse times the mean of the values before
//! and after, or what the store of a part says about it. If the solver cannot tell the impulse, it warns, and the accounts
//! leave this moment out.
//!
//! In a model with amplitudes, the power is the mean over a period, and the
//! square of an offset that decays counts in full.

mod audit;
mod claim;
mod direct;
mod leap;
mod linear;
mod offset;
mod part;
pub(crate) mod ports;
mod report;
mod split;

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::f64::consts::TAU;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use rustscape_compile::CompiledModel;
use rustscape_ir::{ComponentId, Diagnostic, ExprId, Library, Origin};
use rustscape_solve::{Sample, Simulator};

pub use audit::Audit;
pub use ports::LeftOut;
pub use report::{EnergyAccount, EnergyReport};

pub(crate) use claim::Rule;
use claim::{Boards, Claim, Statements};
use part::{Part, Slot, Workspace, add_step};
use ports::{Extras, Flow, Ports, Reference, owner};
use split::{Split, rates, symbols_in};

use crate::names::{error, unknown};

/// How much of what is declared may be missing before it is doubted.
const DOUBTFUL: f64 = 0.01;

/// The same relative to all energy that passed the ports, because the errors of
/// the solver grow with it.
const UNCERTAIN: f64 = 1e-4;

/// The same relative to the largest amount that is stored: the solver keeps the
/// states of a full store at rest only up to its tolerance.
const RESTLESS: f64 = 1e-6;

/// How much of the largest energy in the whole model is noise in each part. The
/// little that a chamber at rest holds is a difference of rounded numbers.
const NOISE: f64 = 1e-9;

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
    /// A number for the network of each part.
    networks: Arc<Vec<usize>>,
    boards: Arc<Boards>,
    extras: Extras,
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
        let Ports {
            flows,
            mut crossings,
            mut swings,
            origins,
            references,
            points,
            mut extras,
            left_out,
        } = Ports::find(model);
        let source = model.model();
        let equations = equations(model);
        let rates = rates(model);
        extras.states = rates.iter().map(|(rate, state)| (*state, *rate)).collect();
        let speed = model.phasors().map_or(0.0, |phasors| TAU * phasors.frequency());
        let (mut statements, boards) = Statements::new(model);
        let mut parts = Vec::with_capacity(flows.len() + references.len());
        for (path, flows) in flows {
            let origin = origins[&path].clone();
            let own = Part {
                crossings: crossings.remove(&path).unwrap_or_default(),
                swings: swings.remove(&path).unwrap_or_default(),
                ..Part::new(path, origin, flows, speed)
            };
            let Some(([stored, lost], place)) = statements.take(&own.path) else {
                let split = Arc::new(derive(model, &extras, (&equations, &rates), &own));
                parts.push(Part { split, ..own });
                continue;
            };
            let (stored, lost, stated) = (Some(stored), Some(lost), Some(place));
            parts.push(Part { split: Arc::new(Split::Unknown), stored, lost, stated, ..own });
        }
        for (path, Reference { flows, crossings, origin }) in references {
            let own = Part::new(path, origin, flows, speed);
            parts.push(Part { reference: true, crossings, ..own });
        }
        parts.sort_by(|a, b| a.path.cmp(&b.path));
        let place = |path: &String| {
            let place = parts.partition_point(|own| own.path < *path);
            parts.get(place).filter(|own| own.path == *path && !own.reference).map(|_| place)
        };
        let points = points.values().map(|point| point.iter().filter_map(place).collect());
        let networks = Arc::new(leap::networks(parts.len(), points));
        let names = (0..model.symbol_count()).map(|k| (model.name(model.symbol_at(k)), k));
        Self {
            mark: new_mark(),
            model: source.name.clone(),
            names: Arc::new(names.collect()),
            parts,
            networks,
            boards: Arc::new(boards),
            extras,
            left_out,
            idle: statements.rest(),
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
        let (extras, boards) = (self.extras.clone(), Arc::clone(&self.boards));
        let networks = Arc::clone(&self.networks);
        let fixed = simulator.settings().fixed_step.is_some();
        let idle: Mutex<Vec<Workspace>> = Mutex::default();
        let tally = move |samples: &[Sample<'_>], totals: &mut [f64]| {
            // Other simulators with the same tally can be in it at the same moment.
            // Each takes any workspace, because none affects a result.
            let taken = idle.lock().ok().and_then(|mut list| list.pop());
            let mut workspace = taken.unwrap_or_default();
            add_step(
                (&parts, &networks),
                (&extras, &boards),
                (samples, fixed),
                totals,
                &mut workspace,
            );
            if let Ok(mut list) = idle.lock() {
                list.push(workspace);
            }
            if let Some(mark) = totals.last_mut() {
                // Totals of another meter can come from a snapshot.
                *mark = if *mark == 0.0 || *mark == own { own } else { f64::NAN };
            }
        };
        simulator.set_tally(self.count(), Arc::new(tally));
        Ok(())
    }

    /// The number of totals. After those of all components follows the mark of
    /// the meter.
    fn count(&self) -> usize {
        self.parts.iter().map(Part::slots).sum::<usize>() + 1
    }

    /// Each component with its totals.
    fn parts<'a>(&'a self, mut totals: &'a [f64]) -> impl Iterator<Item = (&'a Part, &'a [f64])> {
        self.parts.iter().map(move |part| {
            let (own, rest) = totals.split_at(part.slots());
            totals = rest;
            (part, own)
        })
    }

    /// The accounts of a run so far.
    ///
    /// # Errors
    ///
    /// Fails if this meter is not attached to the simulator, or got another
    /// declaration since then.
    pub fn report(&self, simulator: &Simulator) -> Result<EnergyReport, Diagnostic> {
        let mut report = self.detailed(simulator)?;
        let mut last = None;
        let mut accounts: Vec<EnergyAccount> = Vec::with_capacity(report.accounts.len());
        for (part, account) in self.parts.iter().zip(report.accounts) {
            // What a component does as a reference follows what it does otherwise.
            match accounts.last_mut() {
                Some(own) if last == Some(&part.path) => own.join(&account),
                _ => accounts.push(account),
            }
            last = Some(&part.path);
        }
        report.accounts = accounts;
        Ok(report)
    }

    /// A report with an account for each part, so that a component which is also
    /// a reference has two.
    fn detailed(&self, simulator: &Simulator) -> Result<EnergyReport, Diagnostic> {
        let totals = simulator.totals();
        let own = |mark: &f64| *mark == 0.0 || *mark == self.mark;
        if totals.len() != self.count() || !totals.last().is_some_and(own) {
            return Err(error("this energy meter is not attached to the simulator")
                .help("attach it before the run, after all declarations"));
        }
        let accounts = self.parts(totals).map(|(part, own)| part.account(&self.model, own));
        let accounts = accounts.collect();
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
    /// passed the ports plus a millionth of the most that was stored plus a billionth
    /// of the largest energy in any component, plus what the solver may get wrong: in each step twice its relative tolerance of
    /// that store. With a large tolerance and many steps, only large mistakes are
    /// found. In a run with fixed steps nobody holds the errors down. There, as much
    /// may be missing in addition as the powers change within the steps, times the
    /// length of each, and as the store would differ if all states had changed by the
    /// integrals of their rates. A mistake that made no difference in this run is not
    /// found.
    /// There is no warning about a simulator that this meter does not measure.
    #[must_use]
    pub fn doubts(&self, simulator: &Simulator) -> Vec<Diagnostic> {
        let Ok(report) = self.detailed(simulator) else { return Vec::new() };
        let mut doubts = Vec::new();
        // The energy of a store goes with the square of its state, so that a
        // relative error of the state counts twice.
        let settings = simulator.settings();
        #[expect(clippy::cast_precision_loss, reason = "a count of steps is far below 2^53")]
        let steps = simulator.statistics().steps as f64;
        let allowed = 2.0 * settings.relative_tolerance * steps;
        let sizes = self.parts(simulator.totals()).flat_map(|(_, totals)| {
            [Slot::Level, Slot::Exchanged].map(|slot| totals[slot as usize])
        });
        let noise = NOISE * sizes.filter(|size| size.is_finite()).fold(0.0, f64::max);
        let parts = self.parts(simulator.totals()).zip(&report.accounts);
        for ((part, totals), account) in parts {
            let Some(mismatch) = account.mismatch else { continue };
            let level = totals[Slot::Level as usize];
            let limit = DOUBTFUL * totals[Slot::Varied as usize]
                + UNCERTAIN * account.exchanged
                + RESTLESS * level
                + allowed * level
                + totals[Slot::Rough as usize]
                + noise;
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
                            lower the tolerance or the fixed step";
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
                    .help("say it in the parts with these ports"),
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

/// The equations of each component and each connection point.
fn equations(model: &CompiledModel) -> BTreeMap<&str, Vec<ExprId>> {
    let variables: HashSet<&str> =
        model.model().variables.iter().map(|variable| variable.name.as_str()).collect();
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
    equations
}

/// Finds out from the equations how a component handles energy.
fn derive(
    model: &CompiledModel,
    extras: &Extras,
    (equations, rates): (&BTreeMap<&str, Vec<ExprId>>, &BTreeMap<usize, usize>),
    part: &Part,
) -> Split {
    let flows = without_opposites(&part.flows);
    if flows.is_empty() && part.crossings.is_empty() {
        return Split::Memoryless;
    }
    // The equations of the reversed motion do not have the rate of a flow.
    if flows.iter().any(|flow| flow.through > extras.one()) || !part.swings.is_empty() {
        return Split::Unknown;
    }
    let mut own = equations.get(part.path.as_str()).cloned().unwrap_or_default();
    // Equations of a domain, such as that between position and speed, hold at
    // the ports of the component. They matter if it uses what they integrate, as
    // a spring uses the positions of its ends.
    let across = flows.iter().map(|flow| flow.across).filter(|symbol| *symbol < extras.one());
    let points: BTreeSet<String> = across
        .map(|across| {
            let symbol = model.symbol_info(model.symbol_at(across));
            owner(ports::whole(model, symbol.variable).0).to_owned()
        })
        .collect();
    let shared = points.iter().filter_map(|p| equations.get(p.as_str())).flatten();
    let shared: Vec<ExprId> = shared.copied().collect();
    let used = symbols_in(model.graph(), &own);
    let derived = symbols_in(model.graph(), &shared);
    if derived.iter().filter_map(|symbol| rates.get(symbol)).any(|base| used.contains(base)) {
        own.extend(shared);
    }
    Split::new(model, rates, &own, (&flows, &part.crossings))
}

/// The flows without pairs of which one brings in what the other takes out, as
/// at both ends of what conducts heat.
fn without_opposites(flows: &[Flow]) -> Vec<Flow> {
    let mut rest: Vec<Flow> = Vec::with_capacity(flows.len());
    for flow in flows {
        let opposite = Flow { outward: !flow.outward, ..*flow };
        match rest.iter().position(|own| *own == opposite) {
            Some(place) => _ = rest.remove(place),
            None => rest.push(*flow),
        }
    }
    rest
}
