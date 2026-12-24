//! Models whose states somebody else integrates.
//!
//! The solver here is the classical method of Runge and Kutta with steps that
//! are cut at sign changes of the indicators, as an importing tool would do it.
#![allow(clippy::unwrap_used)]

mod common;

use common::{close, compiled, simulator, single, text, tight};
use rustscape_ir::{BinaryOp, ChartBuilder, Expr, Model, Operator, Priority, Trigger, UnaryOp};
use rustscape_solve::{Exchange, Layout, Settings};

fn q(value: f64, unit: &str) -> Expr {
    Expr::quantity(value, unit)
}

fn above(a: impl Into<Expr>, b: impl Into<Expr>) -> Expr {
    a.into().combine(BinaryOp::Greater, b.into())
}

fn exchange(model: &Model) -> Exchange {
    let model = compiled(model);
    let layout = Layout::new(&model).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    Exchange::new(model, tight(1e-10), layout).unwrap()
}

fn layout(model: &Model) -> Layout {
    Layout::new(&compiled(model)).unwrap()
}

/// The other program.
struct Solver {
    unit: Exchange,
    time: f64,
    next: Option<f64>,
    events: Vec<f64>,
}

impl Solver {
    fn new(mut unit: Exchange) -> Self {
        unit.start().unwrap_or_else(|errors| panic!("{}", text(&errors)));
        let next = unit.event().unwrap().next;
        Self { unit, time: 0.0, next, events: Vec::new() }
    }

    fn slope(&mut self, time: f64, states: &[f64]) -> Vec<f64> {
        self.unit.set_time(time);
        self.unit.set_states(states);
        self.unit.derivatives().unwrap_or_else(|errors| panic!("{}", text(&errors)))
    }

    fn step(&mut self, from: &[f64], length: f64) -> Vec<f64> {
        let (start, middle) = (self.time, self.time + 0.5 * length);
        let to = |k: &[f64], h: f64| -> Vec<f64> {
            from.iter().zip(k).map(|(x, k)| x + h * k).collect()
        };
        let a = self.slope(start, from);
        let b = self.slope(middle, &to(&a, 0.5 * length));
        let c = self.slope(middle, &to(&b, 0.5 * length));
        let d = self.slope(start + length, &to(&c, length));
        let sum: Vec<f64> =
            (0..from.len()).map(|k| (a[k] + 2.0 * (b[k] + c[k]) + d[k]) / 6.0).collect();
        to(&sum, length)
    }

    /// The indicators after a step, with the states there.
    fn after(&mut self, from: &[f64], h: f64) -> (Vec<f64>, Vec<f64>) {
        let states = self.step(from, h);
        self.unit.set_time(self.time + h);
        self.unit.set_states(&states);
        (self.unit.indicators().unwrap(), states)
    }

    fn run(&mut self, to: f64, longest: f64) {
        while self.time < to {
            let from = self.unit.states().to_vec();
            let before = self.unit.indicators().unwrap();
            let changes =
                |after: &[f64]| before.iter().zip(after).any(|(a, b)| (*a > 0.0) != (*b > 0.0));
            let end = to.min(self.next.unwrap_or(to)).min(self.time + longest);
            let mut h = end - self.time;
            let mut passed = changes(&self.after(&from, h).0);
            if passed {
                let mut low = 0.0;
                while h - low > 1e-12 {
                    let middle = f64::midpoint(low, h);
                    if changes(&self.after(&from, middle).0) {
                        h = middle;
                    } else {
                        low = middle;
                    }
                }
            }
            self.after(&from, h);
            self.time = if passed { self.time + h } else { end };
            self.unit.set_time(self.time);
            passed |= self.next.is_some_and(|next| self.time >= next);
            let asked = self.unit.complete_step();
            passed |= asked.unwrap_or_else(|errors| panic!("{}", text(&errors)));
            if passed {
                self.events.push(self.time);
                self.next = self.unit.event().unwrap().next;
            }
        }
    }

    /// The times of events. A value that has passed its limit by a rounding
    /// error can pass it again at once, which does not count.
    fn event_times(&self) -> Vec<f64> {
        let mut times = self.events.clone();
        times.dedup_by(|later, earlier| *later - *earlier < 1e-11);
        times
    }

    fn value(&mut self, name: &str) -> f64 {
        self.unit.derivatives().unwrap();
        self.unit.run().value(name).unwrap()
    }
}

