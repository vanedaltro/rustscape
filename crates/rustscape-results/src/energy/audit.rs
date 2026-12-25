//! Checks in a test that components neither create nor lose energy.

use std::collections::BTreeSet;
use std::sync::Arc;

use rustscape_compile::{Options, compile};
use rustscape_ir::{ComponentId, Diagnostic, Library, Model};
use rustscape_solve::{Settings, Simulator};

use super::claim::Function;
use super::part::{Part, Slot};
use super::{EnergyAccount, EnergyMeter, EnergyReport};
use crate::names::error;

/// A function that a test declares for a component.
struct Claim {
    component: String,
    variables: Vec<String>,
    function: Function,
    slot: Slot,
}

/// What an audit simulates.
enum Circuit<'a> {
    Component(&'a Library, ComponentId),
    Model(&'a Model),
}

/// Runs a test circuit and checks the energy balance of every component in it.
///
/// Unless something else is said, a component must be passive: it must not give
/// away more energy than it received, at any moment, and what it does not store
/// must be a loss and not a gain. This finds a wrong sign in a component that
/// does one thing, such as a resistor or, if the circuit starts without stored
/// energy, a capacitor.
///
/// It is not enough for a component that converts energy: its own losses can
/// hide what it creates, and energy that it destroys looks like a loss. Say how
/// such a component behaves with [`Audit::lossless`], or with
/// [`Audit::dissipates`] and, if it stores energy, [`Audit::stores`]. Any wrong
/// sign that matters in the test circuit is then found.
///
/// What can store heat, or a fluid that carries energy, holds some of it at the
/// start. Only [`Audit::charged`] tells how much, so without that a component may
/// give away any of it.
///
/// If the report says that a component is not `resolved`, only the first of the
/// two rules above was checked for it.
///
/// ```
/// use rustscape_ir::{ComponentBuilder, DomainBuilder, Expr, Library, Shape};
/// use rustscape_results::Audit;
///
/// let mut library = Library::new();
/// let mut domain = DomainBuilder::new(&library, "electrical");
/// domain.across("v", "V", Shape::SCALAR)?;
/// domain.through("i", "A", Shape::SCALAR)?;
/// let domain = domain.finish()?;
/// let electrical = library.add_domain(domain);
///
/// // The minus sign is wrong.
/// let mut c = ComponentBuilder::new(&library, "Resistor");
/// let p = c.node("p", electrical)?;
/// let i = c.branch("i", "i", p, None)?;
/// c.equation(c.across(p, "v")?, -(Expr::quantity(2.0, "Ohm") * i))?;
/// let resistor = c.finish()?;
/// let resistor = library.add(resistor);
///
/// let mut c = ComponentBuilder::new(&library, "Battery");
/// let p = c.node("p", electrical)?;
/// c.branch("i", "i", p, None)?;
/// c.equation(c.across(p, "v")?, Expr::quantity(9.0, "V"))?;
/// let battery = c.finish()?;
/// let battery = library.add(battery);
///
/// let mut c = ComponentBuilder::new(&library, "Bench");
/// let (r, b) = (c.child("r", resistor)?, c.child("b", battery)?);
/// c.connect(c.port(r, "p")?, c.port(b, "p")?)?;
/// let bench = c.finish()?;
/// let bench = library.add(bench);
///
/// let errors = Audit::new(&library, bench).source("b").run(1.0).unwrap_err();
/// assert!(errors[0].to_string().contains("`r` created 4.0500e1 J"));
/// # Ok::<(), rustscape_ir::Diagnostic>(())
/// ```
pub struct Audit<'a> {
    circuit: Circuit<'a>,
    settings: Settings,
    tolerance: f64,
    sources: BTreeSet<String>,
    lossless: BTreeSet<String>,
    charged: Vec<(String, f64)>,
    claims: Vec<Claim>,
}

/// Whether a value is above a limit. What is not a number always is.
fn exceeds(value: f64, limit: f64) -> bool {
    !value.partial_cmp(&limit).is_some_and(std::cmp::Ordering::is_le)
}

