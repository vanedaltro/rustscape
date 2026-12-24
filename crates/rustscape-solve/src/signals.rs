//! Conditions of the whole model that a run watches.

use std::collections::{BTreeSet, HashSet};

use rustscape_compile::{CompiledModel, Runtime};
use rustscape_ir::{Crossing, ExprId, Graph, Message, Trigger};

use crate::constrained::symbols_in;
use crate::integrate::as_float;
use crate::plan::conditions;
use crate::tape::Tape;

/// What a condition is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// Decides the structure of the equations.
    Structure,
    /// Causes something when it becomes true.
    Edge,
    /// Enables a transition while a mode of a chart is active, given by the
    /// position of the symbol and the number of the mode.
    Level(usize, usize),
    /// Tells a side of zero. The other side has the first position; the second
    /// one tells whether a change to this side causes anything.
    Side(usize, usize),
    /// Is part of a trigger and causes nothing itself.
    Plain,
    /// Decides a value that is not part of the equations.
    Watch,
}

/// Conditions of the whole model: those that decide the structure, then those
/// of events, transitions and resets, then others.
pub(crate) struct Signals {
    /// The conditions in the graph of the compiled model.
    pub roots: Vec<ExprId>,
    pub tape: Tape,
    /// Whether changes matter only at the end of a step.
    pub quiet: Vec<bool>,
    pub roles: Vec<Role>,
    /// Number of structural conditions.
    pub structural: usize,
    /// For each event, the position of its first condition.
    pub events: Vec<usize>,
    /// For each chart, the position of its first transition.
    pub charts: Vec<usize>,
    /// For each timer, the position of its first operand.
    pub timers: Vec<usize>,
    /// Watched crossings with tolerances of their own.
    pub crossings: Vec<Place>,
    /// Position of the condition that resets an integral, and the integral.
    pub resets: Vec<(usize, usize)>,
    /// Symbols that triggers and assignments read.
    pub read: BTreeSet<usize>,
}

/// Where the conditions of a crossing are, and its tolerances.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Place {
    /// The side above zero. The side below follows.
    pub above: usize,
    /// Whether a side that is empty at the start counts as seen.
    pub seen: bool,
    /// Size of the value.
    pub size: ExprId,
    pub time_tolerance: Option<ExprId>,
    pub value_tolerance: Option<ExprId>,
}

fn crossing_place(crossing: &Crossing, above: usize) -> Place {
    Place {
        above,
        seen: !crossing.from_zero,
        size: crossing.size,
        time_tolerance: crossing.time_tolerance,
        value_tolerance: crossing.value_tolerance,
    }
}

/// The conditions of a trigger in the order of its operands.
fn trigger_roles(
    trigger: &Trigger,
    roles: &mut Vec<Role>,
    timers: &mut Vec<usize>,
    crossings: &mut Vec<Place>,
) {
    let mut trigger_roles =
        |trigger, roles: &mut _| trigger_roles(trigger, roles, timers, crossings);
    match trigger {
        Trigger::Start | Trigger::End | Trigger::Point => {}
        Trigger::Timer(_, period) => {
            timers.push(roles.len());
            roles.extend(vec![Role::Plain; 1 + usize::from(period.is_some())]);
        }
        Trigger::Crosses(crossing) => {
            let above = roles.len();
            crossings.push(crossing_place(crossing, above));
            roles.extend([Role::Side(above + 1, above + 2), Role::Side(above, above + 3)]);
            let count = trigger.operands().len();
            roles.resize(above + count, Role::Plain);
        }
        Trigger::BecomesTrue(_) => roles.push(Role::Edge),
        Trigger::Any(items) | Trigger::All(items) => {
            for item in items {
                trigger_roles(item, roles);
            }
        }
        Trigger::While(trigger, _) => {
            trigger_roles(trigger, roles);
            roles.push(Role::Plain);
        }
        Trigger::Unless(yes, no) => {
            trigger_roles(yes, roles);
            trigger_roles(no, roles);
        }
    }
}

/// What delays, ramps and rate limits are computed from.
pub(crate) fn operands(runtime: &Runtime) -> Vec<ExprId> {
    let mut operands = Vec::new();
    operands.extend(runtime.delays.iter().flat_map(|d| [d.input, d.delay]));
    operands.extend(runtime.ramps.iter().flat_map(|r| [r.input, r.delay, r.rise, r.fall]));
    operands.extend(runtime.slews.iter().flat_map(|s| [s.input, s.rise, s.fall]));
    operands
}

