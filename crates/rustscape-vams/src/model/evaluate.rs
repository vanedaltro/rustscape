//! Calculation of values that are known before the simulation.
//!
//! Expressions are calculated with a list of waiting operands and not by
//! recursion, so a sum may have any number of terms. Only the chosen operand
//! of a conditional expression is calculated.

use std::collections::{BTreeMap, HashMap};

use super::expression::{
    BinaryOperator as B, Body, CallArgument, Expression, ExpressionId, ExpressionKind,
    MathFunction, Target, UnaryOperator,
};
use super::module::{Function, FunctionId, Parameter};
use super::statement::{Statement, StatementKind};
use super::system::{SystemFunction, SystemValues};
use super::value::{Range, Type, Value};
use crate::syntax::Place;

/// Why a value cannot be calculated: a code, a message and a place.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Failure {
    pub code: &'static str,
    pub message: String,
    pub place: Place,
}

type Calculated<T> = Result<T, Failure>;

/// What expressions can refer to.
pub(crate) struct Evaluator<'e> {
    pub parameters: &'e [Parameter],
    pub functions: &'e dyn Fn(FunctionId) -> Option<&'e Function>,
    pub system: &'e SystemValues,
    /// What `$simparam` gives, by name.
    pub simulator: &'e BTreeMap<String, f64>,
    /// Steps that are left, against loops that never end.
    pub steps: u32,
}

/// Characters that a text can have.
const LONGEST_TEXT: usize = 1 << 20;

/// Characters that are copied or compared in one step.
const CHARACTERS_PER_STEP: usize = 64;

/// Where a function is called.
struct Caller<'c> {
    body: &'c Body,
    known: &'c HashMap<ExpressionId, Value>,
    place: Place,
}

/// The values of the variables of a running function.
type Variables = Vec<Vec<Value>>;

/// How a statement ends.
enum Flow {
    Next,
    Break,
    Continue,
    /// Perhaps with the value of the function.
    Return(Option<Value>),
}

fn failure<T>(place: Place, code: &'static str, message: impl Into<String>) -> Calculated<T> {
    Err(Failure { code, message: message.into(), place })
}

/// The position of an element of an array.
pub(crate) fn position(dimensions: &[Range], indices: &[i32]) -> Option<usize> {
    if dimensions.len() != indices.len() {
        return None;
    }
    let pairs = dimensions.iter().zip(indices);
    pairs
        .into_iter()
        .try_fold(0_usize, |sum, (range, index)| Some(sum * range.len() + range.position(*index)?))
}

