//! Sharing, lazy evaluation, derivatives, and unit and size checks.
#![allow(clippy::unwrap_used, clippy::many_single_char_names)]

mod common;

use common::{Outcome, Values};
use rustscape_ir::{
    BinaryOp, ComponentBuilder, DEFAULT_SIZE_LIMIT, Environment, Expr, ExprId, Graph, HostId,
    Library, Model, Number, Op, Shape, UnaryOp, VariableId, compare,
};

/// A model with dimensionless `x` and `y` and the residual `f(x, y) - 0`.
fn model_of(library: &mut Library, f: impl Fn(&Expr, &Expr) -> Expr) -> (Model, ExprId) {
    let mut c = ComponentBuilder::new(library, "Test");
    let (x, y) = (c.variable("x", "1").unwrap(), c.variable("y", "1").unwrap());
    c.equation(f(&x, &y), 0.0).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let model = library.flatten(id).unwrap();
    let residual = model.equations[0].residual;
    (model, residual)
}

fn value(model: &Model, id: ExprId, x: f64, y: f64) -> f64 {
    model.graph.evaluate(id, &Values::new(model, &[("x", x), ("y", y)], &[]))
}

#[test]
fn identical_expressions_share_one_node() {
    let mut library = Library::new();
    let (model, residual) =
        model_of(&mut library, |x, y| (x * y + 1.0).apply(UnaryOp::Sin) / (x * y + 1.0));
    let count = |wanted: BinaryOp| {
        let reachable = model.graph.reachable(&[residual]);
        let is = |id: &&ExprId| matches!(model.graph.op(**id), Op::Binary(op, ..) if *op == wanted);
        reachable.iter().filter(is).count()
    };
    assert_eq!(count(BinaryOp::Multiply), 1);
    assert_eq!(count(BinaryOp::Add), 1);

    let mut graph = Graph::default();
    let (a, b) = (graph.constant(1.0), graph.constant(1.0));
    assert_eq!(a, b);
    assert_ne!(graph.constant(0.0), graph.constant(-0.0));
}

/// Fails the test if a host function is called.
struct Forbidden<'a>(Values<'a>);

impl Environment<f64> for Forbidden<'_> {
    fn atom(&self, graph: &Graph, atom: &Op, element: u32) -> f64 {
        self.0.atom(graph, atom, element)
    }

    fn call(&self, _host: HostId, _arguments: &[f64]) -> f64 {
        panic!("the unselected side was evaluated")
    }
}

#[test]
fn only_the_selected_side_is_evaluated() {
    let mut library = Library::new();
    let host = library.add_host_function("f", &["1"], "1", &[None]).unwrap();
    let guard = |x: &Expr, _: &Expr| {
        x.combine(BinaryOp::GreaterEqual, 0.0).select(Expr::call(host, vec![x.clone()]), 0.0)
    };
    let (model, id) = model_of(&mut library, guard);
    let run = |x| model.graph.evaluate(id, &Forbidden(Values::new(&model, &[("x", x)], &[])));
    assert_eq!(run(-1.0), 0.0);
    assert!(std::panic::catch_unwind(|| run(1.0)).is_err());

    let (model, id) = model_of(&mut library, |x, _| {
        x.combine(BinaryOp::GreaterEqual, 0.0).select(x.apply(UnaryOp::Sqrt), 0.0)
    });
    assert_eq!(value(&model, id, -4.0, 0.0), 0.0);
    assert_eq!(value(&model, id, 4.0, 0.0), 2.0);

    // `and` and `or` stop as soon as the answer is known.
    for (op, x) in [(BinaryOp::And, -1.0), (BinaryOp::Or, 1.0)] {
        let (model, id) = model_of(&mut library, |x, _| {
            let first = x.combine(BinaryOp::Greater, 0.0);
            let second = Expr::call(host, vec![x.clone()]).combine(BinaryOp::Greater, 0.0);
            first.combine(op, second).select(1.0, 0.0)
        });
        model.graph.evaluate(id, &Forbidden(Values::new(&model, &[("x", x)], &[])));
    }
}

/// A complex number. The imaginary part of `f(x + ih)` divided by `h` is the
/// derivative of `f`, without subtracting nearly equal numbers.
#[derive(Debug, Clone, Copy)]
struct Complex(f64, f64);

impl Complex {
    fn ln(self) -> Self {
        Self(self.0.hypot(self.1).ln(), self.1.atan2(self.0))
    }

    fn exp(self) -> Self {
        let size = self.0.exp();
        Self(size * self.1.cos(), size * self.1.sin())
    }