/// Two inertias on one shaft: three equations of motion, one speed.
#[test]
fn coupled_inertias_have_one_speed() {
    let model = single(|c| {
        let (a, b) = (c.variable("a", "rad/s")?, c.variable("b", "rad/s")?);
        let torque = c.variable("torque", "N*m")?;
        c.initial(&a, q(10.0, "rad/s"), Priority::High)?;
        let rad = q(1.0, "rad");
        c.equation(q(2.0, "kg*m^2") * a.der() / &rad, -&torque)?;
        // The second turns three times as fast and has friction.
        let drag = q(0.5, "N*m*s/rad") * &b;
        c.equation(q(4.0, "kg*m^2") * b.der() / &rad, &torque / 3.0 - drag)?;
        c.equation(&b, 3.0 * &a)
    });
    let found = layout(&model);
    assert_eq!((found.names.len(), found.numbered), (1, false), "{found:?}");
    let mut solver = Solver::new(exchange(&model));
    assert_eq!(solver.unit.indicator_count(), 0);
    solver.run(4.0, 0.02);
    // (2 + 9*4) da/dt = -9*0.5 a
    close(solver.value("a"), 10.0 * (-4.5_f64 * 4.0 / 38.0).exp(), 1e-8);
    close(solver.value("b"), 30.0 * (-4.5_f64 * 4.0 / 38.0).exp(), 3e-8);
}

/// A pendulum in Cartesian coordinates, whose states depend on its position.
#[test]
fn a_pendulum_turns_over_with_two_states() {
    let model = single(|c| {
        let mut parts = Vec::new();
        for (name, place, speed) in [("x", 1.0, 0.0), ("y", 0.0, -7.0)] {
            let r = c.variable(name, "m")?;
            let v = c.variable(&format!("v{name}"), "m/s")?;
            c.initial(&r, q(place, "m"), Priority::High)?;
            c.initial(&v, q(speed, "m/s"), Priority::High)?;
            c.equation(r.der(), &v)?;
            parts.push((r, v));
        }
        let pull = c.variable("pull", "s^-2")?;
        let [(x, vx), (y, vy)] = &parts[..] else { unreachable!() };
        c.equation(vx.der(), -&pull * x)?;
        c.equation(vy.der(), -&pull * y - q(9.81, "m/s^2"))?;
        c.equation(x * x + y * y, q(1.0, "m^2"))
    });
    let found = layout(&model);
    assert_eq!(found, Layout { names: vec!["state(1)".into(), "state(2)".into()], numbered: true });
    let mut solver = Solver::new(exchange(&model));
    solver.run(3.0, 5e-4);
    // It went through both axes, so the choice changed.
    assert!(solver.events.len() >= 3, "{:?}", solver.events);
    let (x, y) = (solver.value("x"), solver.value("y"));
    let (vx, vy) = (solver.value("vx"), solver.value("vy"));
    close(x.hypot(y), 1.0, 1e-9);
    close(x * vx + y * vy, 0.0, 1e-9);
    close(f64::midpoint(vx * vx, vy * vy) + 9.81 * y, 24.5, 1e-6);
    // The same motion as an angle, integrated separately.
    let (mut angle, mut speed) = (0.0_f64, -7.0_f64);
    let h = 1e-4;
    for _ in 0..30_000 {
        let slope = |angle: f64| -9.81 * angle.cos();
        let half = speed + 0.5 * h * slope(angle);
        let k1 = (speed, slope(angle));
        let k2 = (half, slope(angle + 0.5 * h * k1.0));
        let k3 = (speed + 0.5 * h * k2.1, slope(angle + 0.5 * h * k2.0));
        let k4 = (speed + h * k3.1, slope(angle + h * k3.0));
        angle += h * (k1.0 + 2.0 * (k2.0 + k3.0) + k4.0) / 6.0;
        speed += h * (k1.1 + 2.0 * (k2.1 + k3.1) + k4.1) / 6.0;
    }
    close(x, angle.cos(), 1e-6);
    close(y, angle.sin(), 1e-6);
}

