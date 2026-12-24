//! Expressions: their types, and the code that calculates them.
//!
//! An operand has the size that its place demands, so the type of the whole
//! expression is known before the code of its parts is written.

use rustscape_digital::{
    Binary, Bits, MAX_WIDTH, Op, RealFunction, RealOperator, ScopeKind, Unary, Value,
};

use super::literal::{literal, text};
use super::{Elaborator, Inner, Symbol, Type};
use crate::report::{Outcome, Reported};
use crate::syntax::{Element, Kind, Leaf, Node};

pub(super) const BIT: Type = Type::Bits { width: 1, signed: false };

/// Sorts of operators, by what their operands need.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    /// Both operands have the type of the result.
    Common,
    /// The first operand has the type of the result, the second its own.
    First,
    /// Both operands have a common type of their own; the result is a bit.
    Compare,
    /// Each operand has its own type; the result is a bit.
    Logic,
}

fn sort(operator: &str) -> Sort {
    match operator {
        "<<" | ">>" | "<<<" | ">>>" | "**" => Sort::First,
        "==" | "!=" | "===" | "!==" | "<" | "<=" | ">" | ">=" => Sort::Compare,
        "&&" | "||" => Sort::Logic,
        _ => Sort::Common,
    }
}

/// Operands and the operators between them.
struct Chain<'t> {
    first: Node<'t>,
    rest: Vec<(Leaf<'t>, Node<'t>)>,
}

fn chain(node: Node<'_>) -> Outcome<Chain<'_>> {
    let mut first = None;
    let mut rest = Vec::new();
    let mut operator = None;
    for child in node.children() {
        match child {
            Element::Leaf(leaf) => operator = Some(leaf),
            Element::Node(node) if node.kind().is_expression() => match operator.take() {
                Some(operator) => rest.push((operator, node)),
                None => first = Some(node),
            },
            Element::Node(_) => {}
        }
    }
    Ok(Chain { first: first.ok_or(Reported)?, rest })
}

/// The conditions with their values, and the value for all other cases.
type Choices<'t> = (Vec<(Node<'t>, Node<'t>)>, Node<'t>);

