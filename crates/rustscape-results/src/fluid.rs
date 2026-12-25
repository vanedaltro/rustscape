//! Accounts of mass and energy in networks of fluids.
//!
//! Pressure times mass flow is not a power, so [`EnergyMeter`](crate::EnergyMeter)
//! leaves fluid ports out. This meter adds up what crosses the ports instead:
//! every flow of mass, including those of single species, and as energy every
//! flow that is itself a power, such as an energy flow or a heat flow, and every
//! flow that is one together with an across variable, such as a torque.
//!
//! What a component receives must be stored in it. Everything else was created
//! or destroyed.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Arc;

use rustscape_compile::CompiledModel;
use rustscape_ir::Diagnostic;
use rustscape_solve::{Sample, Simulator};
use rustscape_units::Registry;

use crate::energy::ports::{Flow, Ports, balances, first_symbols, owner, whole};
use crate::energy::{Rule, new_mark};
use crate::names::{error, unknown};

/// The name of the account of energy. Those of mass have the name of the flow.
const ENERGY: &str = "energy";

/// Slots of an account: received, exchanged and stored.
const SLOTS: usize = 3;

/// What one component received of one quantity.
#[derive(Clone)]
struct Part {
    component: String,
    quantity: String,
    /// Positions of flows, and whether they count what leaves the component.
    direct: Vec<(usize, bool)>,
    /// Flows that are a power together with an across variable.
    pairs: Vec<Flow>,
    stored: Option<Rule>,
}

impl Part {
    fn add(&self, samples: &[Sample], totals: &mut [f64; SLOTS]) {
        for sample in samples.iter().filter(|sample| sample.weight > 0.0) {
            let direct = self.direct.iter().map(|(flow, outward)| {
                let value = sample.values[*flow];
                if *outward { -value } else { value }
            });
            for rate in direct.chain(self.pairs.iter().map(|flow| flow.power(sample.values))) {
                totals[0] += sample.weight * rate;
                totals[1] += sample.weight * rate.abs();
            }
        }
        if let (Some(rule), [first, .., last]) = (&self.stored, samples) {
            totals[2] += rule.evaluate(last) - rule.evaluate(first);
        }
    }
}

/// Measures the mass and the energy that components exchange through ports.
///
/// Components pass on what they receive, unless [`FluidMeter::stores`] says
/// what they contain.
#[derive(Clone)]
pub struct FluidMeter {
    mark: f64,
    model: String,
    names: Arc<BTreeMap<String, usize>>,
    parts: Vec<Part>,
}

impl FluidMeter {
    /// Finds the flows of all components of a model.
    ///
    /// A component with a port where mass flows without an energy flow, as in
    /// an isothermal liquid, gets no account of energy, because nothing tells
    /// how much energy the mass carries.
    #[must_use]
    pub fn new(compiled: &CompiledModel) -> Self {
        let model = compiled.model();
        let first = first_symbols(compiled);
        let dimension =
            |unit: &str| Registry::standard().parse(unit).ok().map(|unit| unit.dimension());
        let (mass, watt) = (dimension("kg/s"), dimension("W"));
        let mut parts: BTreeMap<(String, String), Part> = BTreeMap::new();
        let mut incomplete: BTreeSet<String> = BTreeSet::new();
        for list in balances(model).values() {
            let unit = |variable: usize| Some(model.variables[variable].unit.dimension());
            let is = |wanted| {
                let first = list.iter().filter_map(|balance| balance.terms.first());
                first.map(|(id, _)| unit(id.index())).any(|unit| unit == wanted)
            };
            let hidden = is(mass) && !is(watt);
            for balance in list {
                for &(id, outward) in &balance.terms {
                    let variable = &model.variables[id.index()];
                    let path = owner(whole(compiled, id).0).to_owned();
                    let quantity = match unit(id.index()) {
                        unit if unit == mass => balance.through,
                        unit if unit == watt => ENERGY,
                        _ => continue,
                    };
                    if hidden {
                        incomplete.insert(path.clone());
                    }
                    let elements = 0..variable.shape.count();
                    let flows = elements.map(|element| (first[id.index()] + element, outward));
                    account(&mut parts, &path, quantity).direct.extend(flows);
                }
            }
        }
        // Flows that are themselves a power are above, and this meter does not
        // know the rate of any.
        let Ports { flows, extras, .. } = Ports::find(compiled);
        for (path, flows) in flows {
            let products = flows.into_iter().filter(|flow| extras.is_product(flow));
            let products: Vec<Flow> = products.collect();
            if !products.is_empty() {
                account(&mut parts, &path, ENERGY).pairs.extend(products);
            }
        }
        parts.retain(|(path, quantity), _| quantity != ENERGY || !incomplete.contains(path));
        let names = (0..compiled.symbol_count()).map(|k| (compiled.name(compiled.symbol_at(k)), k));
        Self {
            mark: new_mark(),
            model: model.name.clone(),
            names: Arc::new(names.collect()),
            parts: parts.into_values().collect(),
        }
    }