#[test]
fn a_ball_bounces() {
    let model = single(|c| {
        let (h, v) = (c.variable("h", "m")?, c.variable("v", "m/s")?);
        let (count, kick) =
            (c.discrete("count", "1", 0.0)?, c.discrete("kick", "m/s", q(0.0, "m/s"))?);
        c.initial(&h, q(1.0, "m"), Priority::High)?;
        let hit = h.combine(BinaryOp::Less, q(0.0, "m"));
        c.when(hit.clone(), &[(&count, count.previous() + 1.0), (&kick, -0.5 * v.previous())])?;
        c.equation(h.der(), &v)?;
        let fall = Operator::Integral { input: q(-10.0, "m/s^2"), initial: kick, reset: Some(hit) };
        c.operator_for(&v, &fall)
    });
    let mut solver = Solver::new(exchange(&model));
    solver.run(1.0, 0.01);
    // It falls for sqrt(0.2) s and then flies for as long.
    let first = 0.2_f64.sqrt();
    let events = solver.event_times();
    assert_eq!(events.len(), 2, "{events:?}");
    close(events[0], first, 1e-9);
    close(events[1], 2.0 * first, 1e-9);
    assert_eq!(solver.value("count").to_bits(), 2.0_f64.to_bits());
    let since = 1.0 - 2.0 * first;
    close(solver.value("h"), 0.25 * 10.0 * first * since - 5.0 * since * since, 1e-8);
}

/// Two states become one when the clutch locks.
#[test]
fn a_clutch_that_locks_keeps_its_states() {
    let model = single(|c| {
        let (a, b) = (c.variable("a", "rad/s")?, c.variable("b", "rad/s")?);
        let torque = c.variable("torque", "N*m")?;
        c.initial(&a, q(100.0, "rad/s"), Priority::High)?;
        c.initial(&b, q(-20.0, "rad/s"), Priority::High)?;
        let rad = q(1.0, "rad");
        c.equation(q(2.0, "kg*m^2") * a.der() / &rad, -&torque)?;
        c.equation(q(3.0, "kg*m^2") * b.der() / &rad, &torque)?;
        let mut chart = ChartBuilder::new();
        let (slip, lock) = (chart.mode("slip"), chart.mode("lock"));
        chart.equation(slip, &torque, q(1.0, "N*m"));
        chart.equation(lock, &a, &b);
        chart.transition(slip, lock, above(Expr::time(), q(0.5, "s")));
        c.chart("clutch", &chart).map(|_| ())
    });
    assert_eq!(layout(&model), Layout { names: vec!["a".into(), "b".into()], numbered: false });
    let settings = Settings { conserve_impulses: true, ..tight(1e-10) };
    let compiled = compiled(&model);
    let found = Layout::new(&compiled).unwrap();
    let mut solver = Solver::new(Exchange::new(compiled, settings, found).unwrap());
    let known = solver.next.unwrap();
    // At 0.5 itself, `time > 0.5` is still false, but nobody can make a step to
    // the next number.
    assert_eq!(known.to_bits(), 0.5_f64.to_bits());
    solver.run(1.0, 0.1);
    assert_eq!(solver.events.len(), 1);
    // Momentum is kept: (2*100 - 3*20)/5.
    close(solver.value("a"), 28.0, 1e-9);
    close(solver.value("b"), 28.0, 1e-9);
    assert_eq!(solver.unit.states().len(), 2);
}

/// Jumps of signals that follow time or states without any chart.
#[test]
fn jumps_in_equations_are_events() {
    let model = single(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        let teeth = c.variable("teeth", "1")?;
        c.initial(&x, 0.0, Priority::High)?;
        c.initial(&y, 0.0, Priority::High)?;
        c.equation(x.der() * q(1.0, "s"), 1.0)?;
        // How much of a sawtooth in x has passed.
        c.equation(&teeth, x.combine(BinaryOp::Modulo, 0.4))?;
        c.equation(y.der() * q(1.0, "s"), &teeth + (&x - 0.7).apply(UnaryOp::Sign))
    });
    let mut solver = Solver::new(exchange(&model));
    solver.run(1.0, 0.05);
    let expected = [0.4, 0.7, 0.8];
    let events = solver.event_times();
    assert_eq!(events.len(), 3, "{events:?}");
    for (event, expected) in events.iter().zip(expected) {
        close(*event, expected, 1e-9);
    }
    // Two triangles and one of width 0.2, and the sign for 0.7 and 0.3.
    close(solver.value("y"), 0.08 + 0.08 + 0.02 - 0.7 + 0.3, 1e-8);
}

