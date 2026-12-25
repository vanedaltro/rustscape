//! The accounts of a run.

use std::fmt;

use rustscape_ir::Diagnostic;

use super::ports::LeftOut;
use crate::names::unknown;

/// The energy that a component exchanged during a run, in joules.
///
/// `absorbed = stored + dissipated - supplied + unresolved` always holds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EnergyAccount {
    /// Hierarchical name; that of the model for the outermost component.
    pub component: String,
    /// Energy received through the ports minus energy given away there.
    pub absorbed: f64,
    /// Energy that the component brought into the model, as a source does.
    pub supplied: f64,
    /// Increase of the energy stored in the component; negative if it gave
    /// some of it away.
    pub stored: f64,
    /// Energy that was lost, usually as heat. What leaves through a thermal port
    /// is not lost; see `heat`.
    pub dissipated: f64,
    /// Energy received by a component for which it is not known how much of it
    /// is stored.
    pub unresolved: f64,
    /// The size of all energy that passed the ports in either direction. It
    /// tells which of the other numbers are only rounding errors.
    pub exchanged: f64,
    /// Energy that was lost, added up over the steps with a loss.
    pub lost: f64,
    /// Energy that came from nowhere, added up over the steps with a gain. Zero,
    /// apart from errors of the solver, for everything but a source. In a model
    /// with amplitudes, the power of a loss can also fall below zero for a moment
    /// after a sudden change, which adds a small part of what one period loses.
    pub gained: f64,
    /// The least value that `absorbed` had at any moment. Below zero, the
    /// component gave away energy that it had from the start, or is a source.
    pub lowest: f64,
    /// If the losses were declared, the difference between them and
    /// `absorbed - stored`, added up over all steps.
    pub mismatch: Option<f64>,
    /// Whether it is known how much of the energy is stored.
    pub resolved: bool,
    /// Energy that left as heat through thermal ports, minus what entered there.
    /// It is a part of `absorbed`, with the opposite sign, and not of
    /// `dissipated`, because other components receive it.
    pub heat: f64,
    /// Whether the component has a thermal port.
    pub thermal: bool,
}

impl EnergyAccount {
    fn add(&mut self, other: &Self) {
        self.absorbed += other.absorbed;
        self.supplied += other.supplied;
        self.stored += other.stored;
        self.dissipated += other.dissipated;
        self.unresolved += other.unresolved;
        self.exchanged += other.exchanged;
        self.lost += other.lost;
        self.gained += other.gained;
        self.lowest += other.lowest;
        if let Some(more) = other.mismatch {
            *self.mismatch.get_or_insert(0.0) += more;
        }
        self.resolved &= other.resolved;
        self.heat += other.heat;
        self.thermal |= other.thermal;
    }

    /// Adds another account of the same component. What it supplies in one and
    /// takes back in the other cancels.
    pub(super) fn join(&mut self, other: &Self) {
        self.add(other);
        let rest = self.dissipated - self.supplied;
        self.supplied = (-rest).max(0.0);
        self.dissipated = rest.max(0.0);
    }
}

/// The energy accounts of all components with ports.
#[derive(Debug, Clone, PartialEq)]
pub struct EnergyReport {
    /// The name of the model.
    pub model: String,
    /// One account for each component that has a port of its own which carries
    /// power, or that is a reference and takes up a flow which is itself a power,
    /// sorted by name.
    pub accounts: Vec<EnergyAccount>,
    /// Flows that take no part, because they give no power.
    pub left_out: Vec<LeftOut>,
}

impl EnergyReport {
    /// The account of a component.
    ///
    /// # Errors
    ///
    /// Fails if it has no port that carries power.
    pub fn account(&self, component: &str) -> Result<&EnergyAccount, Diagnostic> {
        self.accounts.iter().find(|account| account.component == component).ok_or_else(|| {
            let known = self.accounts.iter().map(|account| account.component.as_str());
            unknown("no port carries power into", component, known)
        })
    }

    /// The sum of the accounts of a component and everything inside it. The
    /// name of the model stands for all components.
    ///
    /// # Errors
    ///
    /// Fails if neither it nor anything inside it has a port that carries power.
    pub fn within(&self, component: &str) -> Result<EnergyAccount, Diagnostic> {
        if component == self.model {
            return Ok(self.sum(component, |_| true));
        }
        let inside = |name: &str| {
            name.strip_prefix(component)
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        if !self.accounts.iter().any(|account| inside(&account.component)) {
            let names = self.accounts.iter().map(|account| account.component.as_str());
            // Each name also contains those of all components around it.
            let known = names.flat_map(|name| {
                let ends = name.match_indices('.').map(|(end, _)| end).chain([name.len()]);
                ends.map(move |end| &name[..end])
            });
            return Err(unknown("no port carries power into", component, known));
        }
        Ok(self.sum(component, inside))
    }

    /// The sum of all accounts. Energy is conserved, so `absorbed` is zero and
    /// `supplied = stored + dissipated + unresolved`, apart from rounding.
    #[must_use]
    pub fn total(&self) -> EnergyAccount {
        self.sum("total", |_| true)
    }

    fn sum(&self, title: &str, chosen: impl Fn(&str) -> bool) -> EnergyAccount {
        let component = title.to_owned();
        let mut sum = EnergyAccount { component, resolved: true, ..EnergyAccount::default() };
        self.accounts.iter().filter(|a| chosen(&a.component)).for_each(|a| sum.add(a));
        sum
    }

    /// The energy that is missing from the totals: `supplied` minus the sum of
    /// `stored`, `dissipated` and `unresolved`.
    #[must_use]
    pub fn imbalance(&self) -> f64 {
        let total = self.total();
        total.supplied - total.stored - total.dissipated - total.unresolved
    }
}

/// Writes a table in joules, followed by what was left out. There is a column
/// for heat if any component has a thermal port.
impl fmt::Display for EnergyReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let total = self.total();
        let names = self.accounts.iter().map(|account| account.component.chars().count());
        let width = names.max().unwrap_or(0).max("component".len());
        let heat =
            |text: String| if total.thermal { format!(" {text:>13}") } else { String::new() };
        writeln!(
            f,
            "{:<width$} {:>13} {:>13} {:>13} {:>13}{}",
            "component",
            "supplied/J",
            "stored/J",
            "dissipated/J",
            "unresolved/J",
            heat("heat/J".to_owned())
        )?;
        for account in self.accounts.iter().chain([&total]) {
            let EnergyAccount { component, supplied, stored, dissipated, unresolved, .. } = account;
            writeln!(
                f,
                "{component:<width$} {supplied:>13.5e} {stored:>13.5e} {dissipated:>13.5e} \
                 {unresolved:>13.5e}{}",
                heat(format!("{:.5e}", account.heat))
            )?;
        }
        for entry in &self.left_out {
            writeln!(f, "left out: {entry}")?;
        }
        Ok(())
    }
}