impl Evaluator<'_> {
    /// The value of an expression that refers to no variable.
    pub fn value(&mut self, body: &Body, id: ExpressionId) -> Calculated<Value> {
        self.calculate(body, id, &mut Vec::new())
    }

    fn step(&mut self, place: Place) -> Calculated<()> {
        self.take(1, place)
    }

    /// Counts work that takes as long as some steps.
    fn take(&mut self, steps: usize, place: Place) -> Calculated<()> {
        let left = u32::try_from(steps).ok().and_then(|steps| self.steps.checked_sub(steps));
        let Some(left) = left else {
            return failure(place, "endless-loop", "the calculation takes too many steps");
        };
        self.steps = left;
        Ok(())
    }

    fn calculate(
        &mut self,
        body: &Body,
        id: ExpressionId,
        variables: &mut Variables,
    ) -> Calculated<Value> {
        let mut known: HashMap<ExpressionId, Value> = HashMap::new();
        let mut waiting = vec![id];
        while let Some(&next) = waiting.last() {
            self.step(body[next].place)?;
            if known.contains_key(&next) {
                waiting.pop();
                continue;
            }
            let missing = missing(&body[next].kind, &known);
            if missing.is_empty() {
                waiting.pop();
                let value = self.apply(body, next, &known, variables)?;
                known.insert(next, value);
            } else {
                waiting.extend(missing);
            }
        }
        known
            .remove(&id)
            .map_or_else(|| failure(body[id].place, "not-constant", "the value is not known"), Ok)
    }

    /// The value of an expression whose operands are known.
    fn apply(
        &mut self,
        body: &Body,
        id: ExpressionId,
        known: &HashMap<ExpressionId, Value>,
        variables: &mut Variables,
    ) -> Calculated<Value> {
        use ExpressionKind as K;
        let expression: &Expression = &body[id];
        let place = expression.place;
        let value = |id: &ExpressionId| known[id].clone();
        let real = |id: &ExpressionId| known[id].real().unwrap_or(f64::NAN);
        let result = match &expression.kind {
            K::Literal(value) => value.clone(),
            K::Parameter(id) => self.parameters[id.index()].values[0].clone(),
            K::ParameterElement(id, indices) => {
                let parameter = &self.parameters[id.index()];
                let at = element(&parameter.dimensions, indices, known, place)?;
                parameter.values[at].clone()
            }
            K::SystemParameter(parameter) => Value::Real(self.system.get(*parameter)),
            K::Variable(id) => match variables.get(id.index()) {
                Some(values) => values[0].clone(),
                None => return failure(place, "not-constant", "a variable is not constant"),
            },
            K::VariableElement(id, indices) => match variables.get(id.index()) {
                Some(values) => {
                    let dimensions = &body.variables[id.index()].dimensions;
                    values[element(dimensions, indices, known, place)?].clone()
                }
                None => return failure(place, "not-constant", "a variable is not constant"),
            },
            K::Convert(operand) => converted(&known[operand], expression.ty, place)?,
            K::Unary(operator, operand) => unary(*operator, &known[operand]),
            K::Binary(operator, a, b) => {
                // The second operand is missing if the first one decides.
                let first = &known[a];
                if let Value::String(text) = first {
                    self.take(text.len() / CHARACTERS_PER_STEP, place)?;
                }
                binary(*operator, first, known.get(b).unwrap_or(first), place)?
            }
            K::Conditional(condition, then, otherwise) => {
                value(if known[condition].is_true() { then } else { otherwise })
            }
            K::Math(function, operands) => {
                let operands: Vec<&Value> = operands.iter().map(|id| &known[id]).collect();
                math(*function, &operands)
            }
            K::Call(function, arguments) => {
                let caller = Caller { body, known, place };
                return self.call(&caller, *function, arguments, variables);
            }
            K::System(SystemFunction::Clog2, arguments) => {
                let operand = arguments.first().and_then(|a| a.values().first().copied());
                let bits = operand.and_then(|id| known[&id].integer()).unwrap_or(0).cast_unsigned();
                let log = bits.saturating_sub(1).checked_ilog2().map_or(0, |log| log + 1);
                Value::Integer(log.cast_signed())
            }
            K::System(SystemFunction::Rtoi, arguments) => {
                let operand = arguments.first().and_then(|a| a.values().first().copied());
                let number = operand.map_or(0.0, |id| real(&id)).trunc();
                match super::value::round(number) {
                    Some(value) => Value::Integer(value),
                    None => return failure(place, "invalid-value", "the number does not fit"),
                }
            }
            K::System(SystemFunction::Itor, arguments) => {
                let operand = arguments.first().and_then(|a| a.values().first().copied());
                Value::Real(operand.map_or(0.0, |id| real(&id)))
            }
            K::System(SystemFunction::Simparam, arguments) => {
                let mut operands =
                    arguments.iter().filter_map(|a| a.values().first().map(|id| known[id].clone()));
                let Some(Value::String(name)) = operands.next() else {
                    return failure(place, "not-constant", "the name is not known");
                };
                let found = self.simulator.get(&*name).map(|value| Value::Real(*value));
                let Some(value) = found.or_else(|| operands.next()) else {
                    let message = format!("the simulator has no parameter `{name}`");
                    return failure(place, "not-constant", message);
                };
                value
            }
            K::Concat(operands) => self.text(texts(operands, known), 1, place)?,
            K::Replicate(count, operands) => {
                let Ok(count) = usize::try_from(known[count].integer().unwrap_or(0)) else {
                    return failure(
                        place,
                        "invalid-value",
                        "a text cannot be repeated less than 0 times",
                    );
                };
                self.text(texts(operands, known), count, place)?
            }
            _ => return failure(place, "not-constant", "this is not known before the simulation"),
        };
        match result {
            Value::Real(number) if !number.is_finite() => {
                failure(place, "invalid-value", "the result is not a finite number")
            }
            result => Ok(result),
        }
    }

    /// A text that is repeated some times.
    fn text(&mut self, text: String, count: usize, place: Place) -> Calculated<Value> {
        let length = text.len().saturating_mul(count);
        if length > LONGEST_TEXT {
            return failure(place, "too-large", "the text is too long");
        }
        self.take(length / CHARACTERS_PER_STEP, place)?;
        Ok(Value::String(if count == 1 { text } else { text.repeat(count) }.into()))
    }

    /// Runs a function of the module.
    fn call(
        &mut self,
        caller: &Caller<'_>,
        id: FunctionId,
        arguments: &[CallArgument],
        variables: &mut Variables,
    ) -> Calculated<Value> {
        let known = caller.known;
        let place = caller.place;
        let Some(function) = (self.functions)(id) else {
            return failure(place, "not-constant", "the function cannot be calculated");
        };
        let elements: usize = function.body.variables.iter().map(|v| v.initial.len()).sum();
        self.take(elements, place)?;
        let mut own: Variables =
            function.body.variables.iter().map(|variable| variable.initial.clone()).collect();
        for (argument, value) in function.arguments.iter().zip(arguments) {
            let slots = &mut own[argument.variable.index()];
            match value {
                CallArgument::Input(values) => {
                    for (slot, id) in slots.iter_mut().zip(values) {
                        *slot = known[id].clone();
                    }
                }
                CallArgument::InOut(targets) => {
                    for (slot, target) in slots.iter_mut().zip(targets) {
                        let from = place_of(caller.body, variables, target, known, place)?;
                        *slot = converted(from, slot.ty(), place)?;
                    }
                }
                CallArgument::Output(_) => {}
            }
        }
        let flow = self.run(&function.body, &function.body.statements, &mut own)?;
        if let Flow::Return(Some(value)) = flow {
            own[function.result.index()][0] = value;
        }
        for (argument, value) in function.arguments.iter().zip(arguments) {
            if let CallArgument::Output(targets) | CallArgument::InOut(targets) = value {
                let slots = &own[argument.variable.index()];
                for (slot, target) in slots.iter().zip(targets) {
                    let to = place_of(caller.body, variables, target, known, place)?;
                    *to = converted(slot, to.ty(), place)?;
                }
            }
        }
        Ok(own[function.result.index()][0].clone())
    }

    /// Runs statements that only calculate.
    fn run(&mut self, body: &Body, list: &[Statement], own: &mut Variables) -> Calculated<Flow> {
        for statement in list {
            self.step(statement.place)?;
            let flow = self.statement(body, statement, own)?;
            if !matches!(flow, Flow::Next) {
                return Ok(flow);
            }
        }
        Ok(Flow::Next)
    }

    fn assign(
        &mut self,
        body: &Body,
        target: &Target,
        value: Value,
        own: &mut Variables,
    ) -> Calculated<()> {
        let mut known = HashMap::new();
        for index in &target.indices {
            known.insert(*index, self.calculate(body, *index, own)?);
        }
        let place =
            target.indices.first().map_or(Place { first: 0, last: 0 }, |id| body[*id].place);
        *place_of(body, own, target, &known, place)? = value;
        Ok(())
    }

    fn statement(
        &mut self,
        body: &Body,
        statement: &Statement,
        own: &mut Variables,
    ) -> Calculated<Flow> {
        use StatementKind as S;
        match &statement.kind {
            S::Block(_, list) => return self.run(body, list, own),
            S::Assign(target, value) => {
                let value = self.calculate(body, *value, own)?;
                self.assign(body, target, value, own)?;
            }
            S::AssignArray(targets, values) => {
                let mut calculated = Vec::with_capacity(values.len());
                for value in values {
                    calculated.push(self.calculate(body, *value, own)?);
                }
                for (target, value) in targets.iter().zip(calculated) {
                    self.assign(body, target, value, own)?;
                }
            }
            S::If(arms, otherwise) => {
                for (condition, list) in arms {
                    if self.calculate(body, *condition, own)?.is_true() {
                        return self.run(body, list, own);
                    }
                }
                return self.run(body, otherwise, own);
            }
            S::Case(value, items, otherwise) => {
                let value = self.calculate(body, *value, own)?;
                for (labels, list) in items {
                    for label in labels {
                        if self.calculate(body, *label, own)? == value {
                            return self.run(body, list, own);
                        }
                    }
                }
                return self.run(body, otherwise, own);
            }
            S::Repeat(count, list) => {
                let count = self.calculate(body, *count, own)?.integer().unwrap_or(0);
                for _ in 0..count {
                    if let Some(flow) = self.pass(body, list, own, statement.place)? {
                        return Ok(flow);
                    }
                }
            }
            S::While(condition, list) => {
                while self.calculate(body, *condition, own)?.is_true() {
                    if let Some(flow) = self.pass(body, list, own, statement.place)? {
                        return Ok(flow);
                    }
                }
            }
            S::For(first, condition, next, list) => {
                self.statement(body, first, own)?;
                while self.calculate(body, *condition, own)?.is_true() {
                    if let Some(flow) = self.pass(body, list, own, statement.place)? {
                        return Ok(flow);
                    }
                    self.statement(body, next, own)?;
                }
            }
            S::Break => return Ok(Flow::Break),
            S::Continue => return Ok(Flow::Continue),
            S::Return(value) => {
                let value = value.map(|value| self.calculate(body, value, own)).transpose()?;
                return Ok(Flow::Return(value));
            }
            // Messages belong to the simulation.
            S::Task(..) => {}
            _ => return failure(statement.place, "not-constant", "this needs a simulation"),
        }
        Ok(Flow::Next)
    }

    /// One pass of a loop. Returns how the loop ends, if it does.
    fn pass(
        &mut self,
        body: &Body,
        list: &[Statement],
        own: &mut Variables,
        place: Place,
    ) -> Calculated<Option<Flow>> {
        self.step(place)?;
        Ok(match self.run(body, list, own)? {
            Flow::Break => Some(Flow::Next),
            Flow::Return(value) => Some(Flow::Return(value)),
            Flow::Next | Flow::Continue => None,
        })
    }
}