/// Jumps at known times, two of them at 0.5, are reported before they happen.
#[test]
fn known_times_are_announced() {
    let model = single(|c| {
        let (y, saw) = (c.variable("y", "1")?, c.variable("saw", "s")?);
        c.initial(&y, 0.0, Priority::High)?;
        c.equation(&saw, Expr::time().combine(BinaryOp::Modulo, q(0.25, "s")))?;
        let late = above(Expr::time(), q(0.5, "s")).select(1.0, -1.0);
        c.equation(y.der() * q(1.0, "s"), &saw / q(1.0, "s") + late)
    });
    let mut solver = Solver::new(exchange(&model));
    solver.run(0.9, 0.04);
    let exact = [0.25_f64, 0.5, 0.75].map(f64::to_bits);
    assert_eq!(solver.events.iter().map(|time| time.to_bits()).collect::<Vec<_>>(), exact);
    // Three triangles and a part of the fourth, and the sign for 0.5 and 0.4.
    let triangles = 3.0 * 0.25 * 0.25 / 2.0 + 0.15 * 0.15 / 2.0;
    close(solver.value("y"), triangles - 0.5 + 0.4, 1e-10);
}

/// Saved states can be used by another exchange, and points that were only
/// tried leave no trace.
#[test]
fn saving_and_trying() {
    let model = single(|c| {
        let (x, root) = (c.variable("x", "1")?, c.variable("root", "1")?);
        c.initial(&x, 0.0, Priority::High)?;
        c.initial(&root, 1.0, Priority::Low)?;
        // Two solutions; which one is found depends on where one begins.
        c.equation(&root * &root, 1.0 + &x)?;
        c.equation(x.der() * q(1.0, "s"), &root)
    });
    let shared = compiled(&model);
    let found = Layout::new(&shared).unwrap();
    let make = || Exchange::new(shared.clone(), tight(1e-10), found.clone()).unwrap();
    let mut one = Solver::new(make());
    one.run(0.5, 0.01);
    let saved = one.unit.save();
    let expected = one.slope(0.6, &[0.9]);
    let mut two = make();
    two.restore(&saved).unwrap();
    // No solution there, and then the same as if nothing had been tried.
    two.set_states(&[-5.0]);
    assert!(two.derivatives().is_err());
    two.set_states(&[2.0]);
    two.derivatives().unwrap();
    two.set_time(0.6);
    two.set_states(&[0.9]);
    let bits = |list: &[f64]| list.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&two.derivatives().unwrap()), bits(&expected));
    // x = (1 + t/2)^2 - 1
    close(saved_state(&mut one, &saved), 1.25_f64.powi(2) - 1.0, 1e-9);
}

fn saved_state(solver: &mut Solver, saved: &rustscape_solve::SavedExchange) -> f64 {
    solver.unit.restore(saved).unwrap();
    solver.unit.states()[0]
}

#[test]
fn delays_need_the_solver() {
    let model = single(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.equation(&x, Expr::time() / q(1.0, "s"))?;
        let delay = q(0.1, "s");
        let input = x.clone();
        let past = Operator::Delay { input, delay, maximum: None, history: Some(0.0.into()) };
        c.operator_for(&y, &past)
    });
    let errors = Layout::new(&compiled(&model)).unwrap_err();
    assert_eq!(errors[0].code.as_deref(), Some("not-exchangeable"), "{}", text(&errors));
}

#[test]
fn events_of_steps_need_the_solver() {
    let timer = Trigger::Timer(q(0.1, "s"), Some(q(0.1, "s")));
    for trigger in [timer, Trigger::End, Trigger::Any(vec![Trigger::Start, Trigger::Point])] {
        let model = single(|c| {
            let n = c.discrete("n", "1", 0.0)?;
            c.clause(&[(trigger.clone(), &[(&n, n.previous() + 1.0)])])
        });
        let errors = Layout::new(&compiled(&model)).unwrap_err();
        assert_eq!(errors[0].code.as_deref(), Some("not-exchangeable"), "{}", text(&errors));
    }
}

/// Runs can begin at another time and with other values than the model says.
#[test]
fn other_starts() {
    let model = single(|c| {
        let x = c.variable("x", "1")?;
        c.initial(&x, 1.0, Priority::High)?;
        c.equation(x.der() * q(1.0, "s"), Expr::time() / q(1.0, "s"))
    });
    let mut run = simulator(&model, tight(1e-9));
    run.begin_at(2.0).unwrap();
    run.set_initial("x", 5.0).unwrap();
    assert!(run.set_initial("z", 5.0).is_err());
    assert!(run.set_initial("x", f64::NAN).is_err());
    run.advance(4.0).unwrap();
    close(run.value("x").unwrap(), 5.0 + 0.5 * (16.0 - 4.0), 1e-7);
    assert!(run.begin_at(0.0).is_err());
}
