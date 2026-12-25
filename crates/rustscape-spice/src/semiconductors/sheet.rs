//! Equations of a device, written as text.
//!
//! The equations of a transistor are long. Written as calls that build
//! expressions, nobody could compare them with the literature. A [`Sheet`]
//! therefore reads them in the syntax of netlists. All names stand for numbers in
//! SI units; what enters and leaves the equation model gets its unit here.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use rustscape_ir::{BinaryOp, ComponentBuilder, Diagnostic, Expr, ExprKind, NodeRef, Origin};

use crate::deck::{Function, Parsed};
use crate::devices::Maker;
use crate::evaluate::{Effort, Names, Value, binary, evaluate, quantity};
use crate::expression::{Tree, formula};
use crate::scope::constant;

/// Functions that several devices use.
///
/// - `limexp`: the exponential function, continued by a straight line far above
///   any current that a circuit can have, so that no guess overflows.
/// - `raised`: a power of a positive number.
/// - `junction`: the current of a junction with the saturation current `i` at
///   the thermal voltage `vt`. In reverse, the exponential function gives way to
///   a cube, which is what SPICE programs use.
/// - `depletion`: the charge of a junction with the capacitance `c` at 0 V, the
///   potential `p` and the grading `m`. Above `f*p`, the capacitance follows its
///   tangent. (Nagel, "SPICE2: A computer program to simulate semiconductor
///   circuits", Memorandum ERL-M520, Berkeley, 1975.)
/// - `gap`: the band gap of silicon in volts at a temperature in kelvins. (Thurmond,
///   J. Electrochem. Soc. 122(8), 1975, with the numbers that SPICE uses.)
/// - `warmed`: the potential of a junction at the temperature `t` if it is `p` at
///   `n`, and `widened`: the same for a capacitance. (Vladimirescu and Liu, "The
///   simulation of MOS integrated circuits using SPICE2", Memorandum ERL-M80/7,
///   Berkeley, 1980.)
const FUNCTIONS: [(&str, &[&str], &str); 19] = [
    ("square", &["x"], "x*x"),
    ("cube", &["x"], "x*x*x"),
    ("limexp", &["x"], "exp(min(x, 100))*(1 + max(x - 100, 0))"),
    ("raised", &["a", "b"], "exp(b*ln(max(a, 1e-30)))"),
    ("reverse", &["v", "vt"], "-1 - cube(3*vt/(min(v, -vt)*2.718281828459045))"),
    ("junction", &["v", "i", "vt"], "i*if(v >= -3*vt, limexp(v/vt) - 1, reverse(v, vt))"),
    // 1 - (1 - x)^k, without the difference that would lose all digits of a small x.
    ("part", &["w"], "2*w/(1 + w)"),
    ("fallen", &["x", "k"], "part(tanh(k*atanh(x/(2 - x))))"),
    (
        "beyond_f",
        &["d", "p", "m", "f"],
        "d*(1 - f*(1 + m) + m/(2*p)*(d + 2*f*p))/raised(1 - f, 1 + m)",
    ),
    // Here, `d` is how far the voltage is beyond the point where the line begins,
    // which is at 0.95 of `p` at most. While the solver holds the side, a voltage
    // can be on the wrong one, and the charge must still rise with it.
    ("wrong", &["x"], "max(x - 0.96, 0)"),
    ("rising", &["x", "e", "k"], "fallen(x - e, k)/k + 5*e"),
    ("stored", &["x", "d", "p", "m", "f"], "p*rising(x, wrong(x), 1 - m) + beyond_f(d, p, m, f)"),
    ("parted", &["v", "d", "p", "m", "f"], "stored((v - d)/p, d, p, m, f)"),
    ("depletion", &["v", "c", "p", "m", "f"], "c*parted(v, if(v > f*p, v - f*p, 0), p, m, f)"),
    ("thermal", &["t"], "8.617333262e-5*t"),
    ("gap", &["t"], "1.16 - 7.02e-4*t*t/(t + 1108)"),
    ("bend", &["t"], "gap(t) - 3*thermal(t)*ln(t/300.15) - 1.1150877*t/300.15"),
    ("warmed", &["p", "t", "n"], "(p - bend(n))*t/n + bend(t)"),
    (
        "widened",
        &["c", "m", "p", "t", "n"],
        "c*(1 + m*(4e-4*(t - 300.15) + 1 - warmed(p, t, n)/warmed(p, 300.15, n)))\
         /(1 + m*(4e-4*(n - 300.15) + 1 - p/warmed(p, 300.15, n)))",
    ),
];

fn functions() -> &'static BTreeMap<&'static str, Function> {
    static KNOWN: OnceLock<BTreeMap<&'static str, Function>> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let place = Origin::caller();
        let read = |(name, arguments, text): &(&'static str, &[&str], &str)| {
            let arguments = arguments.iter().map(|own| (*own).to_owned()).collect();
            let body = formula(text, &[], &place).ok()?;
            Some((*name, Function { arguments, body }))
        };
        FUNCTIONS.iter().filter_map(read).collect()
    })
}

/// The equations of one device and the component that they become.
pub(crate) struct Sheet<'a> {
    pub c: ComponentBuilder<'a>,
    /// What the domain calls the voltage of a node, and the current.
    names: (&'a str, &'a str),
    at: Origin,
    known: BTreeMap<String, Value>,
    effort: Effort,
}

impl<'a> Sheet<'a> {
    pub fn new(maker: &Maker<'a>, kind: &str, at: &Origin) -> Self {
        let (c, names) = (maker.begin(kind), (maker.voltage(), maker.current()));
        Self { c, names, at: at.clone(), known: BTreeMap::new(), effort: Effort::default() }
    }