    fn sqrt(self) -> Self {
        let log = self.ln();
        Self(0.5 * log.0, 0.5 * log.1).exp()
    }

    fn times(self, other: Self) -> Self {
        Self(self.0 * other.0 - self.1 * other.1, self.0 * other.1 + self.1 * other.0)
    }

    fn over(self, other: Self) -> Self {
        let size = other.0 * other.0 + other.1 * other.1;
        let Self(re, im) = self.times(Self(other.0, -other.1));
        Self(re / size, im / size)
    }

    fn plus(self, other: Self) -> Self {
        Self(self.0 + other.0, self.1 + other.1)
    }

    fn scale(self, factor: f64) -> Self {
        Self(self.0 * factor, self.1 * factor)
    }
}

const ONE: Complex = Complex(1.0, 0.0);
const I: Complex = Complex(0.0, 1.0);

impl Number for Complex {
    fn from_f64(value: f64) -> Self {
        Self(value, 0.0)
    }

    fn real(self) -> f64 {
        self.0
    }

    /// Each function is written from its exponential definition, independently
    /// of the derivative rules under test.
    fn unary(self, op: UnaryOp) -> Self {
        let squared = self.times(self);
        match op {
            UnaryOp::Quiet => self,
            UnaryOp::Negate => self.scale(-1.0),
            UnaryOp::Not | UnaryOp::Sign | UnaryOp::Floor | UnaryOp::Ceil => {
                Self(self.0.unary(op), 0.0)
            }
            UnaryOp::Abs => self.scale(self.0.signum()),
            UnaryOp::Sqrt => self.sqrt(),
            UnaryOp::Exp => self.exp(),
            UnaryOp::Ln => self.ln(),
            UnaryOp::Log10 => self.ln().scale(1.0 / std::f64::consts::LN_10),
            UnaryOp::Sinh => self.exp().plus(self.scale(-1.0).exp().scale(-1.0)).scale(0.5),
            UnaryOp::Cosh => self.exp().plus(self.scale(-1.0).exp()).scale(0.5),
            UnaryOp::Tanh => self.unary(UnaryOp::Sinh).over(self.unary(UnaryOp::Cosh)),
            UnaryOp::Sin => self.times(I).unary(UnaryOp::Sinh).over(I),
            UnaryOp::Cos => self.times(I).unary(UnaryOp::Cosh),
            UnaryOp::Tan => self.unary(UnaryOp::Sin).over(self.unary(UnaryOp::Cos)),
            UnaryOp::Asinh => self.plus(squared.plus(ONE).sqrt()).ln(),
            UnaryOp::Acosh => self.plus(squared.plus(ONE.scale(-1.0)).sqrt()).ln(),
            UnaryOp::Atanh => ONE.plus(self).over(ONE.plus(self.scale(-1.0))).ln().scale(0.5),
            UnaryOp::Asin => self.times(I).unary(UnaryOp::Asinh).over(I),
            UnaryOp::Acos => {
                Self(std::f64::consts::FRAC_PI_2, 0.0).plus(self.unary(UnaryOp::Asin).scale(-1.0))
            }
            // A first order step, which is enough for a tiny imaginary part.
            UnaryOp::Erf | UnaryOp::Erfc => {
                let slope = std::f64::consts::FRAC_2_SQRT_PI * (-self.0 * self.0).exp();
                let sign = if op == UnaryOp::Erf { 1.0 } else { -1.0 };
                Self(self.0.unary(op), sign * slope * self.1)
            }
            UnaryOp::Atan => self.times(I).unary(UnaryOp::Atanh).over(I),
        }
    }

    fn binary(self, op: BinaryOp, other: Self) -> Self {
        match op {
            BinaryOp::Add => self.plus(other),
            BinaryOp::Subtract => self.plus(other.scale(-1.0)),
            BinaryOp::Multiply => self.times(other),
            BinaryOp::Divide => self.over(other),
            BinaryOp::Power => other.times(self.ln()).exp(),
            BinaryOp::Atan2 => other
                .plus(self.times(I))
                .ln()
                .over(I)
                .plus(other.times(other).plus(self.times(self)).sqrt().ln().over(I).scale(-1.0)),
            BinaryOp::Minimum if self.0 <= other.0 => self,
            BinaryOp::Maximum if self.0 >= other.0 => self,
            BinaryOp::Minimum | BinaryOp::Maximum => other,
            BinaryOp::Modulo if other.0 == 0.0 => self,
            BinaryOp::Modulo => self.plus(other.scale(-(self.0 / other.0).floor())),
            comparison => Self(f64::from(compare(comparison, self.0, other.0)), 0.0),
        }
    }
}

