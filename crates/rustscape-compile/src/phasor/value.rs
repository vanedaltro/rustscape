//! Arithmetic with sums of harmonics.
//!
//! A value is the sum of the real parts of `c[k] exp(j k a)`, where the angle
//! `a` is that of the network minus a quarter turn. So `c[1] = re + j im`
//! stands for `re sin(w t) + im cos(w t)`.

use std::collections::{BTreeMap, HashMap};

use rustscape_ir::{BinaryOp, ExprId, Graph, Op, Shape, UnaryOp, VariableId};

use super::Parts;
use super::source::{Source, Use};
use super::support::small_power;
use super::turning::{Turning, Wave, angle};
use crate::fold::{binary, negate, scale, simplify};

/// The real and imaginary part of an amplitude.
pub(super) type Pair = (ExprId, ExprId);

/// The highest harmonic that products can reach.
const HIGHEST: u32 = 8;

/// The variables that stand for one of the original model.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Image {
    pub steady: Option<VariableId>,
    pub wave: Option<(VariableId, VariableId)>,
    /// How fast it grows on top of the first.
    pub rate: f64,
    pub shape: Option<Shape>,
}

/// A sum of harmonics. What is not there is zero.
#[derive(Debug, Clone, Default)]
pub(super) struct Value {
    /// A part that grows evenly with time, per second.
    pub turn: f64,
    pub steady: Option<ExprId>,
    pub waves: BTreeMap<u32, Pair>,
    /// Pulsation with twice the frequency that variables have although their
    /// equations neglect it.
    pub hidden: Option<Pair>,
    /// Sum of the squares of all pulsations that were added up, including
    /// those that cancel each other.
    pub squares: Option<ExprId>,
    /// Whether there may be a pulsation whose size is not known.
    pub unsure: bool,
}

impl Value {
    fn pulsates(&self) -> bool {
        self.hidden.is_some() || self.unsure
    }
}

/// A mean value that is used although it pulsates.
#[derive(Debug, Clone, Copy)]
pub(super) struct Ripple {
    /// What the pulsation is compared with.
    pub mean: ExprId,
    pub pair: Pair,
    /// See [`Value::squares`].
    pub squares: ExprId,
}

/// The pulsation of a variable.
#[derive(Debug, Clone, Copy)]
pub(super) enum Hidden {
    Nothing,
    Known { pair: Pair, squares: ExprId },
    Unsure,
}

/// Why an expression has no amplitudes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Problem {
    /// A condition depends on something that alternates.
    Switching,
    /// A function of something that alternates is not linear.
    Nonlinear,
    /// An event reads something that alternates.
    Reading,
}

/// Rewrites expressions of the source.
pub(super) struct Rewriter<'a> {
    pub source: &'a Source,
    pub turning: &'a Turning,
    pub graph: Graph,
    pub images: Vec<Image>,
    known: HashMap<ExprId, Value>,
    /// What went wrong since this was last emptied.
    pub problems: Vec<Problem>,
    /// Mean values that a function uses although they pulsate.
    pub ripples: Vec<Ripple>,
    /// Whether something uses a mean value that may pulsate by an unknown size.
    pub unsure: bool,
    /// The pulsation of elements of variables and, if marked, of their rates.
    pub hidden: HashMap<(VariableId, u32, bool), Hidden>,
}

/// Which problem it is if the operand of an operation alternates.
fn problem_of(op: &Op) -> Problem {
    match op {
        Op::Unary(UnaryOp::Not, _)
        | Op::Binary(
            BinaryOp::Less
            | BinaryOp::LessEqual
            | BinaryOp::Greater
            | BinaryOp::GreaterEqual
            | BinaryOp::Equal
            | BinaryOp::NotEqual
            | BinaryOp::And
            | BinaryOp::Or,
            ..,
        )
        | Op::Select(..)
        | Op::Inside(..) => Problem::Switching,
        _ => Problem::Nonlinear,
    }
}

