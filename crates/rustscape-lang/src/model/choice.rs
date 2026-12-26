//! Faults that the user chooses for a run, as text such as
//! `lamp.drift(factor = 3, from = 2 ms)`, `open(coil.p)` or
//! `touch(a.p, b.n, until = 5 ms)`.

use std::collections::HashMap;

use rustscape_ir::{
    BinaryOp, Diagnostic, Expr, ExprKind, FaultEnd, FaultStart, Gap, GapKind, Model, NodeNames,
    Origin, UnaryOp,
};
use rustscape_units::Temperature;

use super::index::Index;
use super::inside::{array_of, split};
use super::report::{Outcome, Reported};
use super::session::Session;
use super::term::Run;
use crate::spelling::closest;
use crate::syntax::ast::{self, BinaryOperator, Definition, ExprKind as Kind, Section};
use crate::value::{Evaluator, Value};

/// Arguments that every fault has. No parameter of a fault can have such a name.
pub(super) const RESERVED: [&str; 4] = ["from", "until", "growth", "call"];

/// The words for faults of connections.
const WIRES: [&str; 2] = ["open", "touch"];

/// The most text that names a fault, so that no message or model grows with it.
const LONGEST: usize = 10_000;

/// A chosen fault as others see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChosenFault {
    /// Its name, such as `lamp.open` or `touch(a.p,b.n)`. The model has a mode
    /// chart with this name.
    pub name: String,
    /// The text that chose it.
    pub text: String,
    /// The input that starts and ends it, if it waits for a call.
    pub call: Option<String>,
}

/// A chosen fault of a part.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Choice {
    /// The whole name, such as `cell(2).short`.
    pub name: String,
    /// What is left of it, from a member of this component on.
    pub path: Vec<String>,
    pub timing: (FaultStart, FaultEnd),
    /// How long it takes to reach its full size, in seconds.
    pub growth: Option<f64>,
    /// Values of its parameters as the user wrote them.
    pub parameters: Vec<(String, String)>,
}

impl Choice {
    pub fn origin(&self) -> Origin {
        origin(&self.name)
    }
}

/// A chosen fault of a connection.
#[derive(Debug, Clone)]
struct Wire {
    name: String,
    kind: GapKind,
    timing: (FaultStart, FaultEnd),
    parameters: Vec<(String, String)>,
}

/// A condition under which a fault begins or ends.
#[derive(Debug, Clone)]
struct Condition {
    /// The hidden parameter that stands for it.
    place: String,
    /// The name of the fault with that of the argument.
    of: String,
    text: String,
}

/// All that the user chose.
#[derive(Debug, Clone, Default)]
pub(super) struct Choices {
    pub parts: Vec<Choice>,
    wires: Vec<Wire>,
    conditions: Vec<Condition>,
    pub all: Vec<ChosenFault>,
}

pub(super) fn origin(name: &str) -> Origin {
    Origin::Source { file: format!("fault `{name}`").into(), line: 1, column: 1 }
}

/// The places of a text that are in no bracket or string.
fn outside_brackets(text: &str) -> impl Iterator<Item = (usize, char)> + '_ {
    let (mut depth, mut quote) = (0_usize, None);
    text.char_indices().filter(move |(_, c)| {
        match (quote, c) {
            (Some(open), c) => {
                if open == *c {
                    quote = None;
                }
                return false;
            }
            (None, '\'' | '"') => quote = Some(*c),
            (None, '(' | '[' | '{') => {
                depth += 1;
                return depth == 1;
            }
            (None, ')' | ']' | '}') => {
                depth = depth.saturating_sub(1);
                return depth == 0;
            }
            _ => {}
        }
        depth == 0 && quote.is_none()
    })
}

/// Splits faults that act together, as in `lamp.open + coil.short`.
fn together(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (at, _) in outside_brackets(text).filter(|(_, c)| *c == '+') {
        parts.push(&text[start..at]);
        start = at + 1;
    }
    parts.push(&text[start..]);
    parts
}

/// Splits at commas that are in no bracket.
fn arguments(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (at, _) in outside_brackets(text).filter(|(_, c)| *c == ',') {
        parts.push(text[start..at].trim());
        start = at + 1;
    }
    if !(parts.is_empty() && text[start..].trim().is_empty()) {
        parts.push(text[start..].trim());
    }
    parts
}