struct Point(Complex, Complex);

impl Environment<Complex> for Point {
    fn atom(&self, _graph: &Graph, atom: &Op, _element: u32) -> Complex {
        match atom {
            Op::Variable(id) if id.index() == 0 => self.0,
            Op::Variable(_) => self.1,
            other => panic!("unexpected {other:?}"),
        }
    }

    fn call(&self, _host: HostId, _arguments: &[Complex]) -> Complex {
        panic!("no host functions here")
    }
}

/// Compares both partial derivatives with the complex step.
fn check_derivatives(name: &str, f: impl Fn(&Expr, &Expr) -> Expr, points: &[(f64, f64)]) {
    let (mut model, residual) = model_of(&mut Library::new(), f);
    for (index, variable) in ["x", "y"].into_iter().enumerate() {
        let id = model.variable(variable).unwrap();
        let atom = model.graph.variable(id, Shape::SCALAR);
        let derivative =
            model.graph.differentiate(residual, atom, &[], DEFAULT_SIZE_LIMIT).unwrap();
        for &(x, y) in points {
            let exact = derivative.expression.map_or(0.0, |d| value(&model, d, x, y));
            // Small enough for a truncation error, and large enough for a
            // rounding error, of about 1e-10.
            let step = 1e-6;
            let (hx, hy) = if index == 0 { (step, 0.0) } else { (0.0, step) };
            let point = Point(Complex(x, hx), Complex(y, hy));
            let expected = model.graph.evaluate(residual, &point).1 / step;
            assert!(
                (exact - expected).abs() <= 1e-8 * expected.abs().max(1.0),
                "d({name})/d{variable} at ({x}, {y}): {exact} instead of {expected}"
            );
        }
    }
}

#[test]
fn unary_derivatives_match_complex_step() {
    use UnaryOp::{
        Abs, Acos, Acosh, Asin, Asinh, Atan, Atanh, Ceil, Cos, Cosh, Erf, Erfc, Exp, Floor, Ln,
        Log10, Negate, Not, Sign, Sin, Sinh, Sqrt, Tan, Tanh,
    };
    let both = [(0.3, 0.0), (-0.7, 0.0), (0.05, 0.0)];
    let positive = [(0.3, 0.0), (2.5, 0.0)];
    for op in [
        Negate, Abs, Sign, Floor, Ceil, Exp, Sin, Cos, Tan, Asin, Acos, Atan, Sinh, Cosh, Tanh,
        Asinh, Atanh, Erf, Erfc,
    ] {
        // The inner factor also tests the chain rule.
        check_derivatives(&format!("{op:?}"), |x, _| (x * 1.1).apply(op), &both);
    }
    for op in [Sqrt, Ln, Log10] {
        check_derivatives(&format!("{op:?}"), |x, _| (x * 1.1).apply(op), &positive);
    }
    check_derivatives("Acosh", |x, _| x.apply(Acosh), &[(1.2, 0.0), (4.0, 0.0)]);
    let not = |x: &Expr, _: &Expr| x.combine(BinaryOp::Less, 0.0).apply(Not).select(x * x, x);
    check_derivatives("Not", not, &both);
}

#[test]
fn binary_derivatives_match_complex_step() {
    use BinaryOp::{
        Add, And, Atan2, Divide, Equal, Greater, GreaterEqual, Less, LessEqual, Maximum, Minimum,
        Modulo, Multiply, NotEqual, Or, Power, Subtract,
    };
    let points = [(0.7, 1.9), (2.5, 0.4), (3.1, 2.2)];
    for op in [Add, Subtract, Multiply, Divide, Power, Atan2, Minimum, Maximum, Modulo] {
        check_derivatives(&format!("{op:?}"), |x, y| (x * y).combine(op, y + 0.5), &points);
        check_derivatives(&format!("{op:?} left"), |x, _| x.combine(op, 1.7), &points);
        check_derivatives(&format!("{op:?} right"), |_, y| Expr::from(1.7).combine(op, y), &points);
    }
    for op in [Less, LessEqual, Greater, GreaterEqual, Equal, NotEqual] {
        check_derivatives(
            &format!("{op:?}"),
            |x, y| x.combine(op, y).select(x * x, x * y),
            &points,
        );
    }
    for op in [And, Or] {
        let f = |x: &Expr, y: &Expr| {
            let test = x.combine(Less, 1.0).combine(op, y.combine(Less, 1.0));
            test.select(x * y, x.pow(3.0))
        };
        check_derivatives(&format!("{op:?}"), f, &points);
    }
    check_derivatives("composite", |x, y| (x * y).apply(UnaryOp::Sin) / (y + x.pow(2.0)), &points);
}

