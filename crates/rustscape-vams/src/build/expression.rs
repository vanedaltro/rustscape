//! Expressions, which become numbers and entries of the graph.

use std::collections::HashMap;
use std::rc::Rc;

use rustscape_ir::BinaryOp;

use super::Lowering;
use super::frame::Frame;
use super::number::{Num, Truth};
use super::statement::Leave;
use crate::model::{
    BinaryOperator as B, CallArgument, Expression, ExpressionId, ExpressionKind as K, FunctionId,
    MathFunction as M, Target, Type, UnaryOperator, Value,
};
use crate::report::Outcome;
use crate::syntax::Place;

/// Values of expressions that are needed only once.
type Known = HashMap<ExpressionId, Num>;

/// Characters that a text can have.
const LONGEST_TEXT: usize = 1 << 20;

const fn comparison(operator: B) -> Option<BinaryOp> {
    Some(match operator {
        B::Equal => BinaryOp::Equal,
        B::NotEqual => BinaryOp::NotEqual,
        B::Less => BinaryOp::Less,
        B::LessEqual => BinaryOp::LessEqual,
        B::Greater => BinaryOp::Greater,
        B::GreaterEqual => BinaryOp::GreaterEqual,
        _ => return None,
    })
}

impl<'a> Lowering<'a> {
    /// The value of an expression. It is a number or an entry.
    ///
    /// Operands are kept in a list and not found by recursion, so a sum may
    /// have any number of terms. Only the parts of conditions are a new call.
    pub(super) fn value(&mut self, frame: &mut Frame<'a>, id: ExpressionId) -> Outcome<Num> {
        let mut known = Known::new();
        let mut waiting = vec![id];
        while let Some(&next) = waiting.last() {
            if known.contains_key(&next) {
                waiting.pop();
                continue;
            }
            let body = frame.body;
            let expression = &body[next];
            let operands = match &expression.kind {
                K::Conditional(first, ..) | K::Binary(B::And | B::Or, first, _) => vec![*first],
                // These have to look at their arguments themselves.
                K::System(..) | K::Operator(..) | K::Noise(..) | K::Stimulus(_) => Vec::new(),
                kind => kind.operands(),
            };
            let missing: Vec<ExpressionId> =
                operands.into_iter().filter(|operand| !known.contains_key(operand)).collect();
            if missing.is_empty() {
                self.spend(1, expression.place)?;
                waiting.pop();
                let value = self.apply(frame, expression, &known)?;
                let value = self.read(value);
                known.insert(next, value);
            } else {
                // The first one is calculated first.
                waiting.extend(missing.into_iter().rev());
            }
        }
        Ok(known.remove(&id).unwrap_or(Num::Known(0.0)))
    }

    pub(super) fn values(
        &mut self,
        frame: &mut Frame<'a>,
        list: &[ExpressionId],
    ) -> Outcome<Vec<Num>> {
        list.iter().map(|id| self.value(frame, *id)).collect()
    }

    /// Calculates something where a condition holds.
    fn under(
        &mut self,
        frame: &mut Frame<'a>,
        (condition, holds): (Truth, bool),
        id: ExpressionId,
    ) -> Outcome<Num> {
        let mark = self.mark();
        self.assume(condition, holds);
        let before = frame.env.clone();
        let value = self.value(frame, id);
        self.forget(mark);
        let value = value?;
        if condition != Truth::Known(holds) {
            // A function may have changed variables.
            let after = std::mem::replace(&mut frame.env, before);
            let condition = if holds { condition } else { self.not(condition) };
            frame.env = self.merge(condition, &after, &frame.env);
        }
        Ok(value)
    }