/// The operands that must be calculated before an expression.
fn missing(kind: &ExpressionKind, known: &HashMap<ExpressionId, Value>) -> Vec<ExpressionId> {
    use ExpressionKind as K;
    let operands = match kind {
        K::Conditional(condition, then, otherwise) => match known.get(condition) {
            None => vec![*condition],
            Some(value) => vec![if value.is_true() { *then } else { *otherwise }],
        },
        // The second operand can protect itself with the first.
        K::Binary(operator @ (B::And | B::Or), a, b) => match known.get(a) {
            None => vec![*a],
            Some(value) if value.is_true() == (*operator == B::And) => vec![*b],
            Some(_) => Vec::new(),
        },
        kind => kind.operands(),
    };
    operands.into_iter().filter(|operand| !known.contains_key(operand)).collect()
}

fn element(
    dimensions: &[Range],
    indices: &[ExpressionId],
    known: &HashMap<ExpressionId, Value>,
    place: Place,
) -> Calculated<usize> {
    let numbers: Vec<i32> = indices.iter().map(|id| known[id].integer().unwrap_or(0)).collect();
    match position(dimensions, &numbers) {
        Some(at) => Ok(at),
        None => failure(place, "index-range", "the index is out of range"),
    }
}

fn converted(value: &Value, ty: Type, place: Place) -> Calculated<Value> {
    let result = value.convert(ty);
    result.map_or_else(
        || failure(place, "invalid-value", format!("{value} does not fit into 32 bits")),
        Ok,
    )
}

