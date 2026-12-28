//! What the program did with a run, so that it can be made again.
//!
//! A run repeats to the last bit if everything that was done to it is done
//! again: the inputs, the parameters and the functions at the same steps, and
//! the same advances. This costs one small entry for each call, and nothing for
//! each step. Functions stay with the simulation: one that the program replaces is
//! dropped at once, as if there were no journal, and then a run that used it cannot
//! be made again.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::functions::{WeakHostFunction, WeakInputFunction};
use super::live::InputChange;
use super::{CompiledModel, Error, HostFunction, InputFunction, Options, Outcome, Simulation};
use crate::Diagnostic;
use crate::solver::{OperatingPoint, Simulator, Start};

/// How many entries are kept. A program that embeds a run can go on for days.
const MOST: usize = 250_000;

/// Two runs that differ by more than this part of the range of a variable are
/// not the same.
const SAME: f64 = 1e-3;

/// Something that the program did. Values are in SI units.
#[derive(Debug, Clone)]
enum Deed {
    Input {
        name: String,
        value: f64,
        rate: f64,
    },
    Parameter {
        name: String,
        value: f64,
    },
    InputFunction {
        name: String,
        function: WeakInputFunction,
    },
    Function {
        name: String,
        function: WeakHostFunction,
    },
    Start(Arc<Start>),
    /// A start from rest near these values.
    Rest(Arc<OperatingPoint>),
    /// An advance that ended or was given up at a time, with the changes that took
    /// place on the way.
    Advance {
        to: f64,
        reached: f64,
        changes: Arc<Vec<InputChange>>,
    },
}

#[derive(Debug)]
struct Entry {
    deed: Deed,
    before: Option<Arc<Self>>,
}

/// Goes through the list instead of calling itself for each entry.
impl Drop for Entry {
    fn drop(&mut self) {
        let mut next = self.before.take();
        while let Some(mut entry) = next.and_then(Arc::into_inner) {
            next = entry.before.take();
        }
    }
}

/// Everything that was done to a run. Copies share their entries.
#[derive(Debug, Clone, Default)]
pub(super) struct Journal {
    last: Option<Arc<Entry>>,
    count: usize,
    /// Changes in the advance that goes on.
    changes: Vec<InputChange>,
    /// Why the run cannot be repeated.
    lost: Option<&'static str>,
}

impl Journal {
    /// The journal of a run that did not start, with the inputs and parameters
    /// that somebody has given it. It calls no functions of the program.
    pub fn of(model: &CompiledModel, run: &Simulator) -> Self {
        let mut own = Self::default();
        for (name, value) in run.changed_inputs() {
            own.input(&name, value, 0.0);
        }
        for (name, default) in model.inner().adjustable() {
            if let Some(present) =
                run.parameter(name).filter(|own| own.to_bits() != default.to_bits())
            {
                own.set(false, name, present);
            }
        }
        own
    }

    fn push(&mut self, deed: Deed) {
        if self.lost.is_some() {
            return;
        }
        if self.count >= MOST {
            self.lose("the program has done too much with it");
            return;
        }
        self.count += 1;
        self.last = Some(Arc::new(Entry { deed, before: self.last.take() }));
    }

    /// Something happened that cannot be repeated.
    pub fn lose(&mut self, reason: &'static str) {
        *self = Self { lost: Some(reason), ..Self::default() };
    }

    pub fn input(&mut self, name: &str, value: f64, rate: f64) {
        self.push(Deed::Input { name: name.to_owned(), value, rate });
    }

    /// An input or a parameter got a value.
    pub fn set(&mut self, is_input: bool, name: &str, value: f64) {
        if is_input {
            self.input(name, value, 0.0);
        } else {
            self.push(Deed::Parameter { name: name.to_owned(), value });
        }
    }

    pub fn input_function(&mut self, name: &str, function: &InputFunction) {
        self.push(Deed::InputFunction { name: name.to_owned(), function: function.downgrade() });
    }

    pub fn function(&mut self, name: &str, function: &HostFunction) {
        self.push(Deed::Function { name: name.to_owned(), function: function.downgrade() });
    }

