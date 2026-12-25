//! Checks the statements of analog blocks, functions and paramsets.

use std::rc::Rc;
use std::sync::Arc;

use super::call::arguments;
use super::expression::{
    Access, AnalogOperator, Argument, BinaryOperator, ExpressionId, ExpressionKind as K,
    Variability,
};
use super::module::{
    BranchKind, Direction, Function, FunctionArgument, FunctionId, ModuleNode, VariableId,
};
use super::name::{segments, simple_name};
use super::statement::{BlockId, Event, Statement, StatementKind as S};
use super::structure::{Item, arms, body, items};
use super::system::{SystemName, SystemParameter, SystemTask};
use super::unit::{Context, Region, SlotState, Symbol, Unit};
use super::value::{Type, Value};
use crate::report::{Outcome, Reported};
use crate::syntax::{Element, Kind, Leaf, Node, Place};

/// Functions that can call each other in a row.
const MAX_CALLS: usize = 200;

impl<'t> Unit<'_, 't> {
    /// Checks all functions and analog blocks.
    pub fn procedures(&mut self) {
        for index in 0..self.functions.len() {
            let _ = self.require_function(FunctionId::new(index), self.module.place);
        }
        for (scope, node) in std::mem::take(&mut self.analog) {
            let Some(statement) = body(node) else { continue };
            let region = if node.has("initial") { Region::Initial } else { Region::Analog };
            let context = Context {
                region,
                condition: Variability::Constant,
                looping: false,
                breakable: false,
            };
            let mut list = Vec::new();
            let _ = self.within(scope, |unit| {
                unit.with(context, |unit| unit.statement(statement, &mut list))
            });
            if region == Region::Initial {
                self.module.initial.append(&mut list);
            } else {
                self.module.body.statements.append(&mut list);
            }
        }
        self.seen_by_digital();
        for slot in &self.functions {
            if let SlotState::Done(function) = &slot.state {
                self.module.functions.push((**function).clone());
            }
        }
    }

    /// Checks a function before its first use.
    pub fn require_function(&mut self, id: FunctionId, place: Place) -> Outcome {
        match &self.functions[id.index()].state {
            SlotState::Done(_) => return Ok(()),
            SlotState::Failed => return Err(Reported),
            SlotState::Running => {
                self.functions[id.index()].state = SlotState::Failed;
                let message = "a function cannot call itself, not even through others";
                return Err(self.error(place, "recursive-function", message));
            }
            SlotState::Waiting => {}
        }
        if self.calling >= MAX_CALLS {
            return Err(self.too_many_calls(id, place));
        }
        self.functions[id.index()].state = SlotState::Running;
        self.calling += 1;
        let (node, outer) = (self.functions[id.index()].node, self.functions[id.index()].scope);
        let name = node.name().map_or("", Leaf::text);
        let scope = self.within(outer, |unit| unit.new_scope(Some(name)));
        self.scopes[scope].function = true;
        let own = std::mem::take(&mut self.module.body);
        let result = self.result.take();
        let context = Context {
            region: Region::Function,
            condition: Variability::Constant,
            looping: false,
            breakable: false,
        };
        let function =
            self.within(scope, |unit| unit.with(context, |unit| unit.function_body(node)));
        self.result = result;
        self.module.body = own;
        self.calling -= 1;
        let failed = matches!(self.functions[id.index()].state, SlotState::Failed);
        let Some(function) = function.ok().filter(|_| !failed) else {
            self.functions[id.index()].state = SlotState::Failed;
            return Err(Reported);
        };
        let (variability, depth) = self.function_facts(&function);
        if depth > MAX_CALLS {
            return Err(self.too_many_calls(id, function.place));
        }
        let slot = &mut self.functions[id.index()];
        (slot.variability, slot.depth) = (variability, depth);
        slot.state = SlotState::Done(Rc::new(function));
        Ok(())
    }

    fn too_many_calls(&mut self, id: FunctionId, place: Place) -> Reported {
        self.functions[id.index()].state = SlotState::Failed;
        let message = format!("more than {MAX_CALLS} functions call each other");
        self.error(place, "too-deep", message)
    }

    fn function_body(&mut self, node: Node<'t>) -> Outcome<Function> {
        let Some(name) = node.name() else { return Err(Reported) };
        if let Some(bits) = node.child(Kind::Dimension) {
            return Err(self
                .session
                .digital(bits.place(), "a function whose value is made of bits"));
        }
        let ty = node.leaves().find_map(|leaf| variable_type(leaf.raw())).unwrap_or(Type::Real);
        let result = self.new_variable(name, ty);
        self.declare(name.text(), Symbol::Variable(result), name.place())?;
        self.result = Some((result, ty));
        let head = node.child(Kind::Ports).into_iter().flat_map(items);
        let mut ports: Vec<Item<'t>> = head.collect();
        let mut statements = Vec::new();
        let mut complete = Ok(());
        for item in items(node) {
            match item.node.kind() {
                Kind::Ports | Kind::Dimension => {}
                Kind::PortDeclaration => ports.push(item),
                Kind::VariableDeclaration => self.variables(item.node, &item.attributes),
                Kind::Parameter => self.parameters(item.node, &item.attributes),
                _ => statements.push(item.node),
            }
        }
        let arguments = self.function_arguments(name, &ports)?;
        let mut list = Vec::new();
        for statement in statements {
            complete = complete.and(self.statement(statement, &mut list));
        }
        complete?;
        self.module.body.statements = list;
        Ok(Function {
            name: name.text().into(),
            ty,
            arguments,
            result,
            body: std::mem::take(&mut self.module.body),
            place: node.place(),
        })
    }

    fn new_variable(&mut self, name: Leaf<'t>, ty: Type) -> VariableId {
        self.module.body.variables.push(super::module::Variable {
            name: name.text().into(),
            ty,
            dimensions: Vec::new(),
            initial: vec![Value::zero(ty)],
            output: false,
            description: None,
            units: None,
            place: name.place(),
        });
        VariableId::new(self.module.body.variables.len() - 1)
    }

    /// The arguments in the order of their directions.
    fn function_arguments(
        &mut self,
        function: Leaf<'t>,
        ports: &[Item<'t>],
    ) -> Outcome<Vec<FunctionArgument>> {
        let mut arguments: Vec<FunctionArgument> = Vec::new();
        for Item { node, .. } in ports {
            let direction = match node.leaves().next().map(Leaf::raw) {
                Some("input") => Direction::Input,
                Some("output") => Direction::Output,
                Some("inout") => Direction::InOut,
                _ => {
                    let message = "an argument needs a direction such as `input`";
                    return Err(self.error(node.place(), "no-direction", message));
                }
            };
            if let Some(discipline) = node.child(Kind::TypeName) {
                let message = "an argument has a type, not a discipline";
                return Err(self.error(discipline.place(), "misplaced", message));
            }
            let inline = node.leaves().find_map(|leaf| variable_type(leaf.raw()));
            for declarator in node.all(Kind::Declarator) {
                let Some(name) = declarator.name() else { continue };
                if let Some(ty) = inline {
                    let id = self.new_variable(name, ty);
                    self.declare(name.text(), Symbol::Variable(id), name.place())?;
                }
                let symbol = self.scopes[self.scope].symbols.get(name.text()).cloned();
                let variable = match symbol {
                    Some((Symbol::Variable(id), _)) => id,
                    Some((Symbol::Failed, _)) => return Err(Reported),
                    _ => {
                        let text = name.text();
                        let message = format!("the argument `{text}` has no type");
                        let help = format!("add for example `real {text};`");
                        let place = name.place();
                        return Err(self.error_help(place, "type-mismatch", message, help));
                    }
                };
                if arguments.iter().any(|other| other.variable == variable) {
                    let message = format!("`{}` has two directions", name.text());
                    return Err(self.error(name.place(), "duplicate-name", message));
                }
                self.argument_range(*node, declarator, name, variable)?;
                arguments.push(FunctionArgument { direction, variable });
            }
        }
        if arguments.is_empty() {
            let message = format!("the function `{}` has no arguments", function.text());
            let help = "it needs at least one, such as `input x; real x;`";
            return Err(self.error_help(function.place(), "wrong-arguments", message, help));
        }
        Ok(arguments)
    }

    /// Compares the range after the direction with that after the type.
    fn argument_range(
        &mut self,
        node: Node<'t>,
        declarator: Node<'t>,
        name: Leaf<'t>,
        variable: VariableId,
    ) -> Outcome {
        let mut ranges = self.dimensions(declarator)?;
        if let Some(range) = node.child(Kind::Dimension) {
            ranges.push(self.dimension(range)?);
        }
        let own = &self.module.body.variables[variable.index()].dimensions;
        if !ranges.is_empty() && *own != ranges {
            let message =
                format!("the range of `{}` differs between its direction and type", name.text());
            return Err(self.error(name.place(), "invalid-range", message));
        }
        Ok(())
    }

    /// Checks a statement and adds what it does to a list.
    pub fn statement(&mut self, node: Node<'t>, list: &mut Vec<Statement>) -> Outcome {
        let place = node.place();
        let digital = match node.kind() {
            Kind::Empty | Kind::Attributes => return Ok(()),
            Kind::Block => return self.block_statement(node, list),
            Kind::Assignment => return self.assignment(node, list),
            Kind::Contribution => return self.contribution(node, list),
            Kind::Indirect => return self.indirect(node, list),
            Kind::If => return self.if_statement(node, list),
            Kind::Case => return self.case_statement(node, list),
            Kind::For => return self.for_statement(node, list),
            Kind::While | Kind::Repeat => return self.repeated(node, list),
            Kind::AtEvent => return self.event_statement(node, list),
            Kind::Trigger => {
                let id = self.event_name(node.expressions().next(), true)?;
                self.only_analog(place, "`->`")?;
                list.push(Statement { kind: S::Trigger(id), place });
                return Ok(());
            }
            Kind::Disable => return self.disable(node, list),
            Kind::Return => return self.return_statement(node, list),
            Kind::Break | Kind::Continue => {
                if !self.context.breakable {
                    let message = "this is only possible in a loop that runs during the simulation";
                    return Err(self.error(place, "misplaced", message));
                }
                let kind = if node.kind() == Kind::Break { S::Break } else { S::Continue };
                list.push(Statement { kind, place });
                return Ok(());
            }
            Kind::CallStatement => return self.task(node, list),
            Kind::Fork => "`fork`",
            Kind::Forever => "`forever`",
            Kind::Wait => "`wait`",
            Kind::AfterDelay => "a delay before a statement",
            Kind::Force => "`assign`, `deassign`, `force` or `release` in a procedure",
            // The parser has a message about it.
            Kind::Error => return Err(Reported),
            _ => {
                let message = "this can only be declared in the module";
                return Err(self.error(place, "misplaced", message));
            }
        };
        Err(self.session.digital(place, digital))
    }

    /// Checks a statement as a list of its own.
    fn list(&mut self, node: Option<Node<'t>>) -> Outcome<Vec<Statement>> {
        let mut list = Vec::new();
        node.map_or(Ok(()), |node| self.statement(node, &mut list))?;
        Ok(list)
    }

    fn block_statement(&mut self, node: Node<'t>, list: &mut Vec<Statement>) -> Outcome {
        let Some(name) = node.name() else {
            return self.block_items(node, false, list);
        };
        if matches!(self.context.region, Region::Function | Region::Paramset) {
            let message = "a function or paramset cannot have a named block";
            return Err(self.error(name.place(), "misplaced", message));
        }
        let id = BlockId(self.blocks);
        self.blocks += 1;
        let scope = self.new_scope(Some(name.text()));
        self.declare(name.text(), Symbol::Block(scope, Some(id)), name.place())?;
        let mut inner = Vec::new();
        self.within(scope, |unit| unit.block_items(node, true, &mut inner))?;
        list.push(Statement { kind: S::Block(id, inner), place: node.place() });
        Ok(())
    }

    fn block_items(&mut self, node: Node<'t>, named: bool, list: &mut Vec<Statement>) -> Outcome {
        let mut result = Ok(());
        for Item { node, attributes } in items(node) {
            let declaration = matches!(
                node.kind(),
                Kind::Parameter
                    | Kind::VariableDeclaration
                    | Kind::GenvarDeclaration
                    | Kind::EventDeclaration
            );
            if !declaration {
                result = result.and(self.statement(node, list));
                continue;
            }
            match node.kind() {
                _ if !named => {
                    let message = "only a block with a name can have declarations";
                    let help = "write `begin : name`";
                    result = Err(self.error_help(node.place(), "misplaced", message, help));
                }
                Kind::Parameter => self.parameters(node, &attributes),
                Kind::VariableDeclaration => self.variables(node, &attributes),
                _ => {
                    let message = "this can only be declared in the module";
                    result = Err(self.error(node.place(), "misplaced", message));
                }
            }
        }
        result
    }

    fn assignment(&mut self, node: Node<'t>, list: &mut Vec<Statement>) -> Outcome {
        let place = node.place();
        if node.has("<=") {
            return Err(self.session.digital(place, "an assignment with `<=`"));
        }
        if node.nodes().any(|n| matches!(n.kind(), Kind::Delay | Kind::AtEvent | Kind::Repeat)) {
            return Err(self.session.digital(place, "a delay within an assignment"));
        }
        let mut parts = node.expressions();
        let (Some(target), Some(value)) = (parts.next(), parts.next()) else {
            return Err(Reported);
        };
        if self.context.region == Region::Constant {
            return Err(Reported);
        }
        let target = self.target(target);
        let Ok((id, target)) = target else {
            // Mistakes in the value are independent.
            let _ = self.expression(value);
            return Err(Reported);
        };
        let ty = self.variable_type(id);
        let kind = if let Some(target) = target {
            S::Assign(target, self.converted(value, ty)?)
        } else {
            let sizes = super::declare::sizes(&self.module.body.variables[id.index()].dimensions);
            let values = self.array_values(value, &sizes, Some(ty))?;
            S::AssignArray(self.array_targets(id, place)?, values)
        };
        list.push(Statement { kind, place });
        Ok(())
    }

    /// Checks that the branch of a contribution can be driven here.
    fn source(&mut self, node: Node<'t>, indirect: bool) -> Outcome<Access> {
        let place = node.place();
        let wrong = match self.context.region {
            Region::Analog if self.context.looping => {
                "in a loop that runs during the simulation; loop over a `genvar` instead"
            }
            Region::Analog if indirect && self.context.condition >= Variability::Phase => {
                "under a condition that can change during the simulation"
            }
            Region::Analog => "",
            Region::Event => "in a statement after an event; assign to a variable there instead",
            Region::Initial => "in `analog initial`",
            Region::Function => "within a function",
            Region::Constant | Region::Paramset => "in a paramset",
        };
        if !wrong.is_empty() {
            let message = format!("a contribution is not possible {wrong}");
            return Err(self.error(place, "misplaced-contribution", message));
        }
        let access = self.access_expression(node)?;
        let branch = &self.module.branches[access.branch.index()];
        if branch.kind != BranchKind::Own {
            let what = match branch.kind {
                BranchKind::Port(_) => "the flow through a port can only be read",
                _ => "the branch of another instance can only be read",
            };
            return Err(self.error(place, "invalid-target", what));
        }
        let ground = |node: Option<super::module::NodeId>| {
            node.is_none_or(|node| match self.module.nodes[node.index()] {
                ModuleNode::Net(net, _) => self.module.nets[net.index()].ground,
                ModuleNode::Remote(..) => false,
            })
        };
        if ground(Some(branch.positive)) && ground(branch.negative) {
            let message = "both ends of the branch are the reference node";
            return Err(self.error(place, "invalid-target", message));
        }
        if let Some((other, first)) = self.driven.get(&access.branch)
            && *other != indirect
        {
            let message = "a branch cannot have a direct and an indirect contribution";
            let error = rustscape_ir::Diagnostic::error("conflicting-contributions", message);
            let error = self.session.at(error, place, "contributes again here");
            return Err(self.session.push(self.session.at(error, *first, "contributes here")));
        }
        self.driven.entry(access.branch).or_insert((indirect, place));
        Ok(access)
    }

    fn contribution(&mut self, node: Node<'t>, list: &mut Vec<Statement>) -> Outcome {
        let mut parts = node.expressions();
        let (Some(target), Some(value)) = (parts.next(), parts.next()) else {
            return Err(Reported);
        };
        let target = self.source(target, false);
        let value = self.converted(value, Type::Real)?;
        let target = target?;
        if target.flow && self.scaled(value) {
            let message = "the flow is multiplied by `$mfactor`, which happens by itself";
            let help = "remove `$mfactor` here, or the flow is scaled twice";
            self.session.warning(self.place(value), "double-scaling", message, help);
        }
        list.push(Statement { kind: S::Contribute(target, value), place: node.place() });
        Ok(())
    }

    /// Whether `$mfactor` is a factor of a whole value.
    fn scaled(&self, id: ExpressionId) -> bool {
        let mut waiting = vec![id];
        while let Some(id) = waiting.pop() {
            match &self.module.body[id].kind {
                K::SystemParameter(SystemParameter::Multiplicity) => return true,
                K::Binary(BinaryOperator::Multiply, a, b) => waiting.extend([*a, *b]),
                K::Binary(BinaryOperator::Divide, a, _) | K::Unary(_, a) | K::Convert(a) => {
                    waiting.push(*a);
                }
                _ => {}
            }
        }
        false
    }

    /// `V(out) : V(in) == 0;`
    fn indirect(&mut self, node: Node<'t>, list: &mut Vec<Statement>) -> Outcome {
        let parts: Vec<Node<'t>> = node.expressions().collect();
        let [target, left, right] = parts[..] else { return Err(Reported) };
        let target = self.source(target, true)?;
        let side = left.place();
        let left = self.expression(left)?;
        let probe = |id: ExpressionId| matches!(self.module.body[id].kind, K::Probe(_));
        let valid = match &self.module.body[left].kind {
            K::Probe(_) => true,
            K::Operator(
                AnalogOperator::Ddt | AnalogOperator::Idt | AnalogOperator::Idtmod,
                arguments,
            ) => matches!(arguments[0], Argument::Value(value) if probe(value)),
            _ => false,
        };
        if !valid {
            let message = "the left side must be a potential or flow, or its `ddt` or `idt`";
            return Err(self.error(side, "wrong-access", message));
        }
        let right = self.converted(right, Type::Real)?;
        list.push(Statement { kind: S::Indirect { target, left, right }, place: node.place() });
        Ok(())
    }

    /// The context below a condition.
    fn below(&self, condition: ExpressionId) -> Context {
        let variability = self.module.body[condition].variability;
        Context { condition: self.context.condition.max(variability), ..self.context }
    }

    fn if_statement(&mut self, node: Node<'t>, list: &mut Vec<Statement>) -> Outcome {
        let (arms, otherwise) = arms(node);
        let before = self.context;
        let mut result = Ok(());
        let mut checked = Vec::new();
        for (condition, statement) in arms {
            let condition = self.condition(condition);
            if let Ok(condition) = condition {
                self.context = self.below(condition);
            }
            // Mistakes below a wrong condition are independent of it.
            match (condition, self.list(Some(statement))) {
                (Ok(condition), Ok(statements)) => checked.push((condition, statements)),
                _ => result = Err(Reported),
            }
        }
        let otherwise = self.list(otherwise);
        self.context = before;
        result?;
        list.push(Statement { kind: S::If(checked, otherwise?), place: node.place() });
        Ok(())
    }

    fn case_statement(&mut self, node: Node<'t>, list: &mut Vec<Statement>) -> Outcome {
        if self.is_digital_case(node) {
            return self.digital_case(node, list);
        }
        if !node.has("case") {
            return Err(self.session.digital(node.place(), "`casex` or `casez`"));
        }
        let Some(value) = node.expressions().next() else { return Err(Reported) };
        let mut value = self.expression(value)?;
        let mut items = Vec::new();
        let mut default = None;
        let mut context = self.below(value);
        for item in node.all(Kind::CaseItem) {
            if item.has("default") && default.replace(item).is_some() {
                let message = "`case` can have one `default` only";
                return Err(self.error(item.place(), "duplicate-value", message));
            }
            let mut labels = Vec::new();
            for label in item.expressions() {
                let label = self.expression(label)?;
                let (_, label) = self.unify(value, label)?;
                context.condition = context.condition.max(self.module.body[label].variability);
                labels.push(label);
            }
            if !item.has("default") {
                items.push((labels, body(item)));
            }
        }
        let real =
            items.iter().flat_map(|(labels, _)| labels).any(|label| self.ty(*label) == Type::Real);
        if real {
            value = self.convert(value, Type::Real)?;
        }
        let mut result = Vec::new();
        for (labels, statement) in items {
            let ty = self.ty(value);
            let labels: Outcome<Vec<_>> =
                labels.into_iter().map(|label| self.convert(label, ty)).collect();
            let statements = self.with(context, |unit| unit.list(statement))?;
            result.push((labels?, statements));
        }
        let otherwise = self.with(context, |unit| unit.list(default.and_then(body)))?;
        list.push(Statement { kind: S::Case(value, result, otherwise), place: node.place() });
        Ok(())
    }

    /// The context within a loop that runs during the simulation.
    fn in_loop(&self) -> Context {
        Context { looping: true, breakable: true, ..self.context }
    }

    fn repeated(&mut self, node: Node<'t>, list: &mut Vec<Statement>) -> Outcome {
        let Some(condition) = node.expressions().next() else { return Err(Reported) };
        let statement = body(node);
        let context = self.in_loop();
        let kind = if node.kind() == Kind::Repeat {
            let count = self.converted(condition, Type::Integer)?;
            S::Repeat(count, self.with(context, |unit| unit.list(statement))?)
        } else {
            // The condition runs as often as the loop.
            let condition = self.with(context, |unit| unit.condition(condition))?;
            S::While(condition, self.with(context, |unit| unit.list(statement))?)
        };
        list.push(Statement { kind, place: node.place() });
        Ok(())
    }

    fn for_statement(&mut self, node: Node<'t>, list: &mut Vec<Statement>) -> Outcome {
        let mut assignments = node.all(Kind::Assignment);
        let (Some(first), Some(next)) = (assignments.next(), assignments.next()) else {
            return Err(Reported);
        };
        let statement = body(node).filter(|body| body.place() != next.place());
        let target = first.expressions().next().and_then(simple_name);
        let genvar = target
            .is_some_and(|name| matches!(self.lookup(name.text()), Some((Symbol::Genvar(_), _))));
        if genvar {
            let Some(statement) = statement else { return Ok(()) };
            let context = Context { breakable: false, ..self.context };
            return self.unroll(node, |unit, value, variable| {
                let scope = unit.new_scope(Some(&format!("{}[{value}]", variable.text())));
                unit.within(scope, |unit| {
                    let symbol = Symbol::Genvar(Some(value));
                    unit.declare(variable.text(), symbol, variable.place())?;
                    unit.with(context, |unit| unit.statement(statement, list))
                })
            });
        }
        let Some(condition) = node.expressions().next() else { return Err(Reported) };
        let mut start = Vec::new();
        self.assignment(first, &mut start)?;
        let context = self.in_loop();
        let condition = self.with(context, |unit| unit.condition(condition))?;
        let mut step = Vec::new();
        self.with(context, |unit| unit.assignment(next, &mut step))?;
        let statements = self.with(context, |unit| unit.list(statement))?;
        let (Some(start), Some(step)) = (start.pop(), step.pop()) else { return Err(Reported) };
        let kind = S::For(Box::new(start), condition, Box::new(step), statements);
        list.push(Statement { kind, place: node.place() });
        Ok(())
    }

    /// `@(...)` and its statement.
    fn event_statement(&mut self, node: Node<'t>, list: &mut Vec<Statement>) -> Outcome {
        let place = node.place();
        let wrong = match self.context.region {
            Region::Analog if self.context.looping => {
                "in a loop that runs during the simulation; loop over a `genvar` instead"
            }
            Region::Analog if self.context.condition >= Variability::Phase => {
                "under a condition that can change during the simulation"
            }
            Region::Analog => "",
            Region::Event => "in the statement of another event",
            Region::Initial => "in `analog initial`",
            Region::Function => "within a function",
            Region::Constant | Region::Paramset => "in a paramset",
        };
        if !wrong.is_empty() {
            let message = format!("waiting for an event is not possible {wrong}");
            return Err(self.error(place, "misplaced", message));
        }
        let Some(events) = node.child(Kind::Events) else { return Err(Reported) };
        if events.has("*") {
            return Err(self.session.digital(events.place(), "`@*`"));
        }
        let mut result = Ok(());
        let mut checked = Vec::new();
        for event in events.nodes().filter(|event| event.kind() != Kind::Attributes) {
            match self.event(event) {
                Ok(event) => checked.push(event),
                Err(Reported) => result = Err(Reported),
            }
        }
        let context = self.region(Region::Event);
        self.event_blocks = self.blocks;
        let statements = self.with(context, |unit| unit.list(body_after(node, events)))?;
        result?;
        list.push(Statement { kind: S::Event(checked, statements), place });
        Ok(())
    }

    pub fn event(&mut self, node: Node<'t>) -> Outcome<Event> {
        if let Some(event) = self.digital_event(node)? {
            return Ok(event);
        }
        match node.kind() {
            Kind::EdgeEvent => {
                Err(self.session.digital(node.place(), "waiting for the edge of a signal"))
            }
            Kind::StepEvent => {
                let mut names: Vec<Arc<str>> = Vec::new();
                for argument in arguments(node) {
                    if let Value::String(name) = self.constant_as(argument, Type::String)? {
                        names.push(name);
                    }
                }
                Ok(if node.has("initial_step") {
                    Event::InitialStep(names)
                } else {
                    Event::FinalStep(names)
                })
            }
            Kind::Name => Ok(Event::Named(self.event_name(Some(node), false)?)),
            _ => self.event_function(node),
        }
    }

    fn event_name(
        &mut self,
        node: Option<Node<'t>>,
        triggered: bool,
    ) -> Outcome<super::statement::EventId> {
        let Some(node) = node else { return Err(Reported) };
        let found = self.resolve(node)?;
        match found.symbol {
            Symbol::Event(id) if matches!(found.location, super::name::Location::Own) => Ok(id),
            Symbol::Event(_) => {
                let message = "the event of another module cannot be used";
                Err(self.error(node.place(), "misplaced", message))
            }
            Symbol::Failed => Err(Reported),
            _ if triggered => {
                let message = format!("`{}` is no event", node.text());
                Err(self.error(node.place(), "type-mismatch", message))
            }
            _ => {
                let what = format!("waiting for a change of `{}`", node.text());
                Err(self.session.digital(node.place(), &what))
            }
        }
    }

    fn disable(&mut self, node: Node<'t>, list: &mut Vec<Statement>) -> Outcome {
        let Some(name) = node.expressions().next() else { return Err(Reported) };
        let (_, parts) = segments(name);
        let found = parts.last().filter(|_| parts.len() == 1);
        let symbol = found.and_then(|part| self.lookup(part.name.text()));
        let mut around = Some(self.scope);
        if let Some((Symbol::Block(block, Some(id)), _)) = symbol {
            if self.context.region == Region::Event && id.0 < self.event_blocks {
                let message = format!("the event cannot leave the block `{}`", name.text());
                let help = "the statements after the event also run without it; let it assign \
                    a variable and use that in a condition";
                return Err(self.error_help(name.place(), "misplaced", message, help));
            }
            while let Some(scope) = around {
                if scope == block {
                    list.push(Statement { kind: S::Disable(id), place: node.place() });
                    return Ok(());
                }
                around = self.scopes[scope].parent;
            }
        }
        let message = format!("`{}` is no block around this statement", name.text());
        Err(self.error(name.place(), "misplaced", message))
    }

    fn return_statement(&mut self, node: Node<'t>, list: &mut Vec<Statement>) -> Outcome {
        let place = node.place();
        let Some((_, ty)) = self.result.filter(|_| self.context.region == Region::Function) else {
            let message = "`return` is only possible in a function";
            return Err(self.error(place, "misplaced", message));
        };
        let Some(value) = node.expressions().next() else {
            let message = "`return` needs the value of the function";
            return Err(self.error(place, "wrong-arguments", message));
        };
        let value = self.converted(value, ty)?;
        list.push(Statement { kind: S::Return(Some(value)), place });
        Ok(())
    }

    /// A task of the simulator.
    fn task(&mut self, node: Node<'t>, list: &mut Vec<Statement>) -> Outcome {
        let place = node.place();
        let call = node.child(Kind::Call);
        let name = call.and_then(|call| match call.children().next() {
            Some(Element::Leaf(leaf)) => Some(leaf),
            _ => None,
        });
        let system = name.filter(|name| name.raw().starts_with('$'));
        let (Some(call), Some(name)) = (call, system) else {
            let expression = node.expressions().next();
            let known = expression.is_some_and(|expression| {
                expression
                    .child(Kind::Name)
                    .and_then(simple_name)
                    .or(simple_name(expression))
                    .is_some_and(|name| self.lookup(name.text()).is_some())
            });
            if known || name.is_some() {
                let message = "this value is not used";
                let help = "assign it to a variable, or contribute it with `<+`";
                return Err(self.error_help(place, "misplaced", message, help));
            }
            if let Some(expression) = expression
                && expression.kind() == Kind::Call
            {
                // Perhaps a misspelt name of a function.
                self.expression(expression)?;
                let message = "this value is not used";
                return Err(self.error(place, "misplaced", message));
            }
            return Err(self.session.digital(place, "calling a task"));
        };
        let SystemName::Task(task, letters) = self.system_name(name)? else {
            // The arguments are checked as well.
            self.expression(call)?;
            let message = format!("the value of `{}` is not used", name.raw());
            let help = "assign it to a variable";
            return Err(self.error_help(place, "misplaced", message, help));
        };
        let region = self.context.region;
        let refused = match task {
            SystemTask::BoundStep | SystemTask::Discontinuity => {
                !matches!(region, Region::Analog | Region::Event)
            }
            SystemTask::Stop => region == Region::Initial,
            _ => false,
        };
        if refused {
            let message = format!("`{}` is not possible here", name.raw());
            return Err(self.error(place, "misplaced", message));
        }
        let values = self.task_arguments(letters, &arguments(call), name, place)?;
        list.push(Statement { kind: S::Task(task, values), place });
        Ok(())
    }

    /// Reads the statements of a paramset, which can only calculate.
    pub fn paramset_statements(&mut self, nodes: &[Node<'t>]) -> Outcome {
        self.running = true;
        let context = Context {
            region: Region::Paramset,
            condition: Variability::Constant,
            looping: false,
            breakable: false,
        };
        let mut list = Vec::new();
        let mut result = Ok(());
        for node in nodes {
            result = result.and(self.with(context, |unit| unit.statement(*node, &mut list)));
        }
        self.running = false;
        self.module.body.statements = list;
        result
    }

    /// Adds a statement of a paramset that gives a variable of the module a
    /// new value.
    pub fn paramset_output(
        &mut self,
        id: VariableId,
        ty: Type,
        value: Node<'t>,
    ) -> Outcome<(VariableId, ExpressionId)> {
        self.running = true;
        let context = self.region(Region::Paramset);
        let value = self.with(context, |unit| unit.converted(value, ty));
        self.running = false;
        Ok((id, value?))
    }
}

/// The statement after the events.
fn body_after<'t>(node: Node<'t>, events: Node<'t>) -> Option<Node<'t>> {
    body(node).filter(|body| body.place() != events.place())
}

fn variable_type(word: &str) -> Option<Type> {
    Some(match word {
        "integer" => Type::Integer,
        "real" => Type::Real,
        "string" => Type::String,
        _ => return None,
    })
}