fn place_of<'v>(
    body: &Body,
    variables: &'v mut Variables,
    target: &Target,
    known: &HashMap<ExpressionId, Value>,
    place: Place,
) -> Calculated<&'v mut Value> {
    let Some(values) = variables.get_mut(target.variable.index()) else {
        return failure(place, "not-constant", "a variable is not constant");
    };
    if target.indices.is_empty() {
        return Ok(&mut values[0]);
    }
    let dimensions = &body.variables[target.variable.index()].dimensions;
    Ok(&mut values[element(dimensions, &target.indices, known, place)?])
}

fn texts(operands: &[ExpressionId], known: &HashMap<ExpressionId, Value>) -> String {
    let text = |id: &ExpressionId| match &known[id] {
        Value::String(text) => text.to_string(),
        other => other.to_string(),
    };
    operands.iter().map(text).collect()
}

fn unary(operator: UnaryOperator, operand: &Value) -> Value {
    match (operator, operand) {
        (UnaryOperator::Negate, Value::Integer(value)) => Value::Integer(value.wrapping_neg()),
        (UnaryOperator::Negate, other) => Value::Real(-other.real().unwrap_or(f64::NAN)),
        (UnaryOperator::Not, other) => Value::Integer(i32::from(!other.is_true())),
        (UnaryOperator::BitNot, other) => Value::Integer(!other.integer().unwrap_or(0)),
    }
}