    pub fn start(&mut self, start: &Start) {
        self.push(Deed::Start(Arc::new(start.clone())));
    }

    pub fn rest(&mut self, point: &OperatingPoint) {
        self.push(Deed::Rest(Arc::new(point.clone())));
    }

    /// A planned change took place. It belongs to the advance that goes on.
    pub fn change(&mut self, change: InputChange) {
        if self.lost.is_none() {
            self.changes.push(change);
        }
    }

    /// An advance ended, or a part of it.
    pub fn advance(&mut self, goal: f64, time: f64) {
        let mut own = std::mem::take(&mut self.changes);
        if let Some(entry) = &mut self.last
            && let Deed::Advance { to, reached, .. } = &entry.deed
            && to.to_bits() == goal.to_bits()
            && *reached < goal
        {
            if own.is_empty() && reached.to_bits() == time.to_bits() {
                return;
            }
            // Many programs go forward in small parts of one advance. Only an entry
            // that a snapshot has as well needs a copy.
            if Arc::get_mut(entry).is_none() {
                let (deed, before) = (entry.deed.clone(), entry.before.clone());
                *entry = Arc::new(Entry { deed, before });
            }
            if let Some(Entry { deed: Deed::Advance { reached, changes, .. }, .. }) =
                Arc::get_mut(entry)
            {
                *reached = time;
                if !own.is_empty() {
                    Arc::make_mut(changes).append(&mut own);
                }
            }
            return;
        }
        self.push(Deed::Advance { to: goal, reached: time, changes: Arc::new(own) });
    }

    /// The entries from the first one on.
    fn deeds(&self) -> Vec<Deed> {
        let mut list = Vec::with_capacity(self.count);
        let mut next = self.last.as_ref();
        while let Some(entry) = next {
            list.push(entry.deed.clone());
            next = entry.before.as_ref();
        }
        list.reverse();
        list
    }
}

/// Who looks at a run that is made again.
pub(super) trait Witness {
    /// The run has not started.
    fn prepare(&mut self, run: &mut Simulator) -> Result<(), Vec<Diagnostic>>;
    /// The run stays between two steps, first after its start.
    fn look(&mut self, run: &Simulator);
}

impl Simulation {
    /// Makes this run again until a time is reached. `watched` is a variable to
    /// compare both runs by, if it was recorded.
    ///
    /// Only the first moment at which the run stays at this time counts: what the
    /// program did there later has not happened yet.
    pub(super) fn again(
        &self,
        until: f64,
        watched: Option<&str>,
        witness: &mut dyn Witness,
    ) -> Outcome<Self> {
        let journal = &self.log.journal;
        if let Some(reason) = journal.lost {
            let text = format!("this run cannot be made again, because {reason}");
            return Err(Diagnostic::error("cannot-repeat", text).into());
        }
        if until.is_nan() || until > self.time() || !self.is_started() {
            let text = format!("the run has not reached {until} s");
            return Err(Diagnostic::error("invalid-request", text)
                .help("advance it to this time before asking about it")
                .into());
        }
        let columns = self.results.columns();
        let known = |name: &&str| columns.iter().any(|own| own.name == **name);
        let recorded = watched.filter(known).or_else(|| Some(columns.first()?.name.as_str()));
        let options = Options {
            record: recorded.map_or_else(|| self.options().record.clone(), |k| vec![k.to_owned()]),
            without: if recorded.is_some() { Vec::new() } else { self.options().without.clone() },
            energy: false,
            profile: false,
            memory_limit: None,
            ..self.options().clone()
        };
        let mut own = Self::new(self.model(), &options)?;
        witness.prepare(&mut own.run).map_err(|errors| self.explain(errors))?;
        // Functions that the program has replaced since. That does not matter if they
        // were replaced before they were used.
        let mut gone = BTreeSet::new();
        for deed in journal.deeds() {
            if own.is_started() && own.time() >= until {
                break;
            }
            if let (Some(name), Deed::Start(_) | Deed::Rest(_) | Deed::Advance { .. }) =
                (gone.first(), &deed)
            {
                let text = format!(
                    "this run cannot be made again, because the program has replaced a function \
                     that it used for `{name}`"
                );
                return Err(Diagnostic::error("cannot-repeat", text)
                    .help("ask before you replace it, or keep a snapshot from before")
                    .into());
            }
            match deed {
                Deed::Input { name, value, rate } => {
                    own.set_ramp(&name, value, rate, None)?;
                    gone.remove(&name);
                }
                Deed::Parameter { name, value } => own.set(&name, value, None)?,
                Deed::InputFunction { name, function } => {
                    if let Some(function) = function.upgrade() {
                        own.set_input_function(&name, function)?;
                        gone.remove(&name);
                    } else {
                        gone.insert(name);
                    }
                }
                Deed::Function { name, function } => {
                    if let Some(function) = function.upgrade() {
                        own.set_function(&name, function)?;
                        gone.remove(&name);
                    } else {
                        gone.insert(name);
                    }
                }
                Deed::Start(start) => {
                    own.start_from(&start)?;
                    witness.look(&own.run);
                }
                Deed::Rest(point) => {
                    own.rest_near(&point)?;
                    witness.look(&own.run);
                }
                Deed::Advance { to, reached, changes } => {
                    own.repeat(&changes)?;
                    let end = reached.min(until);
                    while own.time() < end {
                        let progress = own.next_step(to)?;
                        witness.look(&own.run);
                        if progress.is_some() {
                            break;
                        }
                    }
                }
            }
        }
        if own.time() < until {
            return Err(self.other_run());
        }
        if let Some(name) = recorded {
            self.compare(&own, name)?;
        }
        Ok(own)
    }

