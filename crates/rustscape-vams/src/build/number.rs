//! Numbers and conditions of a model under construction.
//!
//! What is known is calculated at once. Everything else becomes an entry of
//! the expression graph. A text stands for a number too: its position in a
//! list of all texts.

use rustscape_ir::{BinaryOp, ExprId, Number, Op, UnaryOp, compare};

use super::Lowering;

/// A value of a variable or expression.
#[derive(Debug, Clone, Copy)]
pub(super) enum Num {
    /// It is the same in every simulation.
    Known(f64),
    /// It is calculated while the simulation runs.
    Id(ExprId),
    /// The value that an element of a variable of the module had at the end of
    /// the last solution. Turned into an entry only if something needs it.
    Old(u32, u32),
    /// One of two values, of which at least one is not an entry yet.
    Lazy(u32),
}

/// Whether something holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Truth {
    Known(bool),
    Id(ExprId),
}

/// A choice between two values that has not been needed so far.
#[derive(Debug, Clone, Copy)]
pub(super) struct Lazy {
    when: ExprId,
    yes: Num,
    no: Num,
    done: Option<Num>,
}

/// Where the list of assumptions stood.
#[derive(Debug, Clone, Copy)]
pub(super) struct Mark(usize, usize);

impl Num {
    /// Whether two values are certainly equal.
    pub fn same(self, other: Self) -> bool {
        match (self, other) {
            (Self::Known(a), Self::Known(b)) => a.to_bits() == b.to_bits(),
            (Self::Id(a), Self::Id(b)) => a == b,
            (Self::Old(a, i), Self::Old(b, j)) => (a, i) == (b, j),
            (Self::Lazy(a), Self::Lazy(b)) => a == b,
            _ => false,
        }
    }

    const fn is_ready(self) -> bool {
        matches!(self, Self::Known(_) | Self::Id(_))
    }

    /// The value if it is known.
    pub const fn known(self) -> Option<f64> {
        if let Self::Known(value) = self { Some(value) } else { None }
    }
}

impl Truth {
    pub const YES: Self = Self::Known(true);
}

/// The whole numbers that fit into 32 bits.
pub(super) const WHOLE: (f64, f64) = (i32::MIN as f64, i32::MAX as f64);