fn binary(operator: B, a: &Value, b: &Value, place: Place) -> Calculated<Value> {
    if let B::And | B::Or = operator {
        let (a, b) = (a.is_true(), b);
        let result = if operator == B::And { a && b.is_true() } else { a || b.is_true() };
        return Ok(Value::Integer(result.into()));
    }
    let ordering = match (a, b) {
        (Value::String(a), Value::String(b)) => Some(a.cmp(b)),
        (Value::Integer(a), Value::Integer(b)) => Some(a.cmp(b)),
        _ => a.real().zip(b.real()).and_then(|(a, b)| a.partial_cmp(&b)),
    };
    let compared = match operator {
        B::Equal => Some(ordering.is_some_and(std::cmp::Ordering::is_eq)),
        B::NotEqual => Some(ordering.is_none_or(std::cmp::Ordering::is_ne)),
        B::Less => Some(ordering.is_some_and(std::cmp::Ordering::is_lt)),
        B::LessEqual => Some(ordering.is_some_and(std::cmp::Ordering::is_le)),
        B::Greater => Some(ordering.is_some_and(std::cmp::Ordering::is_gt)),
        B::GreaterEqual => Some(ordering.is_some_and(std::cmp::Ordering::is_ge)),
        _ => None,
    };
    if let Some(result) = compared {
        return Ok(Value::Integer(result.into()));
    }
    if let (Value::Integer(a), Value::Integer(b)) = (a, b) {
        return match integers(operator, *a, *b) {
            Some(value) => Ok(Value::Integer(value)),
            None => failure(place, "invalid-value", "a whole number is divided by zero"),
        };
    }
    let (a, b) = (a.real().unwrap_or(f64::NAN), b.real().unwrap_or(f64::NAN));
    Ok(Value::Real(match operator {
        B::Add => a + b,
        B::Subtract => a - b,
        B::Multiply => a * b,
        B::Divide => a / b,
        B::Remainder => a % b,
        B::Power => a.powf(b),
        _ => f64::NAN,
    }))
}

/// Whole numbers of 32 bits, which start again at the other end when a result
/// is too large. Nothing for a division by zero.
fn integers(operator: B, a: i32, b: i32) -> Option<i32> {
    let shift = u32::try_from(b).unwrap_or(u32::MAX);
    Some(match operator {
        B::Add => a.wrapping_add(b),
        B::Subtract => a.wrapping_sub(b),
        B::Multiply => a.wrapping_mul(b),
        B::Divide if b != 0 => a.wrapping_div(b),
        B::Remainder if b != 0 => a.wrapping_rem(b),
        B::Power => match (a, u32::try_from(b)) {
            (_, Ok(exponent)) => a.wrapping_pow(exponent),
            (0, Err(_)) => return None,
            (1, Err(_)) => 1,
            (-1, Err(_)) => 1 - 2 * (b & 1),
            (_, Err(_)) => 0,
        },
        B::BitAnd => a & b,
        B::BitOr => a | b,
        B::BitXor => a ^ b,
        B::BitXnor => !(a ^ b),
        B::ShiftLeft => a.checked_shl(shift).unwrap_or(0),
        B::ShiftRight => a.cast_unsigned().checked_shr(shift).unwrap_or(0).cast_signed(),
        _ => return None,
    })
}

fn math(function: MathFunction, operands: &[&Value]) -> Value {
    use MathFunction as M;
    if let [Value::Integer(a)] = operands
        && function == M::Abs
    {
        return Value::Integer(a.wrapping_abs());
    }
    if let [Value::Integer(a), Value::Integer(b)] = operands {
        match function {
            M::Min => return Value::Integer(*a.min(b)),
            M::Max => return Value::Integer(*a.max(b)),
            _ => {}
        }
    }
    let at = |index: usize| operands.get(index).and_then(|v| v.real()).unwrap_or(f64::NAN);
    let (x, y) = (at(0), at(1));
    Value::Real(match function {
        M::Ln => x.ln(),
        M::Ln1p => x.ln_1p(),
        M::Log => x.log10(),
        M::Exp => x.exp(),
        M::Expm1 => x.exp_m1(),
        M::Sqrt => x.sqrt(),
        M::Min => x.min(y),
        M::Max => x.max(y),
        M::Abs => x.abs(),
        M::Pow => x.powf(y),
        M::Floor => x.floor(),
        M::Ceil => x.ceil(),
        M::Sin => x.sin(),
        M::Cos => x.cos(),
        M::Tan => x.tan(),
        M::Asin => x.asin(),
        M::Acos => x.acos(),
        M::Atan => x.atan(),
        M::Atan2 => x.atan2(y),
        M::Hypot => x.hypot(y),
        M::Sinh => x.sinh(),
        M::Cosh => x.cosh(),
        M::Tanh => x.tanh(),
        M::Asinh => x.asinh(),
        M::Acosh => x.acosh(),
        M::Atanh => x.atanh(),
    })
}
