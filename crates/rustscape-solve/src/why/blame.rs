//! Which of the things that happen at one moment matters to a quantity.
//!
//! Often much happens at once: two parts switch at the same time, or an event of one
//! part meets a sign that changes in another. Only what a quantity depends on at
//! this moment can be behind its jump, and the same condition can stand in the
//! equations of several parts. Of what remains, the first micro-step counts.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use rustscape_compile::{Mode, Runtime, System};
use rustscape_ir::{ExprId, Origin};

use super::record::Jump;
use super::whole::Whole;
use crate::constrained::symbols_in;
use crate::count::Counted;
use crate::event::Cause;
use crate::simulator::Simulator;

/// How many things that happen at once are named after the first one.
const NAMED: usize = 3;

/// A cause of an event, with the residual of the compiled model that has its
/// condition.
pub(super) type Blamed = (Counted, Option<usize>);

/// What happened at a moment: each cause with its micro-step.
pub(super) type Happened = Vec<(Counted, u32)>;

/// Which quantities of a system depend on which others without any time passing.
struct Web {
    system: Arc<System>,
    /// For each residual of the model its symbols.
    rows: Vec<Vec<usize>>,
    /// The residual that determines each symbol.
    determined: BTreeMap<usize, usize>,
    unknown: Vec<bool>,
    /// What events read before they change a symbol.
    read: HashMap<usize, Vec<usize>>,
    /// What was found so far, by where the search began.
    known: HashMap<Vec<usize>, Arc<Reach>>,
}

/// What some quantities depend on.
#[derive(Default)]
struct Reach {
    rows: BTreeSet<usize>,
    symbols: BTreeSet<usize>,
    /// Whether they may depend on more than that.
    open: bool,
}

impl Web {
    #[inline]
    fn reach(&mut self, from: Vec<usize>) -> Arc<Reach> {
        if let Some(known) = self.known.get(&from) {
            return Arc::clone(known);
        }
        let mut found = Reach::default();
        let mut pending = from.clone();
        while let Some(symbol) = pending.pop() {
            if !found.symbols.insert(symbol) {
                continue;
            }
            pending.extend(self.read.get(&symbol).into_iter().flatten());
            if let Some(row) = self.determined.get(&symbol) {
                if found.rows.insert(*row) {
                    pending.extend(&self.rows[*row]);
                }
            } else {
                found.open |= self.unknown[symbol];
            }
        }
        let found = Arc::new(found);
        self.known.insert(from, Arc::clone(&found));
        found
    }
}

/// The symbols that a cause changes.
#[inline]
fn changed_by(runtime: &Runtime, cause: Cause) -> Vec<usize> {
    let targets = match cause {
        Cause::Event(k) => runtime.events[k].updates.iter().map(|own| own.0).collect(),
        Cause::Transition(k, _) => {
            let chart = &runtime.charts[k];
            let entries = chart.entry.iter().flatten().map(|own| own.0);
            entries.chain([chart.active]).collect::<Vec<_>>()
        }
        Cause::Reset(k) => vec![runtime.integrals[k].output],
    };
    targets.into_iter().map(rustscape_compile::SymbolId::index).collect()
}

/// Finds what is behind the jumps of a run.
#[derive(Default)]
pub(super) struct Blame {
    webs: Vec<Web>,
    /// The residuals with the condition of each cause.
    rows: HashMap<Counted, Vec<usize>>,
}