/// Splits `name = value`, but not `a == b`.
fn named(argument: &str) -> Option<(&str, &str)> {
    let (name, value) = argument.split_once('=')?;
    let name = name.trim();
    let is_name = name.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    (is_name && !value.starts_with('=')).then(|| (name, value.trim()))
}

/// Splits a text into the name and the arguments at its end. An index such as
/// that of `cell(2)` has no name for its values and no letters.
fn name_and_arguments(text: &str) -> Option<(&str, &str)> {
    let text = text.trim();
    let Some(inner) = text.strip_suffix(')') else { return Some((text, "")) };
    let open = outside_brackets(text).filter(|(_, c)| *c == '(').last()?.0;
    let inside = inner.get(open + 1..)?;
    let index = inside.chars().all(|c| c.is_ascii_digit() || c == ',' || c.is_whitespace());
    let empty = inside.trim().is_empty();
    Some(if index && !empty { (text, "") } else { (text[..open].trim_end(), inside) })
}

/// Whether a text is a condition and not a time.
fn is_condition(text: &str) -> bool {
    text.contains(['<', '>', '~', '&', '|']) || text.contains("==")
}

/// What the arguments of a fault say.
struct Said {
    timing: (FaultStart, FaultEnd),
    growth: Option<f64>,
    parameters: Vec<(String, String)>,
}