#[test]
fn powers_have_finite_slopes_at_zero() {
    for (exponent, slope) in [(0.0, 0.0), (1.0, 1.0), (2.0, 0.0), (3.0, 0.0)] {
        let (mut model, residual) = model_of(&mut Library::new(), |x, _| x.pow(exponent));
        let atom = model.graph.variable(model.variable("x").unwrap(), Shape::SCALAR);
        let result = model.graph.differentiate(residual, atom, &[], 100).unwrap();
        let actual = result.expression.map_or(0.0, |d| value(&model, d, 0.0, 0.0));
        assert_eq!(actual, slope, "x^{exponent}");
    }
}

#[test]
fn host_functions_use_their_derivative_or_differencing() {
    let mut library = Library::new();
    let slope = library.add_host_function("slope", &["1"], "1", &[None]).unwrap();
    let smooth = library.add_host_function("smooth", &["1"], "1", &[Some(slope)]).unwrap();
    let plain = library.add_host_function("plain", &["1"], "1", &[None]).unwrap();
    for (host, noted) in [(smooth, false), (plain, true)] {
        let (mut model, id) = model_of(&mut library, |x, _| Expr::call(host, vec![x * 2.0]));
        let atom = model.graph.variable(model.variable("x").unwrap(), Shape::SCALAR);
        let hosts = model.hosts.clone();
        let result = model.graph.differentiate(id, atom, &hosts, 100).unwrap();
        assert_eq!(result.notes.len(), usize::from(noted));
        let actual = value(&model, result.expression.unwrap(), 0.5, 0.0);
        if noted {
            assert!(result.notes[0].to_string().contains("`plain`"));
            // The test host computes x^3, so the slope at 2 * 0.5 is 3 * 2.
            assert!((actual - 6.0).abs() < 1e-8, "{actual}");
        } else {
            // The declared derivative is also x^3 here: 1 * 2.
            assert_eq!(actual, 2.0);
        }
    }
}

#[test]
fn oversized_derivatives_are_refused() {
    let (mut model, id) = model_of(&mut Library::new(), |x, y| {
        (0..50).fold(x.clone(), |sum, i| (sum * y + f64::from(i)).apply(UnaryOp::Sin))
    });
    let atom = model.graph.variable(model.variable("y").unwrap(), Shape::SCALAR);
    let error = model.graph.differentiate(id, atom, &[], 20).unwrap_err();
    assert!(error.to_string().contains("more than 20 operations"), "{error}");
    assert!(model.graph.differentiate(id, atom, &[], 1000).is_ok());
}

/// Builds with one voltage, one current and one length in scope.
fn failure(f: impl Fn(&mut ComponentBuilder, &Expr, &Expr) -> Outcome) -> String {
    let library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Test");
    let (v, i) = (c.variable("v", "mV").unwrap(), c.variable("i", "A").unwrap());
    let error = f(&mut c, &v, &i).unwrap_err();
    assert!(error.labels.iter().all(|(o, _)| o.to_string().contains("expressions.rs:")), "{error}");
    error.to_string()
}

#[test]
fn mismatched_units_show_both_units_and_places() {
    let line = line!() + 2;
    let text = failure(|c, v, i| {
        let (left, right) = (v * 2.0, i * 3.0);
        c.equation(left + right, Expr::quantity(0.0, "V"))
    });
    assert!(text.contains("cannot add"), "{text}");
    assert!(text.contains("has unit A"), "{text}");
    assert!(text.contains("kg*m^2*s^-3*A^-1"), "{text}");
    assert_eq!(text.matches(&format!("expressions.rs:{line}:")).count(), 2, "{text}");

    let text = failure(|c, v, i| c.equation(v, i));
    assert!(text.contains("cannot equate `mV` and `A`"), "{text}");
    let text = failure(|c, v, i| c.equation(v.combine(BinaryOp::Less, i).select(1.0, 0.0), 0.0));
    assert!(text.contains("cannot compare `mV` and `A`"), "{text}");
}