/// The symbols that triggers, assignments and messages read before a change.
/// What happens at each solution reads the values of the solution itself.
fn read_by_events(graph: &Graph, runtime: &Runtime) -> BTreeSet<usize> {
    let triggers = runtime.events.iter().flat_map(|event| event.trigger.operands()).copied();
    let transitions = runtime.charts.iter().flat_map(|chart| &chart.transitions);
    let entries = runtime.charts.iter().flat_map(|chart| chart.entry.iter().flatten());
    let events = || runtime.events.iter().filter(|event| event.trigger != Trigger::Point);
    let updates = events().flat_map(|event| &event.updates).chain(entries);
    let messages = events().flat_map(|event| &event.messages).flat_map(Message::operands).copied();
    let resets = runtime.integrals.iter().filter_map(|i| Some([i.reset?, i.initial])).flatten();
    let roots = triggers
        .chain(transitions.map(|transition| transition.condition))
        .chain(updates.map(|(_, value)| *value))
        .chain(messages)
        .chain(resets);
    roots.flat_map(|root| symbols_in(graph, root)).collect()
}

impl Signals {
    pub fn new(model: &CompiledModel) -> Self {
        let (graph, runtime) = (model.graph(), model.runtime());
        let mut roots = model.conditions().to_vec();
        let structural = roots.len();
        let mut roles = vec![Role::Structure; structural];
        let loud: HashSet<ExprId> = conditions(graph, &model.residuals()).into_iter().collect();
        let mut quiet: Vec<bool> = roots.iter().map(|id| !loud.contains(id)).collect();

        let (mut events, mut charts, mut resets) = (Vec::new(), Vec::new(), Vec::new());
        let (mut timers, mut crossings) = (Vec::new(), Vec::new());
        for event in &runtime.events {
            events.push(roots.len());
            roots.extend(event.trigger.operands().into_iter().copied());
            trigger_roles(&event.trigger, &mut roles, &mut timers, &mut crossings);
        }
        for chart in &runtime.charts {
            charts.push(roots.len());
            for transition in &chart.transitions {
                roots.push(transition.condition);
                roles.push(Role::Level(chart.active.index(), transition.from.index()));
            }
        }
        for (k, integral) in runtime.integrals.iter().enumerate() {
            if let Some(reset) = integral.reset {
                resets.push((roots.len(), k));
                roots.push(reset);
                roles.push(Role::Edge);
            }
        }
        // Operands of operators are not among the equations, but what jumps in
        // them matters as well.
        let watched = conditions(graph, &operands(runtime));
        roles.extend(watched.iter().map(|_| Role::Watch));
        roots.extend(watched);
        // Whoever waits for an event wants to know exactly when it happens.
        quiet.resize(roots.len(), false);
        let read = read_by_events(graph, runtime);
        let (symbols, parameters) = (model.symbol_count(), model.adjustable().len());
        let tape = Tape::new(graph, &roots, symbols, parameters, &[]);
        Self {
            roots,
            tape,
            quiet,
            roles,
            structural,
            events,
            charts,
            timers,
            crossings,
            resets,
            read,
        }
    }

    /// What to remember of a condition before the next look at it. A value keeps
    /// the side of zero that it came from until it is on the other.
    pub fn remembered(&self, k: usize, now: &[bool], truth: &[bool]) -> bool {
        match self.roles[k] {
            Role::Side(other, _) => now[k] || truth[k] && !now[other],
            _ => now[k],
        }
    }

    /// Whether a condition differs from before in a way that must be handled.
    /// `mode` is the truth that the current structure is based on.
    pub fn matters(
        &self,
        k: usize,
        now: &[bool],
        truth: &[bool],
        mode: &[Option<bool>],
        values: &[f64],
    ) -> bool {
        match self.roles[k] {
            Role::Structure => mode[k].is_some_and(|held| held != now[k]),
            Role::Edge => now[k] && !truth[k],
            Role::Level(active, from) => {
                now[k] && values[active].to_bits() == as_float(from).to_bits()
            }
            Role::Side(_, wanted) => now[k] && !truth[k] && now[wanted],
            Role::Plain => false,
            Role::Watch => now[k] != truth[k],
        }
    }
}
