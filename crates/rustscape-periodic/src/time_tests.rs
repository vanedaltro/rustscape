//! Expressions of the time in the end, compared with what they were.

use rustscape_ir::{BinaryOp, Environment, ExprId, Graph, HostId, Op, UnaryOp};

use super::Clockwork;

struct At(f64);

impl Environment<f64> for At {
    fn atom(&self, _: &Graph, atom: &Op, _: u32) -> f64 {
        match atom {
            Op::Time => self.0,
            // Any other symbol is a constant of its own.
            Op::Variable(id) => 0.3 + 0.1 * f64::from(u32::try_from(id.index()).unwrap()),
            _ => f64::NAN,
        }
    }

    fn call(&self, _: HostId, _: &[f64]) -> f64 {
        f64::NAN
    }
}

struct Text {
    graph: Graph,
}

impl Text {
    fn c(&mut self, value: f64) -> ExprId {
        self.graph.constant(value)
    }

    fn two(&mut self, op: BinaryOp, a: ExprId, b: ExprId) -> ExprId {
        self.graph.binary(op, a, b)
    }

    fn one(&mut self, op: UnaryOp, a: ExprId) -> ExprId {
        self.graph.unary(op, a)
    }
}

/// Rewrites an expression and compares it with the original at late times. Returns the
/// frequencies of its waves.
fn frequencies(define: impl FnOnce(&mut Text) -> ExprId) -> Result<Vec<f64>, &'static str> {
    let mut text = Text { graph: Graph::default() };
    let root = define(&mut text);
    let mut clockwork = Clockwork::default();
    let graph = &mut text.graph;
    let new = clockwork.rewrite(graph, root)?;
    for k in 0..200 {
        let time = clockwork.settled + 0.013 + 0.137 * f64::from(k);
        let (old, new) = (graph.evaluate(root, &At(time)), graph.evaluate(new, &At(time)));
        assert!((old - new).abs() < 1e-9, "{old} became {new} at {time}");
    }
    let reached = graph.reachable(&[new]);
    let mut list: Vec<f64> =
        clockwork.waves.iter().filter(|(id, _)| reached.contains(id)).map(|(_, f)| *f).collect();
    list.sort_by(f64::total_cmp);
    list.dedup();
    Ok(list)
}

const TURN: f64 = std::f64::consts::TAU;

#[test]
fn a_sine_after_a_delay_repeats() {
    // sin(2 pi 5 (since)) with since = 0 until 2 s, then time - 2 s.
    let found = frequencies(|t| {
        let (time, delay, zero) = (t.graph.time(), t.c(2.0), t.c(0.0));
        let early = t.two(BinaryOp::LessEqual, time, delay);
        let since = t.two(BinaryOp::Subtract, time, delay);
        let since = t.graph.select(early, zero, since);
        let speed = t.c(5.0 * TURN);
        let angle = t.two(BinaryOp::Multiply, speed, since);
        t.one(UnaryOp::Sin, angle)
    });
    assert!((found.unwrap()[0] - 5.0).abs() < 1e-12);
}

#[test]
fn a_phase_that_depends_on_something_else_is_taken_out() {
    for op in [UnaryOp::Sin, UnaryOp::Cos] {
        let found = frequencies(|t| {
            let (time, speed) = (t.graph.time(), t.c(-3.0 * TURN));
            let angle = t.two(BinaryOp::Multiply, time, speed);
            let own = t
                .graph
                .variable(rustscape_ir::VariableId::from_index(4), rustscape_ir::Shape::SCALAR);
            let angle = t.two(BinaryOp::Add, own, angle);
            t.one(op, angle)
        });
        assert!((found.unwrap()[0] - 3.0).abs() < 1e-12);
    }
}

#[test]
fn remainders_and_whole_parts_repeat() {
    for op in [UnaryOp::Floor, UnaryOp::Ceil] {
        // time - 0.25 op(time / 0.25 + 0.3)
        let found = frequencies(|t| {
            let (time, period, shift) = (t.graph.time(), t.c(0.25), t.c(0.3));
            let turns = t.two(BinaryOp::Divide, time, period);
            let turns = t.two(BinaryOp::Add, turns, shift);
            let whole = t.one(op, turns);
            let begun = t.two(BinaryOp::Multiply, period, whole);
            t.two(BinaryOp::Subtract, time, begun)
        });
        assert_eq!(found.unwrap(), [4.0]);
    }
    let found = frequencies(|t| {
        let (time, period) = (t.graph.time(), t.c(-0.5));
        t.two(BinaryOp::Modulo, time, period)
    });
    assert_eq!(found.unwrap(), [2.0]);
}

#[test]
fn a_limit_or_a_condition_is_decided_in_the_end() {
    let found = frequencies(|t| {
        let (time, four, minus) = (t.graph.time(), t.c(4.0), t.c(-1.0));
        let least = t.two(BinaryOp::Minimum, time, four);
        let back = t.two(BinaryOp::Multiply, minus, time);
        let most = t.two(BinaryOp::Maximum, back, minus);
        let size = t.one(UnaryOp::Abs, back);
        let zero = t.two(BinaryOp::Subtract, size, time);
        let sum = t.two(BinaryOp::Add, least, most);
        t.two(BinaryOp::Add, sum, zero)
    });
    assert_eq!(found.unwrap(), [0.0; 0]);
}

#[test]
fn nothing_passes_infinity() {
    for (op, end) in [(BinaryOp::Minimum, f64::INFINITY), (BinaryOp::Maximum, f64::NEG_INFINITY)] {
        // The limit never acts, so the value goes on to grow, in either order.
        for swap in [false, true] {
            let refused = frequencies(|t| {
                let (time, end) = (t.graph.time(), t.c(end));
                if swap { t.two(op, end, time) } else { t.two(op, time, end) }
            });
            assert_eq!(refused, Err("it grows with the time"));
        }
    }
    let found = frequencies(|t| {
        let (time, never) = (t.graph.time(), t.c(f64::INFINITY));
        let is_over = t.two(BinaryOp::GreaterEqual, time, never);
        let (one, sine) = (t.c(1.0), t.one(UnaryOp::Sin, time));
        t.graph.select(is_over, one, sine)
    });
    assert!((found.unwrap()[0] * TURN - 1.0).abs() < 1e-12);
}

#[test]
fn what_never_repeats_is_refused() {
    let refused = |define: fn(&mut Text) -> ExprId| frequencies(define).is_err();
    assert!(refused(|t| t.graph.time()));
    // A chirp, a decaying exponential, and a sine whose size grows.
    assert!(refused(|t| {
        let time = t.graph.time();
        let square = t.two(BinaryOp::Multiply, time, time);
        t.one(UnaryOp::Sin, square)
    }));
    assert!(refused(|t| {
        let time = t.graph.time();
        let back = t.one(UnaryOp::Negate, time);
        t.one(UnaryOp::Exp, back)
    }));
    assert!(refused(|t| {
        let time = t.graph.time();
        let sine = t.one(UnaryOp::Sin, time);
        t.two(BinaryOp::Multiply, sine, time)
    }));
    // What is refused does not matter in a branch that is left for good.
    assert!(!refused(|t| {
        let (time, one) = (t.graph.time(), t.c(1.0));
        let early = t.two(BinaryOp::Less, time, one);
        let steep = t.one(UnaryOp::Exp, time);
        t.graph.select(early, steep, one)
    }));
}