    /// Declares what a component contains, as a function of some variables in
    /// SI units. The `quantity` is `energy` or the name of a mass flow, such as
    /// `mdot`. The meter must be attached after this.
    ///
    /// # Errors
    ///
    /// Fails if there is no such account or variable.
    pub fn stores(
        &mut self,
        component: &str,
        quantity: &str,
        variables: &[&str],
        content: impl Fn(&[f64]) -> f64 + Send + Sync + 'static,
    ) -> Result<(), Diagnostic> {
        let rule = Rule::new(&self.names, variables, Arc::new(content))?;
        let is = |part: &Part| part.component == component && part.quantity == quantity;
        let Some(position) = self.parts.iter().position(is) else {
            let known = self.parts.iter().map(|part| part.component.as_str());
            let text = format!("no port carries `{quantity}` into");
            return Err(unknown(&text, component, known));
        };
        self.parts[position].stored = Some(rule);
        self.mark = new_mark();
        Ok(())
    }

    /// Starts measuring in a simulator of the model. This replaces any other
    /// tally of the simulator, also that of an energy meter, and does not
    /// affect its steps.
    ///
    /// # Errors
    ///
    /// Fails if the simulator runs another model.
    pub fn attach(&self, simulator: &mut Simulator) -> Result<(), Diagnostic> {
        let model = simulator.model();
        if model.model().name != self.model || model.symbol_count() != self.names.len() {
            return Err(error("the fluid meter was made for another model"));
        }
        let (parts, own) = (self.parts.clone(), self.mark);
        let tally = move |samples: &[Sample<'_>], totals: &mut [f64]| {
            for (part, totals) in parts.iter().zip(totals.as_chunks_mut::<SLOTS>().0) {
                part.add(samples, totals);
            }
            if let Some(mark) = totals.last_mut() {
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
    pub fn report(&self, simulator: &Simulator) -> Result<FluidReport, Diagnostic> {
        let totals = simulator.totals();
        let own = |mark: &f64| *mark == 0.0 || *mark == self.mark;
        if totals.len() != SLOTS * self.parts.len() + 1 || !totals.last().is_some_and(own) {
            return Err(error("this fluid meter is not attached to the simulator")
                .help("attach it before the run, after all declarations"));
        }
        let accounts = self.parts.iter().zip(totals.as_chunks::<SLOTS>().0);
        let accounts = accounts.map(|(part, [received, exchanged, stored])| FluidAccount {
            component: part.component.clone(),
            quantity: part.quantity.clone(),
            received: *received,
            exchanged: *exchanged,
            stored: *stored,
        });
        Ok(FluidReport { accounts: accounts.collect() })
    }
}

impl fmt::Debug for FluidMeter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let parts: Vec<_> = self.parts.iter().map(|p| (&p.component, &p.quantity)).collect();
        f.debug_struct("FluidMeter").field("accounts", &parts).finish_non_exhaustive()
    }
}

fn account<'a>(
    parts: &'a mut BTreeMap<(String, String), Part>,
    component: &str,
    quantity: &str,
) -> &'a mut Part {
    parts.entry((component.to_owned(), quantity.to_owned())).or_insert_with(|| Part {
        component: component.to_owned(),
        quantity: quantity.to_owned(),
        direct: Vec::new(),
        pairs: Vec::new(),
        stored: None,
    })
}

/// What a component received of a quantity, in kg or J.
#[derive(Debug, Clone, PartialEq)]
pub struct FluidAccount {
    /// Path of the component.
    pub component: String,
    /// `energy`, or the name of a mass flow.
    pub quantity: String,
    /// What came in through the ports, minus what left.
    pub received: f64,
    /// What passed the ports in either direction.
    pub exchanged: f64,
    /// Increase of the declared content.
    pub stored: f64,
}

impl FluidAccount {
    /// What the component stored or gave away without receiving it. It is
    /// negative if something disappeared.
    #[must_use]
    pub fn created(&self) -> f64 {
        self.stored - self.received
    }
}

/// The accounts of all components.
#[derive(Debug, Clone, PartialEq)]
pub struct FluidReport {
    /// By component and quantity.
    pub accounts: Vec<FluidAccount>,
}

impl FluidReport {
    /// The account of a component.
    #[must_use]
    pub fn account(&self, component: &str, quantity: &str) -> Option<&FluidAccount> {
        self.accounts.iter().find(|a| a.component == component && a.quantity == quantity)
    }

    /// The accounts that do not close: those of components other than
    /// `sources` that created or destroyed more than a share of what passed
    /// their ports. Values that are not numbers do not close either.
    #[must_use]
    pub fn open(&self, sources: &[&str], share: f64) -> Vec<&FluidAccount> {
        let closed = |a: &&FluidAccount| {
            sources.contains(&a.component.as_str()) || a.created().abs() <= share * a.exchanged
        };
        self.accounts.iter().filter(|account| !closed(account)).collect()
    }

    /// What all components received of a quantity. It is zero if the flows
    /// close at every junction.
    #[must_use]
    pub fn at_junctions(&self, quantity: &str) -> f64 {
        self.accounts.iter().filter(|a| a.quantity == quantity).map(|a| a.received).sum()
    }
}

impl fmt::Display for FluidReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for a in &self.accounts {
            let (component, quantity) = (&a.component, &a.quantity);
            let [received, stored, created] =
                [a.received, a.stored, a.created()].map(|value| format!("{value:.6e}"));
            writeln!(
                f,
                "{component} {quantity}: received {received}, stored {stored}, created {created}"
            )?;
        }
        Ok(())
    }
}