impl<'a> Rewriter<'a> {
    pub fn new(source: &'a Source, turning: &'a Turning, images: Vec<Image>) -> Self {
        Self {
            source,
            turning,
            graph: Graph::default(),
            images,
            known: HashMap::new(),
            problems: Vec::new(),
            ripples: Vec::new(),
            unsure: false,
            hidden: HashMap::new(),
        }
    }

    /// Forgets all values, because the pulsation of variables has changed.
    pub fn forget(&mut self) {
        self.known.clear();
        self.problems.clear();
        self.ripples.clear();
        self.unsure = false;
    }

    /// The value of an expression of the source.
    pub fn value(&mut self, root: ExprId) -> Value {
        // Costs only as much as what is new.
        let mut pending = vec![root];
        while let Some(&id) = pending.last() {
            if self.known.contains_key(&id) {
                pending.pop();
                continue;
            }
            let before = pending.len();
            if self.source.atom(id).is_none() {
                let operands = self.source.graph.op(id).operands();
                let operands = operands.into_iter().map(|a| self.remainder(id, a));
                pending.extend(operands.filter(|a| !self.known.contains_key(a)));
            }
            if pending.len() == before {
                pending.pop();
                let value = self.evaluate(id);
                self.known.insert(id, value);
            }
        }
        self.known[&root].clone()
    }

    /// The operand of a sine without a remainder by full turns.
    fn remainder(&self, id: ExprId, operand: ExprId) -> ExprId {
        match self.source.graph.op(id) {
            Op::Unary(UnaryOp::Sin | UnaryOp::Cos, _) => angle(&self.source.graph, operand),
            _ => operand,
        }
    }

    /// The value of an expression that must not alternate.
    pub fn ordinary(&mut self, root: ExprId, problem: Problem) -> ExprId {
        let value = self.value(root);
        self.flat(&value, problem)
    }

    /// The mean of an expression, whether it alternates or not.
    pub fn average(&mut self, root: ExprId) -> ExprId {
        let value = self.value(root);
        self.mean(&value, 0.0)
    }

    pub fn zero(&mut self) -> ExprId {
        self.graph.constant(0.0)
    }

    pub fn binary(&mut self, op: BinaryOp, a: ExprId, b: ExprId) -> ExprId {
        binary(&mut self.graph, op, a, b)
    }

    fn times(&mut self, factor: f64, a: ExprId) -> ExprId {
        scale(&mut self.graph, factor, a)
    }

    fn unary(&mut self, op: UnaryOp, a: ExprId) -> ExprId {
        let made = Op::Unary(op, a);
        simplify(&mut self.graph, &made).unwrap_or_else(|| self.graph.unary(op, a))
    }

    pub fn select(&mut self, condition: ExprId, yes: ExprId, no: ExprId) -> ExprId {
        let made = Op::Select(condition, yes, no);
        simplify(&mut self.graph, &made).unwrap_or_else(|| self.graph.select(condition, yes, no))
    }

    fn is_zero(&self, id: ExprId) -> bool {
        self.graph.as_constant(id) == Some(0.0)
    }

    fn steady(&self, id: ExprId) -> Value {
        Value { steady: (!self.is_zero(id)).then_some(id), ..Value::default() }
    }

    /// The part that does not alternate, with an even growth other than `turn`
    /// written out.
    pub fn mean(&mut self, value: &Value, turn: f64) -> ExprId {
        let own = value.steady.unwrap_or_else(|| self.graph.constant(0.0));
        let more = value.turn - turn;
        // Rounding is no drift.
        if more.abs() <= 1e-9 * self.turning.speed.min(turn.abs()) || more == 0.0 {
            return own;
        }
        let time = self.graph.time();
        let grown = self.times(more, time);
        self.binary(BinaryOp::Add, grown, own)
    }

    /// The mean, if nothing with the nominal frequency is lost by it.
    fn flat(&mut self, value: &Value, problem: Problem) -> ExprId {
        if value.waves.keys().any(|k| *k != 2) {
            self.problems.push(problem);
        }
        let mean = self.mean(value, 0.0);
        if let Some((pair, squares)) = self.pulsation(value) {
            self.ripples.push(Ripple { mean, pair, squares });
        }
        self.unsure |= value.unsure;
        mean
    }