    fn scaled(&self, op: BinaryOp, value: Expr, unit: &str) -> Expr {
        if unit == "1" {
            return value;
        }
        let one = quantity(1.0, unit, &self.at);
        if op == BinaryOp::Divide {
            return binary(op, value, one, &self.at);
        }
        Expr::new(ExprKind::Product(value, one), self.at.clone())
    }

    /// Gives a quantity of the model a name in the equations.
    pub fn know(&mut self, name: &str, value: Expr, unit: &str) {
        let value = self.scaled(BinaryOp::Divide, value, unit);
        self.known.insert(name.to_owned(), Value::Expr(value));
    }

    /// Adds a parameter of the component with its name.
    pub fn parameter(&mut self, name: &str, unit: &str) -> Parsed<()> {
        let own = self.c.parameter(name, 1.0, unit)?;
        self.know(name, own, unit);
        Ok(())
    }

    /// A name for the voltage between two nodes, as a variable of the component.
    pub fn voltage(&mut self, name: &str, p: NodeRef, n: NodeRef) -> Parsed<()> {
        let v = self.c.variable(name, "V")?;
        let across = |c: &ComponentBuilder, node| c.across(node, self.names.0);
        let between =
            binary(BinaryOp::Subtract, across(&self.c, p)?, across(&self.c, n)?, &self.at);
        self.c.equation(&v, between)?;
        self.know(name, v, "V");
        Ok(())
    }

    fn evaluated(&mut self, text: &str) -> Parsed<Value> {
        let tree = formula(text, &[], &self.at)?;
        evaluate(&tree, self)
    }

    /// Computes an expression and gives it a name.
    pub fn define(&mut self, name: &str, text: &str) -> Parsed<()> {
        let value = self.evaluated(text)?;
        self.known.insert(name.to_owned(), value);
        Ok(())
    }

    /// Several definitions, each of which can use those before it.
    pub fn defines(&mut self, list: &[(&str, &str)]) -> Parsed<()> {
        list.iter().try_for_each(|(name, text)| self.define(name, text))
    }

    /// The value of an expression with a unit.
    pub fn value(&mut self, text: &str, unit: &str) -> Parsed<Expr> {
        let value = self.evaluated(text)?.expr(&self.at);
        Ok(self.scaled(BinaryOp::Multiply, value, unit))
    }

    /// A current from one node to another.
    pub fn flow(&mut self, name: &str, (from, to): (NodeRef, NodeRef), text: &str) -> Parsed<()> {
        let i = self.c.branch(name, self.names.1, from, Some(to))?;
        let value = self.value(text, "A")?;
        self.c.equation(&i, value)?;
        self.know(name, i, "A");
        Ok(())
    }

    /// A resistance between two nodes, which can depend on anything.
    pub fn resistance(
        &mut self,
        name: &str,
        (from, to): (NodeRef, NodeRef),
        text: &str,
    ) -> Parsed<()> {
        let i = self.c.branch(name, self.names.1, from, Some(to))?;
        self.know(name, i, "A");
        let drop = self.value(&format!("({text})*{name}"), "V")?;
        let across = |c: &ComponentBuilder, node| c.across(node, self.names.0);
        let v = binary(BinaryOp::Subtract, across(&self.c, from)?, across(&self.c, to)?, &self.at);
        self.c.equation(v, drop)
    }

    /// A variable for something that is worth knowing.
    pub fn show(&mut self, name: &str, unit: &str, text: &str) -> Parsed<()> {
        let own = self.c.variable(name, unit)?;
        let value = self.value(text, unit)?;
        self.c.equation(&own, value)?;
        self.know(name, own, unit);
        Ok(())
    }
}

impl Names for Sheet<'_> {
    fn behaves(&self) -> bool {
        true
    }

    /// The equations of a device have no jumps, so no event has to be looked for
    /// where a region begins.
    fn quiet(&self) -> bool {
        true
    }

    fn name(&mut self, name: &str, at: &Origin) -> Parsed<Value> {
        if let Some(value) = self.known.get(name) {
            return Ok(value.clone());
        }
        constant(name).map(Value::Number).ok_or_else(|| {
            let text = format!("an equation of a device uses `{name}`, which has no value");
            Diagnostic::error("internal", text)
                .at(at, "for this element")
                .help("this is a mistake in rustscape; please report it")
        })
    }

    fn function(&self, name: &str) -> Option<Function> {
        functions().get(name).cloned()
    }

    fn voltage(&mut self, _: &str, _: Option<&str>, at: &Origin) -> Parsed<Value> {
        self.name("v()", at)
    }

    fn current(&mut self, _: &str, at: &Origin) -> Parsed<Value> {
        self.name("i()", at)
    }

    fn derivative(&mut self, value: Value, at: &Origin) -> Parsed<Value> {
        if matches!(value, Value::Number(_)) {
            return Ok(Value::Number(0.0));
        }
        let rate = Expr::new(ExprKind::Derivative(value.expr(at)), at.clone());
        let second = quantity(1.0, "s", at);
        Ok(Value::Expr(Expr::new(ExprKind::Product(rate, second), at.clone())))
    }

    fn curve(&mut self, _: Value, _: &[f64], _: bool, at: &Origin) -> Parsed<Value> {
        self.name("table()", at)
    }

    fn fixed(&mut self, tree: &Tree) -> Parsed<f64> {
        self.name("table()", tree.origin()).map(|_| 0.0)
    }

    fn effort(&self) -> &Effort {
        &self.effort
    }

    fn within(&mut self, _: Option<usize>) -> Option<usize> {
        None
    }
}