#[test]
fn other_unit_and_kind_errors() {
    let zero = || Expr::quantity(0.0, "V");
    for (expected, text) in [
        ("must be dimensionless", failure(|c, v, _| c.equation(v.apply(UnaryOp::Exp), 0.0))),
        ("exponent must be dimensionless", failure(|c, v, i| c.equation(v.pow(i), 0.0))),
        (
            "constant simple fraction",
            failure(|c, v, _| c.equation(v.pow(Expr::time() / Expr::time()), 0.0)),
        ),
        (
            "expected a number",
            failure(|c, v, _| c.equation(v.combine(BinaryOp::Less, zero()) + 1.0, 0.0)),
        ),
        ("expected a single condition", failure(|c, v, _| c.equation(v.select(1.0, 0.0), 0.0))),
        (
            "unknown unit `furlong`",
            failure(|c, v, _| c.equation(v, Expr::quantity(1.0, "furlong"))),
        ),
        ("only in an event update", failure(|c, v, _| c.equation(v.previous(), zero()))),
        ("`v` is declared twice", failure(|c, _, _| c.variable("v", "V").map(drop))),
        ("not a valid name", failure(|c, _, _| c.variable("a.b", "V").map(drop))),
    ] {
        assert!(text.contains(expected), "`{expected}` missing from: {text}");
    }
}

#[test]
fn units_convert_while_building() {
    let library = &mut Library::new();
    let mut c = ComponentBuilder::new(library, "Test");
    let x = c.variable("x", "mm").unwrap();
    c.equation(x, Expr::quantity(1.0, "km") + Expr::quantity(1.0, "m")).unwrap();
    let t = c.variable("t", "K").unwrap();
    c.equation(t, Expr::quantity(25.0, "degC") - Expr::difference(25.0, "degC")).unwrap();
    // The cube root of a volume is a length; the exponent stays exact.
    let side = c.variable("side", "m").unwrap();
    c.equation(side, Expr::quantity(8.0, "m^3").pow(Expr::from(1.0) / 3.0)).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let model = library.flatten(id).unwrap();
    let values = Values::new(&model, &[("x", 0.0), ("t", 0.0), ("side", 0.0)], &[]);
    let residuals: Vec<f64> =
        model.equations.iter().map(|e| -model.graph.evaluate(e.residual, &values)).collect();
    assert_eq!(residuals, [1001.0, 273.15, 2.0]);
}

#[test]
fn frequency_given_for_angular_velocity_warns() {
    let library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Test");
    let w = c.variable("w", "rad/s").unwrap();
    let f = c.variable("f", "Hz").unwrap();
    c.equation(&w, Expr::quantity(50.0, "Hz")).unwrap();
    // Correct use, and torque times angle as energy, must not warn.
    c.equation(&w, 2.0 * std::f64::consts::PI * f).unwrap();
    let work = Expr::quantity(2.0, "N*m") * Expr::quantity(1.0, "rad");
    c.equation(work + Expr::quantity(1.0, "J"), Expr::quantity(3.0, "J")).unwrap();
    let warnings = c.finish().unwrap().warnings;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert!(warnings[0].to_string().contains("2*pi"));
}

#[test]
fn array_sizes_are_checked_and_products_expand() {
    let library = &mut Library::new();
    let mut c = ComponentBuilder::new(library, "Test");
    let x = c.array_variable("x", "m", Shape::vector(2)).unwrap();
    let z = c.array_variable("z", "m", Shape::vector(3)).unwrap();
    let k = Expr::array(vec![
        vec![Expr::from(1.0), Expr::from(2.0)],
        vec![Expr::from(3.0), Expr::from(4.0)],
    ]);
    let text = c.equation(&x, &z).unwrap_err().to_string();
    assert!(text.contains("sizes 2x1 and 3x1"), "{text}");
    let text = c.equation(&k * &z, &x).unwrap_err().to_string();
    assert!(text.contains("2x2 and 3x1"), "{text}");
    let text = c.equation(x.at(2, 0), x.at(0, 0)).unwrap_err().to_string();
    assert!(text.contains("outside a 2x1 array"), "{text}");
    c.equation(k.transpose() * &x, Expr::quantity(0.0, "m")).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let mut model = library.flatten(id).unwrap();
    let rows = model.graph.elements(model.equations[0].residual);
    let values = |x0: f64, x1: f64| {
        struct Pair(f64, f64);
        impl Environment<f64> for Pair {
            fn atom(&self, _: &Graph, _: &Op, element: u32) -> f64 {
                if element == 0 { self.0 } else { self.1 }
            }
            fn call(&self, _: HostId, _: &[f64]) -> f64 {
                0.0
            }
        }
        let point = Pair(x0, x1);
        rows.iter().map(|row| model.graph.evaluate(*row, &point)).collect::<Vec<_>>()
    };
    // [1 3; 2 4] * [10; 100]
    assert_eq!(values(10.0, 100.0), [310.0, 420.0]);
}