    /// All that oscillates with twice the frequency, and its sum of squares.
    pub fn pulsation(&mut self, value: &Value) -> Option<(Pair, ExprId)> {
        let pair = match (value.waves.get(&2).copied(), value.hidden) {
            (Some(a), Some(b)) => {
                (self.binary(BinaryOp::Add, a.0, b.0), self.binary(BinaryOp::Add, a.1, b.1))
            }
            (a, b) => a.or(b)?,
        };
        let squares = value.squares.unwrap_or_else(|| self.size(pair));
        Some((pair, squares))
    }

    /// The square of an amplitude.
    pub fn size(&mut self, (re, im): Pair) -> ExprId {
        let (re, im) =
            (self.binary(BinaryOp::Multiply, re, re), self.binary(BinaryOp::Multiply, im, im));
        self.binary(BinaryOp::Add, re, im)
    }

    /// A pulsation times a number.
    pub fn scaled(&mut self, (re, im): Pair, squares: ExprId, factor: f64) -> (Pair, ExprId) {
        let pair = (self.times(factor, re), self.times(factor, im));
        (pair, self.times(factor * factor, squares))
    }

    /// The sum of pulsations.
    pub fn added(&mut self, parts: Vec<(Pair, ExprId)>) -> Option<(Pair, ExprId)> {
        parts.into_iter().reduce(|(a, all), (b, more)| {
            let re = self.binary(BinaryOp::Add, a.0, b.0);
            let im = self.binary(BinaryOp::Add, a.1, b.1);
            ((re, im), self.binary(BinaryOp::Add, all, more))
        })
    }

    /// The pulsation of a rate, if that of the variable is known.
    pub fn rate(&mut self, (re, im): Pair, squares: ExprId) -> Hidden {
        let speed = 2.0 * self.turning.speed;
        let (pair, squares) = self.scaled((im, re), squares, speed);
        Hidden::Known { pair: (negate(&mut self.graph, pair.0), pair.1), squares }
    }

    /// The pulsation of an integral, if that of the rate is known.
    pub fn integrated(&mut self, (re, im): Pair, squares: ExprId) -> Hidden {
        let speed = 2.0 * self.turning.speed;
        let (pair, squares) = self.scaled((im, re), squares, 1.0 / speed);
        Hidden::Known { pair: (pair.0, negate(&mut self.graph, pair.1)), squares }
    }

    /// Notes that something uses the mean of what variables hide.
    fn uses(&mut self, value: &Value, mean: ExprId) {
        if let Some(pair) = value.hidden {
            let squares = value.squares.unwrap_or_else(|| self.size(pair));
            self.ripples.push(Ripple { mean, pair, squares });
        }
        self.unsure |= value.unsure;
    }

    fn add_squares(&mut self, a: Option<ExprId>, b: Option<ExprId>) -> Option<ExprId> {
        match (a, b) {
            (Some(a), Some(b)) => Some(self.binary(BinaryOp::Add, a, b)),
            (a, b) => a.or(b),
        }
    }

    fn map(&mut self, value: &Value, mut change: impl FnMut(&mut Self, ExprId) -> ExprId) -> Value {
        let steady = value.steady.map(|id| change(self, id));
        let waves = value.waves.iter();
        let waves = waves.map(|(k, (re, im))| (*k, (change(self, *re), change(self, *im))));
        let waves = waves.collect();
        let hidden = value.hidden.map(|(re, im)| (change(self, re), change(self, im)));
        // A factor counts twice in a square, and a sign cancels.
        let squares = value.squares.map(|id| {
            let once = change(self, id);
            change(self, once)
        });
        self.clean(Value { turn: value.turn, steady, waves, hidden, squares, unsure: value.unsure })
    }

    /// Leaves out what is zero.
    fn clean(&self, mut value: Value) -> Value {
        value.steady = value.steady.filter(|id| !self.is_zero(*id));
        let zero = |(re, im): &Pair| self.is_zero(*re) && self.is_zero(*im);
        value.waves.retain(|_, pair| !zero(pair));
        value.hidden = value.hidden.filter(|pair| !zero(pair));
        value
    }

