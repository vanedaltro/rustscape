//! What an analog block takes from the digital part of a program.
//!
//! The digital side was built before and knows all names, so names are looked
//! up by their complete path. A digital value has two more numbers beside it
//! that say which of its bits are `x` and which are `z`. Only `===`, `!==`
//! and `case` look at them; everywhere else, such a bit ends the simulation.

use std::fmt::Write as _;
use std::rc::Rc;

use rustscape_digital::{Bit, Bits, Declared, Item};

use super::expression::{BinaryOperator as B, ExpressionId, ExpressionKind as K};
use super::module::{DigitalValue, ModuleNode, Net, NodeId, Variable, VariableId};
use super::name::{Segment, segments, simple_name};
use super::statement::{Event, Statement, StatementKind as S};
use super::structure::body;
use super::unit::{Context, Region, Symbol, Unit};
use super::value::{Type, Value};
use super::{Plane, Target, Variability};
use crate::mixed::{Count, End, Info, Known, Seen};
use crate::report::{Outcome, Reported};
use crate::source::to_u32;
use crate::syntax::{Kind, Leaf, Node, Place};

/// A number with a known size: its value and, if they are looked at, the bits
/// that are `x` and those that are `z`.
struct Sized {
    planes: Vec<ExpressionId>,
    width: u32,
}

