//! Operators that remember the past, for quantities that alternate.

use rustscape_ir::{
    BinaryOp, Equation, ExprId, Initial, Operator, OperatorInstance, Priority, Shape, UnaryOp,
    Variable, VariableId,
};

use super::Parts;
use super::build::Builder;
use super::value::{Pair, Problem, Value};

impl Builder<'_> {
    /// Copies an operator, or writes it as equations if its result alternates.
    /// Returns a problem in words if it has no form for amplitudes.
    pub(super) fn operator(
        &mut self,
        instance: &OperatorInstance,
        parts: Parts,
    ) -> Result<(), &'static str> {
        if parts.wave {
            return self.alternating(instance, parts);
        }
        let mut operator = instance.operator.clone();
        let linear = match &mut operator {
            Operator::Integral { input, .. }
            | Operator::Delay { input, .. }
            | Operator::MovingIntegral { input, .. } => Some(input),
            _ => None,
        };
        if let Some(input) = linear {
            // These only pass on a pulsation, which is neglected everywhere.
            let value = self.rewriter.value(self.source.elements(*input)[0]);
            let steady = Parts { steady: true, ..Parts::default() };
            *input = self.rewriter.balance(&value, steady)[0];
        }
        for place in places(&mut operator) {
            let own = self.source.elements(*place)[0];
            *place = self.rewriter.ordinary(own, Problem::Nonlinear);
        }
        if let Operator::Integral { input, .. } = &mut operator
            && parts.rate != 0.0
        {
            // The angle without its even rotation.
            let rate = self.rewriter.graph.constant(parts.rate);
            *input = self.rewriter.binary(BinaryOp::Subtract, *input, rate);
        }
        let output = self.image(instance.output).steady.unwrap_or(instance.output);
        let origin = instance.origin.clone();
        self.operators.push(OperatorInstance { operator, output, origin });
        Ok(())
    }

    fn alternating(
        &mut self,
        instance: &OperatorInstance,
        parts: Parts,
    ) -> Result<(), &'static str> {
        let single = |own: &Self, id: ExprId| own.source.elements(id)[0];
        match &instance.operator {
            Operator::Integral { input, initial, reset } => {
                if reset.is_some() {
                    return Err("an integral that starts again");
                }
                let input = single(self, *input);
                let input = self.rewriter.value(input);
                let initial = self.rewriter.ordinary(single(self, *initial), Problem::Nonlinear);
                self.start(instance.output, initial, Priority::High);
                self.integrate(instance, instance.output, &input, parts);
            }
            Operator::Delay { input, delay, maximum, history } => {
                let input = single(self, *input);
                let input = self.rewriter.value(input);
                let mut plain = |id: ExprId| {
                    self.rewriter.ordinary(self.source.elements(id)[0], Problem::Nonlinear)
                };
                let delay = plain(*delay);
                let maximum = maximum.map(&mut plain);
                let history = history.map(|id| self.rewriter.value(self.source.elements(id)[0]));
                if history.as_ref().is_some_and(|own| own.steady.is_some() && !parts.steady) {
                    return Err("a delay whose history does not alternate");
                }
                self.delay(instance, &input, (delay, maximum), history.as_ref(), parts);
            }
            Operator::MovingIntegral { input, window } => {
                let input = single(self, *input);
                let input = self.rewriter.value(input);
                let window = self.rewriter.ordinary(single(self, *window), Problem::Nonlinear);
                self.moving_integral(instance, &input, window, parts);
            }
            _ => return Err("a change of shape"),
        }
        Ok(())
    }

    /// Adds a variable for a part of an operator.
    fn helper(&mut self, like: VariableId, what: &str) -> VariableId {
        let own = &self.source.model.variables[like.index()];
        let name = format!("{}#{what}", own.name);
        let variable = Variable { name, initial: None, bounds: None, ..own.clone() };
        self.add_variable(variable, None)
    }

    fn atom(&mut self, id: VariableId) -> ExprId {
        self.rewriter.graph.variable(id, Shape::SCALAR)
    }

    fn equate(&mut self, instance: &OperatorInstance, a: ExprId, b: ExprId) {
        let residual = self.rewriter.graph.binary(BinaryOp::Subtract, a, b);
        let name = &self.source.model.variables[instance.output.index()].name;
        let owner = name.rsplit_once('.').map_or("", |(owner, _)| owner).to_owned();
        let origin = instance.origin.clone();
        self.equations.push(Equation { owner, residual, origin });
    }

    /// `der(output) == input` for every part.
    fn integrate(
        &mut self,
        instance: &OperatorInstance,
        output: VariableId,
        input: &Value,
        parts: Parts,
    ) {
        let image = self.image(output);
        let input = self.rewriter.balance(input, parts);
        let mut at = 0;
        if let Some(id) = image.steady {
            let own = self.atom(id);
            let rate = self.rewriter.graph.derivative(own);
            self.equate(instance, rate, input[0]);
            at = 1;
        }
        if let Some(pair) = image.wave {
            self.integrate_wave(instance, pair, (input[at], input[at + 1]));
        }
    }

    /// `dX/dt + j w X = U`.
    fn integrate_wave(
        &mut self,
        instance: &OperatorInstance,
        output: (VariableId, VariableId),
        input: Pair,
    ) {
        let (re, im) = (self.atom(output.0), self.atom(output.1));
        let speed = self.rewriter.graph.constant(self.speed);
        let turned = [
            self.rewriter.graph.binary(BinaryOp::Multiply, speed, im),
            self.rewriter.graph.binary(BinaryOp::Multiply, speed, re),
        ];
        let rate = self.rewriter.graph.derivative(re);
        let left = self.rewriter.graph.binary(BinaryOp::Subtract, rate, turned[0]);
        self.equate(instance, left, input.0);
        let rate = self.rewriter.graph.derivative(im);
        let left = self.rewriter.graph.binary(BinaryOp::Add, rate, turned[1]);
        self.equate(instance, left, input.1);
    }

    /// Delays an amplitude, and turns it back by the angle of the delay.
    fn delayed(
        &mut self,
        instance: &OperatorInstance,
        input: Pair,
        (delay, maximum): (ExprId, Option<ExprId>),
        history: Option<Pair>,
    ) -> Pair {
        let mut past = Vec::new();
        let histories = [history.map(|own| own.0), history.map(|own| own.1)];
        for ((input, history), what) in
            [input.0, input.1].into_iter().zip(histories).zip(["re", "im"])
        {
            let output = self.helper(instance.output, &format!("past.{what}"));
            let operator = Operator::Delay { input, delay, maximum, history };
            let origin = instance.origin.clone();
            self.operators.push(OperatorInstance { operator, output, origin });
            past.push(self.atom(output));
        }
        let speed = self.rewriter.graph.constant(self.speed);
        let angle = self.rewriter.binary(BinaryOp::Multiply, speed, delay);
        let cosine = self.rewriter.graph.unary(UnaryOp::Cos, angle);
        let sine = self.rewriter.graph.unary(UnaryOp::Sin, angle);
        self.rewriter.complex((past[0], past[1]), (cosine, sine), true)
    }

    fn delay(
        &mut self,
        instance: &OperatorInstance,
        input: &Value,
        times: (ExprId, Option<ExprId>),
        history: Option<&Value>,
        parts: Parts,
    ) {
        let image = self.image(instance.output);
        let input = self.rewriter.balance(input, parts);
        let history = history.map(|own| self.rewriter.balance(own, parts));
        let mut at = 0;
        if let Some(output) = image.steady {
            let history = history.as_ref().map(|list| list[0]);
            let (delay, maximum) = times;
            let operator = Operator::Delay { input: input[0], delay, maximum, history };
            let origin = instance.origin.clone();
            self.operators.push(OperatorInstance { operator, output, origin });
            at = 1;
        }
        if let Some((re, im)) = image.wave {
            let history = history.map(|list| (list[at], list[at + 1]));
            let made = self.delayed(instance, (input[at], input[at + 1]), times, history);
            let (re, im) = (self.atom(re), self.atom(im));
            self.equate(instance, re, made.0);
            self.equate(instance, im, made.1);
        }
    }

    /// The integral since the start, minus what it was a window ago.
    fn moving_integral(
        &mut self,
        instance: &OperatorInstance,
        input: &Value,
        window: ExprId,
        parts: Parts,
    ) {
        let image = self.image(instance.output);
        let input = self.rewriter.balance(input, parts);
        let mut at = 0;
        if let Some(output) = image.steady {
            let operator = Operator::MovingIntegral { input: input[0], window };
            let origin = instance.origin.clone();
            self.operators.push(OperatorInstance { operator, output, origin });
            at = 1;
        }
        let Some((re, im)) = image.wave else { return };
        let sum = (self.helper(instance.output, "sum.re"), self.helper(instance.output, "sum.im"));
        let zero = self.rewriter.zero();
        for id in [sum.0, sum.1] {
            self.variables[id.index()].initial =
                Some(Initial { value: zero, priority: Priority::High });
        }
        self.integrate_wave(instance, sum, (input[at], input[at + 1]));
        let own = (self.atom(sum.0), self.atom(sum.1));
        let past = self.delayed(instance, own, (window, None), Some((zero, zero)));
        for (output, own, past) in [(re, own.0, past.0), (im, own.1, past.1)] {
            let output = self.atom(output);
            let rest = self.rewriter.graph.binary(BinaryOp::Subtract, own, past);
            self.equate(instance, output, rest);
        }
    }
}

/// The expressions of an operator that must not alternate or pulsate.
fn places(operator: &mut Operator<ExprId>) -> Vec<&mut ExprId> {
    match operator {
        Operator::Integral { initial, reset, .. } => {
            std::iter::once(initial).chain(reset.as_mut()).collect()
        }
        Operator::Delay { delay, maximum, history, .. } => {
            let optional = [maximum.as_mut(), history.as_mut()];
            std::iter::once(delay).chain(optional.into_iter().flatten()).collect()
        }
        Operator::MovingIntegral { window, .. } => vec![window],
        Operator::Transition { input, delay, rise, fall } => vec![input, delay, rise, fall],
        Operator::Slew { input, rise, fall } => vec![input, rise, fall],
        Operator::LastCrossing { input, .. } => vec![input],
        // These have become equations.
        Operator::Laplace { .. } => Vec::new(),
    }
}