impl<'a> Audit<'a> {
    /// Prepares the audit of a component that holds a complete test circuit.
    #[must_use]
    pub fn new(library: &'a Library, bench: ComponentId) -> Self {
        Self::with(Circuit::Component(library, bench))
    }

    /// Prepares the audit of a complete test circuit that was already expanded,
    /// such as one from text.
    #[must_use]
    pub fn of_model(model: &'a Model) -> Self {
        Self::with(Circuit::Model(model))
    }

    fn with(circuit: Circuit<'a>) -> Self {
        let (relative_tolerance, absolute_tolerance) = (1e-8, 1e-8);
        Self {
            circuit,
            settings: Settings { relative_tolerance, absolute_tolerance, ..Settings::default() },
            tolerance: 1e-5,
            sources: BTreeSet::new(),
            lossless: BTreeSet::new(),
            charged: Vec::new(),
            claims: Vec::new(),
        }
    }

    /// Says that a component may bring energy into the circuit.
    #[must_use]
    pub fn source(mut self, component: &str) -> Self {
        self.sources.insert(component.to_owned());
        self
    }

    /// Says that a component passes on or stores all energy it receives.
    #[must_use]
    pub fn lossless(mut self, component: &str) -> Self {
        self.lossless.insert(component.to_owned());
        self
    }

    /// Says how much energy in joules a component holds at the start, so that it
    /// may give it away.
    #[must_use]
    pub fn charged(mut self, component: &str, energy: f64) -> Self {
        self.charged.push((component.to_owned(), energy));
        self
    }

    /// Declares the energy a component stores; see [`EnergyMeter::stores`].
    #[must_use]
    pub fn stores(
        self,
        component: &str,
        variables: &[&str],
        energy: impl Fn(&[f64]) -> f64 + Send + Sync + 'static,
    ) -> Self {
        self.claim(component, variables, Arc::new(energy), Slot::Stored)
    }

    /// Declares the power a component dissipates; see
    /// [`EnergyMeter::dissipates`]. The audit fails if the component loses more
    /// or less than that.
    #[must_use]
    pub fn dissipates(
        self,
        component: &str,
        variables: &[&str],
        power: impl Fn(&[f64]) -> f64 + Send + Sync + 'static,
    ) -> Self {
        self.claim(component, variables, Arc::new(power), Slot::Lost)
    }

    fn claim(mut self, name: &str, variables: &[&str], function: Function, slot: Slot) -> Self {
        let variables = variables.iter().map(ToString::to_string).collect();
        self.claims.push(Claim { component: name.to_owned(), variables, function, slot });
        self
    }

    /// Replaces the settings of the solver. By default the tolerances are 1e-8.
    #[must_use]
    pub fn settings(mut self, settings: Settings) -> Self {
        self.settings = settings;
        self
    }

    /// The error that is accepted, relative to the energy that passed the ports
    /// of a component. The default is 1e-5.
    #[must_use]
    pub fn tolerance(mut self, tolerance: f64) -> Self {
        self.tolerance = tolerance;
        self
    }

    /// Simulates the circuit from zero to a time and checks all components.
    ///
    /// # Errors
    ///
    /// Lists every component that violates its energy balance. Fails also if
    /// the circuit cannot be simulated or something named here does not exist.
    pub fn run(&self, until: f64) -> Result<EnergyReport, Vec<Diagnostic>> {
        let compile = |model: &Model| compile(model, &Options::default()).map(Arc::new);
        let (compiled, mut meter) = match self.circuit {
            Circuit::Component(library, bench) => {
                let compiled = compile(&library.flatten(bench)?)?;
                let meter = EnergyMeter::new(&compiled).name_domains(library, bench);
                (compiled, meter)
            }
            Circuit::Model(model) => {
                let compiled = compile(model)?;
                let meter = EnergyMeter::new(&compiled);
                (compiled, meter)
            }
        };
        self.declare(&mut meter)?;
        let mut simulator = Simulator::new(compiled, self.settings.clone())?;
        meter.attach(&mut simulator).map_err(|problem| vec![problem])?;
        simulator.advance(until)?;
        let detailed = meter.detailed(&simulator).map_err(|problem| vec![problem])?;
        let errors = self.check(&meter, &detailed);
        if !errors.is_empty() {
            return Err(errors);
        }
        meter.report(&simulator).map_err(|problem| vec![problem])
    }