    fn apply(
        &mut self,
        frame: &mut Frame<'a>,
        expression: &'a Expression,
        known: &Known,
    ) -> Outcome<Num> {
        let place = expression.place;
        let at = |id: &ExpressionId| known.get(id).copied().unwrap_or(Num::Known(0.0));
        Ok(match &expression.kind {
            K::Literal(value) => self.literal(value),
            K::Parameter(id) => self.literal(&frame.parameters[id.index()].values[0]),
            K::ParameterElement(id, indices) => {
                let parameter = &frame.parameters[id.index()];
                let indices: Vec<Num> = indices.iter().map(at).collect();
                let elements = self.elements(&parameter.dimensions, &indices, place)?;
                let list: Vec<Num> =
                    parameter.values.iter().map(|value| self.literal(value)).collect();
                self.pick(&list, &elements)
            }
            K::SystemParameter(parameter) => Num::Known(self.system().get(*parameter)),
            K::Variable(id) => self.element(frame, id.index(), 0),
            K::VariableElement(id, indices) => {
                let dimensions = &frame.body.variables[id.index()].dimensions;
                let indices: Vec<Num> = indices.iter().map(at).collect();
                let elements = self.elements(dimensions, &indices, place)?;
                let list = Rc::clone(&frame.env[id.index()]);
                self.pick(&list, &elements)
            }
            K::ModuleVariable(id) => {
                let outer = frame.outer.as_ref();
                outer.map_or(Num::Known(0.0), |outer| outer[id.index()][0])
            }
            K::Digital(index, plane) => self.digital_value(*index, *plane, place),
            K::Convert(operand) => {
                self.convert(at(operand), frame.body[*operand].ty, expression.ty, place)
            }
            K::Unary(operator, operand) => {
                let whole = expression.ty == Type::Integer;
                self.apply_unary(*operator, at(operand), whole)
            }
            K::Binary(operator @ (B::And | B::Or), a, b) => {
                self.apply_logic(frame, *operator == B::And, at(a), *b)?
            }
            K::Binary(operator, a, b) => {
                let ty = frame.body[*a].ty;
                self.apply_binary(*operator, ty, (at(a), at(b)), place)?
            }
            K::Conditional(condition, yes, no) => {
                let condition = self.truth(at(condition));
                match self.settled(condition) {
                    Truth::Known(holds) => self.value(frame, if holds { *yes } else { *no })?,
                    condition @ Truth::Id(_) => {
                        let yes = self.under(frame, (condition, true), *yes)?;
                        let no = self.under(frame, (condition, false), *no)?;
                        self.select(condition, yes, no)
                    }
                }
            }
            K::Math(function, operands) => {
                let operand = |index: usize| operands.get(index).map_or(Num::Known(0.0), at);
                self.apply_math(*function, operand(0), operand(1), expression.ty)
            }
            K::Call(function, arguments) => self.call(frame, *function, arguments, known, place)?,
            K::Probe(access) => self.probe(*access, place)?,
            K::Operator(operator, arguments) => {
                self.operator(frame, *operator, arguments, place)?
            }
            K::Derivative(operand, access) => self.derivative(at(operand), *access, place)?,
            K::Noise(function, arguments) => self.noise(frame, *function, arguments, place)?,
            K::Stimulus(arguments) => self.stimulus(frame, arguments, place)?,
            K::Analysis(names) => {
                let truth = self.analysis(names);
                self.number(truth)
            }
            K::System(function, arguments) => {
                self.system_function(frame, *function, arguments, expression)?
            }
            K::Concat(operands) => self.concatenate(1, operands.iter().map(at), place)?,
            K::Replicate(count, operands) => {
                let Some(count) = at(count).known() else {
                    return Err(self.not_known(place, "how often a text is repeated"));
                };
                if count < 0.0 {
                    let message = "a text cannot be repeated less than 0 times";
                    return Err(self.error(place, "invalid-value", message));
                }
                self.concatenate(count_of(count), operands.iter().map(at), place)?
            }
        })
    }

    pub(super) fn literal(&mut self, value: &Value) -> Num {
        let texts = &mut self.texts;
        Num::Known(super::frame::number(value, &mut |text| texts.code(text)))
    }