impl Blame {
    #[inline]
    fn web(&mut self, run: &Simulator, whole: impl FnOnce() -> Whole, own: &Arc<System>) -> usize {
        if let Some(place) = self.webs.iter().position(|web| Arc::ptr_eq(&web.system, own)) {
            return place;
        }
        let whole = whole();
        let count = own.symbol_count();
        let mut states = BTreeSet::new();
        states.extend(own.states().iter().map(|state| state.symbol.index()));
        let mut web = Web {
            system: Arc::clone(own),
            rows: whole.symbols_of_residuals(),
            determined: whole.determining_residuals(),
            unknown: (0..count).map(|k| whole.is_unknown(k) && !states.contains(&k)).collect(),
            read: HashMap::new(),
            known: HashMap::new(),
        };
        let (runtime, graph) = (run.model.runtime(), run.model.graph());
        let mut note = |targets: Vec<usize>, roots: &[ExprId]| {
            let symbols: Vec<usize> =
                roots.iter().flat_map(|root| symbols_in(graph, *root)).collect();
            for target in targets {
                web.read.entry(target).or_default().extend(&symbols);
            }
        };
        for (k, event) in runtime.events.iter().enumerate() {
            let values = event.updates.iter().map(|own| own.1);
            let roots: Vec<ExprId> =
                values.chain(event.trigger.operands().into_iter().copied()).collect();
            note(changed_by(runtime, Cause::Event(k)), &roots);
        }
        for (k, chart) in runtime.charts.iter().enumerate() {
            let values = chart.entry.iter().flatten().map(|own| own.1);
            let conditions = chart.transitions.iter().map(|own| own.condition);
            let roots: Vec<ExprId> = values.chain(conditions).collect();
            note(changed_by(runtime, Cause::Transition(k, 0)), &roots);
        }
        for (k, integral) in runtime.integrals.iter().enumerate() {
            let roots: Vec<ExprId> = integral.reset.into_iter().chain(integral.restart).collect();
            note(changed_by(runtime, Cause::Reset(k)), &roots);
        }
        for own in &runtime.ramps {
            note(vec![own.output.index()], &[own.input, own.delay, own.rise, own.fall]);
        }
        for own in &runtime.slews {
            note(vec![own.output.index()], &[own.input, own.rise, own.fall]);
        }
        self.webs.push(web);
        self.webs.len() - 1
    }

    /// The causes of a jump that matter to some symbols of the system after it. If
    /// none seems to, all are given.
    #[inline]
    pub fn of_jump(
        &mut self,
        run: &Simulator,
        jump: &Jump,
        mut symbols: Vec<usize>,
    ) -> Vec<Blamed> {
        symbols.sort_unstable();
        symbols.dedup();
        let after = &jump.after;
        let Some(mode) = &jump.mode else {
            return jump.sources.iter().map(|own| (own.0, None)).collect();
        };
        let moment = (jump.time, after.values.to_vec(), &**after.parameters);
        self.find(run, (&after.system, mode), moment, symbols, &jump.sources)
    }

    /// Like [`of_jump`](Self::of_jump), from the parts of a moment.
    #[inline]
    pub fn find(
        &mut self,
        run: &Simulator,
        (system, mode): (&Arc<System>, &Mode),
        moment: (f64, Vec<f64>, &[f64]),
        symbols: Vec<usize>,
        sources: &Happened,
    ) -> Vec<Blamed> {
        let host = run.context_at(moment.0).host;
        let whole = || Whole::new(&run.model, system, mode, moment, host);
        let web = self.web(run, whole, system);
        let reach = self.webs[web].reach(symbols);
        let mut found: Vec<(Blamed, u32)> = Vec::new();
        for (source, round) in sources {
            if let Counted::Cause(cause) = source {
                let mut changed = changed_by(run.model.runtime(), *cause).into_iter();
                if reach.open || changed.any(|own| reach.symbols.contains(&own)) {
                    found.push(((*source, None), *round));
                }
                continue;
            }
            let rows = self.rows.entry(*source).or_insert_with(|| run.rows_of(*source));
            if rows.is_empty() {
                // A condition of a ramp or a delay.
                found.push(((*source, None), *round));
            }
            let own = rows.iter().filter(|row| reach.open || reach.rows.contains(row));
            found.extend(own.map(|row| ((*source, Some(*row)), *round)));
        }
        let Some(first) = found.iter().map(|own| own.1).min() else {
            return sources.iter().map(|own| (own.0, None)).collect();
        };
        found.retain(|own| own.1 == first);
        found.into_iter().map(|own| own.0).collect()
    }
}

impl Simulator {
    /// Describes what happened: the first cause with its component and its place, and
    /// what happened at the same time.
    #[inline]
    pub(super) fn describe_blamed(&self, list: &[Blamed]) -> Option<(String, String, Origin)> {
        let mut found: Vec<(String, String, Origin)> = Vec::new();
        for (source, row) in list {
            let own = row.and_then(|row| self.describe_row(row));
            let own = own.unwrap_or_else(|| self.describe_source(*source));
            if !found.contains(&own) {
                found.push(own);
            }
        }
        let mut found = found.into_iter();
        let (mut text, component, origin) = found.next()?;
        let others: Vec<String> = found
            .map(|(text, component, origin)| format!("{text} in `{component}` ({origin})"))
            .collect();
        if !others.is_empty() {
            let more = others.len().saturating_sub(NAMED);
            let shown = others[..others.len() - more].join(" and ");
            let rest = if more > 0 { format!(" and {more} more") } else { String::new() };
            text = format!("{text}, together with {shown}{rest}");
        }
        Some((text, component, origin))
    }
}
