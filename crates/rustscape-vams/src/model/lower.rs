//! Checks expressions and brings them into the form of [`Body`].
//!
//! [`Body`]: super::expression::Body

use super::declare::sizes;
use super::expression::{
    ArrayId, BinaryOperator as B, ExpressionId, ExpressionKind as K, Target, UnaryOperator,
};
use super::module::ParameterId;
use super::name::{Location, Segment, segments};
use super::session::MIXED_SIGNAL;
use super::unit::{Context, Region, Symbol, Unit};
use super::value::{Range, Type, Value};
use crate::literal;
use crate::report::{Outcome, Reported};
use crate::syntax::{Element, Kind, Leaf, Node, Place};
use crate::token::TokenKind;

/// The operator with two operands, or what makes it digital.
fn binary_operator(text: &str) -> Option<B> {
    Some(match text {
        "+" => B::Add,
        "-" => B::Subtract,
        "*" => B::Multiply,
        "/" => B::Divide,
        "%" => B::Remainder,
        "**" => B::Power,
        "==" => B::Equal,
        "!=" => B::NotEqual,
        "<" => B::Less,
        "<=" => B::LessEqual,
        ">" => B::Greater,
        ">=" => B::GreaterEqual,
        "&&" => B::And,
        "||" => B::Or,
        "&" => B::BitAnd,
        "|" => B::BitOr,
        "^" => B::BitXor,
        "^~" | "~^" => B::BitXnor,
        "<<" => B::ShiftLeft,
        ">>" => B::ShiftRight,
        _ => return None,
    })
}

fn is_identity(sign: Leaf<'_>) -> bool {
    sign.is("===") || sign.is("!==")
}