    /// The present value of an element of a variable.
    fn element(&mut self, frame: &mut Frame<'a>, slot: usize, element: usize) -> Num {
        let value = frame.env[slot][element];
        self.read(value)
    }

    /// The text that a number stands for.
    pub(super) fn text(&self, value: Num) -> Option<&str> {
        self.texts.get(value.known()?)
    }

    fn concatenate(
        &mut self,
        count: usize,
        operands: impl Iterator<Item = Num>,
        place: Place,
    ) -> Outcome<Num> {
        let mut result = String::new();
        for operand in operands {
            let Some(text) = self.text(operand) else {
                return Err(self.not_known(place, "a text that is put together"));
            };
            result += text;
        }
        if result.len().saturating_mul(count) > LONGEST_TEXT {
            return Err(self.error(place, "too-large", "the text is too long"));
        }
        self.spend(text_steps(result.len() * count), place)?;
        Ok(Num::Known(self.texts.code(&result.repeat(count))))
    }

    pub(super) fn convert(&mut self, value: Num, from: Type, to: Type, place: Place) -> Num {
        if (from, to) != (Type::Real, Type::Integer) {
            return value;
        }
        self.demand_whole(value, 0.5, place);
        self.round(value)
    }

    fn apply_unary(&mut self, operator: UnaryOperator, a: Num, whole: bool) -> Num {
        match operator {
            UnaryOperator::Negate if whole => self.whole_negative(a),
            UnaryOperator::Negate => self.unary(rustscape_ir::UnaryOp::Negate, a),
            UnaryOperator::Not => {
                let holds = self.truth(a);
                let turned = self.not(holds);
                self.number(turned)
            }
            UnaryOperator::BitNot => self.bit_not(a),
        }
    }

    fn apply_logic(
        &mut self,
        frame: &mut Frame<'a>,
        and: bool,
        first: Num,
        second: ExpressionId,
    ) -> Outcome<Num> {
        let first = self.truth(first);
        let first = self.settled(first);
        // An operator with a memory has to run even if the result is clear.
        if first == Truth::Known(!and) && !Self::has_memory(frame, second) {
            return Ok(self.number(first));
        }
        let second = self.under(frame, (first, and), second)?;
        let second = self.truth(second);
        let result = if and { self.and(first, second) } else { self.or(first, second) };
        Ok(self.number(result))
    }

    /// Whether an expression has an operator with a memory.
    fn has_memory(frame: &Frame<'a>, id: ExpressionId) -> bool {
        let mut waiting = vec![id];
        while let Some(id) = waiting.pop() {
            let kind = &frame.body[id].kind;
            if matches!(kind, K::Operator(..)) {
                return true;
            }
            waiting.extend(kind.operands());
        }
        false
    }

    fn apply_binary(
        &mut self,
        operator: B,
        ty: Type,
        (a, b): (Num, Num),
        place: Place,
    ) -> Outcome<Num> {
        if let Some(op) = comparison(operator) {
            let truth = if ty == Type::String && !matches!(operator, B::Equal | B::NotEqual) {
                let (Some(a), Some(b)) = (self.text(a), self.text(b)) else {
                    return Err(self.not_known(place, "a text whose order matters"));
                };
                let order = f64::from(a.cmp(b) as i8);
                Truth::Known(rustscape_ir::compare(op, order, 0.0))
            } else {
                self.compare(op, a, b)
            };
            return Ok(self.number(truth));
        }
        if ty != Type::Integer {
            return Ok(self.real_binary(operator, a, b));
        }
        let zero = Num::Known(0.0);
        let divides = match operator {
            B::Divide | B::Remainder => true,
            // One divided by a power of zero.
            B::Power => {
                let negative = self.compare(BinaryOp::Less, b, zero);
                negative != Truth::Known(false)
            }
            _ => false,
        };
        if divides {
            let (divisor, always) = if operator == B::Power {
                (a, self.compare(BinaryOp::GreaterEqual, b, zero))
            } else {
                (b, Truth::Known(false))
            };
            let safe = self.truth(divisor);
            let safe = self.or(always, safe);
            if safe == Truth::Known(false) && self.here() == Truth::YES {
                let message = "a whole number is divided by zero";
                return Err(self.error(place, "invalid-value", message));
            }
            self.demand(safe, "a whole number is divided by zero", place);
        }
        Ok(self.whole_binary(operator, a, b))
    }