#[test]
fn deep_expressions_do_not_exhaust_the_stack() {
    let (mut model, id) =
        model_of(&mut Library::new(), |x, y| (0..20_000).fold(x.clone(), |sum, _| sum * 0.5 + y));
    assert!((value(&model, id, 0.0, 1.0) - 2.0).abs() < 1e-12);
    let atom = model.graph.variable(model.variable("y").unwrap(), Shape::SCALAR);
    let slope = model.graph.differentiate(id, atom, &[], DEFAULT_SIZE_LIMIT).unwrap();
    assert!((value(&model, slope.expression.unwrap(), 0.0, 1.0) - 2.0).abs() < 1e-12);
    assert!(model.dump().len() > 1000);
}

/// Results must not depend on the system, and in particular not on whether they
/// come from a browser. These numbers are from `libm` 0.2.16 alone. The functions
/// of macOS give another last digit for each of them.
#[test]
fn functions_give_the_same_bits_on_every_system() {
    use rustscape_ir::Number as _;
    let ones = [
        (UnaryOp::Exp, 8.61, 0x40b5_6e3f_a959_2c62_u64),
        (UnaryOp::Sin, 17.12, 0xbfef_98fa_842d_73a4),
        (UnaryOp::Tan, 0.1, 0x3fb9_af88_7743_0b80),
        (UnaryOp::Tanh, 0.47, 0x3fdc_0b75_2395_86ad),
    ];
    for (op, x, bits) in ones {
        assert_eq!(x.unary(op).to_bits(), bits, "{op:?} of {x}");
    }
    let twos = [
        (BinaryOp::Power, 6.02, 0x4024_a15b_004a_1738_u64),
        (BinaryOp::Power, 7.13, 0x4029_b4ea_8152_1a02),
        (BinaryOp::Atan2, 0.47, 0x3fd6_33e2_cb2e_21ee),
    ];
    for (op, x, bits) in twos {
        assert_eq!(x.binary(op, 1.3).to_bits(), bits, "{op:?} of {x} and 1.3");
    }
}

/// A long chain in which each part uses two before it.
fn long_chain(graph: &mut Graph) -> (Vec<ExprId>, Vec<ExprId>) {
    let atoms: Vec<ExprId> =
        (0..3).map(|k| graph.variable(VariableId::from_index(k), Shape::SCALAR)).collect();
    let mut all = atoms.clone();
    for k in 0..400 {
        let (a, b) = (all[all.len() - 1], all[all.len() / 2]);
        let op = if k % 3 == 0 { BinaryOp::Multiply } else { BinaryOp::Subtract };
        let next = graph.binary(op, a, b);
        all.push(graph.unary(UnaryOp::Sin, next));
    }
    (atoms, all)
}

/// Short and long expressions are searched in different ways.
#[test]
fn everything_an_expression_needs_is_found_in_order() {
    let mut graph = Graph::default();
    let (_, all) = long_chain(&mut graph);
    for roots in [vec![all[4]], vec![all[12]], vec![all[30], all[17]], vec![*all.last().unwrap()]] {
        let mut wanted = std::collections::BTreeSet::new();
        let mut pending = roots.clone();
        while let Some(id) = pending.pop() {
            wanted.insert(id);
            pending.extend(graph.op(id).operands().into_iter().filter(|id| !wanted.contains(id)));
        }
        assert_eq!(graph.reachable(&roots), wanted.into_iter().collect::<Vec<_>>());
    }
    assert_eq!(graph.reachable(&[]), []);
}

/// Derivatives with a memory are the same entries of the graph.
#[test]
fn derivatives_with_a_memory_are_the_same() {
    let mut graph = Graph::default();
    let (atoms, all) = long_chain(&mut graph);
    for atom in atoms {
        let mut known = std::collections::HashMap::new();
        for root in [all[40], all[25], all[80], all[2]] {
            let once = graph.differentiate(root, atom, &[], DEFAULT_SIZE_LIMIT).unwrap();
            let size = graph.len();
            let again = graph.differentiate_again(root, atom, &[], DEFAULT_SIZE_LIMIT, &mut known);
            assert_eq!(again.unwrap(), once);
            assert_eq!(graph.len(), size);
        }
    }
}
