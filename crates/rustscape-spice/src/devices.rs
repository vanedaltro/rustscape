//! The equations of the elements.
//!
//! Each function makes the definition of one element. Its nodes, parameters and
//! inputs have the names that the plans of elements in `plan` refer to. The
//! variables `v` and `i` are the voltage from the first node to the second and
//! the current that enters at the first.

use rustscape_ir::{
    Action, BinaryOp, ChartBuilder, Component, ComponentBuilder, Diagnostic, DomainId, Expr,
    ExprKind, Extrapolation, Interpolation, Library, NodeRef, Operator, Origin, Priority, Table,
    UnaryOp,
};

use crate::evaluate::{binary, number, quantity, select, unary};

type Built<T> = Result<T, Diagnostic>;

/// What a source supplies.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Supply {
    Voltage,
    Current,
}

impl Supply {
    pub fn unit(self) -> &'static str {
        match self {
            Self::Voltage => "V",
            Self::Current => "A",
        }
    }
}

/// How a source follows time.
#[derive(Debug, Clone)]
pub(crate) enum Shape {
    Constant,
    /// `last` tells that only a number of pulses occurs.
    Pulse {
        last: bool,
    },
    Sine,
    Exponential,
    /// Frequency modulation.
    Modulated,
    /// Amplitude modulation.
    Amplitude,
    /// Straight lines between points. After the last, it goes on from a time.
    Lines {
        times: Vec<f64>,
        values: Vec<f64>,
        repeat: Option<f64>,
        delay: f64,
    },
}

/// Makes definitions with the place of an element.
pub(crate) struct Maker<'a> {
    pub library: &'a Library,
    pub electrical: DomainId,
    pub at: &'a Origin,
}

/// A definition whose first two nodes are `p` and `n`.
struct Branch<'a> {
    c: ComponentBuilder<'a>,
    v: Expr,
    i: Expr,
}