impl<'t> Unit<'_, 't> {
    pub fn mixed(&self) -> Option<Rc<Info<'t>>> {
        self.session.mixed.borrow().clone()
    }

    /// What the digital side knows about a name of the present scope.
    pub fn known_name(&self, name: &str) -> Option<Known> {
        self.known_in(self.scope, name)
    }

    fn known_in(&self, scope: usize, name: &str) -> Option<Known> {
        let path = format!("{}.{}{name}", self.path, self.scopes[scope].prefix);
        self.mixed()?.names.get(&path).cloned()
    }

    /// Whether a declaration stands where digital declarations stand, too.
    pub fn is_shared(&self) -> bool {
        self.session.mixed.borrow().is_some() && !self.scopes[self.scope].function
    }

    /// Declares a name of the digital part. It may have several declarations.
    pub fn digital_name(&mut self, name: Leaf<'t>) {
        let symbols = &mut self.scopes[self.scope].symbols;
        symbols.entry(name.text()).or_insert((Symbol::Digital, name.place()));
    }

    /// The value that the digital side has for a parameter, in the type of
    /// the analog part.
    pub fn known_parameter(&self, name: &str) -> Option<Value> {
        match self.known_name(name) {
            Some(Known::Parameter(value)) => Some(value),
            _ => None,
        }
    }

    // --- Names

    /// The item that a name stands for, and the indices that are left.
    fn digital_item(
        &mut self,
        root: bool,
        parts: &[Segment<'t>],
    ) -> Outcome<Option<(u32, Vec<Node<'t>>)>> {
        let Some(info) = self.mixed() else { return Ok(None) };
        let Some((last, first)) = parts.split_last() else { return Ok(None) };
        let mut candidates = Vec::new();
        if first.is_empty() && !root {
            match self.lookup(last.name.text()) {
                Some((Symbol::Digital, scope)) => {
                    let prefix = &self.scopes[scope].prefix;
                    candidates.push(format!("{}.{prefix}{}", self.path, last.name.text()));
                }
                Some(_) => return Ok(None),
                None => candidates.push(format!("{}.{}", self.path, last.name.text())),
            }
        } else {
            let mut joined = String::new();
            for part in first {
                joined += part.name.text();
                for index in &part.indices {
                    let index = self.single_index(*index)?;
                    let _ = write!(joined, "[{index}]");
                }
                joined.push('.');
            }
            joined += last.name.text();
            if !root {
                let mut present = format!(
                    "{}.{}",
                    self.path,
                    self.scopes[self.scope].prefix.trim_end_matches('.')
                );
                present.truncate(present.trim_end_matches('.').len());
                loop {
                    candidates.push(format!("{present}.{joined}"));
                    let Some(end) = present.rfind('.') else { break };
                    present.truncate(end);
                }
            }
            candidates.push(joined);
        }
        for path in candidates {
            match info.names.get(&path) {
                Some(Known::Digital(item)) => return Ok(Some((*item, last.indices.clone()))),
                Some(Known::Array) => {
                    let Some((index, rest)) = last.indices.split_first() else {
                        let message = format!("the array `{}` needs an index", last.name.text());
                        return Err(self.error(last.name.place(), "type-mismatch", message));
                    };
                    let path = format!("{path}[{}]", self.single_index(*index)?);
                    let Some(Known::Digital(item)) = info.names.get(&path) else {
                        return Err(self.outside(*index));
                    };
                    return Ok(Some((*item, rest.to_vec())));
                }
                Some(_) => return Ok(None),
                None => {}
            }
        }
        Ok(None)
    }

    fn outside(&self, node: Node<'t>) -> Reported {
        let message = "there is no element or bit with this number";
        self.error(node.place(), "index-range", message)
    }

    /// A digital value that a name stands for, or nothing if the name does
    /// not belong to the digital part.
    fn digital_value(&mut self, node: Node<'t>) -> Outcome<Option<DigitalValue>> {
        if node.kind() != Kind::Name || self.session.mixed.borrow().is_none() {
            return Ok(None);
        }
        let (root, parts) = segments(node);
        let Some((number, mut indices)) = self.digital_item(root, &parts)? else {
            return Ok(None);
        };
        let place = node.place();
        let Some(info) = self.mixed() else { return Ok(None) };
        let item = &info.items[number as usize];
        match self.context.region {
            Region::Constant | Region::Paramset => {
                let message = format!("the digital value `{}` is not constant", node.text());
                return Err(self.error(place, "not-constant", message));
            }
            Region::Function => {
                let message = "a function can only use its arguments, not a digital value";
                return Err(self.error(place, "misplaced", message));
            }
            Region::Analog | Region::Initial | Region::Event => {}
        }
        if item.declared == Declared::Event {
            let message = format!("the event `{}` has no value", node.text());
            return Err(self.error(place, "type-mismatch", message));
        }
        let mut value = DigitalValue {
            name: format!("{}.{}", info.scopes[item.scope as usize], item.name).into(),
            item: number,
            element: 0,
            offset: 0,
            width: item.parts.iter().map(|part| part.width).sum(),
            signed: item.signed,
            real: matches!(item.declared, Declared::Real | Declared::RealTime | Declared::RealNet),
            place,
        };
        if let Some((first, last)) = item.elements {
            if indices.is_empty() {
                let message = format!("the array `{}` needs an index", node.text());
                return Err(self.error(place, "type-mismatch", message));
            }
            let index = indices.remove(0);
            let position = i64::from(self.digital_index(index)?);
            let (low, high) = (first.min(last), first.max(last));
            if position < low || position > high {
                return Err(self.outside(index));
            }
            value.element = u32::try_from(position.abs_diff(first)).unwrap_or(0);
            value.name = format!("{}[{position}]", value.name).into();
        }
        self.digital_part(node, item, &indices, &mut value)?;
        if !value.real && value.width > 32 {
            let message = format!(
                "`{}` has {} bits, but an analog block can read at most 32 at once",
                node.text(),
                value.width
            );
            return Err(self.error_help(
                place,
                "wrong-size",
                message,
                "select some, such as `[31:0]`",
            ));
        }
        Ok(Some(value))
    }

    fn digital_index(&mut self, node: Node<'t>) -> Outcome<i32> {
        let single = node.expressions().next().filter(|_| node.expressions().count() == 1);
        if let Some(value) = single {
            let context = Context { region: Region::Analog, ..self.context };
            let mark = self.module.body.expressions.len();
            let id = self.with(context, |unit| unit.expression(value))?;
            let varying = self.module.body[id].variability != Variability::Constant;
            self.module.body.expressions.truncate(mark);
            if varying {
                let message = "the index of a digital value must be constant in an analog block";
                let help = "select the element in the digital part, and read the result here";
                return Err(self.error_help(node.place(), "not-constant", message, help));
            }
        }
        self.single_index(node)
    }

    /// Applies the index of a bit or part.
    fn digital_part(
        &mut self,
        node: Node<'t>,
        item: &Item,
        indices: &[Node<'t>],
        value: &mut DigitalValue,
    ) -> Outcome {
        let index = match indices {
            [] => return Ok(()),
            [index] if !value.real => *index,
            _ => {
                let message = format!("`{}` has too many indices", node.text());
                return Err(self.error(node.place(), "index-range", message));
            }
        };
        let (first, last) = match item.range {
            Some(range) => range,
            None if value.width > 1 => (i64::from(value.width) - 1, 0),
            None => {
                let message = format!("`{}` is a single bit and takes no index", node.text());
                return Err(self.error(node.place(), "index-range", message));
            }
        };
        let limits: Vec<Node<'t>> = index.expressions().collect();
        let (from, to) = if let [a, b] = limits[..] {
            let (a, b) =
                (i64::from(self.constant_integer(a)?), i64::from(self.constant_integer(b)?));
            if index.has(":") {
                (a, b)
            } else if index.has("+:") {
                (a, a + b - 1)
            } else {
                (a, a - b + 1)
            }
        } else {
            let one = i64::from(self.digital_index(index)?);
            (one, one)
        };
        let (low, high) = (first.min(last), first.max(last));
        if from.min(to) < low || from.max(to) > high {
            return Err(self.outside(index));
        }
        let offset = from.abs_diff(last).min(to.abs_diff(last));
        value.offset = u32::try_from(offset).unwrap_or(0);
        value.width = u32::try_from(from.abs_diff(to) + 1).unwrap_or(1);
        value.signed = false;
        let text = if from == to { format!("[{from}]") } else { format!("[{from}:{to}]") };
        value.name = format!("{}{text}", value.name).into();
        Ok(())
    }

    fn digital_plane(&mut self, value: &DigitalValue, plane: Plane) -> ExpressionId {
        let known = self.module.digital.iter().position(|own| {
            (own.item, own.element, own.offset, own.width)
                == (value.item, value.element, value.offset, value.width)
        });
        let index = known.unwrap_or_else(|| {
            self.module.digital.push(value.clone());
            self.module.digital.len() - 1
        });
        let ty = if value.real { Type::Real } else { Type::Integer };
        self.push(K::Digital(to_u32(index), plane), ty, value.place)
    }

    /// The value of a digital name in an expression.
    pub fn digital_expression(&mut self, node: Node<'t>) -> Outcome<Option<ExpressionId>> {
        let value = self.digital_value(node)?;
        Ok(value.map(|value| self.digital_plane(&value, Plane::Known)))
    }

    // --- Bits

    /// Reads a digital value, a number with a base, or such things in braces.
    /// With `raw`, the unknown bits come apart; otherwise there may be none.
    fn sized(&mut self, node: Node<'t>, raw: bool) -> Outcome<Option<Sized>> {
        if self.session.mixed.borrow().is_none() {
            return Ok(None);
        }
        match node.kind() {
            Kind::Paren => match node.expressions().next() {
                Some(inner) => self.sized(inner, raw),
                None => Ok(None),
            },
            Kind::Name => {
                let Some(value) = self.digital_value(node)?.filter(|value| !value.real) else {
                    return Ok(None);
                };
                let planes: &[Plane] =
                    if raw { &[Plane::Value, Plane::Unknown, Plane::Off] } else { &[Plane::Known] };
                let planes = planes.iter().map(|plane| self.digital_plane(&value, *plane));
                Ok(Some(Sized { planes: planes.collect(), width: value.width }))
            }
            Kind::Number => {
                let Some(bits) = crate::digital::sized_number(node) else { return Ok(None) };
                let known = (0..bits.width())
                    .map(|index| bits.get(index))
                    .all(|bit| matches!(bit, Bit::Zero | Bit::One));
                if bits.width() > 32 || !(raw || known) {
                    return Ok(None);
                }
                let place = node.place();
                let list: &[Bit] = if raw { &[Bit::One, Bit::X, Bit::Z] } else { &[Bit::One] };
                let planes =
                    list.iter().map(|bit| self.literal(Value::Integer(mask(&bits, *bit)), place));
                Ok(Some(Sized { planes: planes.collect(), width: bits.width() }))
            }
            Kind::Concat => {
                let mut result: Option<Sized> = None;
                for part in node.expressions() {
                    let Some(part) = self.sized(part, raw)? else { return Ok(None) };
                    result = Some(match result {
                        None => part,
                        Some(high) => self.beside(high, part, node.place())?,
                    });
                }
                Ok(result)
            }
            Kind::Unary if !raw && node.leaves().count() == 1 && node.has("~") => {
                let Some(inner) = node.expressions().next() else { return Ok(None) };
                let Some(inner) = self.sized(inner, raw)? else { return Ok(None) };
                let place = node.place();
                let all = i32::from_ne_bytes((u32::MAX >> (32 - inner.width)).to_ne_bytes());
                let all = self.literal(Value::Integer(all), place);
                let kind = K::Binary(B::BitXor, inner.planes[0], all);
                let value = self.push(kind, Type::Integer, place);
                Ok(Some(Sized { planes: vec![value], width: inner.width }))
            }
            _ => Ok(None),
        }
    }

    /// Two numbers next to each other.
    fn beside(&mut self, high: Sized, low: Sized, place: Place) -> Outcome<Sized> {
        let width = high.width + low.width;
        if width > 32 {
            let message = "an analog block can read at most 32 bits at once";
            return Err(self.error(place, "wrong-size", message));
        }
        let count = self.literal(Value::Integer(low.width.cast_signed()), place);
        let all = i32::from_ne_bytes((u32::MAX >> (32 - low.width)).to_ne_bytes());
        let all = self.literal(Value::Integer(all), place);
        let mut planes = Vec::new();
        for (high, low) in high.planes.into_iter().zip(low.planes) {
            let high = self.push(K::Binary(B::ShiftLeft, high, count), Type::Integer, place);
            // A number with a sign repeats it above.
            let low = self.push(K::Binary(B::BitAnd, low, all), Type::Integer, place);
            planes.push(self.push(K::Binary(B::BitOr, high, low), Type::Integer, place));
        }
        Ok(Sized { planes, width })
    }

    /// Numbers in braces, if they are digital.
    pub fn digital_joined(&mut self, node: Node<'t>) -> Outcome<Option<ExpressionId>> {
        Ok(self.sized(node, false)?.map(|own| own.planes[0]))
    }

    /// `~q` as a condition looks at the bits of `q` alone.
    pub fn digital_condition(&mut self, node: Node<'t>) -> Outcome<Option<ExpressionId>> {
        let mut inner = node;
        while inner.kind() == Kind::Paren {
            let Some(next) = inner.expressions().next() else { break };
            inner = next;
        }
        if inner.kind() != Kind::Unary {
            return Ok(None);
        }
        self.digital_joined(inner)
    }

    /// `|q`, `&q` and `^q`
    pub fn digital_reduction(
        &mut self,
        sign: &str,
        operand: Node<'t>,
    ) -> Outcome<Option<ExpressionId>> {
        if matches!(sign, "^" | "~^" | "^~") {
            return self.digital_parity(operand, sign == "^");
        }
        let (operator, any) = match sign {
            "|" => (B::NotEqual, true),
            "~|" => (B::Equal, true),
            "&" => (B::Equal, false),
            "~&" => (B::NotEqual, false),
            _ => return Ok(None),
        };
        let Some(own) = self.sized(operand, false)? else { return Ok(None) };
        let place = operand.place();
        let all = i32::from_ne_bytes((u32::MAX >> (32 - own.width)).to_ne_bytes());
        let all = self.literal(Value::Integer(all), place);
        // A number with a sign repeats it above.
        let bits = self.push(K::Binary(B::BitAnd, own.planes[0], all), Type::Integer, place);
        let other = if any { self.literal(Value::Integer(0), place) } else { all };
        Ok(Some(self.push(K::Binary(operator, bits, other), Type::Integer, place)))
    }

    /// Whether the number of ones in a digital value is odd, or even.
    fn digital_parity(&mut self, operand: Node<'t>, odd: bool) -> Outcome<Option<ExpressionId>> {
        let Some(own) = self.sized(operand, false)? else { return Ok(None) };
        let place = operand.place();
        let whole = |unit: &mut Self, operator, a, b| {
            unit.push(K::Binary(operator, a, b), Type::Integer, place)
        };
        let all = i32::from_ne_bytes((u32::MAX >> (32 - own.width)).to_ne_bytes());
        let all = self.literal(Value::Integer(all), place);
        let mut bits = whole(self, B::BitAnd, own.planes[0], all);
        // Each round adds the upper half of the bits to the lower one.
        for half in [16, 8, 4, 2, 1].into_iter().filter(|half| *half < own.width) {
            let count = self.literal(Value::Integer(half.cast_signed()), place);
            let upper = whole(self, B::ShiftRight, bits, count);
            bits = whole(self, B::BitXor, bits, upper);
        }
        let one = self.literal(Value::Integer(1), place);
        let last = whole(self, B::BitAnd, bits, one);
        let wanted = self.literal(Value::Integer(i32::from(odd)), place);
        Ok(Some(whole(self, B::Equal, last, wanted)))
    }

    /// The value and the unknown bits of one side of `===`.
    fn sides(&mut self, node: Node<'t>) -> Outcome<Vec<ExpressionId>> {
        if let Some(own) = self.sized(node, true)? {
            return Ok(own.planes);
        }
        let value = self.expression(node)?;
        let zero = self.literal(Value::Integer(0), node.place());
        Ok(vec![value, zero, zero])
    }

    /// `a === b`, also in `case`. With `casex` and `casez`, some of the
    /// unknown bits count as equal.
    fn identical(
        &mut self,
        a: Node<'t>,
        b: Node<'t>,
        free: (bool, bool),
        place: Place,
    ) -> Outcome<ExpressionId> {
        let (left, right) = (self.sides(a)?, self.sides(b)?);
        let (x, y) = self.unify(left[0], right[0])?;
        if self.ty(x) != Type::Integer {
            return Ok(self.push(K::Binary(B::Equal, x, y), Type::Integer, place));
        }
        let whole = |unit: &mut Self, operator, a, b| {
            unit.push(K::Binary(operator, a, b), Type::Integer, place)
        };
        let mut differ = whole(self, B::BitXor, x, y);
        for plane in 1..3 {
            let other = whole(self, B::BitXor, left[plane], right[plane]);
            differ = whole(self, B::BitOr, differ, other);
        }
        for (plane, free) in [(1, free.0), (2, free.1)] {
            if free {
                let either = whole(self, B::BitOr, left[plane], right[plane]);
                let kind = K::Unary(super::UnaryOperator::BitNot, either);
                let rest = self.push(kind, Type::Integer, place);
                differ = whole(self, B::BitAnd, differ, rest);
            }
        }
        let zero = self.literal(Value::Integer(0), place);
        Ok(self.push(K::Binary(B::Equal, differ, zero), Type::Integer, place))
    }

    /// `===` and `!==`
    pub fn case_equality(
        &mut self,
        a: Node<'t>,
        b: Node<'t>,
        equal: bool,
    ) -> Outcome<ExpressionId> {
        let place = Place { first: a.place().first, last: b.place().last };
        let same = self.identical(a, b, (false, false), place)?;
        if equal {
            return Ok(same);
        }
        let kind = K::Unary(super::UnaryOperator::Not, same);
        Ok(self.push(kind, Type::Integer, place))
    }

    /// Whether a `case` has to look at unknown bits.
    pub fn is_digital_case(&mut self, node: Node<'t>) -> bool {
        if self.session.mixed.borrow().is_none() {
            return false;
        }
        if !node.has("case") {
            return true;
        }
        let labels = node.all(Kind::CaseItem).flat_map(Node::expressions);
        let mut all = node.expressions().take(1).chain(labels);
        all.any(|value| {
            let mut waiting = vec![value];
            while let Some(node) = waiting.pop() {
                match node.kind() {
                    Kind::Paren | Kind::Concat => waiting.extend(node.expressions()),
                    Kind::Name => {
                        let (root, parts) = segments(node);
                        let mark = self.session.saved();
                        let found = self.digital_item(root, &parts);
                        self.session.restore(mark);
                        if matches!(found, Ok(Some(_))) {
                            return true;
                        }
                    }
                    Kind::Number => {
                        let bits = crate::digital::sized_number(node);
                        if bits.is_some_and(|bits| {
                            (0..bits.width())
                                .map(|index| bits.get(index))
                                .any(|bit| matches!(bit, Bit::X | Bit::Z))
                        }) {
                            return true;
                        }
                    }
                    _ => {}
                }
            }
            false
        })
    }

    /// A `case` over digital values.
    pub fn digital_case(&mut self, node: Node<'t>, list: &mut Vec<Statement>) -> Outcome {
        let Some(value) = node.expressions().next() else { return Err(Reported) };
        let free = (node.has("casex"), node.has("casex") || node.has("casez"));
        let mut arms = Vec::new();
        let mut default = None;
        for item in node.all(Kind::CaseItem) {
            if item.has("default") {
                if default.replace(item).is_some() {
                    let message = "`case` can have one `default` only";
                    return Err(self.error(item.place(), "duplicate-value", message));
                }
                continue;
            }
            let mut condition = None;
            for label in item.expressions() {
                let same = self.identical(value, label, free, label.place())?;
                condition = Some(match condition {
                    None => same,
                    Some(before) => {
                        let kind = K::Binary(B::Or, before, same);
                        self.push(kind, Type::Integer, label.place())
                    }
                });
            }
            let Some(condition) = condition else { continue };
            let context = Context { condition: Variability::Varying, ..self.context };
            let mut inner = Vec::new();
            if let Some(statement) = body(item) {
                self.with(context, |unit| unit.statement(statement, &mut inner))?;
            }
            arms.push((condition, inner));
        }
        let context = Context { condition: Variability::Varying, ..self.context };
        let mut otherwise = Vec::new();
        if let Some(statement) = default.and_then(body) {
            self.with(context, |unit| unit.statement(statement, &mut otherwise))?;
        }
        if arms.is_empty() {
            list.append(&mut otherwise);
        } else {
            list.push(Statement { kind: S::If(arms, otherwise), place: node.place() });
        }
        Ok(())
    }

    // --- Events

    /// An event of the digital part, or nothing if this is an analog one.
    pub fn digital_event(&mut self, node: Node<'t>) -> Outcome<Option<Event>> {
        let Some(info) = self.mixed() else { return Ok(None) };
        let digital = match node.kind() {
            Kind::StepEvent => false,
            Kind::Name => {
                let (root, parts) = segments(node);
                self.digital_item(root, &parts)?.is_some()
            }
            Kind::Call => {
                let first = node.leaves().next().map_or("", Leaf::raw);
                !matches!(first, "cross" | "above" | "timer" | "absdelta")
            }
            _ => true,
        };
        if !digital {
            return Ok(None);
        }
        // The variables of loops have values only here.
        let mut genvars: Vec<(&'t str, i64, Place)> = Vec::new();
        let mut scope = Some(self.scope);
        while let Some(index) = scope {
            for (name, (symbol, place)) in &self.scopes[index].symbols {
                if let Symbol::Genvar(Some(value)) = symbol
                    && !genvars.iter().any(|(known, ..)| known == name)
                {
                    genvars.push((*name, i64::from(*value), *place));
                }
            }
            scope = self.scopes[index].parent;
        }
        genvars.sort_unstable_by_key(|(name, ..)| *name);
        let mut counts = info.counts.borrow_mut();
        counts.push(Count {
            module: self.path.clone(),
            prefix: self.block_prefix(),
            node,
            genvars,
        });
        Ok(Some(Event::Digital(to_u32(counts.len() - 1))))
    }

    /// The names of the generated blocks around the present scope.
    fn block_prefix(&self) -> String {
        let Some(info) = self.mixed() else { return String::new() };
        let mut scope = Some(self.scope);
        while let Some(index) = scope {
            let prefix = &self.scopes[index].prefix;
            let path = format!("{}.{prefix}", self.path);
            if info.blocks.contains(path.trim_end_matches('.')) {
                return prefix.clone();
            }
            scope = self.scopes[index].parent;
        }
        String::new()
    }

    // --- What the digital part reads

    /// Calculates what digital code of this module reads, after everything
    /// else.
    pub fn seen_by_digital(&mut self) {
        let Some(info) = self.mixed() else { return };
        for (index, seen) in info.seen.iter().enumerate() {
            if seen.module != self.path {
                continue;
            }
            let wanted = &seen.prefix;
            let scope = self.scopes.iter().position(|scope| scope.prefix == *wanted).unwrap_or(0);
            let context = Context {
                region: Region::Analog,
                condition: Variability::Constant,
                looping: false,
                breakable: false,
            };
            let name = crate::mixed::hidden_name(seen.event, index);
            let _ = self
                .within(scope, |unit| unit.with(context, |unit| unit.seen_one(seen, name.into())));
        }
    }

    fn seen_one(&mut self, seen: &Seen<'t>, name: std::sync::Arc<str>) -> Outcome {
        let place = seen.node.place();
        let variable = VariableId::new(self.module.body.variables.len());
        let assigned = if seen.event { self.assigned_variable(seen.node)? } else { None };
        let (value, events) = if assigned.is_some() {
            (None, Vec::new())
        } else if seen.event {
            let event = match self.digital_event(seen.node)? {
                Some(event) => event,
                None => self.event(seen.node)?,
            };
            (None, vec![event])
        } else {
            (Some(self.converted(seen.node, Type::Real)?), Vec::new())
        };
        // The variable comes last, so that no declaration is in between.
        let variable = VariableId::new(self.module.body.variables.len().max(variable.index()));
        self.module.body.variables.push(Variable {
            name,
            ty: Type::Real,
            dimensions: Vec::new(),
            initial: vec![Value::Real(0.0)],
            output: true,
            description: None,
            units: None,
            place,
        });
        let target = Target { variable, indices: Vec::new() };
        let kind = if let Some(value) = value {
            S::Assign(target, value)
        } else {
            let old = self.push(K::Variable(variable), Type::Real, place);
            let one = self.literal(Value::Real(1.0), place);
            let sum = self.push(K::Binary(B::Add, old, one), Type::Real, place);
            if let Some(assigned) = assigned {
                let count = Statement { kind: S::Assign(target, sum), place };
                count_assignments(&mut self.module.body.statements, assigned, &count);
                return Ok(());
            }
            S::Event(events, vec![Statement { kind: S::Assign(target, sum), place }])
        };
        self.module.body.statements.push(Statement { kind, place });
        Ok(())
    }

    /// The analog variable for whose assignments digital code waits, or
    /// nothing if it waits for something else.
    fn assigned_variable(&self, node: Node<'t>) -> Outcome<Option<VariableId>> {
        if node.kind() != Kind::Name {
            return Ok(None);
        }
        let first = segments(node).1.first().map(|own| own.name.text());
        let found = first.filter(|_| segments(node).1.len() == 1);
        match found.and_then(|name| self.lookup(name)) {
            Some((Symbol::Variable(variable), _)) => Ok(Some(variable)),
            None if found.is_none() => {
                let message = format!("the variable `{}` is in another module", node.text());
                let help = "wait for it there, and trigger an event of the digital part";
                Err(self.error_help(node.place(), "unsupported", message, help))
            }
            _ => Ok(None),
        }
    }

    // --- Connections

    /// Whether only the digital side connects something.
    pub fn is_digital_connection(&mut self, node: Node<'t>) -> bool {
        if self.session.mixed.borrow().is_none() {
            return false;
        }
        match node.kind() {
            Kind::Concat | Kind::Replicate => {
                node.expressions().any(|part| self.is_digital_connection(part))
            }
            Kind::Name => {
                let (root, parts) = segments(node);
                let simple = simple_name(node).and_then(|name| self.lookup(name.text()));
                match simple {
                    Some((Symbol::Net(_), _)) => false,
                    Some(_) => true,
                    None => !matches!(self.digital_item(root, &parts), Ok(None)),
                }
            }
            _ => true,
        }
    }
}

/// Puts a statement behind each assignment to a variable.
fn count_assignments(list: &mut Vec<Statement>, variable: VariableId, count: &Statement) {
    let mut index = 0;
    while index < list.len() {
        let inner = |list: &mut Vec<Statement>| count_assignments(list, variable, count);
        let found = match &mut list[index].kind {
            S::Assign(target, _) => target.variable == variable,
            S::AssignArray(targets, _) => targets.iter().any(|own| own.variable == variable),
            S::Block(_, body)
            | S::Repeat(_, body)
            | S::While(_, body)
            | S::For(_, _, _, body)
            | S::Event(_, body) => {
                inner(body);
                false
            }
            S::If(arms, otherwise) => {
                for (_, body) in arms {
                    inner(body);
                }
                inner(otherwise);
                false
            }
            S::Case(_, arms, otherwise) => {
                for (_, body) in arms {
                    inner(body);
                }
                inner(otherwise);
                false
            }
            _ => false,
        };
        index += 1;
        if found {
            list.insert(index, count.clone());
            index += 1;
        }
    }
}

/// The bits of one sort as a number.
fn mask(bits: &Bits, wanted: Bit) -> i32 {
    let mut result = 0_u32;
    for (index, bit) in (0..bits.width()).map(|index| bits.get(index)).enumerate() {
        if bit == wanted {
            result |= 1 << index;
        }
    }
    result.cast_signed()
}

/// The node of a module at the end of a converter or connection.
pub(crate) fn end_node(nets: &[Net], nodes: &[ModuleNode], end: &End) -> Option<NodeId> {
    let net = nets.iter().find(|net| *net.name == *end.net)?;
    let node = NodeId::new(net.first.index() + end.element);
    (node.index() < nodes.len()).then_some(node)
}