impl Lowering<'_> {
    /// The value as an entry or number, chosen by what is assumed now.
    pub fn read(&mut self, value: Num) -> Num {
        let mut value = match value {
            Num::Old(slot, element) => self.old(slot, element),
            Num::Lazy(position) => self.choose_lazy(position),
            ready => ready,
        };
        while let Num::Id(id) = value
            && let Op::Select(condition, yes, no) = *self.c.graph().op(id)
            && let Some(holds) = self.fact(condition)
        {
            value = self.as_num(if holds { yes } else { no });
        }
        value
    }

    fn choose_lazy(&mut self, position: u32) -> Num {
        let mut waiting = vec![position];
        while let Some(&next) = waiting.last() {
            let Lazy { when, yes, no, done } = self.lazies[next as usize];
            if done.is_some() {
                waiting.pop();
                continue;
            }
            let missing = |value: Num| match value {
                Num::Lazy(k) if self.lazies[k as usize].done.is_none() => Some(k),
                _ => None,
            };
            let inner: Vec<u32> = [yes, no].into_iter().filter_map(missing).collect();
            if inner.is_empty() {
                let [yes, no] = [yes, no].map(|value| match value {
                    Num::Old(slot, element) => self.old(slot, element),
                    Num::Lazy(k) => self.lazies[k as usize].done.unwrap_or(Num::Known(0.0)),
                    ready => ready,
                });
                self.lazies[next as usize].done = Some(self.make_choice(when, yes, no));
                waiting.pop();
            } else {
                waiting.extend(inner);
            }
        }
        self.lazies[position as usize].done.unwrap_or(Num::Known(0.0))
    }

    /// Whether a value depends on that of the last solution.
    pub fn is_old(&self, value: Num, slot: u32, element: u32) -> bool {
        let mut waiting = vec![value];
        let mut seen = std::collections::HashSet::new();
        while let Some(value) = waiting.pop() {
            match value {
                Num::Old(a, b) if (a, b) == (slot, element) => return true,
                Num::Lazy(k) if seen.insert(k) => {
                    let Lazy { yes, no, .. } = self.lazies[k as usize];
                    waiting.extend([yes, no]);
                }
                Num::Id(id) => {
                    let Some(old) = self.own.retained.get(&(slot, element)) else { continue };
                    let old = old.id;
                    if self.c.graph().reachable(&[id]).contains(&old) {
                        return true;
                    }
                }
                _ => {}
            }
        }
        false
    }

    pub fn as_num(&self, id: ExprId) -> Num {
        self.c.graph().as_constant(id).map_or(Num::Id(id), Num::Known)
    }

    pub fn id(&mut self, value: Num) -> ExprId {
        match self.read(value) {
            Num::Id(id) => id,
            Num::Known(value) => self.c.graph_mut().constant(value),
            // `read` returns nothing else.
            Num::Old(..) | Num::Lazy(_) => self.c.graph_mut().constant(0.0),
        }
    }

    /// A condition as an entry.
    pub fn truth_id(&mut self, truth: Truth) -> ExprId {
        match truth {
            Truth::Id(id) => id,
            Truth::Known(holds) => {
                let graph = self.c.graph_mut();
                let one = graph.constant(1.0);
                let other = graph.constant(if holds { 0.0 } else { 2.0 });
                graph.binary(BinaryOp::Greater, one, other)
            }
        }
    }

    // --- Assumptions

    /// Whether a condition is known where the program is now.
    pub fn fact(&self, condition: ExprId) -> Option<bool> {
        if self.facts.is_empty() {
            return None;
        }
        let mut id = condition;
        let mut turned = false;
        loop {
            if let Some(holds) = self.facts.get(&id) {
                return Some(*holds != turned);
            }
            match self.c.graph().op(id) {
                Op::Unary(UnaryOp::Quiet, inner) => id = *inner,
                Op::Unary(UnaryOp::Not, inner) => {
                    id = *inner;
                    turned = !turned;
                }
                _ => return None,
            }
        }
    }

    pub fn mark(&self) -> Mark {
        Mark(self.assumed.len(), self.path.len())
    }

    /// From now on the program is where a condition holds, or does not.
    pub fn assume(&mut self, condition: Truth, holds: bool) {
        let Truth::Id(id) = condition else { return };
        self.path.push((id, holds));
        let mut waiting = vec![(id, holds)];
        while let Some((id, holds)) = waiting.pop() {
            let before = self.facts.insert(id, holds);
            self.assumed.push((id, before));
            match *self.c.graph().op(id) {
                Op::Unary(UnaryOp::Not, a) => waiting.push((a, !holds)),
                Op::Unary(UnaryOp::Quiet, a) => waiting.push((a, holds)),
                Op::Binary(BinaryOp::And, a, b) if holds => waiting.extend([(a, true), (b, true)]),
                Op::Binary(BinaryOp::Or, a, b) if !holds => {
                    waiting.extend([(a, false), (b, false)]);
                }
                _ => {}
            }
        }
    }

    /// Forgets what was assumed since.
    pub fn forget(&mut self, mark: Mark) {
        while self.assumed.len() > mark.0 {
            let Some((id, before)) = self.assumed.pop() else { break };
            match before {
                Some(holds) => self.facts.insert(id, holds),
                None => self.facts.remove(&id),
            };
        }
        self.path.truncate(mark.1);
    }

    /// The condition for the program to be where it is, starting from the
    /// statements of the module or event.
    pub fn here(&mut self) -> Truth {
        let path: Vec<(ExprId, bool)> = self.path[self.own.path_start..].to_vec();
        let mut result = Truth::YES;
        for (id, holds) in path {
            // Not simplified by what is assumed, which is just this.
            let next = if holds { id } else { self.c.graph_mut().unary(UnaryOp::Not, id) };
            result = match result {
                Truth::Id(before) => {
                    Truth::Id(self.c.graph_mut().binary(BinaryOp::And, before, next))
                }
                Truth::Known(_) => Truth::Id(next),
            };
        }
        result
    }

    // --- Conditions

    pub fn not(&mut self, a: Truth) -> Truth {
        match a {
            Truth::Known(a) => Truth::Known(!a),
            Truth::Id(a) => Truth::Id(match *self.c.graph().op(a) {
                Op::Unary(UnaryOp::Not, inner) => inner,
                _ => self.c.graph_mut().unary(UnaryOp::Not, a),
            }),
        }
    }

    pub fn and(&mut self, a: Truth, b: Truth) -> Truth {
        match (self.settled(a), self.settled(b)) {
            (Truth::Known(false), _) | (_, Truth::Known(false)) => Truth::Known(false),
            (Truth::Known(true), other) | (other, Truth::Known(true)) => other,
            (Truth::Id(a), Truth::Id(b)) if a == b => Truth::Id(a),
            (Truth::Id(a), Truth::Id(b)) => {
                Truth::Id(self.c.graph_mut().binary(BinaryOp::And, a, b))
            }
        }
    }

    pub fn or(&mut self, a: Truth, b: Truth) -> Truth {
        match (self.settled(a), self.settled(b)) {
            (Truth::Known(true), _) | (_, Truth::Known(true)) => Truth::Known(true),
            (Truth::Known(false), other) | (other, Truth::Known(false)) => other,
            (Truth::Id(a), Truth::Id(b)) if a == b => Truth::Id(a),
            (Truth::Id(a), Truth::Id(b)) => {
                Truth::Id(self.c.graph_mut().binary(BinaryOp::Or, a, b))
            }
        }
    }

    /// A condition, or its value if that is assumed.
    pub fn settled(&self, truth: Truth) -> Truth {
        match truth {
            Truth::Id(id) => self.fact(id).map_or(truth, Truth::Known),
            Truth::Known(_) => truth,
        }
    }

    pub fn compare(&mut self, op: BinaryOp, a: Num, b: Num) -> Truth {
        let (a, b) = (self.read(a), self.read(b));
        if let (Num::Known(a), Num::Known(b)) = (a, b) {
            return Truth::Known(compare(op, a, b));
        }
        if let (Some(left), Some(right)) = (self.range(a), self.range(b)) {
            // Whether all or none of the pairs fulfil it.
            let less = (left.1 < right.0, left.0 >= right.1);
            let more = (left.0 > right.1, left.1 <= right.0);
            let apart = less.0 || more.0;
            let decided = match op {
                BinaryOp::Less => less,
                BinaryOp::GreaterEqual => (less.1, less.0),
                BinaryOp::Greater => more,
                BinaryOp::LessEqual => (more.1, more.0),
                BinaryOp::Equal => (false, apart),
                BinaryOp::NotEqual => (apart, false),
                _ => (false, false),
            };
            if decided.0 || decided.1 {
                return Truth::Known(decided.0);
            }
        }
        // Comparing the result of a condition with a number.
        if let (Num::Id(id), Num::Known(number)) = (a, b)
            && let Some(condition) = self.conditions.get(&id).copied()
            && let BinaryOp::Equal | BinaryOp::NotEqual = op
        {
            let equal = if number == 1.0 {
                Truth::Id(condition)
            } else if number == 0.0 {
                self.not(Truth::Id(condition))
            } else {
                Truth::Known(false)
            };
            let result = if op == BinaryOp::Equal { equal } else { self.not(equal) };
            return self.settled(result);
        }
        let (a, b) = (self.id(a), self.id(b));
        let id = self.c.graph_mut().binary(op, a, b);
        self.settled(Truth::Id(id))
    }

    /// Whether a number is not zero.
    pub fn truth(&mut self, value: Num) -> Truth {
        self.compare(BinaryOp::NotEqual, value, Num::Known(0.0))
    }

    /// One if a condition holds, otherwise zero.
    pub fn number(&mut self, truth: Truth) -> Num {
        match truth {
            Truth::Known(holds) => Num::Known(f64::from(holds)),
            Truth::Id(condition) => {
                let [one, zero] = [1.0, 0.0].map(|value| self.c.graph_mut().constant(value));
                let calm = self.calm(condition);
                let id = self.c.graph_mut().select(calm, one, zero);
                self.conditions.insert(id, condition);
                self.ranges.insert(id, (0.0, 1.0));
                Num::Id(id)
            }
        }
    }

    // --- Choices

    /// One of two values.
    pub fn select(&mut self, condition: Truth, yes: Num, no: Num) -> Num {
        match self.settled(condition) {
            Truth::Known(true) => yes,
            Truth::Known(false) => no,
            Truth::Id(_) if yes.same(no) => yes,
            Truth::Id(when) if yes.is_ready() && no.is_ready() => self.make_choice(when, yes, no),
            Truth::Id(when) => {
                self.lazies.push(Lazy { when, yes, no, done: None });
                Num::Lazy(u32::try_from(self.lazies.len() - 1).unwrap_or(u32::MAX))
            }
        }
    }

    fn make_choice(&mut self, when: ExprId, yes: Num, no: Num) -> Num {
        if yes.same(no) {
            return yes;
        }
        if let (Some(a), Some(b)) = (yes.known(), no.known()) {
            if (a, b) == (1.0, 0.0) {
                return self.number(Truth::Id(when));
            }
            if (a, b) == (0.0, 1.0) {
                let turned = self.not(Truth::Id(when));
                return self.number(turned);
            }
        }
        let ranges = (self.range(yes), self.range(no));
        let constant = |lowering: &mut Self, value| match value {
            Num::Id(id) => id,
            other => lowering.c.graph_mut().constant(other.known().unwrap_or(0.0)),
        };
        let (yes, no) = (constant(self, yes), constant(self, no));
        let calm = self.calm(when);
        let id = self.c.graph_mut().select(calm, yes, no);
        if let (Some(a), Some(b)) = ranges {
            self.ranges.entry(id).or_insert((a.0.min(b.0), a.1.max(b.1)));
        }
        Num::Id(id)
    }

    /// The limits of a whole number, if they are known.
    pub fn range(&self, value: Num) -> Option<(f64, f64)> {
        match value {
            Num::Known(value) => (value.fract() == 0.0).then_some((value, value)),
            Num::Id(id) => self.ranges.get(&id).copied(),
            _ => None,
        }
    }

    /// Remembers the limits of a whole number.
    pub fn limited(&mut self, value: Num, low: f64, high: f64) -> Num {
        if let Num::Id(id) = value {
            self.ranges.entry(id).or_insert((low.max(WHOLE.0), high.min(WHOLE.1)));
        }
        value
    }

    /// A condition in the form for a choice between two values. One on
    /// voltages and the like must not hold still while a solution is searched,
    /// since models use them to keep functions within their domain. Those on
    /// the time and on variables of events are watched, so that the moment of
    /// a jump is exact.
    fn calm(&mut self, condition: ExprId) -> ExprId {
        if self.moves(condition) {
            self.c.graph_mut().unary(UnaryOp::Quiet, condition)
        } else {
            condition
        }
    }

    /// Whether something depends on a quantity that changes gradually.
    pub fn moves(&mut self, id: ExprId) -> bool {
        let graph = self.c.graph();
        for index in self.moving.len()..graph.len() {
            let op = graph.op(ExprId::from_index(crate::source::to_u32(index)));
            let moves = match op {
                Op::Variable(id) => !self.still.contains(id),
                Op::Constant(_) | Op::Time | Op::Parameter(_) => false,
                op if op.is_atom() => true,
                op => op.operands().iter().any(|operand| self.moving[operand.index()]),
            };
            self.moving.push(moves);
        }
        self.moving[id.index()]
    }

    /// The same expression with all of its conditions watched, for operators
    /// that must know the moment of a jump.
    pub fn watched(&mut self, id: ExprId) -> ExprId {
        let mut known = std::mem::take(&mut self.loud);
        let id = self.c.graph_mut().rewrite_again(id, &mut known, |_, op| match op {
            Op::Unary(UnaryOp::Quiet, inner) => Some(*inner),
            _ => None,
        });
        self.loud = known;
        id
    }

    // --- Arithmetic

    pub fn unary(&mut self, op: UnaryOp, a: Num) -> Num {
        let a = self.read(a);
        if let Num::Known(value) = a {
            let result = value.unary(op);
            if result.is_finite() {
                return Num::Known(result);
            }
        }
        let a = self.id(a);
        let id = self.c.graph_mut().unary(op, a);
        let jumps = matches!(op, UnaryOp::Floor | UnaryOp::Ceil | UnaryOp::Sign);
        Num::Id(if jumps { self.calm(id) } else { id })
    }

    pub fn binary(&mut self, op: BinaryOp, a: Num, b: Num) -> Num {
        let (a, b) = (self.read(a), self.read(b));
        if let (Num::Known(a), Num::Known(b)) = (a, b) {
            let result = a.binary(op, b);
            if result.is_finite() {
                return Num::Known(result);
            }
        }
        let (left, right) = (a.known(), b.known());
        match (op, left, right) {
            (BinaryOp::Add | BinaryOp::Subtract, _, Some(0.0))
            | (BinaryOp::Multiply | BinaryOp::Divide | BinaryOp::Power, _, Some(1.0)) => return a,
            (BinaryOp::Add, Some(0.0), _) | (BinaryOp::Multiply, Some(1.0), _) => return b,
            (BinaryOp::Multiply, Some(0.0), _)
            | (BinaryOp::Multiply | BinaryOp::Power, _, Some(0.0)) => {
                return Num::Known(f64::from(op == BinaryOp::Power));
            }
            (BinaryOp::Subtract, Some(0.0), _) => return self.unary(UnaryOp::Negate, b),
            (BinaryOp::Power, _, Some(2.0)) => return self.binary(BinaryOp::Multiply, a, a),
            _ => {}
        }
        let (a, b) = (self.id(a), self.id(b));
        Num::Id(self.c.graph_mut().binary(op, a, b))
    }

    pub fn add(&mut self, a: Num, b: Num) -> Num {
        self.binary(BinaryOp::Add, a, b)
    }

    pub fn subtract(&mut self, a: Num, b: Num) -> Num {
        self.binary(BinaryOp::Subtract, a, b)
    }

    pub fn multiply(&mut self, a: Num, b: Num) -> Num {
        self.binary(BinaryOp::Multiply, a, b)
    }

    pub fn divide(&mut self, a: Num, b: Num) -> Num {
        self.binary(BinaryOp::Divide, a, b)
    }
}