impl Session<'_> {
    fn wrong(&mut self, text: &str, message: impl Into<String>, label: &str) -> Reported {
        let shown: String = text.chars().take(200).collect();
        let error = Diagnostic::error("invalid-fault", message).at(&origin(&shown), label);
        self.report(error.with_excerpt(shown).help(
            "write `part.fault`, `open(part.node)` or `touch(part.node, part.node)`, with \
             arguments such as `from = 2 ms` in the brackets",
        ))
    }

    /// Reads the faults that a user chooses.
    pub fn choices(&mut self, file: usize, texts: &[&str]) -> Outcome<Choices> {
        let mut found = Choices::default();
        let mut failed = false;
        for text in texts {
            for part in together(text) {
                failed |= self.choose(file, part.trim(), &mut found).is_err();
            }
        }
        let mut seen: Vec<&str> = Vec::new();
        for own in &found.all {
            if seen.contains(&own.name.as_str()) {
                let message = format!("the fault `{}` is chosen twice", own.name);
                let error = Diagnostic::error("duplicate-name", message);
                self.report(error.at(&origin(&own.name), "chosen again here"));
                failed = true;
            }
            seen.push(&own.name);
        }
        if failed { Err(Reported) } else { Ok(found) }
    }

    fn choose(&mut self, file: usize, text: &str, found: &mut Choices) -> Outcome {
        if text.len() > LONGEST {
            return Err(self.wrong(text, "the text that chooses a fault is too long", "here"));
        }
        let Some((head, inside)) = name_and_arguments(text).filter(|(head, _)| !head.is_empty())
        else {
            return Err(self.wrong(text, format!("`{text}` names no fault"), "is something else"));
        };
        let given = arguments(inside);
        let word = WIRES.contains(&head);
        if word && given.first().is_some_and(|first| named(first).is_none()) {
            return self.choose_wire(file, text, (head, &given), found);
        }
        let path = split(head);
        if path.iter().any(|part| part.is_empty() || array_of(part).is_empty()) {
            return Err(self.wrong(text, format!("`{head}` is no name"), "is something else"));
        }
        let name = path.join(".");
        let said = self.said(file, text, &name, &given, &mut found.conditions)?;
        let call = (said.timing.0 == FaultStart::Call).then(|| format!("{name}.call"));
        found.all.push(ChosenFault { name: name.clone(), text: text.to_owned(), call });
        let Said { timing, growth, parameters } = said;
        found.parts.push(Choice { name, path, timing, growth, parameters });
        Ok(())
    }

    fn choose_wire(
        &mut self,
        file: usize,
        text: &str,
        (word, given): (&str, &[&str]),
        found: &mut Choices,
    ) -> Outcome {
        let count = given.iter().take_while(|argument| named(argument).is_none()).count();
        let nodes: Vec<String> = given[..count].iter().map(|node| split(node).join(".")).collect();
        let needed = if word == "open" { 1 } else { 2 };
        if count != needed || nodes.iter().any(String::is_empty) {
            let message = match needed {
                1 => "`open` needs the node whose wire opens",
                _ => "`touch` needs the two nodes that touch",
            };
            return Err(self.wrong(text, message, &format!("has {count} nodes")));
        }
        let name = format!("{word}({})", nodes.join(","));
        let said = self.said(file, text, &name, &given[count..], &mut found.conditions)?;
        if said.growth.is_some() {
            let message = "a fault of a connection cannot grow slowly";
            return Err(self.wrong(text, message, "has `growth`"));
        }
        let mut nodes = nodes.into_iter();
        let kind = match (nodes.next(), nodes.next()) {
            (Some(a), Some(b)) => GapKind::Touch(a, b),
            (Some(node), None) => GapKind::Open(node),
            _ => return Err(Reported),
        };
        let call = (said.timing.0 == FaultStart::Call).then(|| format!("{name}.call"));
        found.all.push(ChosenFault { name: name.clone(), text: text.to_owned(), call });
        let (timing, parameters) = (said.timing, said.parameters);
        found.wires.push(Wire { name, kind, timing, parameters });
        Ok(())
    }

    /// Reads arguments such as `from = 2 ms` and `factor = 3`.
    fn said(
        &mut self,
        file: usize,
        text: &str,
        name: &str,
        given: &[&str],
        conditions: &mut Vec<Condition>,
    ) -> Outcome<Said> {
        let mut said = Said {
            timing: (FaultStart::Run, FaultEnd::Never),
            growth: None,
            parameters: Vec::new(),
        };
        let mut seen: Vec<&str> = Vec::new();
        for argument in given {
            let Some((key, value)) = named(argument).filter(|(_, value)| !value.is_empty()) else {
                let message = format!("`{argument}` is no argument of a fault");
                return Err(self.wrong(text, message, "is not of the form `name = value`"));
            };
            if seen.contains(&key) {
                return Err(self.wrong(text, format!("`{key}` is given twice"), "given twice"));
            }
            seen.push(key);
            let of = format!("{name}.{key}");
            let place = format!("{of}#");
            match key {
                "call" => {
                    let message = "write `from = call` for a fault that waits for a call";
                    return Err(self.wrong(text, message, "has an argument `call`"));
                }
                "from" if value == "call" => said.timing.0 = FaultStart::Call,
                "until" if value == "call" => {
                    let message = "the call that ends a fault is the one that began it";
                    return Err(self.wrong(text, message, "write `from = call` alone"));
                }
                "from" | "until" if is_condition(value) => {
                    conditions.push(Condition { place, of, text: value.to_owned() });
                    if key == "from" {
                        said.timing.0 = FaultStart::Condition;
                    } else {
                        said.timing.1 = FaultEnd::Condition;
                    }
                }
                "from" => said.timing.0 = FaultStart::Time(self.seconds(file, &of, value)?),
                "until" => said.timing.1 = FaultEnd::Time(self.seconds(file, &of, value)?),
                "growth" => {
                    let time = self.seconds(file, &of, value)?;
                    if time <= 0.0 {
                        let message = "the growth of a fault takes more than no time";
                        return Err(self.wrong(text, message, "is not positive"));
                    }
                    said.growth = Some(time);
                }
                _ => said.parameters.push((key.to_owned(), value.to_owned())),
            }
        }
        if let (FaultStart::Time(from), FaultEnd::Time(until)) = said.timing
            && until <= from
        {
            let message = "a fault must end after it began";
            return Err(self.wrong(text, message, "ends too early"));
        }
        Ok(said)
    }

    /// A time in seconds.
    fn seconds(&mut self, file: usize, name: &str, text: &str) -> Outcome<f64> {
        let (value, at) = self.constant(file, name, text)?;
        let second = super::units().parse("s").map_err(|_| Reported)?;
        let found = value.as_quantity().filter(|q| q.measure.unit().is_commensurate(&second));
        let single = found.map(|q| q.to_si().into_items());
        match single.as_deref() {
            Some([time]) if time.is_finite() => Ok(*time),
            _ => {
                let message = format!("`{name}` must be a time");
                let error = Diagnostic::error("type-mismatch", message)
                    .at(&at, format!("is {}", value.describe()))
                    .with_excerpt(text)
                    .help("write a time such as `2 ms`, a condition such as `i > {5, 'A'}`");
                Err(self.report(error))
            }
        }
    }
}