impl<'t> Unit<'_, 't> {
    /// Checks an expression and adds it to the present body.
    pub fn expression(&mut self, node: Node<'t>) -> Outcome<ExpressionId> {
        let place = node.place();
        self.session.spend(5, place)?;
        match node.kind() {
            Kind::Number => {
                let value = self.number(node)?;
                Ok(self.literal(value, place))
            }
            Kind::Text => {
                let text = node.leaves().next().map_or("", |leaf| leaf.raw());
                Ok(self
                    .literal(Value::String(literal::string(text).replace('\0', "").into()), place))
            }
            Kind::Paren => match node.expressions().next() {
                Some(inner) => self.expression(inner),
                None => Err(Reported),
            },
            Kind::Unary => self.unary(node),
            Kind::Binary => self.binary(node),
            Kind::Conditional => self.conditional(node),
            Kind::Name => self.name(node),
            Kind::Call => self.call(node),
            Kind::Concat | Kind::Replicate => self.joined(node),
            Kind::Infinity => {
                let message = "`inf` can only be the limit of a range";
                Err(self.error(place, "misplaced", message))
            }
            Kind::MinTypMax => {
                let message = "a choice of least, typical and greatest value is not supported";
                let help = "write the one value that is meant";
                Err(self.error_help(place, "unsupported", message, help))
            }
            Kind::Pattern | Kind::PatternReplicate => {
                let message = "a list of values can only stand for an array";
                Err(self.error(place, "type-mismatch", message))
            }
            Kind::PortAccess => {
                let message =
                    "`<` and `>` around a port are only possible in `branch` and `I(<port>)`";
                Err(self.error(place, "misplaced", message))
            }
            // The parser reported what is wrong.
            _ => Err(Reported),
        }
    }

    fn number(&self, node: Node<'t>) -> Outcome<Value> {
        let leaves: Vec<Leaf<'t>> = node.leaves().collect();
        let fail = |message: &str| Err(self.error(node.place(), "invalid-value", message));
        let Some(base) = leaves.iter().position(|leaf| leaf.kind() == TokenKind::Base) else {
            let value = literal::number(leaves[0].raw()).unwrap_or(0.0);
            if leaves[0].kind() == TokenKind::Real {
                if !value.is_finite() {
                    return fail("the number is too large");
                }
                return Ok(Value::Real(value));
            }
            return match super::value::round(value) {
                Some(value) => Ok(Value::Integer(value)),
                None => fail("the whole number does not fit into 32 bits; write it with a point"),
            };
        };
        let size = leaves[..base].first().and_then(|size| literal::number(size.raw()));
        let Some(digits) = leaves.get(base + 1) else { return Err(Reported) };
        let number = match literal::based(leaves[base].raw(), digits.raw()) {
            Ok(number) => number,
            Err(message) if message.starts_with("x and z") && self.session.both.get() => {
                let help = "an analog block can only compare with x and z, by `===`, `!==` and \
                    `case`";
                return Err(self.error_help(node.place(), "type-mismatch", message, help));
            }
            Err(message) if message.starts_with("x and z") => {
                let message = format!("{message}, which need mixed-signal simulation");
                return Err(self.error_help(
                    node.place(),
                    "needs-mixed-signal",
                    message,
                    MIXED_SIGNAL,
                ));
            }
            Err(message) => return fail(message),
        };
        let size = super::value::round(size.unwrap_or(32.0)).unwrap_or(0).cast_unsigned();
        if size == 0 || size > 64 {
            return fail("a number must have between 1 and 64 bits");
        }
        let mask = u64::MAX >> (64 - size);
        let bits = number.bits & mask;
        let negative = number.signed && bits >> (size - 1) & 1 == 1;
        // The bits above the sign repeat it.
        let value = if negative { (bits | !mask).cast_signed() } else { bits.cast_signed() };
        match i32::try_from(value) {
            Ok(value) if value >= 0 || negative => Ok(Value::Integer(value)),
            _ => fail("the number does not fit into 32 bits with a sign"),
        }
    }

    /// An operand that must be a number.
    fn numeric(&mut self, node: Node<'t>) -> Outcome<ExpressionId> {
        let id = self.expression(node)?;
        self.require_number(id)
    }

    fn require_number(&self, id: ExpressionId) -> Outcome<ExpressionId> {
        if self.ty(id) == Type::String {
            let message = "a number is needed here, found a text";
            return Err(self.error(self.place(id), "type-mismatch", message));
        }
        Ok(id)
    }

    /// An operand that must be a whole number already.
    pub fn whole(&mut self, node: Node<'t>) -> Outcome<ExpressionId> {
        let id = self.expression(node)?;
        self.require_whole(id)
    }

    fn require_whole(&self, id: ExpressionId) -> Outcome<ExpressionId> {
        if self.ty(id) != Type::Integer {
            let message = format!("a whole number is needed here, found the type {}", self.ty(id));
            return Err(self.error(self.place(id), "type-mismatch", message));
        }
        Ok(id)
    }

    /// An expression converted to a type.
    pub fn converted(&mut self, node: Node<'t>, ty: Type) -> Outcome<ExpressionId> {
        let id = self.expression(node)?;
        self.convert(id, ty)
    }

    /// A condition: any number.
    pub fn condition(&mut self, node: Node<'t>) -> Outcome<ExpressionId> {
        if let Some(value) = self.digital_condition(node)? {
            return Ok(value);
        }
        self.numeric(node)
    }

    fn unary(&mut self, node: Node<'t>) -> Outcome<ExpressionId> {
        let place = node.place();
        let Some(operand) = node.expressions().next() else { return Err(Reported) };
        let signs: Vec<Leaf<'t>> = node.leaves().collect();
        // The least whole number has no positive counterpart.
        let least = operand.kind() == Kind::Number
            && operand.leaves().count() == 1
            && operand.leaves().all(|leaf| {
                leaf.kind() == TokenKind::Integer
                    && literal::number(leaf.raw()) == Some(2_147_483_648.0)
            });
        if least && signs.last().is_some_and(|sign| sign.is("-")) && signs.len() == 1 {
            return Ok(self.literal(Value::Integer(i32::MIN), place));
        }
        if let [sign] = signs[..]
            && let Some(value) = self.digital_reduction(sign.raw(), operand)?
        {
            return Ok(value);
        }
        let mut value = self.numeric(operand)?;
        for sign in signs.into_iter().rev() {
            let (operator, ty) = match sign.raw() {
                "+" => continue,
                "-" => (UnaryOperator::Negate, self.ty(value)),
                "!" => (UnaryOperator::Not, Type::Integer),
                "~" => {
                    self.require_whole(value)?;
                    (UnaryOperator::BitNot, Type::Integer)
                }
                other => {
                    let what = format!("`{other}` before a single operand");
                    return Err(self.session.digital(sign.place(), &what));
                }
            };
            value = self.push(K::Unary(operator, value), ty, place);
        }
        Ok(value)
    }

    fn binary(&mut self, node: Node<'t>) -> Outcome<ExpressionId> {
        let mut result = None;
        let mut operator: Option<Leaf<'t>> = None;
        let mixed = self.session.mixed.borrow().is_some();
        let mut before = None;
        for child in node.children() {
            match child {
                Element::Leaf(leaf) => operator = Some(leaf),
                Element::Node(next) if next.kind().is_expression() => {
                    let first = std::mem::replace(&mut before, None);
                    if result.is_none() {
                        before = Some(next);
                        if mixed && node.leaves().next().is_some_and(is_identity) {
                            // Its unknown bits count, too.
                            result = Some(self.literal(Value::Integer(0), next.place()));
                            continue;
                        }
                    }
                    if let (Some(first), Some(sign)) = (first, operator)
                        && mixed
                        && is_identity(sign)
                    {
                        let equal = sign.is("===");
                        result = Some(self.case_equality(first, next, equal)?);
                        continue;
                    }
                    let right = self.expression(next)?;
                    result = Some(match (result, operator) {
                        (Some(left), Some(operator)) => self.combine(operator, left, right)?,
                        _ => right,
                    });
                }
                Element::Node(_) => {}
            }
        }
        result.ok_or(Reported)
    }

    /// Gives both numbers the type `real` if one of them has it.
    pub fn unify(
        &mut self,
        a: ExpressionId,
        b: ExpressionId,
    ) -> Outcome<(ExpressionId, ExpressionId)> {
        let (left, right) = (self.ty(a), self.ty(b));
        if left == right {
            return Ok((a, b));
        }
        if left == Type::String || right == Type::String {
            let message = "a text and a number cannot be combined";
            return Err(self.error(self.place(b), "type-mismatch", message));
        }
        Ok((self.convert(a, Type::Real)?, self.convert(b, Type::Real)?))
    }

    fn combine(
        &mut self,
        sign: Leaf<'t>,
        left: ExpressionId,
        right: ExpressionId,
    ) -> Outcome<ExpressionId> {
        let Some(operator) = binary_operator(sign.raw()) else {
            return Err(self
                .session
                .digital(sign.place(), &format!("the operator `{}`", sign.raw())));
        };
        let (left, right) = self.unify(left, right)?;
        let place = Place { first: self.place(left).first, last: self.place(right).last };
        let compares = matches!(
            operator,
            B::Equal | B::NotEqual | B::Less | B::LessEqual | B::Greater | B::GreaterEqual
        );
        if !compares {
            self.require_number(left)?;
        }
        let bits = matches!(
            operator,
            B::BitAnd | B::BitOr | B::BitXor | B::BitXnor | B::ShiftLeft | B::ShiftRight
        );
        if bits {
            self.require_whole(left)?;
        }
        let logic = compares || matches!(operator, B::And | B::Or);
        let ty = if logic { Type::Integer } else { self.ty(left) };
        Ok(self.push(K::Binary(operator, left, right), ty, place))
    }

    fn conditional(&mut self, node: Node<'t>) -> Outcome<ExpressionId> {
        let parts: Vec<Node<'t>> = node.expressions().collect();
        let before = self.context;
        let mut arms = Vec::new();
        let (pairs, rest) = parts.as_chunks::<2>();
        let result: Outcome = pairs.iter().try_for_each(|[condition, value]| {
            let condition = self.condition(*condition)?;
            self.context.condition =
                self.context.condition.max(self.module.body[condition].variability);
            arms.push((condition, self.expression(*value)?));
            Ok(())
        });
        let last = match (result, rest) {
            (Ok(()), [last]) => self.expression(*last),
            _ => Err(Reported),
        };
        self.context = before;
        let mut result = last?;
        for (condition, value) in arms.into_iter().rev() {
            let (value, other) = self.unify(value, result)?;
            let ty = self.ty(value);
            result = self.push(K::Conditional(condition, value, other), ty, node.place());
        }
        Ok(result)
    }

    /// Texts in braces.
    fn joined(&mut self, node: Node<'t>) -> Outcome<ExpressionId> {
        let mut parts = node.expressions();
        let count = if node.kind() == Kind::Replicate {
            let Some(count) = parts.next() else { return Err(Reported) };
            Some(self.whole(count)?)
        } else {
            None
        };
        if count.is_none()
            && let Some(value) = self.digital_joined(node)?
        {
            return Ok(value);
        }
        let mut texts = Vec::new();
        for part in parts {
            let id = self.expression(part)?;
            if self.ty(id) != Type::String {
                let what = "joining the bits of numbers with braces";
                return Err(self.session.digital(part.place(), what));
            }
            texts.push(id);
        }
        let kind = match count {
            Some(count) => K::Replicate(count, texts),
            None => K::Concat(texts),
        };
        Ok(self.push(kind, Type::String, node.place()))
    }

    /// The scope of the function that is being checked.
    fn function_scope(&self) -> Option<usize> {
        let mut scope = Some(self.scope);
        while let Some(index) = scope {
            if self.scopes[index].function {
                return Some(index);
            }
            scope = self.scopes[index].parent;
        }
        None
    }

    fn name(&mut self, node: Node<'t>) -> Outcome<ExpressionId> {
        let place = node.place();
        if node.leaves().next().is_some_and(|leaf| leaf.is(".")) {
            return self.module_variable(node);
        }
        let (root, parts) = segments(node);
        if let [start @ .., bound, attribute] = parts.as_slice()
            && (bound.name.is("potential") || bound.name.is("flow"))
            && !start.is_empty()
        {
            let value = self.attribute(root, start, bound.name.is("flow"), attribute.name)?;
            return Ok(self.literal(value, place));
        }
        if let Some(value) = self.digital_expression(node)? {
            return Ok(value);
        }
        let found = self.resolve_segments(root, &parts, place)?;
        let text = found.last.name.text();
        let what = match found.symbol {
            Symbol::Parameter(id) => {
                return self.parameter_value(id, &found.location, &found.last, place);
            }
            Symbol::Variable(id) => {
                if !matches!(found.location, Location::Own) {
                    let message = format!("the variable `{text}` belongs to another module");
                    let help = "only potentials, flows and parameters of other modules can be read";
                    return Err(self.error_help(place, "misplaced", message, help));
                }
                let target = self.element(id, found.scope, &found.last)?;
                let Some(target) = target else {
                    let message = format!("the array `{text}` needs an index here");
                    return Err(self.error(place, "type-mismatch", message));
                };
                let ty = self.module.body.variables[id.index()].ty;
                let kind = if target.indices.is_empty() {
                    K::Variable(id)
                } else {
                    K::VariableElement(id, target.indices)
                };
                return Ok(self.push(kind, ty, place));
            }
            Symbol::Genvar(Some(value)) => {
                self.no_index(&found.last)?;
                return Ok(self.literal(Value::Integer(value), place));
            }
            Symbol::Genvar(None) => {
                let message = format!("the genvar `{text}` has a value only within its loop");
                return Err(self.error(place, "not-constant", message));
            }
            Symbol::Alias => {
                let message = format!("`{text}` is another name for instances only");
                let help = "use the name of the parameter itself";
                return Err(self.error_help(place, "misplaced", message, help));
            }
            Symbol::Net(_) => {
                let message = format!("the net `{text}` has no value of its own");
                let help = format!("read its potential, for example with `V({text})`");
                return Err(self.error_help(place, "type-mismatch", message, help));
            }
            Symbol::Failed => return Err(Reported),
            Symbol::Digital => "a digital name",
            Symbol::Branch(..) => "a branch, whose potential or flow can be read",
            Symbol::Function(_) => "a function, which needs arguments",
            Symbol::Event(_) => "an event",
            Symbol::Block(..) | Symbol::Loop(_) => "a block",
            Symbol::Instance(_) => "an instance",
        };
        Err(self.error(place, "type-mismatch", format!("`{text}` is {what}, not a value")))
    }

    fn no_index(&self, name: &Segment<'t>) -> Outcome {
        match name.indices.first() {
            Some(index) => {
                let message = format!("`{}` is no array and takes no index", name.name.text());
                Err(self.error(index.place(), "index-range", message))
            }
            None => Ok(()),
        }
    }

    /// `.gm` in a paramset.
    fn module_variable(&mut self, node: Node<'t>) -> Outcome<ExpressionId> {
        let place = node.place();
        let Some(name) = node.name() else { return Err(Reported) };
        if self.context.region != Region::Paramset {
            let message = "a name can begin with a point in a paramset only";
            return Err(self.error(place, "misplaced", message));
        }
        let Some((id, ty, scalar)) = self.foreign.get(name.text()).copied() else {
            let message = format!("the module has no output variable `{}`", name.text());
            return Err(self.error(place, "unknown-name", message));
        };
        if !scalar {
            let message = format!("`{}` is an array", name.text());
            return Err(self.error(place, "type-mismatch", message));
        }
        Ok(self.push(K::ModuleVariable(id), ty, place))
    }

    /// The value of a parameter of this or another module.
    fn parameter_value(
        &mut self,
        id: ParameterId,
        location: &Location<'t>,
        name: &Segment<'t>,
        place: Place,
    ) -> Outcome<ExpressionId> {
        let world = self.position.clone();
        let parameter = match (location, &world) {
            (Location::Static(module), _) => &module.parameters[id.index()],
            (Location::Instance(instance), Some(position)) => {
                &position.world.unit(*instance).module.parameters[id.index()]
            }
            _ => &self.module.parameters[id.index()].clone(),
        };
        let own = matches!(location, Location::Own);
        if self.context.region == Region::Paramset && !own && !parameter.local {
            let message = format!("the parameter `{}` belongs to another module", parameter.name);
            let help = "a paramset can only use the `localparam`s of other modules";
            return Err(self.error_help(place, "misplaced", message, help));
        }
        if parameter.dimensions.is_empty() {
            self.no_index(name)?;
            if own {
                return Ok(self.push(K::Parameter(id), parameter.ty, place));
            }
            return Ok(self.literal(parameter.values[0].clone(), place));
        }
        if name.indices.is_empty() {
            let message = format!("the array `{}` needs an index here", name.name.text());
            return Err(self.error(place, "type-mismatch", message));
        }
        if own {
            let indices = self.indices(name, &parameter.dimensions)?;
            return Ok(self.push(K::ParameterElement(id, indices), parameter.ty, place));
        }
        let mut numbers = Vec::new();
        for index in &name.indices {
            numbers.push(self.single_index(*index)?);
        }
        match super::evaluate::position(&parameter.dimensions, &numbers) {
            Some(position) => Ok(self.literal(parameter.values[position].clone(), place)),
            None => Err(self.error(place, "index-range", "the index is out of range")),
        }
    }

    /// One index for each dimension. Those that are known are checked.
    fn indices(&mut self, name: &Segment<'t>, dimensions: &[Range]) -> Outcome<Vec<ExpressionId>> {
        let text = name.name.text();
        if name.indices.len() != dimensions.len() {
            let message = format!(
                "`{text}` needs {} indices, but {} are given",
                dimensions.len(),
                name.indices.len()
            );
            return Err(self.error(name.name.place(), "index-range", message));
        }
        let mut result = Vec::new();
        for (node, range) in name.indices.iter().zip(dimensions) {
            let mut values = node.expressions();
            let (Some(value), None) = (values.next(), values.next()) else {
                let message = "one element is needed here, not a part of the array";
                return Err(self.error(node.place(), "index-range", message));
            };
            let id = self.whole(value)?;
            if let K::Literal(Value::Integer(index)) = self.module.body[id].kind
                && range.position(index).is_none()
            {
                let message = format!("the index {index} is not in the range {range} of `{text}`");
                return Err(self.error(node.place(), "index-range", message));
            }
            result.push(id);
        }
        Ok(result)
    }

    /// The variable or element of an array that a name stands for; nothing
    /// for a whole array.
    fn element(
        &mut self,
        id: super::module::VariableId,
        scope: usize,
        name: &Segment<'t>,
    ) -> Outcome<Option<Target>> {
        let place = name.name.place();
        let text = name.name.text();
        if self.function_scope().is_some_and(|function| scope < function) {
            let message = format!("a function cannot use the variable `{text}` of the module");
            let help = "give it to the function as an argument";
            return Err(self.error_help(place, "misplaced", message, help));
        }
        if self.context.region == Region::Constant
            || self.context.region == Region::Paramset && !self.running
        {
            let message = format!("the variable `{text}` is not constant");
            return Err(self.error(place, "not-constant", message));
        }
        let dimensions = self.module.body.variables[id.index()].dimensions.clone();
        if dimensions.is_empty() {
            self.no_index(name)?;
            return Ok(Some(Target { variable: id, indices: Vec::new() }));
        }
        if name.indices.is_empty() {
            return Ok(None);
        }
        let indices = self.indices(name, &dimensions)?;
        Ok(Some(Target { variable: id, indices }))
    }

    /// What an assignment changes: one variable, or the whole array.
    pub fn target(
        &mut self,
        node: Node<'t>,
    ) -> Outcome<(super::module::VariableId, Option<Target>)> {
        let place = node.place();
        if node.kind() == Kind::Concat {
            return Err(self.session.digital(place, "assigning to several names in braces"));
        }
        let (root, parts) = segments(node);
        if node.kind() != Kind::Name || root {
            let message = "a value can only be given to a variable";
            return Err(self.error(place, "invalid-target", message));
        }
        if parts.len() > 1 {
            let message = "a variable can only be changed within its own block";
            return Err(self.error(place, "invalid-target", message));
        }
        let text = parts[0].name.text();
        let what = match self.lookup(text) {
            Some((Symbol::Variable(id), scope)) => {
                let target = self.element(id, scope, &parts[0])?;
                return Ok((id, target));
            }
            Some((Symbol::Failed, _)) => return Err(Reported),
            None => return Err(self.unknown(parts[0].name)),
            Some((Symbol::Parameter(_) | Symbol::Alias, _)) => "a parameter",
            Some((Symbol::Net(_) | Symbol::Branch(..), _)) => {
                let message = format!("`{text}` is a net or branch, not a variable");
                let help = format!("contribute to it, for example with `V({text}) <+ ...`");
                return Err(self.error_help(place, "invalid-target", message, help));
            }
            Some((Symbol::Genvar(_), _)) => "a genvar, which only its loop changes",
            Some((Symbol::Function(_), _)) => "a function",
            Some(_) => "no variable",
        };
        Err(self.error(place, "invalid-target", format!("`{text}` is {what}")))
    }

    /// The value of `net.potential.abstol`.
    fn attribute(
        &mut self,
        root: bool,
        start: &[Segment<'t>],
        flow: bool,
        name: Leaf<'t>,
    ) -> Outcome<Value> {
        let place = Place { first: start[0].name.place().first, last: name.place().last };
        let found = self.resolve_segments(root, start, place)?;
        let world = self.position.clone();
        let module = match (&found.location, &world) {
            (Location::Instance(instance), Some(position)) => {
                &position.world.unit(*instance).module
            }
            _ => &self.module,
        };
        let discipline = match &found.symbol {
            Symbol::Net(id) => module.nets[id.index()].discipline,
            Symbol::Branch(ids, _) => Some(module.branches[ids[0].index()].discipline),
            Symbol::Failed => return Err(Reported),
            _ => None,
        };
        let natures = self.session.natures();
        let nature = discipline.and_then(|discipline| natures.bound(discipline, flow));
        let Some(nature) = nature else {
            let message = "only a net or branch with such a nature has attributes";
            return Err(self.error(place, "unknown-attribute", message));
        };
        let nature = &natures[nature];
        let other = || nature.attributes.iter().find(|(other, _)| **other == *name.text());
        match name.raw() {
            "abstol" => Ok(Value::Real(nature.abstol)),
            "units" => Ok(Value::String(nature.units.clone())),
            "access" | "ddt_nature" | "idt_nature" => {
                let message = format!("`{}` is no value that can be read", name.raw());
                Err(self.error(place, "unknown-attribute", message))
            }
            _ => other().map(|(_, value)| value.clone()).ok_or_else(|| {
                let message = format!("the nature has no attribute `{}`", name.text());
                self.error(place, "unknown-attribute", message)
            }),
        }
    }

    /// The values in a list and how often they are repeated.
    pub fn pattern_parts(&mut self, node: Node<'t>) -> Outcome<(Vec<Node<'t>>, usize)> {
        if let Some(gap) = node.child(Kind::Empty) {
            let message = "only the initial potentials of a bus can be left out";
            return Err(self.error(gap.place(), "invalid-value", message));
        }
        let mut parts: Vec<Node<'t>> = node.expressions().collect();
        if parts.is_empty() {
            return Err(Reported);
        }
        let mut count = 1;
        if node.kind() == Kind::PatternReplicate {
            let first = parts.remove(0);
            count = self.count(first)?;
        }
        self.check_size(parts.len().saturating_mul(count), node.place())?;
        Ok((parts, count))
    }

    /// A parameter or variable that is an array, with its dimensions, if the
    /// node names a whole one.
    pub fn whole_array(&mut self, node: Node<'t>) -> Option<(ArrayId, Vec<Range>, Type)> {
        let name = super::name::simple_name(node)?;
        let (symbol, scope) = self.lookup(name.text())?;
        let hidden = self.function_scope().is_some_and(|function| scope < function);
        let (array, dimensions, ty) = match symbol {
            Symbol::Parameter(id) => {
                let parameter = &self.module.parameters[id.index()];
                (ArrayId::Parameter(id), &parameter.dimensions, parameter.ty)
            }
            Symbol::Variable(id) if !hidden => {
                let variable = &self.module.body.variables[id.index()];
                (ArrayId::Variable(id), &variable.dimensions, variable.ty)
            }
            _ => return None,
        };
        (!dimensions.is_empty()).then(|| (array, dimensions.clone(), ty))
    }

    /// The elements of a whole array as expressions.
    fn array_elements(
        &mut self,
        array: ArrayId,
        dimensions: &[Range],
        ty: Type,
        place: Place,
    ) -> Outcome<Vec<ExpressionId>> {
        self.reserve_elements(dimensions, place)?;
        let elements = all_indices(dimensions)
            .into_iter()
            .map(|indices| {
                let indices = indices
                    .into_iter()
                    .map(|index| self.literal(Value::Integer(index), place))
                    .collect();
                let kind = match array {
                    ArrayId::Parameter(id) => K::ParameterElement(id, indices),
                    ArrayId::Variable(id) => K::VariableElement(id, indices),
                };
                self.push(kind, ty, place)
            })
            .collect();
        Ok(elements)
    }

    /// Makes sure that there is memory for naming each element of an array.
    fn reserve_elements(&self, dimensions: &[Range], place: Place) -> Outcome {
        // Each needs its indices, itself and perhaps a conversion.
        let count: usize = dimensions.iter().map(|range| range.len()).product();
        self.session.reserve(count * (dimensions.len() + 2), place)
    }

    /// The elements of a whole array as targets.
    pub fn array_targets(
        &mut self,
        id: super::module::VariableId,
        place: Place,
    ) -> Outcome<Vec<Target>> {
        let dimensions = self.module.body.variables[id.index()].dimensions.clone();
        self.reserve_elements(&dimensions, place)?;
        let mut targets = Vec::new();
        for indices in all_indices(&dimensions) {
            let indices = indices.into_iter();
            let indices = indices.map(|index| self.literal(Value::Integer(index), place)).collect();
            targets.push(Target { variable: id, indices });
        }
        Ok(targets)
    }

    /// The values for an array: a list, or another array of the same size.
    pub fn array_values(
        &mut self,
        node: Node<'t>,
        lengths: &[usize],
        ty: Option<Type>,
    ) -> Outcome<Vec<ExpressionId>> {
        let place = node.place();
        let Some((length, inner)) = lengths.split_first() else {
            let id = self.expression(node)?;
            return Ok(vec![match ty {
                Some(ty) => self.convert(id, ty)?,
                None => id,
            }]);
        };
        if let Some((array, dimensions, own)) = self.whole_array(node) {
            if sizes(&dimensions) != lengths {
                let message = "the arrays have different sizes";
                return Err(self.error(place, "wrong-size", message));
            }
            let constant = matches!(self.context.region, Region::Constant);
            if constant && matches!(array, ArrayId::Variable(_)) {
                return Err(self.error(place, "not-constant", "a variable is not constant"));
            }
            let elements = self.array_elements(array, &dimensions, own, place)?;
            let ty = ty.unwrap_or(own);
            return elements.into_iter().map(|element| self.convert(element, ty)).collect();
        }
        if !matches!(node.kind(), Kind::Pattern | Kind::PatternReplicate) {
            let message = "an array needs a list of values such as `'{1, 2}`";
            return Err(self.error(place, "wrong-size", message));
        }
        let (parts, count) = self.pattern_parts(node)?;
        if parts.len() * count != *length {
            let found = parts.len() * count;
            let message = format!("the array needs {length} values here, but {found} are given");
            return Err(self.error(place, "wrong-size", message));
        }
        let mut values = Vec::new();
        for part in parts {
            values.extend(self.array_values(part, inner, ty)?);
        }
        Ok(values.repeat(count))
    }

    /// A list of numbers of any length: a list in braces, an array, or a part
    /// of one.
    pub fn number_list(&mut self, node: Node<'t>) -> Outcome<Vec<ExpressionId>> {
        let place = node.place();
        if let Some((array, dimensions, ty)) = self.whole_array(node) {
            if dimensions.len() > 1 {
                let message = "an array with one dimension is needed here";
                return Err(self.error(place, "wrong-size", message));
            }
            let elements = self.array_elements(array, &dimensions, ty, place)?;
            return elements.into_iter().map(|id| self.convert(id, Type::Real)).collect();
        }
        if matches!(node.kind(), Kind::Pattern | Kind::PatternReplicate) {
            let (parts, count) = self.pattern_parts(node)?;
            let mut values = Vec::new();
            for part in parts {
                values.push(self.converted(part, Type::Real)?);
            }
            return Ok(values.repeat(count));
        }
        let (root, parts) = segments(node);
        if let ([part], false, Kind::Name) = (parts.as_slice(), root, node.kind())
            && let Some((Symbol::Parameter(id), _)) = self.lookup(part.name.text())
            && let [range] = self.module.parameters[id.index()].dimensions[..]
        {
            let ty = self.module.parameters[id.index()].ty;
            let (positions, _) = self.select(Some(range), part)?;
            let mut values = Vec::new();
            for position in positions {
                let index = self.literal(Value::Integer(range.index(position)), place);
                let element = self.push(K::ParameterElement(id, vec![index]), ty, place);
                values.push(self.convert(element, Type::Real)?);
            }
            return Ok(values);
        }
        let message = "a list such as `'{1, 2}` or an array is needed here";
        Err(self.error(place, "wrong-arguments", message))
    }

    /// Reports the use of something that changes during a simulation in a
    /// place where it has no meaning.
    pub fn only_analog(&self, place: Place, what: &str) -> Outcome {
        let region = match self.context.region {
            Region::Analog | Region::Event => return Ok(()),
            Region::Constant => {
                let message = format!("{what} has no value before the simulation");
                return Err(self.error(place, "not-constant", message));
            }
            Region::Initial => "in `analog initial`",
            Region::Function => "within a function",
            Region::Paramset => "in a paramset",
        };
        Err(self.error(place, "misplaced", format!("{what} cannot be used {region}")))
    }

    pub fn region(&self, region: Region) -> Context {
        Context { region, ..self.context }
    }
}

/// The indices of all elements; the last one runs fastest.
pub(crate) fn all_indices(dimensions: &[Range]) -> Vec<Vec<i32>> {
    let mut result = vec![Vec::new()];
    for range in dimensions {
        let mut next = Vec::with_capacity(result.len() * range.len());
        for start in &result {
            for position in 0..range.len() {
                let mut indices: Vec<i32> = start.clone();
                indices.push(range.index(position));
                next.push(indices);
            }
        }
        result = next;
    }
    result
}
