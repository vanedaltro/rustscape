//! Tasks and functions.

use rustscape_digital::{Declared, Op, ScopeKind, SignalKind};

use super::statement::is_statement;
use super::target::Use;
use super::{Direction, Elaborator, Inner, Shape, Symbol, elements};
use crate::report::{Outcome, Reported};
use crate::syntax::{Kind, Leaf, Node};

/// What holds the value of a variable.
pub(super) fn storage(shape: Shape, dimensions: &[super::Limits]) -> SignalKind {
    let length = elements(dimensions).map(|count| u32::try_from(count).unwrap_or(u32::MAX));
    match (shape.declared, length) {
        (Declared::Event, _) => SignalKind::Event,
        (Declared::Real | Declared::RealTime, None) => SignalKind::Real,
        (Declared::Real | Declared::RealTime, Some(length)) => SignalKind::RealArray(length),
        (_, None) => SignalKind::Bits(shape.width),
        (_, Some(length)) => SignalKind::Array { width: shape.width, length },
    }
}

impl<'t> Elaborator<'_, 't> {
    /// The variable with the name of a function, which holds its result.
    pub(super) fn result_variable(
        &mut self,
        scope: usize,
        node: Node<'t>,
        name: Leaf<'t>,
    ) -> Outcome {
        let word = node.leaves().find_map(|leaf| match leaf.raw() {
            "integer" => Some(Declared::Integer),
            "time" => Some(Declared::Time),
            "real" => Some(Declared::Real),
            "realtime" => Some(Declared::RealTime),
            _ => None,
        });
        let shape = self.shape(scope, node, word.unwrap_or(Declared::Register))?;
        self.variable_named(scope, name, shape, Vec::new(), None).map(|_| ())
    }

    /// The variables of the ports of a routine, with their directions.
    fn formal(&self, scope: usize) -> Outcome<Vec<(usize, Direction)>> {
        let own = &self.scopes[scope];
        let find = |port: &super::Port<'t>| {
            let Inner::Name(name) = port.inner else { return Err(Reported) };
            match own.names.get(name) {
                Some((Symbol::Variable(variable), _)) => {
                    let direction = self.variables[*variable].direction;
                    Ok((*variable, direction.unwrap_or(Direction::Input)))
                }
                _ => Err(Reported),
            }
        };
        own.ports.iter().map(find).collect()
    }

    /// Writes the code of a routine that is called somewhere.
    pub(super) fn routine_code(&mut self, scope: usize) -> Outcome {
        let node = self.scopes[scope].node;
        let function = self.scopes[scope].kind == ScopeKind::Function;
        let formal = self.formal(scope)?;
        if function {
            if let Some((variable, _)) =
                formal.iter().find(|(_, direction)| *direction != Direction::Input)
            {
                let message = format!(
                    "the function has the output `{}`, but only tasks have some",
                    self.variables[*variable].name
                );
                return Err(self.error(node.place(), "misplaced", message));
            }
            if formal.is_empty() {
                let message = "a function needs at least one input";
                return Err(self.error(node.place(), "wrong-arguments", message));
            }
        }
        self.origin(node.place());
        let entry = self.here();
        let before = std::mem::replace(&mut self.in_function, function);
        let procedure = self.in_procedure(true);
        let result = self.guarded(scope, |own| {
            let mut result = Ok(());
            for statement in node.nodes().filter(is_statement) {
                let written = own.statement(scope, statement);
                result = result.and(written);
            }
            result
        });
        self.in_procedure(procedure);
        self.in_function = before;
        self.op(Op::Return);
        result?;
        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        for (variable, direction) in formal {
            let place = self.place_of(variable, node.place())?;
            if direction != Direction::Output {
                inputs.push(place);
            }
            if direction != Direction::Input {
                outputs.push(place);
            }
        }
        if function
            && let Some((Symbol::Variable(result), _)) =
                self.scopes[scope].names.get(self.scopes[scope].name.as_str())
        {
            let result = *result;
            outputs.push(self.place_of(result, node.place())?);
        }
        let framed = self.scopes[scope].automatic || self.out.constant;
        let locals = if framed {
            let kind = |variable: &usize| {
                let own = &self.variables[*variable];
                storage(own.shape, &own.dimensions)
            };
            self.scopes[scope].locals.iter().map(kind).collect()
        } else {
            Vec::new()
        };
        let number = self.out.routines[&scope];
        let routine = &mut self.out.program.routines[number as usize];
        routine.entry = entry;
        routine.locals = locals;
        routine.inputs = inputs;
        routine.outputs = outputs;
        Ok(())
    }

    /// Calls a task of the program or of the system.
    pub(super) fn call_task(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        let name = if node.kind() == Kind::Name { Some(node) } else { node.child(Kind::Name) };
        let Some(name) = name else { return self.system_task(scope, node) };
        self.no_function(node, "a task")?;
        let routine = self.called(scope, name, ScopeKind::Task)?;
        let arguments = Self::arguments(node);
        let formal = self.formal(routine)?;
        self.check_count(node, arguments.len(), formal.len())?;
        let mut targets = Vec::new();
        for ((variable, direction), argument) in formal.into_iter().zip(arguments) {
            let kind = self.variables[variable].shape.kind();
            if argument.kind() == Kind::Empty {
                let message = "the argument is missing";
                return Err(self.error(node.place(), "wrong-arguments", message));
            }
            if direction != Direction::Input {
                targets.push((self.target(scope, argument, Use::Blocking)?, kind));
            }
            if direction != Direction::Output {
                self.assigned(scope, argument, kind)?;
            }
        }
        let number = self.routine_number(routine);
        self.op(Op::Call(number));
        // The last output is on top.
        for (target, kind) in targets.into_iter().rev() {
            self.adapt(kind, target.kind());
            self.store(scope, &target)?;
        }
        Ok(())
    }

    /// The variables of a routine without a place of their own.
    pub(super) fn has_signal(&self, variable: usize) -> bool {
        let own = &self.variables[variable];
        !(own.slot.is_some() && self.scopes[own.scope].automatic)
    }
}