    /// Hands declarations to the meter and checks all names.
    fn declare(&self, meter: &mut EnergyMeter) -> Result<(), Vec<Diagnostic>> {
        let charged = self.charged.iter().map(|(name, _)| name);
        let names = self.sources.iter().chain(&self.lossless).chain(charged);
        let mut errors: Vec<Diagnostic> = names.filter_map(|name| meter.part(name).err()).collect();
        for Claim { component, variables, function, slot } in &self.claims {
            let variables: Vec<&str> = variables.iter().map(String::as_str).collect();
            let function = Arc::clone(function);
            let declared = match slot {
                Slot::Stored => meter.stores(component, &variables, move |x| function(x)),
                _ => meter.dissipates(component, &variables, move |x| function(x)),
            };
            errors.extend(declared.err());
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }

    fn check(&self, meter: &EnergyMeter, report: &EnergyReport) -> Vec<Diagnostic> {
        let mut errors = Vec::new();
        if report.accounts.is_empty() {
            let left_out: Vec<String> = report.left_out.iter().map(ToString::to_string).collect();
            let text = "no port in the circuit carries power, so nothing was checked";
            errors.push(error(text).help(left_out.join("; ")));
        }
        for (part, account) in meter.parts.iter().zip(&report.accounts) {
            let problems = self.problems(account, part, part.is_full_at_start(&meter.extras));
            let place = format!("`{}` has a port here", account.component);
            errors.extend(problems.into_iter().map(|p| p.at(&part.origin, place.clone())));
        }
        let total = report.total();
        if exceeds(total.absorbed.abs(), self.tolerance * total.exchanged) {
            errors.push(error(format!(
                "the components together received {:.4e} J from nowhere",
                total.absorbed
            )));
        }
        errors
    }

    fn problems(&self, account: &EnergyAccount, part: &Part, full: bool) -> Vec<Diagnostic> {
        let name = &account.component;
        let allowed = self.tolerance * account.exchanged;
        let mut errors = Vec::new();
        if !(account.exchanged.is_finite() && account.stored.is_finite()) {
            return vec![error(format!("the energy of `{name}` is not finite"))];
        }
        if let Some(mismatch) = account.mismatch
            && exceeds(mismatch, allowed)
        {
            let rest = account.absorbed - account.stored + account.heat;
            let text = format!(
                "`{name}` lost {rest:.4e} J, which differs from the declared loss by {mismatch:.4e} J"
            );
            errors.push(error(text).help("check the signs in its equations"));
        }
        if !account.resolved && (self.lossless.contains(name) || account.mismatch.is_some()) {
            let text = format!("it is not known how much energy `{name}` stores");
            errors.push(error(text).help("declare its stored energy"));
        }
        if self.lossless.contains(name) && exceeds(account.lost, allowed) {
            errors.push(error(format!("`{name}` lost {:.4e} J", account.lost)));
        }
        // A reference takes and gives any heat.
        if self.sources.contains(name) || part.reference {
            return errors;
        }
        if exceeds(account.gained, allowed) {
            errors.push(
                error(format!("`{name}` created {:.4e} J", account.gained))
                    .help("check the signs in its equations, or mark it as a source"),
            );
        }
        let own = self.charged.iter().filter(|(other, _)| other == name);
        let is_told = own.clone().next().is_some();
        let own: f64 = own.map(|(_, energy)| energy).sum();
        let given = -account.lowest;
        // Declared energy already explains what a component gives away. Nothing
        // tells how much heat it holds, unless the test does.
        let explained = part.stored.is_some() || (full && !is_told);
        if !explained && exceeds(given, own + allowed + self.tolerance * own.abs()) {
            let text =
                format!("`{name}` gave away {given:.4e} J although it held only {own:.4e} J");
            errors.push(error(text).help(
                "check the signs in its equations, or declare the energy it holds at the start",
            ));
        }
        errors
    }
}