impl Session<'_> {
    /// Joins the parts of a model with the connections that are at fault.
    pub fn flat_with(
        &mut self,
        file: usize,
        component: rustscape_ir::ComponentId,
        choices: &Choices,
    ) -> Outcome<Model> {
        if choices.wires.is_empty() && choices.conditions.is_empty() {
            return super::project::flat(self, component);
        }
        super::project::check_size(self, component)?;
        // Without a gap there are no names of nodes, and conditions need them.
        let plain = self.library.flatten_with(component, &[]);
        let (_, names) = plain.map_err(|errors| self.report_all(errors))?;
        let mut gaps = Vec::with_capacity(choices.wires.len());
        let mut failed = false;
        for wire in &choices.wires {
            match self.gap(component, file, wire, &names) {
                Ok(gap) => gaps.push(gap),
                Err(Reported) => failed = true,
            }
        }
        if failed {
            return Err(Reported);
        }
        let made = self.library.flatten_with(component, &gaps);
        let (mut model, names) = made.map_err(|errors| self.report_all(errors))?;
        let mut conditions = Vec::with_capacity(choices.conditions.len());
        for condition in &choices.conditions {
            conditions
                .push((condition.place.clone(), self.model_condition(&model, &names, condition)?));
        }
        model.replace_conditions(&self.library, &conditions).map_err(|error| self.report(error))?;
        Ok(model)
    }

    /// Compiles a component once with each of its faults, to find mistakes in
    /// them.
    pub fn check_faults(&mut self, file: usize, compiled: &super::scope::Compiled) {
        let stated = std::sync::Arc::clone(&self.library.component(compiled.id).faults);
        for fault in stated.iter() {
            let choice = Choice {
                name: fault.name.clone(),
                path: vec![fault.name.clone()],
                timing: (FaultStart::Run, FaultEnd::Never),
                growth: fault.grows.then_some(1.0),
                parameters: Vec::new(),
            };
            let given = super::session::Given { faults: vec![choice], ..Default::default() };
            let _ = self.component(file, &given);
        }
    }

    fn report_all(&mut self, errors: Vec<Diagnostic>) -> Reported {
        for error in errors {
            self.report(error);
        }
        Reported
    }

    /// The component that takes the place of a connection.
    fn gap(
        &mut self,
        component: rustscape_ir::ComponentId,
        file: usize,
        wire: &Wire,
        names: &NodeNames,
    ) -> Outcome<Gap> {
        let at = origin(&wire.name);
        let nodes: Vec<&String> = match &wire.kind {
            GapKind::Open(node) => vec![node],
            GapKind::Touch(a, b) => vec![a, b],
        };
        let mut domains = Vec::new();
        for node in &nodes {
            let Some(domain) = self.library.domain_of_node(component, node) else {
                let mut known: Vec<&str> = names.keys().map(String::as_str).collect();
                known.sort_unstable();
                let error = Diagnostic::error("fault-place", format!("there is no node `{node}`"));
                let error = error.at(&at, "names a node that the model does not have");
                return Err(self.report(match closest(node, known.iter().copied()) {
                    Some(near) => error.help(format!("did you mean `{near}`?")),
                    None => error.help(some_of(&known)),
                }));
            };
            domains.push(domain);
        }
        if let [first, second] = domains.as_slice() {
            let (a, b) = (self.library.domain(*first), self.library.domain(*second));
            if first != second {
                let message = "only nodes of one domain can touch";
                let label = format!("`{}` is {}, `{}` is {}", nodes[0], a.name, nodes[1], b.name);
                return Err(self.report(Diagnostic::error("fault-place", message).at(&at, label)));
            }
            if names.get(nodes[0]).is_some_and(|point| Some(point) == names.get(nodes[1])) {
                let message = format!("`{}` and `{}` are connected already", nodes[0], nodes[1]);
                let error = Diagnostic::error("fault-place", message);
                return Err(self.report(error.at(&at, "has no effect")));
            }
        }
        let open = matches!(wire.kind, GapKind::Open(_));
        let made = self.library.gap(domains[0], open, wire.timing, &at);
        let mut made = made.map_err(|error| self.report(error))?;
        for (name, text) in &wire.parameters {
            let of = format!("{}.{name}", wire.name);
            let (value, place) = self.constant(file, &of, text)?;
            let own = made.parameters.iter_mut().find(|own| own.name == *name);
            let Some(own) = own.filter(|_| !RESERVED.contains(&name.as_str())) else {
                let known: Vec<&str> =
                    made.parameters.iter().map(|own| own.name.as_str()).collect();
                let known: Vec<&str> =
                    known.into_iter().filter(|name| !name.contains('#')).collect();
                let message = format!("`{}` has no parameter `{name}`", wire.name);
                let error = Diagnostic::error("unknown-name", message).at(&place, "is not known");
                return Err(self.report(error.help(some_of(&known))));
            };
            let found = value.as_quantity();
            let fits = found.is_some_and(|q| q.measure.unit().is_commensurate(&own.unit));
            let single = found.map(|q| q.to_si().into_items());
            let (Some([number]), true) = (single.as_deref(), fits) else {
                let message = format!("`{of}` must be a value in `{}`", own.unit);
                let error = Diagnostic::error("unit-mismatch", message);
                return Err(self.report(error.at(&place, format!("is {}", value.describe()))));
            };
            own.value = Some(made.graph.constant(*number));
        }
        let component = self.library.add(made);
        Ok(Gap { name: wire.name.clone(), kind: wire.kind.clone(), component })
    }

    /// The condition of a fault in terms of the whole model.
    fn model_condition(
        &mut self,
        model: &Model,
        nodes: &NodeNames,
        condition: &Condition,
    ) -> Outcome<Expr> {
        const BEFORE: &str = "component override; parameters; value = ";
        let text = &condition.text;
        let index = Index::single(&condition.of, &format!("{BEFORE}{text}; end; end"));
        let expr = match &index.files[0].ast.definition {
            Some(Definition::Component(component)) if index.files[0].parse.is_valid() => {
                match component.sections.as_slice() {
                    [Section::Members(section)] => match section.members.as_slice() {
                        [ast::Member { value: Some(value), .. }]
                            if value.span.end - value.span.start == text.len() =>
                        {
                            Some(value)
                        }
                        _ => None,
                    },
                    _ => None,
                }
            }
            _ => None,
        };
        let at = origin(&condition.of);
        let Some(expr) = expr else {
            let message = format!("`{}` is no condition", condition.of);
            let error = Diagnostic::error("invalid-fault", message).at(&at, "cannot be read");
            return Err(self.report(error.with_excerpt(text.as_str())));
        };
        let mut translator = Translator { model, nodes, at, ids: HashMap::new() };
        for (position, own) in model.variables.iter().enumerate() {
            let id = u32::try_from(position).map_err(|_| Reported)?;
            let kind = ExprKind::Variable(rustscape_ir::VariableId::from_index(id));
            translator.ids.insert(&own.name, kind);
        }
        for (position, own) in model.parameters.iter().enumerate() {
            let id = u32::try_from(position).map_err(|_| Reported)?;
            let kind = ExprKind::Parameter(rustscape_ir::ParameterId::from_index(id));
            translator.ids.insert(&own.name, kind);
        }
        let made = translator.expression(expr);
        made.map_err(|error| self.report(error.with_excerpt(text.as_str())))
    }
}