fn choices(node: Node<'_>) -> Outcome<Choices<'_>> {
    let parts: Vec<Node<'_>> = node.expressions().collect();
    let (last, pairs) = parts.split_last().ok_or(Reported)?;
    Ok((pairs.as_chunks::<2>().0.iter().map(|pair| (pair[0], pair[1])).collect(), *last))
}

/// The value that stands for three of them: the typical one.
pub(super) fn typical(node: Node<'_>) -> Node<'_> {
    let node = super::select::plain(node);
    if node.kind() != Kind::MinTypMax {
        return node;
    }
    node.expressions().nth(1).map_or(node, super::select::plain)
}

impl<'t> Elaborator<'_, 't> {
    // --- Types

    /// The type that an expression has by itself.
    pub(super) fn kind(&mut self, scope: usize, node: Node<'t>) -> Outcome<Type> {
        self.session.spend(1, node.place())?;
        let node = typical(node);
        match node.kind() {
            Kind::Number => {
                let own =
                    literal(node).map_err(|(code, text)| self.error(node.place(), code, text))?;
                if self.mixed.is_none() && super::literal::is_scaled(node) {
                    let message = "only Verilog-AMS has numbers with a scale letter";
                    return Err(self.error(node.place(), "invalid-number", message));
                }
                Ok(own.kind())
            }
            Kind::Text => {
                let bits = text(node.leaves().next().map_or("", Leaf::raw));
                Ok(Type::Bits { width: bits.width(), signed: false })
            }
            Kind::Name => self.name_kind(scope, node),
            Kind::Unary => self.unary_kind(scope, node),
            Kind::Binary => self.binary_kind(scope, node),
            Kind::Conditional => {
                let (pairs, last) = choices(node)?;
                let mut result = self.kind(scope, last)?;
                for (_, value) in pairs {
                    result = result.with(self.kind(scope, value)?);
                }
                Ok(result)
            }
            Kind::Concat | Kind::Replicate => {
                let width = self.concat_width(scope, node)?;
                Ok(Type::Bits { width, signed: false })
            }
            Kind::Call => self.call_kind(scope, node),
            Kind::Infinity if self.mixed.is_some() => {
                let message = "`inf` is only possible in the range of a parameter";
                Err(self.error(node.place(), "misplaced", message))
            }
            Kind::Infinity => Err(self.session.digital(node.place(), "`inf`")),
            _ => Err(self.session.digital(node.place(), &format!("`{}`", shortened(node)))),
        }
    }

    fn name_kind(&mut self, scope: usize, node: Node<'t>) -> Outcome<Type> {
        let found = self.find(scope, node)?;
        match &found.symbol {
            Symbol::Parameter(value, range) => {
                let kind = parameter_kind(value);
                let Some(shape) =
                    parameter_shape(value, *range).filter(|_| !found.indices.is_empty())
                else {
                    if !found.indices.is_empty() {
                        let message = "a real parameter has no bits";
                        return Err(self.error(node.place(), "index-range", message));
                    }
                    return Ok(kind);
                };
                let thing = super::select::Thing::Net(0);
                let own = self.selected(scope, node, thing, shape, Vec::new(), &found.indices)?;
                Ok(own.kind())
            }
            Symbol::Net(_) | Symbol::Variable(_) => {
                let own = self.select(scope, node)?;
                if own.shape.declared == rustscape_digital::Declared::Event {
                    let message = format!("the event `{}` has no value", node.text());
                    return Err(self.error(node.place(), "type-mismatch", message));
                }
                Ok(own.kind())
            }
            Symbol::Genvar => {
                let message =
                    format!("`{}` is a `genvar`, which has a value only in its loop", node.text());
                Err(self.error(node.place(), "not-constant", message))
            }
            Symbol::Analog(own) => self.analog_kind(node, *own),
            Symbol::Routine(_) | Symbol::Scope => {
                let message = format!("`{}` has no value", node.text());
                Err(self.error(node.place(), "type-mismatch", message))
            }
        }
    }

    fn unary_kind(&mut self, scope: usize, node: Node<'t>) -> Outcome<Type> {
        let operand = node.expressions().next().ok_or(Reported)?;
        let mut kind = self.kind(scope, operand)?;
        for sign in node.leaves().rev() {
            match sign.raw() {
                "+" | "-" => {}
                "~" if kind != Type::Real => {}
                "!" => kind = BIT,
                _ if kind == Type::Real => {
                    let message = format!("`{}` needs bits, not a real number", sign.raw());
                    return Err(self.error(sign.place(), "type-mismatch", message));
                }
                _ => kind = BIT,
            }
        }
        Ok(kind)
    }

    /// The type of an operator with its operands.
    fn joined_type(&self, operator: Leaf<'t>, left: Type, right: Type) -> Outcome<Type> {
        let word = operator.raw();
        let real = left == Type::Real || right == Type::Real;
        if real
            && matches!(
                word,
                "%" | "&" | "|" | "^" | "^~" | "~^" | "<<" | ">>" | "<<<" | ">>>" | "===" | "!=="
            )
        {
            let message = format!("`{word}` needs bits, not a real number");
            return Err(self.error(operator.place(), "type-mismatch", message));
        }
        Ok(match sort(word) {
            Sort::Compare | Sort::Logic => BIT,
            Sort::First if real => Type::Real,
            Sort::First => left,
            Sort::Common => left.with(right),
        })
    }

    fn binary_kind(&mut self, scope: usize, node: Node<'t>) -> Outcome<Type> {
        let chain = chain(node)?;
        let mut kind = self.kind(scope, chain.first)?;
        for (operator, operand) in chain.rest {
            let right = self.kind(scope, operand)?;
            kind = self.joined_type(operator, kind, right)?;
        }
        Ok(kind)
    }

    /// The bits of values in braces, and how often they are repeated.
    fn repeated(&mut self, scope: usize, node: Node<'t>) -> Outcome<(u32, Vec<Node<'t>>)> {
        let mut parts: Vec<Node<'t>> = node.expressions().collect();
        if node.kind() == Kind::Concat {
            return Ok((1, parts));
        }
        let count = parts.remove(0);
        let value = self.whole(scope, count)?;
        let count = u32::try_from(value).ok().filter(|count| *count <= MAX_WIDTH);
        let count = count.ok_or_else(|| {
            let message = format!("values can be repeated up to {MAX_WIDTH} times");
            self.error(node.place(), "invalid-value", message)
        })?;
        Ok((count, parts))
    }

    /// Whether a value in braces is one that is repeated zero times, and so
    /// has no bits.
    fn is_nothing(&mut self, scope: usize, node: Node<'t>) -> Outcome<bool> {
        Ok(node.kind() == Kind::Replicate && self.repeated(scope, node)?.0 == 0)
    }

    fn concat_width(&mut self, scope: usize, node: Node<'t>) -> Outcome<u32> {
        let (count, parts) = self.repeated(scope, node)?;
        let mut width = 0_u64;
        for part in parts {
            if self.is_nothing(scope, part)? {
                continue;
            }
            if !matches!(part.kind(), Kind::Text) && is_unsized(part) {
                let message = "a number needs its size within `{ }`";
                return Err(self.error_help(
                    part.place(),
                    "wrong-size",
                    message,
                    "write the number of bits, as in `8'd5`",
                ));
            }
            match self.kind(scope, part)? {
                Type::Bits { width: own, .. } => width += u64::from(own),
                Type::Real => {
                    let message = "a real number has no bits for `{ }`";
                    return Err(self.error(part.place(), "type-mismatch", message));
                }
            }
        }
        let width = width.saturating_mul(u64::from(count));
        if width == 0 {
            let message = "nothing is left of this value, which is repeated zero times";
            let help = "something else within the same `{ }` must have bits";
            return Err(self.error_help(node.place(), "invalid-value", message, help));
        }
        u32::try_from(width).ok().filter(|width| (1..=MAX_WIDTH).contains(width)).ok_or_else(|| {
            let message = format!("a vector can have up to {MAX_WIDTH} bits");
            self.error(node.place(), "too-large", message)
        })
    }

    // --- Code

    /// Leaves the value of an expression with a type on the stack. The type
    /// has at least the bits of that of the expression, or is real.
    pub(super) fn expression(&mut self, scope: usize, node: Node<'t>, wanted: Type) -> Outcome {
        self.session.spend(1, node.place())?;
        let node = typical(node);
        let own = self.kind(scope, node)?;
        match (own, wanted) {
            (Type::Bits { signed, .. }, Type::Real) => {
                self.sized(scope, node, own)?;
                self.op(Op::ToReal { signed });
                Ok(())
            }
            (Type::Real, Type::Bits { width, .. }) => {
                self.sized(scope, node, Type::Real)?;
                self.op(Op::FromReal(width));
                Ok(())
            }
            _ => self.sized(scope, node, wanted),
        }
    }

    /// The value with the type that it has by itself.
    pub(super) fn natural(&mut self, scope: usize, node: Node<'t>) -> Outcome<Type> {
        let kind = self.kind(scope, node)?;
        self.expression(scope, node, kind)?;
        Ok(kind)
    }

    /// The value as it is assigned to something with a type: calculated with
    /// the bits of the larger of both.
    pub(super) fn assigned(&mut self, scope: usize, node: Node<'t>, target: Type) -> Outcome {
        let own = self.kind(scope, node)?;
        let (Type::Bits { width, signed }, Type::Bits { width: wanted, .. }) = (own, target) else {
            return self.expression(scope, node, target);
        };
        self.expression(scope, node, Type::Bits { width: width.max(wanted), signed })?;
        if width > wanted {
            self.op(Op::Resize { width: wanted, signed });
        }
        Ok(())
    }

    /// A value that is there with a type gets another one.
    pub(super) fn adapt(&mut self, own: Type, wanted: Type) {
        match (own, wanted) {
            (Type::Bits { width, signed }, Type::Bits { width: other, .. }) if width != other => {
                self.op(Op::Resize { width: other, signed });
            }
            (Type::Bits { signed, .. }, Type::Real) => self.op(Op::ToReal { signed }),
            (Type::Real, Type::Bits { width, .. }) => self.op(Op::FromReal(width)),
            _ => {}
        }
    }

    /// Both types are real or both are not.
    fn sized(&mut self, scope: usize, node: Node<'t>, wanted: Type) -> Outcome {
        match node.kind() {
            Kind::Number => {
                let own =
                    literal(node).map_err(|(code, text)| self.error(node.place(), code, text))?;
                self.push_value(&own.with_width(wanted.width()));
                self.widen(own.kind(), wanted);
            }
            Kind::Text => {
                let bits = text(node.leaves().next().map_or("", Leaf::raw));
                let own = Type::Bits { width: bits.width(), signed: false };
                self.push(bits);
                self.widen(own, wanted);
            }
            Kind::Name => {
                let own = self.name_value(scope, node)?;
                self.widen(own, wanted);
            }
            Kind::Unary => self.unary(scope, node, wanted)?,
            Kind::Binary => self.binary(scope, &chain(node)?, wanted)?,
            Kind::Conditional => self.conditional(scope, node, wanted)?,
            Kind::Concat | Kind::Replicate => {
                let (count, parts) = self.repeated(scope, node)?;
                let (mut width, mut some) = (0, 0);
                for part in &parts {
                    if !self.is_nothing(scope, *part)? {
                        width += self.natural(scope, *part)?.width();
                        some += 1;
                    }
                }
                if some > 1 {
                    self.op(Op::Concat(some));
                }
                if count > 1 {
                    self.op(Op::Replicate(count));
                }
                self.widen(Type::Bits { width: width * count, signed: false }, wanted);
            }
            Kind::Call => {
                let own = self.call(scope, node)?;
                self.widen(own, wanted);
            }
            _ => return Err(Reported),
        }
        Ok(())
    }

    /// Extends a value, by its sign only if the whole expression has one.
    fn widen(&mut self, own: Type, wanted: Type) {
        if let (Type::Bits { width, .. }, Type::Bits { width: more, signed }) = (own, wanted)
            && width != more
        {
            self.op(Op::Resize { width: more, signed });
        }
    }

    fn name_value(&mut self, scope: usize, node: Node<'t>) -> Outcome<Type> {
        let found = self.find(scope, node)?;
        if let Symbol::Analog(own) = found.symbol {
            let kind = self.analog_kind(node, own)?;
            return self.probe(scope, node, kind);
        }
        let Symbol::Parameter(value, range) = found.symbol else {
            let own = self.select(scope, node)?;
            return self.load(scope, &own);
        };
        self.push_value(&value.value);
        let kind = parameter_kind(&value);
        let Some(shape) = parameter_shape(&value, range).filter(|_| !found.indices.is_empty())
        else {
            return Ok(kind);
        };
        let thing = super::select::Thing::Net(0);
        let own = self.selected(scope, node, thing, shape, Vec::new(), &found.indices)?;
        if let Some(width) = self.bit_index(scope, own.bits, shape)? {
            self.op(Op::Extract(width));
        }
        Ok(own.kind())
    }

    fn unary(&mut self, scope: usize, node: Node<'t>, wanted: Type) -> Outcome {
        let operand = node.expressions().next().ok_or(Reported)?;
        // Up to the first sign that makes a bit, seen from the outside, the
        // operand has the type of the result.
        let signs: Vec<&str> = node.leaves().map(Leaf::raw).collect();
        let keeps = |sign: &&str| matches!(*sign, "+" | "-" | "~");
        let outer = signs.iter().take_while(|sign| keeps(sign)).count();
        let all = outer == signs.len();
        let mut present = if all { wanted } else { self.kind(scope, operand)? };
        self.expression(scope, operand, present)?;
        for (index, sign) in signs.iter().enumerate().rev() {
            if !all && index + 1 == outer {
                self.adapt(present, wanted);
                present = wanted;
            }
            match (*sign, present) {
                ("+", _) => {}
                ("-", Type::Real) => self.op(Op::RealFunction(RealFunction::Negate)),
                ("-", _) => self.op(Op::Unary(Unary::Negate)),
                ("~", _) => self.op(Op::Unary(Unary::Not)),
                ("!", Type::Real) => {
                    self.op(Op::Truth);
                    self.op(Op::Unary(Unary::Not));
                    present = BIT;
                }
                (sign, _) => {
                    self.op(Op::Unary(match sign {
                        "!" => Unary::False,
                        "&" => Unary::All,
                        "~&" => Unary::NotAll,
                        "|" => Unary::Any,
                        "~|" => Unary::None,
                        "^" => Unary::Odd,
                        _ => Unary::Even,
                    }));
                    present = BIT;
                }
            }
        }
        if outer == 0 {
            self.adapt(present, wanted);
        }
        Ok(())
    }

    /// Calculates from left to right. All operators have the same rank.
    fn binary(&mut self, scope: usize, chain: &Chain<'t>, wanted: Type) -> Outcome {
        let word = chain.rest.first().map_or("", |(operator, _)| operator.raw());
        match sort(word) {
            Sort::Logic => self.logic(scope, chain, wanted),
            Sort::Compare => self.compare(scope, chain, wanted),
            Sort::Common | Sort::First => self.arithmetic(scope, chain, wanted),
        }
    }

    fn arithmetic(&mut self, scope: usize, chain: &Chain<'t>, wanted: Type) -> Outcome {
        // The part before the first real operand is calculated with bits.
        let mut present = self.kind(scope, chain.first)?;
        let mut before = Vec::new();
        for (operator, operand) in &chain.rest {
            before.push(present);
            let right = self.kind(scope, *operand)?;
            present = self.joined_type(*operator, present, right)?;
        }
        let real = before.iter().position(|kind| *kind == Type::Real);
        let bits = real.unwrap_or(before.len());
        // Up to there, everything has the type of the last such result.
        let common = match (wanted, before.last()) {
            (Type::Real, _) if bits > 0 => before[bits - 1],
            _ => wanted,
        };
        self.expression(scope, chain.first, common)?;
        let mut left = common;
        for (index, (operator, operand)) in chain.rest.iter().enumerate() {
            let to_real = wanted == Type::Real && index + 1 >= bits;
            if to_real {
                self.adapt(left, Type::Real);
                left = Type::Real;
            }
            let first = sort(operator.raw()) == Sort::First;
            let right = if first && left != Type::Real {
                self.natural(scope, *operand)?
            } else {
                self.expression(scope, *operand, left)?;
                left
            };
            self.op(operation(operator.raw(), left, right));
        }
        Ok(())
    }

    fn compare(&mut self, scope: usize, chain: &Chain<'t>, wanted: Type) -> Outcome {
        let mut left = self.kind(scope, chain.first)?;
        for (index, (operator, operand)) in chain.rest.iter().enumerate() {
            let right = self.kind(scope, *operand)?;
            self.joined_type(*operator, left, right)?;
            let common = left.with(right);
            if index == 0 {
                self.expression(scope, chain.first, common)?;
            } else {
                self.adapt(left, common);
            }
            self.expression(scope, *operand, common)?;
            self.op(comparison(operator.raw(), common));
            // `a > b` is the opposite of `a <= b`, also if it is unknown.
            if common != Type::Real && matches!(operator.raw(), ">" | ">=") {
                self.op(Op::Unary(Unary::Not));
            }
            left = BIT;
        }
        self.adapt(BIT, wanted);
        Ok(())
    }

    fn logic(&mut self, scope: usize, chain: &Chain<'t>, wanted: Type) -> Outcome {
        self.condition(scope, chain.first)?;
        for (operator, operand) in &chain.rest {
            let both = operator.raw() == "&&";
            let end = self.jump(Op::ShortCut { value: !both, end: 0 });
            self.condition(scope, *operand)?;
            self.op(Op::Binary(if both { Binary::Both } else { Binary::Either }));
            self.land(end);
        }
        self.adapt(BIT, wanted);
        Ok(())
    }

    /// Leaves one bit: whether a value is true.
    pub(super) fn condition(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        if self.natural(scope, node)?.width() > 1 || self.kind(scope, node)? == Type::Real {
            self.op(Op::Truth);
        }
        Ok(())
    }

    fn conditional(&mut self, scope: usize, node: Node<'t>, wanted: Type) -> Outcome {
        let (pairs, last) = choices(node)?;
        let mut ends = Vec::with_capacity(pairs.len());
        for (condition, value) in pairs {
            self.natural(scope, condition)?;
            let second = self.jump(Op::First(0));
            self.expression(scope, value, wanted)?;
            ends.push(self.jump(Op::Second(0)));
            self.land(second);
        }
        self.expression(scope, last, wanted)?;
        for end in ends.into_iter().rev() {
            self.op(Op::Merge);
            self.land(end);
        }
        Ok(())
    }

    // --- Calls

    fn call_kind(&mut self, scope: usize, node: Node<'t>) -> Outcome<Type> {
        if self.is_access(scope, node) {
            return Ok(Type::Real);
        }
        let Some(name) = node.child(Kind::Name) else { return self.system_kind(scope, node) };
        let routine = self.called(scope, name, ScopeKind::Function)?;
        self.result_kind(routine)
    }

    /// The type of what a function returns.
    fn result_kind(&self, routine: usize) -> Outcome<Type> {
        let own = &self.scopes[routine];
        match own.names.get(own.name.as_str()) {
            Some((Symbol::Variable(variable), _)) => Ok(self.variables[*variable].shape.kind()),
            _ => Err(Reported),
        }
    }

    fn call(&mut self, scope: usize, node: Node<'t>) -> Outcome<Type> {
        if self.is_access(scope, node) {
            return self.probe(scope, node, Type::Real);
        }
        let Some(name) = node.child(Kind::Name) else { return self.system_call(scope, node) };
        let routine = self.called(scope, name, ScopeKind::Function)?;
        let arguments: Vec<Node<'t>> =
            node.child(Kind::Arguments).into_iter().flat_map(Node::nodes).collect();
        let ports = self.scopes[routine].ports.clone();
        self.check_count(node, arguments.len(), ports.len())?;
        for (port, argument) in ports.iter().zip(arguments) {
            let Inner::Name(port) = port.inner else { return Err(Reported) };
            let Some((Symbol::Variable(port), _)) = self.scopes[routine].names.get(port) else {
                return Err(Reported);
            };
            let kind = self.variables[*port].shape.kind();
            self.assigned(scope, argument, kind)?;
        }
        let number = self.routine_number(routine);
        self.op(Op::Call(number));
        self.result_kind(routine)
    }

    pub(super) fn check_count(&self, node: Node<'t>, given: usize, wanted: usize) -> Outcome {
        if given == wanted {
            return Ok(());
        }
        let message = format!("the call has {given} arguments, but {wanted} are needed");
        Err(self.error(node.place(), "wrong-arguments", message))
    }
}

fn shortened(node: Node<'_>) -> String {
    crate::report::shorten(&node.text())
}

fn parameter_kind(own: &super::Constant) -> Type {
    match &own.value {
        Value::Bits(bits) => Type::Bits { width: bits.width(), signed: own.signed },
        Value::Real(_) => Type::Real,
    }
}

/// A parameter as something with numbered bits.
fn parameter_shape(own: &super::Constant, range: Option<super::Limits>) -> Option<super::Shape> {
    let Value::Bits(bits) = &own.value else { return None };
    let width: u32 = Bits::width(bits);
    Some(super::Shape {
        declared: rustscape_digital::Declared::Register,
        signed: own.signed,
        range: range.or(Some((i64::from(width) - 1, 0))),
        width,
    })
}

fn operation(word: &str, left: Type, right: Type) -> Op {
    if left == Type::Real {
        return Op::RealBinary(match word {
            "+" => RealOperator::Add,
            "-" => RealOperator::Subtract,
            "*" => RealOperator::Multiply,
            "/" => RealOperator::Divide,
            _ => RealOperator::Power,
        });
    }
    let signed = left.is_signed();
    Op::Binary(match word {
        "+" => Binary::Add,
        "-" => Binary::Subtract,
        "*" => Binary::Multiply,
        "/" => Binary::Divide { signed },
        "%" => Binary::Remainder { signed },
        "**" => Binary::Power { base: signed, exponent: right.is_signed() },
        "&" => Binary::And,
        "|" => Binary::Or,
        "^" => Binary::Xor,
        "^~" | "~^" => Binary::Xnor,
        "<<" | "<<<" => Binary::ShiftLeft,
        ">>>" if signed => Binary::ShiftSigned,
        _ => Binary::ShiftRight,
    })
}

/// `>` and `>=` of vectors have to be inverted afterwards.
fn comparison(word: &str, common: Type) -> Op {
    if common == Type::Real {
        return Op::RealBinary(match word {
            "==" => RealOperator::Equal,
            "!=" => RealOperator::Unequal,
            "<" => RealOperator::Less,
            "<=" => RealOperator::LessOrEqual,
            ">" => RealOperator::Greater,
            _ => RealOperator::GreaterOrEqual,
        });
    }
    let signed = common.is_signed();
    Op::Binary(match word {
        "==" => Binary::Equal,
        "!=" => Binary::Unequal,
        "===" => Binary::Same,
        "!==" => Binary::Different,
        "<" | ">=" => Binary::Less { signed },
        _ => Binary::LessOrEqual { signed },
    })
}

fn is_unsized(node: Node<'_>) -> bool {
    let node = super::select::plain(node);
    node.kind() == Kind::Number
        && literal(node).is_ok_and(|own| !own.sized && own.kind() != Type::Real)
}