    fn merge(
        &mut self,
        a: &Value,
        b: &Value,
        mut join: impl FnMut(&mut Self, ExprId, ExprId) -> ExprId,
    ) -> Value {
        let zero = self.zero();
        let steady = (a.steady.is_some() || b.steady.is_some())
            .then(|| join(self, a.steady.unwrap_or(zero), b.steady.unwrap_or(zero)));
        let mut waves = BTreeMap::new();
        for k in a.waves.keys().chain(b.waves.keys()) {
            if !waves.contains_key(k) {
                let pick = |value: &Value| value.waves.get(k).copied().unwrap_or((zero, zero));
                let (a, b) = (pick(a), pick(b));
                waves.insert(*k, (join(self, a.0, b.0), join(self, a.1, b.1)));
            }
        }
        let hidden = (a.hidden.is_some() || b.hidden.is_some()).then(|| {
            let (a, b) = (a.hidden.unwrap_or((zero, zero)), b.hidden.unwrap_or((zero, zero)));
            (join(self, a.0, b.0), join(self, a.1, b.1))
        });
        let squares = self.add_squares(a.squares, b.squares);
        let unsure = a.unsure || b.unsure;
        self.clean(Value { turn: 0.0, steady, waves, hidden, squares, unsure })
    }

    pub fn sum(&mut self, op: BinaryOp, a: &Value, b: &Value) -> Value {
        let turn = if op == BinaryOp::Add { a.turn + b.turn } else { a.turn - b.turn };
        let sum = self.merge(a, b, |own, a, b| own.binary(op, a, b));
        Value { turn, ..sum }
    }

    /// `(a.0 + j a.1) (b.0 + j b.1)`, of the second the conjugate if asked for.
    pub fn complex(&mut self, a: Pair, b: Pair, conjugate: bool) -> Pair {
        use BinaryOp::{Add, Multiply, Subtract};
        let (plus, minus) = if conjugate { (Subtract, Add) } else { (Add, Subtract) };
        let (rr, ii) = (self.binary(Multiply, a.0, b.0), self.binary(Multiply, a.1, b.1));
        let (ir, ri) = (self.binary(Multiply, a.1, b.0), self.binary(Multiply, a.0, b.1));
        (self.binary(minus, rr, ii), self.binary(plus, ir, ri))
    }

    fn number(&self, value: &Value) -> Option<f64> {
        if value.turn != 0.0 || !value.waves.is_empty() {
            return None;
        }
        value.steady.map_or(Some(0.0), |id| self.graph.as_constant(id))
    }

    fn product(&mut self, a: &Value, b: &Value) -> Value {
        for (known, other) in [(a, b), (b, a)] {
            if let Some(factor) = self.number(known) {
                let mut scaled = self.map(other, |own, id| own.times(factor, id));
                scaled.turn = if other.turn == 0.0 { 0.0 } else { factor * other.turn };
                return scaled;
            }
        }
        let (a, b) = (self.written(a), self.written(b));
        let mut sum = self.hidden_product(&a, &b);
        let zero = self.zero();
        let list = |value: &Value| -> Vec<(u32, Pair)> {
            let steady = value.steady.map(|id| (0, (id, zero)));
            steady.into_iter().chain(value.waves.iter().map(|(k, pair)| (*k, *pair))).collect()
        };
        for (m, x) in list(&a) {
            for (n, y) in list(&b) {
                let whole = self.complex(x, y, false);
                if m == 0 || n == 0 {
                    self.add_to(&mut sum, m + n, whole);
                    continue;
                }
                // Half of the product oscillates with the sum of the
                // frequencies, the other half with their difference.
                let half = (self.times(0.5, whole.0), self.times(0.5, whole.1));
                if m + n == 2 {
                    let size = self.size(half);
                    sum.squares = self.add_squares(sum.squares, Some(size));
                }
                if m + n <= HIGHEST {
                    self.add_to(&mut sum, m + n, half);
                } else {
                    self.problems.push(Problem::Nonlinear);
                }
                let (x, y) = if m >= n { (x, y) } else { (y, x) };
                let whole = self.complex(x, y, true);
                let half = (self.times(0.5, whole.0), self.times(0.5, whole.1));
                self.add_to(&mut sum, m.abs_diff(n), half);
            }
        }
        self.clean(sum)
    }