impl<'a> Maker<'a> {
    pub fn begin(&self, name: &str) -> ComponentBuilder<'a> {
        let mut c = ComponentBuilder::new(self.library, name);
        c.locate(self.at);
        c
    }

    /// What the domain calls the voltage of a node.
    pub fn voltage(&self) -> &'a str {
        self.library.domain(self.electrical).across.first().map_or("v", |own| &own.name)
    }

    /// What the domain calls the current.
    pub fn current(&self) -> &'a str {
        self.library.domain(self.electrical).through.first().map_or("i", |own| &own.name)
    }

    /// The voltage between two nodes.
    fn between(&self, c: &ComponentBuilder, p: NodeRef, n: NodeRef) -> Built<Expr> {
        let [p, n] = [p, n].map(|node| c.across(node, self.voltage()));
        Ok(binary(BinaryOp::Subtract, p?, n?, self.at))
    }

    fn branch(&self, name: &str) -> Built<Branch<'a>> {
        let mut c = self.begin(name);
        let (from, to) = (c.node("p", self.electrical)?, c.node("n", self.electrical)?);
        let v = c.variable("v", "V")?;
        let i = c.branch("i", self.current(), from, Some(to))?;
        c.equation(&v, self.between(&c, from, to)?)?;
        Ok(Branch { c, v, i })
    }

    fn times(&self, a: &Expr, b: &Expr) -> Expr {
        Expr::new(ExprKind::Product(a.clone(), b.clone()), self.at.clone())
    }

    fn over(&self, a: &Expr, b: &Expr) -> Expr {
        binary(BinaryOp::Divide, a.clone(), b.clone(), self.at)
    }

    fn plus(&self, a: &Expr, b: &Expr) -> Expr {
        binary(BinaryOp::Add, a.clone(), b.clone(), self.at)
    }

    fn minus(&self, a: &Expr, b: &Expr) -> Expr {
        binary(BinaryOp::Subtract, a.clone(), b.clone(), self.at)
    }

    fn is(&self, op: BinaryOp, a: &Expr, b: &Expr) -> Expr {
        binary(op, a.clone(), b.clone(), self.at)
    }

    /// `v = r i`.
    pub fn resistor(&self) -> Built<Component> {
        let Branch { mut c, v, i, .. } = self.branch("resistor")?;
        let r = c.parameter("r", 1.0, "Ohm")?;
        c.equation(&v, self.times(&r, &i))?;
        c.finish()
    }

    /// `v = r i` with a resistance that follows the circuit.
    pub fn varying_resistor(&self) -> Built<Component> {
        let Branch { mut c, v, i, .. } = self.branch("resistor")?;
        let r = c.input("r", "Ohm", quantity(1.0, "Ohm", self.at))?;
        c.equation(&v, self.times(&r, &i))?;
        c.finish()
    }

    /// `i = c dv/dt`.
    pub fn capacitor(&self) -> Built<Component> {
        let Branch { mut c, v, i, .. } = self.branch("capacitor")?;
        let capacitance = c.parameter("c", 1e-6, "F")?;
        c.initial(&v, quantity(0.0, "V", self.at), Priority::None)?;
        c.equation(&i, self.times(&capacitance, &v.der()))?;
        c.finish()
    }

    /// `v = l di/dt`, and with `coupled` also what other inductors add.
    pub fn inductor(&self, coupled: bool) -> Built<Component> {
        let Branch { mut c, v, i, .. } = self.branch("inductor")?;
        let l = c.parameter("l", 1e-3, "H")?;
        c.initial(&i, quantity(0.0, "A", self.at), Priority::None)?;
        let own = self.times(&l, &i.der());
        if coupled {
            let others = c.input("coupled", "V", quantity(0.0, "V", self.at))?;
            c.equation(&v, self.plus(&own, &others))?;
        } else {
            c.equation(&v, own)?;
        }
        c.finish()
    }

    /// A winding on a core that all windings share: its voltage comes from the
    /// flux of the core, which its user knows.
    pub fn winding(&self) -> Built<Component> {
        let Branch { mut c, v, .. } = self.branch("winding")?;
        c.parameter("l", 1e-3, "H")?;
        let coupled = c.input("coupled", "V", quantity(0.0, "V", self.at))?;
        c.equation(&v, &coupled)?;
        c.finish()
    }

    /// A branch without current, for a capacitance of zero, or without voltage,
    /// for an inductance of zero.
    pub fn nothing(&self, open: bool) -> Built<Component> {
        let Branch { mut c, v, i, .. } = self.branch(if open { "open" } else { "short" })?;
        if open {
            c.equation(&i, quantity(0.0, "A", self.at))?;
        } else {
            c.equation(&v, quantity(0.0, "V", self.at))?;
        }
        c.finish()
    }

    /// A source whose value follows an expression of the circuit.
    pub fn controlled(&self, supply: Supply) -> Built<Component> {
        let Branch { mut c, v, i, .. } = self.branch("controlled_source")?;
        let unit = supply.unit();
        let value = c.input("value", unit, quantity(0.0, unit, self.at))?;
        let own = if supply == Supply::Voltage { &v } else { &i };
        c.equation(own, &value)?;
        c.finish()
    }

    /// An independent source. With `scaled`, a parameter `m` multiplies its
    /// value. With `signal`, the input `ac` is added to it, which is zero except
    /// in studies of small signals.
    pub fn source(
        &self,
        supply: Supply,
        shape: &Shape,
        (scaled, signal): (bool, bool),
    ) -> Built<Component> {
        let Branch { mut c, v, i, .. } = self.branch("source")?;
        let unit = supply.unit();
        let value = match shape {
            Shape::Constant => c.parameter("dc", 0.0, unit)?,
            Shape::Pulse { last } => self.pulse(&mut c, unit, *last)?,
            Shape::Sine => self.sine(&mut c, unit)?,
            Shape::Exponential => self.exponential(&mut c, unit)?,
            Shape::Modulated | Shape::Amplitude => {
                self.modulated(&mut c, unit, matches!(shape, Shape::Amplitude))?
            }
            Shape::Lines { times, values, repeat, delay } => {
                self.lines(&mut c, unit, (times, values), *repeat, *delay)?
            }
        };
        let own = if supply == Supply::Voltage { &v } else { &i };
        let mut sum = value;
        if signal {
            sum = self.plus(&sum, &c.input("ac", unit, quantity(0.0, unit, self.at))?);
        }
        if scaled {
            sum = self.times(&c.parameter("m", 1.0, "1")?, &sum);
        }
        c.equation(own, sum)?;
        c.finish()
    }

    fn seconds(&self, value: f64) -> Expr {
        quantity(value, "s", self.at)
    }

    fn time(&self) -> Expr {
        Expr::new(ExprKind::Time, self.at.clone())
    }

    fn pulse(&self, c: &mut ComponentBuilder, unit: &str, last: bool) -> Built<Expr> {
        let (low, high) = (c.parameter("v1", 0.0, unit)?, c.parameter("v2", 1.0, unit)?);
        let first = c.parameter("td", 0.0, "s")?;
        let (rise, fall) = (c.parameter("tr", 1.0, "s")?, c.parameter("tf", 1.0, "s")?);
        let (width, period) = (c.parameter("pw", 1.0, "s")?, c.parameter("per", 1.0, "s")?);
        for (value, text) in [
            (&rise, "the rise time of a pulse must be greater than zero"),
            (&fall, "the fall time of a pulse must be greater than zero"),
            (&period, "the period of a pulse must be greater than zero"),
        ] {
            let positive = self.is(BinaryOp::Greater, value, &self.seconds(0.0));
            c.assert(positive, text, Action::Error)?;
        }
        // The begin of the latest pulse, so that no pulse can be missed.
        // Several can have passed before the start.
        let passed = self.over(&unary(UnaryOp::Negate, first.clone(), self.at), &period);
        let passed = unary(UnaryOp::Floor, passed, self.at);
        let passed = binary(BinaryOp::Maximum, passed, number(0.0, self.at), self.at);
        let delay = self.plus(&first, &self.times(&passed, &period));
        let begin = c.discrete("begin", "s", &delay)?;
        let mut next = self.is(BinaryOp::GreaterEqual, &self.time(), &self.plus(&begin, &period));
        if last {
            let count = c.parameter("np", 1.0, "1")?;
            let half = binary(BinaryOp::Subtract, count, number(1.5, self.at), self.at);
            let end = self.plus(&first, &self.times(&half, &period));
            let more = self.is(BinaryOp::Less, &begin, &end);
            next = self.is(BinaryOp::And, &more, &next);
        }
        // One event may have to do for several periods if they are tiny.
        let missed = self.over(&self.minus(&self.time(), &begin.previous()), &period);
        let missed = unary(UnaryOp::Floor, missed, self.at);
        let missed = binary(BinaryOp::Maximum, missed, number(1.0, self.at), self.at);
        c.when(next, &[(&begin, self.plus(&begin.previous(), &self.times(&missed, &period)))])?;
        let later = self.is(BinaryOp::Greater, &self.plus(&begin, &period), &begin);
        let text = "the period of a pulse is too short to change the time";
        c.assert(later, text, Action::Error)?;
        let since = self.minus(&self.time(), &begin);
        let step = self.minus(&high, &low);
        let top = self.plus(&rise, &width);
        let bottom = self.plus(&top, &fall);
        let up = self.plus(&low, &self.times(&step, &self.over(&since, &rise)));
        let falling = self.over(&self.minus(&since, &top), &fall);
        let down = self.minus(&high, &self.times(&step, &falling));
        let mut value = low.clone();
        for (end, part) in [(&bottom, &down), (&top, &high), (&rise, &up)] {
            let before = self.is(BinaryOp::Less, &since, end);
            value = select(before, part.clone(), value, self.at);
        }
        if last {
            let over = self.is(BinaryOp::GreaterEqual, &since, &period);
            value = select(over, low.clone(), value, self.at);
        }
        let waits = self.is(BinaryOp::LessEqual, &since, &self.seconds(0.0));
        Ok(select(waits, low, value, self.at))
    }

    /// The angle of an oscillation that begins with a phase in degrees.
    fn angle(&self, frequency: &Expr, since: &Expr, phase: &Expr) -> Expr {
        let turn = number(2.0 * std::f64::consts::PI, self.at);
        let degree = number(std::f64::consts::PI / 180.0, self.at);
        let turned = self.times(&turn, &self.times(frequency, since));
        self.plus(&turned, &self.times(phase, &degree))
    }

    fn sine(&self, c: &mut ComponentBuilder, unit: &str) -> Built<Expr> {
        let (middle, size) = (c.parameter("vo", 0.0, unit)?, c.parameter("va", 1.0, unit)?);
        let (frequency, delay) = (c.parameter("freq", 1.0, "Hz")?, c.parameter("td", 0.0, "s")?);
        let (damping, phase) = (c.parameter("theta", 0.0, "1/s")?, c.parameter("phase", 0.0, "1")?);
        let since = self.minus(&self.time(), &delay);
        let waits = self.is(BinaryOp::LessEqual, &self.time(), &delay);
        let since = select(waits, self.seconds(0.0), since, self.at);
        let less = unary(UnaryOp::Negate, self.times(&since, &damping), self.at);
        let less = unary(UnaryOp::Exp, less, self.at);
        let wave = unary(UnaryOp::Sin, self.angle(&frequency, &since, &phase), self.at);
        Ok(self.plus(&middle, &self.times(&size, &self.times(&less, &wave))))
    }

    fn exponential(&self, c: &mut ComponentBuilder, unit: &str) -> Built<Expr> {
        let (low, high) = (c.parameter("v1", 0.0, unit)?, c.parameter("v2", 1.0, unit)?);
        let step = self.minus(&high, &low);
        let mut value = low;
        for (k, (delay, constant)) in [("td1", "tau1"), ("td2", "tau2")].into_iter().enumerate() {
            let (delay, constant) =
                (c.parameter(delay, 0.0, "s")?, c.parameter(constant, 1.0, "s")?);
            let since = self.over(&self.minus(&delay, &self.time()), &constant);
            let rest = unary(UnaryOp::Exp, since, self.at);
            let way = self.times(&step, &self.minus(&number(1.0, self.at), &rest));
            let waits = self.is(BinaryOp::LessEqual, &self.time(), &delay);
            let part = select(waits, quantity(0.0, unit, self.at), way, self.at);
            value = if k == 0 { self.plus(&value, &part) } else { self.minus(&value, &part) };
        }
        Ok(value)
    }

    fn modulated(&self, c: &mut ComponentBuilder, unit: &str, amplitude: bool) -> Built<Expr> {
        let middle = c.parameter("vo", 0.0, unit)?;
        let size = c.parameter("va", 1.0, unit)?;
        let mut depth = c.parameter("depth", 0.0, if amplitude { unit } else { "1" })?;
        let carrier = c.parameter("fc", 1.0, "Hz")?;
        let modulation = c.parameter("fm", 1.0, "Hz")?;
        let delay = c.parameter("td", 0.0, "s")?;
        let (phase_m, phase_c) =
            (c.parameter("phasem", 0.0, "1")?, c.parameter("phasec", 0.0, "1")?);
        if !amplitude {
            // The limits that ngspice has too.
            let none = number(0.0, self.at);
            let most = self.over(&carrier, &modulation);
            let limited = binary(BinaryOp::Minimum, depth, most, self.at);
            depth = binary(BinaryOp::Maximum, limited, none, self.at);
        }
        let since = self.minus(&self.time(), &delay);
        let slow = unary(UnaryOp::Sin, self.angle(&modulation, &since, &phase_m), self.at);
        let swing = self.times(&depth, &slow);
        let fast = self.angle(&carrier, &since, &phase_c);
        let wave = if amplitude {
            self.times(&self.plus(&size, &swing), &unary(UnaryOp::Sin, fast, self.at))
        } else {
            self.times(&size, &unary(UnaryOp::Sin, self.plus(&fast, &swing), self.at))
        };
        let waits = self.is(BinaryOp::LessEqual, &self.time(), &delay);
        let zero = quantity(0.0, unit, self.at);
        Ok(select(waits, zero, self.plus(&middle, &wave), self.at))
    }

    fn table(&self, x: (&[f64], &str), y: (&[f64], &str)) -> Built<Table> {
        let hold = Extrapolation::Nearest;
        Table::gridded(&self.library.units, &[x], y, Interpolation::Linear, hold, self.at)
    }

    /// Straight lines between points. Events lead the solver to each corner, so
    /// that it cannot miss one.
    fn lines(
        &self,
        c: &mut ComponentBuilder,
        unit: &str,
        (times, values): (&[f64], &[f64]),
        repeat: Option<f64>,
        delay: f64,
    ) -> Built<Expr> {
        // Whole repetitions can have passed before the start.
        let delay = match (repeat, times.last()) {
            (Some(from), Some(end)) if -delay > *end => {
                let period = end - from;
                delay + period * ((-delay - from) / period).floor()
            }
            _ => delay,
        };
        let curve = self.table((times, "s"), (values, unit))?;
        let index: Vec<f64> = (0..times.len()).map(as_number).collect();
        let corners = self.table((&index, "1"), (times, "s"))?;
        let first = as_number(times.partition_point(|time| time + delay <= 0.0));
        let next = c.discrete("next", "1", number(first, self.at))?;
        let begin = c.discrete("begin", "s", self.seconds(delay))?;
        let last = as_number(times.len() - 1);
        let look = ExprKind::Lookup(corners, vec![next.clone()]);
        let corner = self.plus(&begin, &Expr::new(look, self.at.clone()));
        let reached = self.is(BinaryOp::GreaterEqual, &self.time(), &corner);
        let more = self.is(BinaryOp::LessEqual, &next, &number(last, self.at));
        let reached = self.is(BinaryOp::And, &more, &reached);
        let (now, before) = (next.previous(), begin.previous());
        let after = self.plus(&now, &number(1.0, self.at));
        match (repeat, times.last()) {
            (Some(from), Some(end)) => {
                let is_last = self.is(BinaryOp::GreaterEqual, &now, &number(last, self.at));
                let again = as_number(times.partition_point(|time| *time <= from));
                let period = self.plus(&before, &self.seconds(end - from));
                let step = select(is_last.clone(), number(again, self.at), after, self.at);
                let moved = select(is_last, period, before, self.at);
                c.when(reached, &[(&next, step), (&begin, moved)])?;
                // Events cannot follow each other faster than time has digits.
                let since = self.minus(&self.time(), &begin);
                let follows = self.is(BinaryOp::Less, &since, &self.seconds(2.0 * end));
                let text = "the points of a source repeat too quickly to change the time";
                c.assert(follows, text, Action::Error)?;
            }
            _ => c.when(reached, &[(&next, after)])?,
        }
        let since = self.minus(&self.time(), &begin);
        Ok(Expr::new(ExprKind::Lookup(curve, vec![since]), self.at.clone()))
    }

    /// A switch with two thresholds, controlled by a voltage or a current. The
    /// parameter `closed` is the state at the start.
    pub fn switch(&self, by: Supply) -> Built<Component> {
        let Branch { mut c, v, i, .. } = self.branch("switch")?;
        let control = self.control(&mut c, by)?;
        let (on, off) = (c.parameter("ron", 1.0, "Ohm")?, c.parameter("roff", 1e12, "Ohm")?);
        let unit = by.unit();
        let (above, below) = (c.parameter("on", 0.0, unit)?, c.parameter("off", 0.0, unit)?);
        let closed = c.parameter("closed", 0.0, "1")?;
        let ordered = self.is(BinaryOp::GreaterEqual, &above, &below);
        c.assert(ordered, "the hysteresis of a switch cannot be negative", Action::Error)?;
        let zero = quantity(0.0, "Ohm", self.at);
        let on_positive = self.is(BinaryOp::Greater, &on, &zero);
        c.assert(on_positive, "`ron` must be greater than zero", Action::Error)?;
        let off_positive = self.is(BinaryOp::Greater, &off, &zero);
        c.assert(off_positive, "`roff` must be greater than zero", Action::Error)?;
        let mut chart = ChartBuilder::new();
        chart.locate(self.at);
        let modes = [chart.mode("open"), chart.mode("closed")];
        chart.equation(modes[0], &i, self.over(&v, &off));
        chart.equation(modes[1], &v, self.times(&on, &i));
        chart.initial(modes[1], self.is(BinaryOp::Greater, &closed, &number(0.5, self.at)));
        chart.transition(modes[0], modes[1], self.is(BinaryOp::Greater, &control, &above));
        chart.transition(modes[1], modes[0], self.is(BinaryOp::Less, &control, &below));
        c.chart("state", &chart)?;
        c.finish()
    }

    fn control(&self, c: &mut ComponentBuilder, by: Supply) -> Built<Expr> {
        if by == Supply::Current {
            return c.input("control", "A", quantity(0.0, "A", self.at));
        }
        let (p, n) = (c.node("cp", self.electrical)?, c.node("cn", self.electrical)?);
        self.between(c, p, n)
    }

    /// A switch whose resistance changes gradually between two levels of its
    /// control. The logarithm of the resistance follows the polynomial
    /// `3 x^2 - 2 x^3`, which begins and ends with slope zero.
    pub fn smooth_switch(&self, by: Supply) -> Built<Component> {
        let Branch { mut c, v, i, .. } = self.branch("switch")?;
        let control = self.control(&mut c, by)?;
        let (on, off) = (c.parameter("ron", 1.0, "Ohm")?, c.parameter("roff", 1e6, "Ohm")?);
        let unit = by.unit();
        let (above, below) = (c.parameter("on", 1.0, unit)?, c.parameter("off", 0.0, unit)?);
        let zero = quantity(0.0, "Ohm", self.at);
        let on_positive = self.is(BinaryOp::Greater, &on, &zero);
        c.assert(on_positive, "`ron` must be greater than zero", Action::Error)?;
        let off_positive = self.is(BinaryOp::Greater, &off, &zero);
        c.assert(off_positive, "`roff` must be greater than zero", Action::Error)?;
        let way = self.over(&self.minus(&control, &below), &self.minus(&above, &below));
        let (none, whole) = (number(0.0, self.at), number(1.0, self.at));
        let low = self.is(BinaryOp::LessEqual, &way, &none);
        let high = self.is(BinaryOp::GreaterEqual, &way, &whole);
        let square = self.times(&way, &way);
        let bend = self.minus(&number(3.0, self.at), &self.times(&number(2.0, self.at), &way));
        let inside = select(high, whole, self.times(&square, &bend), self.at);
        let share = select(low, none, inside, self.at);
        let ratio = unary(UnaryOp::Ln, self.over(&off, &on), self.at);
        let factor = unary(UnaryOp::Exp, self.times(&share, &ratio), self.at);
        c.equation(&i, self.times(&self.over(&v, &off), &factor))?;
        c.finish()
    }

    /// A line without losses. What enters at one end arrives at the other after
    /// a delay (Branin, "Transient analysis of lossless transmission lines",
    /// Proc. IEEE 55(11), 1967). It begins without waves if it is `at_rest`,
    /// otherwise as if its present state had always been there.
    pub fn line(&self, at_rest: bool) -> Built<Component> {
        let Branch { mut c, v, i, .. } = self.branch("line")?;
        let (p, n) = (c.node("p2", self.electrical)?, c.node("n2", self.electrical)?);
        let far = c.variable("v2", "V")?;
        let entering = c.branch("i2", self.current(), p, Some(n))?;
        c.equation(&far, self.between(&c, p, n)?)?;
        let (z, delay) = (c.parameter("z0", 50.0, "Ohm")?, c.parameter("td", 1e-9, "s")?);
        let none = self.seconds(0.0);
        let positive = self.is(BinaryOp::Greater, &delay, &none);
        c.assert(positive, "the delay of a line must be greater than zero", Action::Error)?;
        let arriving = |c: &mut ComponentBuilder, name: &str, v: &Expr, i: &Expr| {
            let input = self.plus(v, &self.times(&z, i));
            let (delay, maximum) = (delay.clone(), None);
            let history = at_rest.then(|| quantity(0.0, "V", self.at));
            c.operator(name, &Operator::Delay { input, delay, maximum, history })
        };
        let from_near = arriving(&mut c, "forward", &v, &i)?;
        let from_far = arriving(&mut c, "backward", &far, &entering)?;
        c.equation(&v, self.plus(&self.times(&z, &i), &from_far))?;
        c.equation(&far, self.plus(&self.times(&z, &entering), &from_near))?;
        c.finish()
    }
}

/// Whole numbers below 2^53 are exact.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn as_number(count: usize) -> f64 {
    count as f64
}
