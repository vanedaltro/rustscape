//! What a module does with its variables and branches, before it is run.

use std::collections::HashSet;

use crate::model::{
    Access, Argument, Body, CallArgument, Event, ExpressionId, ExpressionKind as K, Module,
    Statement, StatementKind as S, Target,
};

/// What the statements of a module use.
#[derive(Debug, Default)]
pub(super) struct Survey {
    /// Variables that can change during the simulation.
    pub assigned: HashSet<usize>,
    /// Variables that only one `initial_step` or `analog initial` assigns,
    /// before anything reads them. They stay as they are.
    pub once: HashSet<usize>,
    /// Branches with a contribution.
    pub contributed: HashSet<usize>,
    /// Branches whose flow is read.
    pub flows: HashSet<usize>,
    /// Branches whose potential is read.
    pub potentials: HashSet<usize>,
}

#[derive(Default)]
struct Walk {
    survey: Survey,
    read: HashSet<usize>,
    /// By which of the events at the start each variable is assigned.
    starting: Vec<HashSet<usize>>,
    first: bool,
}

/// Looks through the statements of a module.
pub(super) fn survey(module: &Module) -> Survey {
    let mut walk = Walk::default();
    walk.event(&module.body, &module.initial);
    walk.top(&module.body, &module.body.statements);
    let Walk { mut survey, starting, .. } = walk;
    for (index, set) in starting.iter().enumerate() {
        for slot in set {
            let other =
                starting.iter().enumerate().any(|(k, set)| k != index && set.contains(slot));
            if other {
                survey.assigned.insert(*slot);
            } else if !survey.assigned.contains(slot) {
                survey.once.insert(*slot);
            }
        }
    }
    survey.once.retain(|slot| !survey.assigned.contains(slot));
    survey
}

/// Whether an event is only the start of any analysis.
pub(super) fn is_start(events: &[Event]) -> bool {
    matches!(events, [Event::InitialStep(names)] if names.is_empty())
}

impl Walk {
    fn event(&mut self, body: &Body, list: &[Statement]) {
        self.first = true;
        self.starting.push(HashSet::new());
        self.list(body, list);
        self.first = false;
    }

    /// Statements that always run, which can have events at the start.
    fn top(&mut self, body: &Body, list: &[Statement]) {
        for statement in list {
            match &statement.kind {
                S::Block(_, list) => self.top(body, list),
                S::Event(events, list) if is_start(events) => self.event(body, list),
                _ => self.list(body, std::slice::from_ref(statement)),
            }
        }
    }

    fn assign_at(&mut self, body: &Body, target: &Target) {
        target.indices.iter().for_each(|index| self.expression(body, *index));
        self.assign(target);
    }

    fn assign(&mut self, target: &Target) {
        let slot = target.variable.index();
        if self.first && !self.read.contains(&slot) {
            if let Some(set) = self.starting.last_mut() {
                set.insert(slot);
            }
        } else {
            self.survey.assigned.insert(slot);
        }
    }

    fn list(&mut self, body: &Body, list: &[Statement]) {
        for statement in list {
            match &statement.kind {
                S::Block(_, list) => self.list(body, list),
                S::Assign(target, value) => {
                    self.expression(body, *value);
                    self.assign_at(body, target);
                }
                S::AssignArray(targets, values) => {
                    for value in values {
                        self.expression(body, *value);
                    }
                    for target in targets {
                        self.assign_at(body, target);
                    }
                }
                S::Contribute(access, value) => {
                    self.expression(body, *value);
                    self.survey.contributed.insert(access.branch.index());
                }
                S::Indirect { target, left, right } => {
                    self.expression(body, *left);
                    self.expression(body, *right);
                    self.survey.contributed.insert(target.branch.index());
                }
                S::If(arms, otherwise) => {
                    for (condition, list) in arms {
                        self.expression(body, *condition);
                        self.list(body, list);
                    }
                    self.list(body, otherwise);
                }
                S::Case(value, items, otherwise) => {
                    self.expression(body, *value);
                    for (labels, list) in items {
                        for label in labels {
                            self.expression(body, *label);
                        }
                        self.list(body, list);
                    }
                    self.list(body, otherwise);
                }
                S::Repeat(value, list) | S::While(value, list) => {
                    self.expression(body, *value);
                    self.list(body, list);
                }
                S::For(first, condition, next, list) => {
                    self.list(body, std::slice::from_ref(first));
                    self.expression(body, *condition);
                    self.list(body, list);
                    self.list(body, std::slice::from_ref(next));
                }
                S::Event(events, list) => {
                    for event in events {
                        if let Event::Cross(arguments)
                        | Event::Above(arguments)
                        | Event::Timer(arguments) = event
                        {
                            self.arguments(body, arguments);
                        }
                    }
                    // This is not one that always happens.
                    let first = std::mem::replace(&mut self.first, false);
                    self.list(body, list);
                    self.first = first;
                }
                S::Task(_, arguments) => self.arguments(body, arguments),
                S::Return(Some(value)) => self.expression(body, *value),
                S::Trigger(_) | S::Disable(_) | S::Break | S::Continue | S::Return(None) => {}
            }
        }
    }

    fn arguments(&mut self, body: &Body, arguments: &[Argument]) {
        for argument in arguments {
            argument.values().iter().for_each(|value| self.expression(body, *value));
        }
        self.uses(arguments);
    }

    fn probe(&mut self, access: Access) {
        let read = if access.flow { &mut self.survey.flows } else { &mut self.survey.potentials };
        read.insert(access.branch.index());
    }

    /// What arguments use besides their expressions.
    fn uses(&mut self, arguments: &[Argument]) {
        for argument in arguments {
            match argument {
                Argument::Target(target) => {
                    self.read.insert(target.variable.index());
                    self.assign(target);
                }
                Argument::Array(crate::model::ArrayId::Variable(id)) => {
                    self.read.insert(id.index());
                }
                Argument::Access(access) => self.probe(*access),
                _ => {}
            }
        }
    }

    fn expression(&mut self, body: &Body, id: ExpressionId) {
        let mut waiting = vec![id];
        while let Some(id) = waiting.pop() {
            let kind = &body[id].kind;
            waiting.extend(kind.operands());
            match kind {
                K::Variable(id) | K::VariableElement(id, _) => {
                    self.read.insert(id.index());
                }
                K::Probe(access) | K::Derivative(_, access) => self.probe(*access),
                K::Operator(_, arguments)
                | K::Noise(_, arguments)
                | K::Stimulus(arguments)
                | K::System(_, arguments) => self.uses(arguments),
                K::Call(_, arguments) => {
                    for argument in arguments {
                        if let CallArgument::Output(targets) | CallArgument::InOut(targets) =
                            argument
                        {
                            for target in targets {
                                if matches!(argument, CallArgument::InOut(_)) {
                                    self.read.insert(target.variable.index());
                                }
                                self.assign(target);
                            }
                        }
                    }
                }
                _ => {}
            }
        }
    }
}