    fn apply_math(&mut self, function: M, a: Num, b: Num, ty: Type) -> Num {
        match (function, ty) {
            (M::Abs, Type::Integer) => self.whole_size(a),
            (M::Min | M::Max, Type::Integer) => self.whole_extreme(function, a, b),
            _ => self.math(function, a, b),
        }
    }

    // --- Functions of the module

    fn call(
        &mut self,
        frame: &mut Frame<'a>,
        id: FunctionId,
        arguments: &'a [CallArgument],
        known: &Known,
        place: Place,
    ) -> Outcome<Num> {
        let function = &frame.functions[id.index()];
        let mut own = self.function_frame(frame, id);
        for (argument, given) in function.arguments.iter().zip(arguments) {
            let slot = argument.variable.index();
            let values = match given {
                CallArgument::Input(values) => {
                    values.iter().map(|id| known.get(id).copied()).collect()
                }
                CallArgument::InOut(targets) => {
                    let mut values = Vec::with_capacity(targets.len());
                    for target in targets {
                        let value = self.target_value(frame, target, place)?;
                        let from = frame.body.variables[target.variable.index()].ty;
                        let to = function.body.variables[slot].ty;
                        values.push(Some(self.convert(value, from, to, place)));
                    }
                    values
                }
                CallArgument::Output(_) => continue,
            };
            let values: Vec<Num> =
                values.into_iter().map(|value| value.unwrap_or(Num::Known(0.0))).collect();
            own.env[slot] = Rc::new(values);
        }
        let flow = self.run(&mut own, &function.body.statements)?;
        self.join(&mut own, flow, Leave::Return);
        for (argument, given) in function.arguments.iter().zip(arguments) {
            let (CallArgument::Output(targets) | CallArgument::InOut(targets)) = given else {
                continue;
            };
            let slot = argument.variable.index();
            let values = Rc::clone(&own.env[slot]);
            for (value, target) in values.iter().zip(targets) {
                let to = frame.body.variables[target.variable.index()].ty;
                let value = self.convert(*value, function.body.variables[slot].ty, to, place);
                self.assign(frame, target, value, place)?;
            }
        }
        Ok(own.env[function.result.index()][0])
    }

    /// The variables of a function before it runs.
    pub(super) fn function_frame(&mut self, frame: &Frame<'a>, id: FunctionId) -> Frame<'a> {
        let function = &frame.functions[id.index()];
        Frame {
            body: &function.body,
            parameters: frame.parameters,
            functions: frame.functions,
            env: self.initial_values(&function.body),
            result: Some(function.result),
            outer: None,
        }
    }

    /// The value of something that can also receive one.
    pub(super) fn target_value(
        &mut self,
        frame: &mut Frame<'a>,
        target: &Target,
        place: Place,
    ) -> Outcome<Num> {
        let slot = target.variable.index();
        let indices = self.values(frame, &target.indices)?;
        let elements = self.elements(&frame.body.variables[slot].dimensions, &indices, place)?;
        let list = Rc::clone(&frame.env[slot]);
        Ok(self.pick(&list, &elements))
    }
}

/// The steps that stand for a text, since every one is kept.
pub(super) const fn text_steps(length: usize) -> u64 {
    1 + length as u64 / 16
}

/// A number of repetitions.
fn count_of(value: f64) -> usize {
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "limited before")]
    let count = value.clamp(0.0, f64::from(i32::MAX)) as usize;
    count
}
