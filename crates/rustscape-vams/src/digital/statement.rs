//! Statements of procedures.

use rustscape_digital::{Binary, Binding, Declared, Op, RealOperator, ScopeKind};

use super::hierarchy::block_name;
use super::target::{Use, Waiting, signals_of};
use super::{Elaborator, Symbol, Type};
use crate::report::{Outcome, Reported};
use crate::syntax::{Kind, Node};

/// Whether something in a block, task or function is a statement.
pub(super) fn is_statement(node: &Node<'_>) -> bool {
    !node.kind().is_expression()
        && !matches!(
            node.kind(),
            Kind::Attributes
                | Kind::Ports
                | Kind::PortDeclaration
                | Kind::Parameter
                | Kind::VariableDeclaration
                | Kind::EventDeclaration
                | Kind::GenvarDeclaration
                | Kind::Dimension
                | Kind::Error
        )
}

impl<'t> Elaborator<'_, 't> {
    /// Writes the code of a statement. It leaves the stack as it was.
    pub(super) fn statement(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        self.session.spend(1, node.place())?;
        self.origin(node.place());
        match node.kind() {
            Kind::Empty => Ok(()),
            Kind::Block => self.block(scope, node, |own, inner| {
                let mut result = Ok(());
                for statement in node.nodes().filter(is_statement) {
                    let written = own.statement(inner, statement);
                    result = result.and(written);
                }
                result
            }),
            Kind::Fork => {
                self.no_function(node, "`fork`")?;
                self.block(scope, node, |own, inner| own.fork(inner, node))
            }
            Kind::Assignment => self.assignment(scope, node),
            Kind::If => self.if_chain(scope, node),
            Kind::Case => self.case(scope, node),
            Kind::For => self.for_loop(scope, node),
            Kind::While | Kind::Repeat | Kind::Forever => self.repeat(scope, node),
            Kind::AfterDelay => {
                let delay = node.child(Kind::Delay).ok_or(Reported)?;
                self.procedural_delay(scope, delay)?;
                self.op(Op::Wait);
                self.body(scope, node)
            }
            Kind::AtEvent => self.at_event(scope, node),
            Kind::Wait => self.wait(scope, node),
            Kind::Trigger => self.trigger(scope, node),
            Kind::Disable => self.disable(scope, node),
            Kind::Force => self.force(scope, node),
            Kind::CallStatement => {
                let call = node.expressions().next().ok_or(Reported)?;
                self.call_task(scope, call)
            }
            Kind::Contribution | Kind::Indirect => {
                Err(self.session.digital(node.place(), "a contribution"))
            }
            _ => {
                let message = format!(
                    "`{}` cannot stand in a digital procedure",
                    crate::report::shorten(&node.text())
                );
                Err(self.error(node.place(), "misplaced", message))
            }
        }
    }

    /// The statement at the end of a node.
    fn body(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        match node.nodes().rfind(is_statement) {
            Some(body) => self.statement(scope, body),
            None => Err(Reported),
        }
    }

    /// Runs `inner` with the scope of a block, which can end from outside if
    /// `disable` names it.
    fn block(
        &mut self,
        scope: usize,
        node: Node<'t>,
        inner: impl FnOnce(&mut Self, usize) -> Outcome,
    ) -> Outcome {
        let Some(name) = block_name(node) else { return inner(self, scope) };
        let own = *self.scopes[scope].children.get(name.text()).ok_or(Reported)?;
        self.guarded(own, |elaborator| inner(elaborator, own))
    }

    /// Runs `inner`, whose code can be ended by `disable`.
    pub(super) fn guarded(
        &mut self,
        scope: usize,
        inner: impl FnOnce(&mut Self) -> Outcome,
    ) -> Outcome {
        if !self.disabled.contains(self.scopes[scope].name.as_str()) {
            return inner(self);
        }
        let block = self.block_number(scope);
        let begin = self.jump(Op::Enter { block, end: 0 });
        let result = inner(self);
        self.op(Op::Leave);
        self.land(begin);
        result
    }

    fn block_number(&mut self, scope: usize) -> u32 {
        let new = super::emit::position(self.out.blocks.len());
        *self.out.blocks.entry(scope).or_insert(new)
    }

    fn fork(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let mut entries = Vec::new();
        for statement in node.nodes().filter(is_statement) {
            entries.push(self.aside(|own| own.statement(scope, statement))?);
        }
        self.out.program.forks.push(entries);
        let number = super::emit::position(self.out.program.forks.len() - 1);
        self.op(Op::Fork(number));
        Ok(())
    }

    fn assignment(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let mut parts = node.expressions();
        let (Some(place), Some(value)) = (parts.next(), parts.next()) else {
            return Err(Reported);
        };
        let later = node.has("<=");
        if later {
            self.no_function(node, "`<=`")?;
        }
        let target = self.target(scope, place, if later { Use::Later } else { Use::Blocking });
        // Both sides are looked at for mistakes.
        let value_kind = self.kind(scope, value);
        let target = target?;
        value_kind?;
        self.assigned(scope, value, target.kind())?;
        let control = node
            .nodes()
            .find(|part| matches!(part.kind(), Kind::Delay | Kind::AtEvent | Kind::Repeat));
        let Some(control) = control else {
            return if later {
                self.schedule(scope, &target, Waiting::Until { delayed: false })
            } else {
                self.store(scope, &target)
            };
        };
        if control.kind() == Kind::Delay {
            self.procedural_delay(scope, control)?;
            if later {
                self.op(Op::Later);
                return self.schedule(scope, &target, Waiting::Until { delayed: true });
            }
            self.op(Op::Wait);
            return self.store(scope, &target);
        }
        let watch = self.events(scope, control)?;
        let count = control.expressions().next().filter(|_| control.kind() == Kind::Repeat);
        if later {
            return self.schedule(scope, &target, Waiting::Event { watch, count });
        }
        if let Some(count) = count {
            self.count(scope, count)?;
        }
        self.wait_events(watch, count.is_some());
        self.store(scope, &target)
    }

    fn if_chain(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let mut parts = node.nodes().filter(|part| part.kind() != Kind::Attributes);
        let mut ends = Vec::new();
        let mut result = Ok(());
        while let Some(condition) = parts.next() {
            let Some(body) = parts.next() else {
                let written = self.statement(scope, condition);
                result = result.and(written);
                break;
            };
            let written = self.natural(scope, condition).map(|_| ());
            result = result.and(written);
            let next = self.jump(Op::Unless(0));
            let written = self.statement(scope, body);
            result = result.and(written);
            ends.push(self.jump(Op::Jump(0)));
            self.land(next);
        }
        for end in ends {
            self.land(end);
        }
        result
    }

    fn case(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let selector = node.expressions().next().ok_or(Reported)?;
        let mut kind = self.kind(scope, selector)?;
        for item in node.all(Kind::CaseItem) {
            for value in item.expressions() {
                kind = kind.with(self.kind(scope, value)?);
            }
        }
        let compare = match (kind, node.has("casez"), node.has("casex")) {
            (Type::Real, false, false) => Op::RealBinary(RealOperator::Equal),
            (Type::Real, ..) => {
                let message = "`casez` and `casex` need bits, not real numbers";
                return Err(self.error(selector.place(), "type-mismatch", message));
            }
            (_, true, _) => Op::Binary(Binary::MatchZ),
            (_, _, true) => Op::Binary(Binary::MatchX),
            _ => Op::Binary(Binary::Same),
        };
        self.expression(scope, selector, kind)?;
        let mut bodies = Vec::new();
        let mut otherwise = None;
        for item in node.all(Kind::CaseItem) {
            let body = item.nodes().rfind(is_statement).ok_or(Reported)?;
            if item.has("default") {
                if otherwise.replace(body).is_some() {
                    let message = "`case` has two `default`s";
                    return Err(self.error(item.place(), "duplicate-value", message));
                }
                continue;
            }
            let mut jumps = Vec::new();
            for value in item.expressions() {
                self.op(Op::Copy);
                self.expression(scope, value, kind)?;
                self.op(compare);
                jumps.push(self.jump(Op::If(0)));
            }
            bodies.push((jumps, body));
        }
        let mut result = Ok(());
        self.op(Op::Drop(1));
        if let Some(body) = otherwise {
            result = self.statement(scope, body);
        }
        let mut ends = vec![self.jump(Op::Jump(0))];
        for (jumps, body) in bodies {
            for jump in jumps {
                self.land(jump);
            }
            self.op(Op::Drop(1));
            let written = self.statement(scope, body);
            result = result.and(written);
            ends.push(self.jump(Op::Jump(0)));
        }
        for end in ends {
            self.land(end);
        }
        result
    }

    fn for_loop(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let mut assignments = node.all(Kind::Assignment);
        let (Some(first), Some(step)) = (assignments.next(), assignments.next()) else {
            return Err(Reported);
        };
        let condition = node.expressions().next().ok_or(Reported)?;
        let body = node.nodes().next_back().filter(is_statement).ok_or(Reported)?;
        self.assignment(scope, first)?;
        let begin = self.here();
        self.natural(scope, condition)?;
        let end = self.jump(Op::Unless(0));
        let result = self.statement(scope, body);
        self.assignment(scope, step)?;
        self.op(Op::Jump(begin));
        self.land(end);
        result
    }

    /// `while`, `repeat` and `forever`.
    fn repeat(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let head = node.expressions().next();
        if let Some(count) = head.filter(|_| node.kind() == Kind::Repeat) {
            self.count(scope, count)?;
        }
        let begin = self.here();
        let end = match (node.kind(), head) {
            (Kind::Repeat, _) => Some(self.jump(Op::Again(0))),
            (Kind::While, Some(condition)) => {
                self.natural(scope, condition)?;
                Some(self.jump(Op::Unless(0)))
            }
            _ => None,
        };
        let result = self.body(scope, node);
        self.op(Op::Jump(begin));
        if let Some(end) = end {
            self.land(end);
        }
        result
    }

    fn at_event(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let list = node.child(Kind::Events).ok_or(Reported)?;
        if !list.has("*") {
            let watch = self.events(scope, node)?;
            self.op(Op::WaitEvent(watch));
            return self.body(scope, node);
        }
        self.no_function(node, "an event")?;
        // Everything that the statement reads.
        let watch = self.new_watch(Vec::new());
        self.op(Op::WaitEvent(watch));
        let ((), inputs) = self.reads(|own| own.body(scope, node))?;
        if inputs.is_empty() {
            let message = "the statement reads no signal, so it never runs";
            self.warning(list.place(), "never-runs", message, "");
        }
        self.out.reads.extend(&inputs);
        self.out.program.watches[watch as usize] = Self::changes_of(&inputs);
        Ok(())
    }

    fn wait(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        self.no_function(node, "`wait`")?;
        let condition = node.expressions().next().ok_or(Reported)?;
        let begin = self.here();
        // Nothing would wake it when an analog value changes.
        let procedure = self.in_procedure(false);
        let read = self.reads(|own| own.natural(scope, condition));
        self.in_procedure(procedure);
        let (_, inputs) = read?;
        let end = self.jump(Op::If(0));
        let watch = self.new_watch(Self::changes_of(&inputs));
        self.op(Op::WaitEvent(watch));
        self.op(Op::Jump(begin));
        self.land(end);
        self.body(scope, node)
    }

    fn trigger(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        self.no_function(node, "`->`")?;
        let name = node.child(Kind::Name).ok_or(Reported)?;
        let found = self.find(scope, name)?;
        match found.symbol {
            Symbol::Variable(variable)
                if self.variables[variable].shape.declared == Declared::Event
                    && found.indices.is_empty() =>
            {
                self.op(Op::Trigger(self.variables[variable].signal));
                Ok(())
            }
            _ => {
                let message = format!("`{}` is no event", name.text());
                Err(self.error(name.place(), "type-mismatch", message))
            }
        }
    }

    fn disable(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let name = node.child(Kind::Name).ok_or(Reported)?;
        let own = self.scope_of(scope, name)?;
        if !matches!(self.scopes[own].kind, ScopeKind::Task | ScopeKind::Block | ScopeKind::Fork) {
            let message = format!("`{}` is neither a named block nor a task", name.text());
            return Err(self.error(name.place(), "type-mismatch", message));
        }
        let block = self.block_number(own);
        self.op(Op::Disable(block));
        Ok(())
    }

    /// `assign`, `deassign`, `force` and `release` in a procedure.
    fn force(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        self.no_function(node, "a procedural continuous assignment")?;
        let mut parts = node.expressions();
        let place = parts.next().ok_or(Reported)?;
        let force = node.has("force") || node.has("release");
        let (targets, kind) = self.held(scope, place, force)?;
        let Some(value) = parts.next() else {
            let alias = self.alias(targets);
            self.op(Op::Release { alias, force });
            return Ok(());
        };
        let before = std::mem::replace(&mut self.out.reads_local, false);
        let procedure = self.in_procedure(false);
        let code = self.reads(|own| own.aside(|own| own.assigned(scope, value, kind)));
        self.in_procedure(procedure);
        let local = std::mem::replace(&mut self.out.reads_local, before);
        let (entry, inputs) = code?;
        if local {
            let message = "the value cannot depend on a variable of an automatic task";
            return Err(self.error(value.place(), "invalid-value", message));
        }
        self.out.reads.extend(&inputs);
        let inputs = signals_of(&inputs);
        self.out.program.bindings.push(Binding { entry, inputs, targets, force });
        let number = super::emit::position(self.out.program.bindings.len() - 1);
        self.op(Op::Bind(number));
        Ok(())
    }
}