    /// What a product has of the pulsations that its factors hide. One that
    /// meets something that oscillates too would add to the result.
    fn hidden_product(&mut self, a: &Value, b: &Value) -> Value {
        let mut sum = Value { unsure: a.unsure || b.unsure, ..Value::default() };
        for (own, other) in [(a, b), (b, a)] {
            if own.pulsates() && (!other.waves.is_empty() || other.pulsates()) {
                let mean = self.mean(own, 0.0);
                self.uses(own, mean);
            }
            let Some(factor) = other.steady else { continue };
            let scaled = own.squares.map(|id| {
                let square = self.binary(BinaryOp::Multiply, factor, factor);
                self.binary(BinaryOp::Multiply, id, square)
            });
            sum.squares = self.add_squares(sum.squares, scaled);
            if let Some((re, im)) = own.hidden {
                let re = self.binary(BinaryOp::Multiply, re, factor);
                let im = self.binary(BinaryOp::Multiply, im, factor);
                sum.hidden = Some(match sum.hidden {
                    Some(old) => (
                        self.binary(BinaryOp::Add, old.0, re),
                        self.binary(BinaryOp::Add, old.1, im),
                    ),
                    None => (re, im),
                });
            }
        }
        sum
    }

    fn add_to(&mut self, sum: &mut Value, harmonic: u32, (re, im): Pair) {
        if harmonic == 0 {
            let own = sum.steady.map_or(re, |own| self.binary(BinaryOp::Add, own, re));
            sum.steady = Some(own);
            return;
        }
        let own = match sum.waves.get(&harmonic).copied() {
            Some(own) => {
                (self.binary(BinaryOp::Add, own.0, re), self.binary(BinaryOp::Add, own.1, im))
            }
            None => (re, im),
        };
        sum.waves.insert(harmonic, own);
    }

    /// The same with an even growth written out.
    fn written(&mut self, value: &Value) -> Value {
        let steady = self.mean(value, 0.0);
        Value { turn: 0.0, steady: self.steady(steady).steady, ..value.clone() }
    }

    /// The value of a variable, its rate, or what it was before an event.
    fn atom(&mut self, (id, element, way): (VariableId, u32, Use)) -> Value {
        let image = self.images[id.index()];
        let shape = image.shape.unwrap_or(Shape::SCALAR);
        let mut of = |id: VariableId| {
            let whole = self.graph.variable(id, shape);
            let whole = match way {
                Use::Value => whole,
                Use::Rate => self.graph.derivative(whole),
                Use::Previous => self.graph.previous(whole),
            };
            self.graph.element(whole, element)
        };
        let mut steady = image.steady.map(&mut of);
        let pair = image.wave.map(|(re, im)| (re, im, of(re), of(im)));
        let mut waves = BTreeMap::new();
        if let Some((re, im, own_re, own_im)) = pair {
            let pair = if way == Use::Rate {
                // The rate of an amplitude in the turning frame.
                let plain = |own: &mut Self, id| {
                    let whole = own.graph.variable(id, shape);
                    own.graph.element(whole, element)
                };
                let (x, y) = (plain(self, re), plain(self, im));
                let speed = self.turning.speed;
                let (x, y) = (self.times(speed, x), self.times(speed, y));
                (self.binary(BinaryOp::Subtract, own_re, y), self.binary(BinaryOp::Add, own_im, x))
            } else {
                (own_re, own_im)
            };
            if way == Use::Previous {
                self.problems.push(Problem::Reading);
            }
            waves.insert(1, pair);
        }
        let mut turn = image.rate;
        if way == Use::Rate {
            if turn != 0.0 {
                let rate = self.graph.constant(turn);
                steady = steady.map(|own| self.binary(BinaryOp::Add, own, rate));
            }
            turn = 0.0;
        }
        let mut value = Value { turn, steady, waves, ..Value::default() };
        match self.hidden.get(&(id, element, way == Use::Rate)) {
            _ if way == Use::Previous => {}
            Some(Hidden::Known { pair, squares }) => {
                (value.hidden, value.squares) = (Some(*pair), Some(*squares));
            }
            Some(Hidden::Unsure) => value.unsure = true,
            Some(Hidden::Nothing) | None => {}
        }
        value
    }