/// Up to ten names for a message.
pub(super) fn some_of(names: &[&str]) -> String {
    let mut shown: Vec<&str> = names.iter().copied().take(10).collect();
    if names.len() > shown.len() {
        shown.push("...");
    }
    if shown.is_empty() {
        "there is none".into()
    } else {
        format!("there are: {}", shown.join(", "))
    }
}

/// Turns the text of a condition into an expression over a whole model.
struct Translator<'m> {
    model: &'m Model,
    nodes: &'m NodeNames,
    at: Origin,
    ids: HashMap<&'m str, ExprKind>,
}

impl Translator<'_> {
    fn node(&self, kind: ExprKind) -> Expr {
        Expr::new(kind, self.at.clone())
    }

    fn error(&self, message: impl Into<String>, label: &str) -> Diagnostic {
        Diagnostic::error("invalid-fault", message).at(&self.at, label)
    }

    fn expression(&self, expr: &ast::Expr) -> Result<Expr, Diagnostic> {
        Ok(match &expr.kind {
            Kind::Number(number) => {
                self.node(ExprKind::Quantity(*number, rustscape_units::Unit::one()))
            }
            Kind::Quantity(value, unit) => self.quantity(value, unit)?,
            Kind::Paren(inner) => self.expression(inner)?,
            Kind::Unary(operator, inner) => {
                let inner = self.expression(inner)?;
                match operator {
                    ast::UnaryOperator::Plus => inner,
                    ast::UnaryOperator::Minus => self.node(ExprKind::Unary(UnaryOp::Negate, inner)),
                    ast::UnaryOperator::Not => self.node(ExprKind::Unary(UnaryOp::Not, inner)),
                }
            }
            Kind::Binary(operator, a, b) => {
                let (a, b) = (self.expression(a)?, self.expression(b)?);
                self.node(ExprKind::Binary(self.operation(*operator)?, a, b))
            }
            Kind::Call(callee, given) => {
                if let Some(function) = function(callee, given.len()) {
                    let mut operands = Vec::with_capacity(given.len());
                    for argument in given {
                        operands.push(self.expression(&argument.value)?);
                    }
                    let mut operands = operands.into_iter();
                    let kind = match (function, operands.next(), operands.next()) {
                        (Function::One(op), Some(a), None) => ExprKind::Unary(op, a),
                        (Function::Two(op), Some(a), Some(b)) => ExprKind::Binary(op, a, b),
                        _ => return Err(self.error("a function has the wrong arguments", "here")),
                    };
                    return Ok(self.node(kind));
                }
                self.named(expr)?
            }
            Kind::Name(_) | Kind::Field(..) => self.named(expr)?,
            _ => {
                let message = "a condition of a fault has values, names, operators and functions \
                               such as `abs`, and nothing else";
                return Err(self.error(message, "contains something else"));
            }
        })
    }

    fn quantity(&self, value: &ast::Expr, unit: &ast::Expr) -> Result<Expr, Diagnostic> {
        let (number, negative) = match &value.kind {
            Kind::Unary(ast::UnaryOperator::Minus, inner) => (&inner.kind, true),
            other => (other, false),
        };
        let (Kind::Number(number), Kind::Text(unit)) = (number, &unit.kind) else {
            let message = "a value with a unit is a number and a text, as in `{5, 'A'}`";
            return Err(self.error(message, "is something else"));
        };
        let number = if negative { -number } else { *number };
        let value = Evaluator::new(super::units())
            .with_unit(&Value::from(number), unit, Temperature::Absolute)
            .map_err(|problem| problem.locate(&self.at, &[]))?;
        let run = Run::constants(&value, &self.at);
        let item = run.and_then(|run| run.items.into_items().pop());
        item.ok_or_else(|| self.error("a number is needed", "is something else"))
    }

    fn operation(&self, operator: BinaryOperator) -> Result<BinaryOp, Diagnostic> {
        use BinaryOperator as From;
        Ok(match operator {
            From::Add => BinaryOp::Add,
            From::Subtract => BinaryOp::Subtract,
            From::Multiply | From::MultiplyElements => BinaryOp::Multiply,
            From::Divide | From::DivideElements => BinaryOp::Divide,
            From::Power | From::PowerElements => BinaryOp::Power,
            From::Equal => BinaryOp::Equal,
            From::NotEqual => BinaryOp::NotEqual,
            From::Less => BinaryOp::Less,
            From::LessEqual => BinaryOp::LessEqual,
            From::Greater => BinaryOp::Greater,
            From::GreaterEqual => BinaryOp::GreaterEqual,
            From::And | From::AndElements => BinaryOp::And,
            From::Or | From::OrElements => BinaryOp::Or,
            From::LeftDivide | From::LeftDivideElements => {
                return Err(self.error("a condition of a fault cannot divide to the left", "here"));
            }
        })
    }

    /// The variable or parameter that names, points and indices stand for.
    fn named(&self, expr: &ast::Expr) -> Result<Expr, Diagnostic> {
        let name = written(expr).ok_or_else(|| {
            self.error("an index in a condition of a fault is a number", "is something else")
        })?;
        if name == "time" {
            return Ok(self.node(ExprKind::Time));
        }
        if let Some(kind) = self.ids.get(name.as_str()) {
            return Ok(self.node(kind.clone()));
        }
        // Connected nodes share their variables, which have the name of one.
        if let Some((node, variable)) = name.rsplit_once('.')
            && let Some(point) = self.nodes.get(node)
            && let Some(kind) = self.ids.get(format!("{point}.{variable}").as_str())
        {
            return Ok(self.node(kind.clone()));
        }
        let message = format!("the model has no variable or parameter `{name}`");
        let error = Diagnostic::error("unknown-name", message).at(&self.at, "is not known");
        let names = self.model.variables.iter().map(|own| own.name.as_str());
        let near = closest(&name, names.filter(|name| !name.contains('#')));
        Err(match near {
            Some(near) => error.help(format!("did you mean `{near}`?")),
            None => error.help("use names as in the results, such as `lamp.i`"),
        })
    }
}