    fn other_run(&self) -> Error {
        let text = "the run took another course when it was made again";
        self.explain(vec![
            Diagnostic::error("cannot-repeat", text)
                .help("functions of the program must give the same result for the same arguments"),
        ])
    }

    /// Fails if two runs do not have the same values.
    fn compare(&self, own: &Self, name: &str) -> Outcome<()> {
        let (first, second) = (self.results(), own.results());
        let (Ok(times), Ok(values)) = (first.times(), first.column(name)) else { return Ok(()) };
        let (Ok(own_times), Ok(own_values)) = (second.times(), second.column(name)) else {
            return Ok(());
        };
        let count = own_times.len().min(times.len());
        let same = |a: &[f64], b: &[f64]| {
            a[..count].iter().zip(&b[..count]).all(|(a, b)| a.to_bits() == b.to_bits())
        };
        if same(times, own_times) && same(values, own_values) {
            return Ok(());
        }
        // After going back to a snapshot, a run is only repeated except for rounding.
        let range = values.iter().fold(0.0_f64, |size, own| size.max(own.abs()));
        let close = own_times.iter().zip(own_values).all(|(time, value)| {
            let after = times.partition_point(|own| own < time).min(times.len() - 1);
            let before = after.saturating_sub(1);
            let until = times.partition_point(|own| own <= time).min(times.len() - 1);
            let around = &values[before..=until];
            let low = around.iter().copied().fold(f64::INFINITY, f64::min);
            let high = around.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            (low - SAME * range..=high + SAME * range).contains(value)
        });
        if close { Ok(()) } else { Err(self.other_run()) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn changes(journal: &Journal) -> &Arc<Vec<InputChange>> {
        match &journal.last.as_ref().expect("an entry").deed {
            Deed::Advance { changes, .. } => changes,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn small_parts_of_an_advance_do_not_copy_all_changes() {
        let mut journal = Journal::default();
        let change = |time: f64| InputChange { time, name: "a".to_owned(), value: time };
        journal.change(change(0.0));
        journal.advance(10.0, 0.5);
        let first = Arc::as_ptr(changes(&journal));
        for k in 1..9_u8 {
            journal.change(change(f64::from(k)));
            journal.advance(10.0, f64::from(k) + 0.5);
        }
        assert_eq!(changes(&journal).len(), 9);
        assert_eq!(Arc::as_ptr(changes(&journal)), first);
        // A copy keeps what it had.
        let copy = journal.clone();
        journal.change(change(9.0));
        journal.advance(10.0, 10.0);
        assert_eq!((changes(&copy).len(), changes(&journal).len()), (9, 10));
        assert_eq!((copy.count, journal.count), (1, 1));
    }
}