    fn evaluate(&mut self, id: ExprId) -> Value {
        if let Some(atom) = self.source.atom(id) {
            return self.atom(atom);
        }
        let op = self.source.graph.op(id).clone();
        let of = |own: &Self, id: ExprId| own.known.get(&id).cloned().unwrap_or_default();
        match &op {
            Op::Constant(_) => {
                let number = self.source.graph.as_constant(id).unwrap_or(f64::NAN);
                let made = self.graph.constant(number);
                self.steady(made)
            }
            Op::Time => Value { turn: 1.0, ..Value::default() },
            Op::Parameter(id) => {
                let made = self.graph.parameter(*id);
                self.steady(made)
            }
            Op::Unary(UnaryOp::Negate, a) => {
                let a = of(self, *a);
                let made = self.map(&a, |own, id| negate(&mut own.graph, id));
                Value { turn: -a.turn, ..made }
            }
            Op::Unary(UnaryOp::Quiet, a) => {
                let a = of(self, *a);
                self.map(&a, |own, id| own.unary(UnaryOp::Quiet, id))
            }
            Op::Unary(op @ (UnaryOp::Sin | UnaryOp::Cos), a) => {
                let a = of(self, angle(&self.source.graph, *a));
                self.wave(id, *op, &a)
            }
            Op::Binary(op @ (BinaryOp::Add | BinaryOp::Subtract), a, b) => {
                let (a, b) = (of(self, *a), of(self, *b));
                self.sum(*op, &a, &b)
            }
            Op::Binary(BinaryOp::Multiply, a, b) => {
                let (a, b) = (of(self, *a), of(self, *b));
                self.product(&a, &b)
            }
            Op::Binary(BinaryOp::Divide, a, b) => {
                let (a, b) = (of(self, *a), of(self, *b));
                self.quotient(&a, &b)
            }
            Op::Binary(BinaryOp::Power, a, b)
                if small_power(self.source.graph.as_constant(*b)).is_some()
                    && (!of(self, *a).waves.is_empty() || of(self, *a).pulsates()) =>
            {
                let a = of(self, *a);
                let count = small_power(self.source.graph.as_constant(*b)).unwrap_or(1);
                (1..count).fold(a.clone(), |power, _| self.product(&power, &a))
            }
            Op::Select(condition, a, b) => {
                let (condition, a, b) = (of(self, *condition), of(self, *a), of(self, *b));
                self.choice(id, &condition, &a, &b)
            }
            op => {
                let problem = problem_of(op);
                let operands: Vec<ExprId> = op
                    .operands()
                    .into_iter()
                    .map(|a| {
                        let value = of(self, a);
                        self.flat(&value, problem)
                    })
                    .collect();
                let made = self.apply(op, &operands);
                self.steady(made)
            }
        }
    }

    fn quotient(&mut self, a: &Value, b: &Value) -> Value {
        let turn = self.number(b).map(|divisor| a.turn / divisor);
        let a = if turn.is_some() { a.clone() } else { self.written(a) };
        let divisor = self.flat(b, Problem::Nonlinear);
        let made = self.map(&a, |own, id| own.binary(BinaryOp::Divide, id, divisor));
        Value { turn: turn.unwrap_or(0.0), ..made }
    }