enum Function {
    One(UnaryOp),
    Two(BinaryOp),
}

fn function(callee: &ast::Expr, count: usize) -> Option<Function> {
    let Kind::Name(name) = &callee.kind else { return None };
    Some(match (name.as_str(), count) {
        ("abs", 1) => Function::One(UnaryOp::Abs),
        ("sign", 1) => Function::One(UnaryOp::Sign),
        ("sqrt", 1) => Function::One(UnaryOp::Sqrt),
        ("exp", 1) => Function::One(UnaryOp::Exp),
        ("log", 1) => Function::One(UnaryOp::Ln),
        ("sin", 1) => Function::One(UnaryOp::Sin),
        ("cos", 1) => Function::One(UnaryOp::Cos),
        ("tan", 1) => Function::One(UnaryOp::Tan),
        ("min", 2) => Function::Two(BinaryOp::Minimum),
        ("max", 2) => Function::Two(BinaryOp::Maximum),
        _ => return None,
    })
}

/// A name as results show it, such as `stage(1,2).x`.
fn written(expr: &ast::Expr) -> Option<String> {
    Some(match &expr.kind {
        Kind::Name(name) => name.clone(),
        Kind::Field(object, name) => format!("{}.{}", written(object)?, name.text),
        Kind::Call(callee, given) => {
            let index = given.iter().map(|argument| match argument.value.kind {
                Kind::Number(number) if number.fract() == 0.0 && number >= 0.0 => {
                    Some(number.to_string())
                }
                _ => None,
            });
            format!("{}({})", written(callee)?, index.collect::<Option<Vec<_>>>()?.join(","))
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_a_choice_into_its_parts() {
        let split = |text| name_and_arguments(text).unwrap();
        assert_eq!(split("cell(2).short"), ("cell(2).short", ""));
        assert_eq!(split("cell(2)"), ("cell(2)", ""));
        assert_eq!(split("cell(1, 2).a(k = {1, 'V'})"), ("cell(1, 2).a", "k = {1, 'V'}"));
        assert_eq!(split("open()"), ("open", ""));
        assert_eq!(split("open(cell(2).p)"), ("open", "cell(2).p"));
        assert_eq!(name_and_arguments("a)"), None);
        assert_eq!(arguments("a.p, b(1,2).n, k = {1, 'V'}"), ["a.p", "b(1,2).n", "k = {1, 'V'}"]);
        assert_eq!(arguments("  "), [""; 0]);
        assert_eq!(named("from = i == 3"), Some(("from", "i == 3")));
        assert_eq!(named("i == 3"), None);
        assert_eq!(named("a.b = 3"), None);
    }

    #[test]
    fn tells_conditions_from_times() {
        assert!(is_condition("i > {5, 'A'}"));
        assert!(is_condition("n == 3"));
        assert!(!is_condition("2 ms"));
    }
}