    fn choice(&mut self, id: ExprId, condition: &Value, a: &Value, b: &Value) -> Value {
        let condition = self.flat(condition, Problem::Switching);
        let turn = self.turning.turns.get(id.index()).map_or(0.0, |turn| turn.rate);
        let mut level = |value: &Value| {
            let steady = self.mean(value, turn);
            Value { turn: 0.0, steady: self.steady(steady).steady, ..value.clone() }
        };
        let (a, b) = (level(a), level(b));
        let made = self.merge(&a, &b, |own, a, b| own.select(condition, a, b));
        Value { turn, ..made }
    }

    /// An operation on ordinary values. Tables stay, so that checks find them.
    fn apply(&mut self, op: &Op, operands: &[ExprId]) -> ExprId {
        let list = operands.to_vec();
        match op {
            Op::Unary(op, _) => self.unary(*op, list[0]),
            Op::Binary(op, ..) => self.binary(*op, list[0], list[1]),
            Op::Lookup(table, partial, _) => {
                let table = self.graph.add_table(self.source.graph.table(*table));
                self.graph.lookup(table, *partial, list)
            }
            Op::Inside(table, _) => {
                let table = self.graph.add_table(self.source.graph.table(*table));
                self.graph.inside(table, list)
            }
            Op::Call(host, _) => self.graph.call(*host, list),
            Op::CallDifference(host, argument, _) => {
                self.graph.call_difference(*host, *argument, list)
            }
            Op::Draw(draw, _) => self.graph.draw(*draw, list),
            // Arrays were split into their elements before.
            _ => {
                self.problems.push(Problem::Nonlinear);
                self.graph.constant(f64::NAN)
            }
        }
    }

    /// The pulsation of an angle matters beside one radian.
    fn shakes(&mut self, angle: &Value) {
        let mean = self.graph.constant(1.0);
        if let Some((pair, squares)) = self.pulsation(angle) {
            self.ripples.push(Ripple { mean, pair, squares });
        }
        self.unsure |= angle.unsure;
    }

    /// The sine or cosine of an angle.
    fn wave(&mut self, id: ExprId, op: UnaryOp, a: &Value) -> Value {
        let Some(Wave::Nominal { backwards }) = self.turning.waves.get(&id).copied() else {
            if self.turning.waves.get(&id) == Some(&Wave::Other) {
                self.problems.push(Problem::Nonlinear);
            }
            if a.waves.keys().any(|k| *k != 2) {
                self.problems.push(Problem::Nonlinear);
            }
            self.shakes(a);
            let a = self.mean(a, 0.0);
            let made = self.unary(op, a);
            return self.steady(made);
        };
        self.shakes(a);
        if !a.waves.is_empty() {
            self.problems.push(Problem::Nonlinear);
        }
        let speed = if backwards { -self.turning.speed } else { self.turning.speed };
        let phase = self.mean(a, speed);
        let (sine, cosine) = (self.unary(UnaryOp::Sin, phase), self.unary(UnaryOp::Cos, phase));
        let mut minus = |id| negate(&mut self.graph, id);
        let pair = match (op, backwards) {
            // sin(w t + p) = cos(p) sin(w t) + sin(p) cos(w t)
            (UnaryOp::Sin, false) => (cosine, sine),
            (UnaryOp::Sin, true) => (minus(cosine), sine),
            // cos(w t + p) = cos(p) cos(w t) - sin(p) sin(w t)
            (_, false) => (minus(sine), cosine),
            (_, true) => (sine, cosine),
        };
        self.clean(Value { waves: BTreeMap::from([(1, pair)]), ..Value::default() })
    }

    /// What must be zero so that a value with these parts is: the mean, then
    /// the factors of the sine and the cosine.
    pub fn balance(&mut self, value: &Value, parts: Parts) -> Vec<ExprId> {
        if value.waves.keys().any(|k| *k > 2) {
            self.problems.push(Problem::Nonlinear);
        }
        let mut list = Vec::new();
        if parts.steady {
            list.push(self.mean(value, 0.0));
        }
        if parts.wave {
            let zero = self.zero();
            let pair = value.waves.get(&1).copied().unwrap_or((zero, zero));
            list.extend([pair.0, pair.1]);
        }
        list
    }
}
