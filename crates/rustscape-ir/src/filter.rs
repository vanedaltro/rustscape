//! Integrals, delays, ramps and filters as analog hardware description
//! languages define them, made of simpler operators, equations and events.
//!
//! Each call declares its own variables, so that every use, and every instance
//! of a component, has a history of its own.

use rustscape_units::Unit;

use crate::analog::Sampler;
use crate::builder::{Built, ComponentBuilder, Joint};
use crate::diagnostic::{Diagnostic, Origin};
use crate::expr::{Expr, ExprKind};
use crate::graph::{BinaryOp, UnaryOp};
use crate::lower::second;
use crate::model::{Crossing, Operator, Priority, Trigger};
use crate::moment::{larger, zero_like};

/// A numerator or denominator. All values are plain numbers in SI units.
#[derive(Debug, Clone)]
pub enum Polynomial {
    /// The real and imaginary part of each root, those of a filter in time in
    /// radians per second. Each root `r` stands for the factor `1 - s / r`, or
    /// `1 - r / z` for sampled filters. A root of zero stands for `s` or, for
    /// sampled filters, for `z`, so that a pole at zero is a delay by one
    /// period. A complex root needs its conjugate as well.
    Roots(Vec<(Expr, Expr)>),
    /// The factors of the ascending powers of `s` or, for sampled filters, of
    /// `1 / z`, beginning with the constant term.
    Coefficients(Vec<Expr>),
}

/// The value, if an expression is a plain number.
fn known(expr: &Expr) -> Option<f64> {
    match expr.kind() {
        ExprKind::Number { value, unit: None, .. } => Some(*value),
        ExprKind::Unary(UnaryOp::Negate, inner) => match inner.kind() {
            ExprKind::Number { value, unit: None, .. } => Some(-value),
            _ => None,
        },
        _ => None,
    }
}

/// An operation, carried out at once if both sides are plain numbers.
fn fold(op: BinaryOp, a: &Expr, b: &Expr) -> Expr {
    use crate::evaluate::Number as _;
    let origin = a.origin().clone();
    let plain = |value| {
        Expr::new(ExprKind::Number { value, unit: None, difference: false }, origin.clone())
    };
    match (op, known(a), known(b)) {
        (_, Some(x), Some(y)) => plain(x.binary(op, y)),
        (BinaryOp::Multiply, Some(0.0), _) | (BinaryOp::Multiply, _, Some(0.0)) => plain(0.0),
        (BinaryOp::Add, Some(0.0), _) | (BinaryOp::Multiply, Some(1.0), _) => b.clone(),
        (BinaryOp::Add | BinaryOp::Subtract, _, Some(0.0))
        | (BinaryOp::Multiply | BinaryOp::Divide, _, Some(1.0)) => a.clone(),
        _ => Expr::new(ExprKind::Binary(op, a.clone(), b.clone()), origin),
    }
}

/// `if a == 0 { yes } else { no }`.
fn if_zero(a: &Expr, yes: f64, no: &Expr) -> Expr {
    match known(a) {
        Some(0.0) => Expr::from(yes),
        Some(_) => no.clone(),
        None => a.combine(BinaryOp::Equal, 0.0).select(yes, no),
    }
}

type Complex = (Expr, Expr);

fn product(a: &Complex, b: &Complex) -> Complex {
    use BinaryOp::{Add, Multiply, Subtract};
    let times = |x: &Expr, y: &Expr| fold(Multiply, x, y);
    (
        fold(Subtract, &times(&a.0, &b.0), &times(&a.1, &b.1)),
        fold(Add, &times(&a.0, &b.1), &times(&a.1, &b.0)),
    )
}

/// The size of a real number.
fn size(a: &Expr) -> Expr {
    known(a).map_or_else(|| a.apply(UnaryOp::Abs), |value| Expr::from(value.abs()))
}

fn sum(a: &Complex, b: &Complex) -> Complex {
    (fold(BinaryOp::Add, &a.0, &b.0), fold(BinaryOp::Add, &a.1, &b.1))
}

fn is_zero((real, imaginary): (&Expr, &Expr)) -> bool {
    known(real) == Some(0.0) && known(imaginary) == Some(0.0)
}

/// How many roots of a sampled filter stand for `z` itself.
fn zero_roots(polynomial: &Polynomial) -> usize {
    match polynomial {
        Polynomial::Roots(list) => list.iter().filter(|(a, b)| is_zero((a, b))).count(),
        Polynomial::Coefficients(_) => 0,
    }
}

/// Whether numbers cancel in their sum, except for rounding.
fn cancels(list: &[Expr]) -> bool {
    let Some(list) = list.iter().map(known).collect::<Option<Vec<f64>>>() else { return false };
    let largest: f64 = list.iter().map(|value| value.abs()).sum();
    list.iter().sum::<f64>().abs() <= 1e-15 * largest
}

/// The most roots or coefficients of one filter.
const LONGEST: usize = 64;

impl ComponentBuilder<'_> {
    /// The coefficients of a polynomial in ascending powers. For sampled
    /// filters, roots that are known to be zero are left out.
    fn coefficients(
        &mut self,
        polynomial: &Polynomial,
        sampled: bool,
        origin: &Origin,
    ) -> Built<Vec<Expr>> {
        use BinaryOp::{Add, Divide, Multiply};
        let count = match polynomial {
            Polynomial::Roots(list) => list.len(),
            Polynomial::Coefficients(list) => list.len(),
        };
        if count > LONGEST {
            let text = format!("a filter may have at most {LONGEST} roots or coefficients");
            return Err(Diagnostic::error("argument-count", text).at(origin, "here"));
        }
        let roots = match polynomial {
            Polynomial::Coefficients(list) => {
                for value in list {
                    self.plain(value)?;
                }
                let mut list = list.clone();
                while list.len() > 1 && list.last().and_then(known) == Some(0.0) {
                    list.pop();
                }
                return Ok(list);
            }
            Polynomial::Roots(roots) => roots,
        };
        let zero = Expr::from(0.0);
        let mut result: Vec<Complex> = vec![(Expr::from(1.0), zero.clone())];
        // The size that each coefficient would have if nothing cancelled.
        let mut largest = vec![Expr::from(1.0)];
        for (real, imaginary) in roots {
            self.plain(real)?;
            self.plain(imaginary)?;
            if sampled && is_zero((real, imaginary)) {
                continue;
            }
            if sampled && (known(real).is_none() || known(imaginary).is_none()) {
                let away = fold(Add, &size(real), &size(imaginary)).combine(BinaryOp::Greater, 0.0);
                let text = "a root of zero of a sampled filter must be written as a number";
                self.demand(&away, text, origin)?;
            }
            let negative = |x: &Expr| fold(Multiply, &Expr::from(-1.0), x);
            let square = |x: &Expr| fold(Multiply, x, x);
            // The factor is `first + second * s`.
            let (first, second) = if sampled {
                (Expr::from(1.0), (negative(real), negative(imaginary)))
            } else {
                let size = fold(Add, &square(real), &square(imaginary));
                // Only a size of zero would divide by zero.
                let safe = if_zero(&size, 1.0, &size);
                let second = (
                    if_zero(&size, 1.0, &fold(Divide, &negative(real), &safe)),
                    fold(Divide, imaginary, &safe),
                );
                (if_zero(&size, 0.0, &Expr::from(1.0)), second)
            };
            let sizes = [first.clone(), fold(Add, &size(&second.0), &size(&second.1))];
            largest = (0..=largest.len())
                .map(|k| {
                    let part = |k: Option<usize>, factor| {
                        let own = k.and_then(|k| largest.get(k)).unwrap_or(&zero);
                        fold(Multiply, own, factor)
                    };
                    fold(Add, &part(Some(k), &sizes[0]), &part(k.checked_sub(1), &sizes[1]))
                })
                .collect();
            let first = (first, zero.clone());
            let mut next = vec![(zero.clone(), zero.clone()); result.len() + 1];
            for (k, term) in result.iter().enumerate() {
                next[k] = sum(&next[k], &product(term, &first));
                next[k + 1] = sum(&next[k + 1], &product(term, &second));
            }
            result = next;
        }
        for ((_, imaginary), largest) in result.iter().zip(&largest) {
            self.check_paired(largest, imaginary, origin)?;
        }
        let mut list: Vec<Expr> = result.into_iter().map(|(real, _)| real).collect();
        while list.len() > 1 && list.last().and_then(known) == Some(0.0) {
            list.pop();
        }
        Ok(list)
    }

    /// Complex roots without their conjugates leave an imaginary part. `largest`
    /// tells how much of it can be due to rounding.
    fn check_paired(&mut self, largest: &Expr, imaginary: &Expr, origin: &Origin) -> Built<()> {
        let text = "each complex root of a filter needs its conjugate";
        match (known(largest), known(imaginary)) {
            (_, Some(0.0)) => Ok(()),
            (Some(largest), Some(part)) => {
                if part.abs() <= 1e-9 * largest {
                    return Ok(());
                }
                Err(Diagnostic::error("unpaired-root", text).at(origin, "this filter"))
            }
            _ => {
                let limit = largest * 1e-9;
                let small = imaginary.apply(UnaryOp::Abs).combine(BinaryOp::LessEqual, limit);
                self.demand(&small, text, origin)
            }
        }
    }

    /// Checks that a value is a single number without a unit.
    fn plain(&mut self, value: &Expr) -> Built<()> {
        let term = self.number(value)?;
        if let Some(value) = known(value).filter(|value| !value.is_finite()) {
            let text = format!("a filter cannot use {value}; its values must be finite");
            return Err(Diagnostic::error("invalid-filter", text).at(&term.origin, "used here"));
        }
        self.component.expect_unit("use in a filter", &Unit::one(), value.origin(), &term)
    }

    fn check_time(&mut self, value: &Expr, origin: &Origin) -> Built<()> {
        let term = self.number(value)?;
        self.component.expect_unit("use as a time", &second(), origin, &term)
    }

    fn unit_of(&mut self, value: &Expr) -> Built<Unit> {
        Ok(self.number(value)?.unit)
    }

    fn check_divisor(list: &[Expr], origin: &Origin) -> Built<()> {
        if list.iter().any(|value| known(value) != Some(0.0)) {
            return Ok(());
        }
        Err(Diagnostic::error("invalid-filter", "the denominator of this filter is zero")
            .at(origin, "this filter"))
    }

    /// Filters a value by a rational function of `s`, the frequency in radians
    /// per second times the imaginary unit. Steady values are multiplied by the
    /// function at zero.
    ///
    /// # Errors
    ///
    /// Fails if the name is invalid, a coefficient is no plain number, complex
    /// roots have no conjugates, or the denominator is zero.
    #[track_caller]
    pub fn laplace(
        &mut self,
        name: &str,
        input: &Expr,
        numerator: &Polynomial,
        denominator: &Polynomial,
    ) -> Built<Expr> {
        let origin = self.here();
        let numerator = self.coefficients(numerator, false, &origin)?;
        let denominator = self.coefficients(denominator, false, &origin)?;
        Self::check_divisor(&denominator, &origin)?;
        let with_unit = |list: Vec<Expr>| -> Vec<Expr> {
            let units = (0..).map(|k: i32| match k {
                0 => String::new(),
                k => format!("s^{k}"),
            });
            let scale = |(value, unit): (Expr, String)| {
                if unit.is_empty() { value } else { value * Expr::quantity(1.0, &unit) }
            };
            list.into_iter().zip(units).map(scale).collect()
        };
        let operator = Operator::Laplace {
            input: input.clone(),
            numerator: with_unit(numerator),
            denominator: with_unit(denominator),
        };
        self.operator(name, &operator)
    }

    /// The time integral of a value.
    ///
    /// With an initial value, the integral starts from it, also in an operating
    /// point. Without one, an operating point is where the input is zero.
    /// While `hold` is true, the result is the present `initial` value, and the
    /// integration starts from there when it becomes false.
    ///
    /// # Errors
    ///
    /// Fails if the name is invalid or an operand does not fit.
    #[track_caller]
    pub fn integral(
        &mut self,
        name: &str,
        input: &Expr,
        initial: Option<&Expr>,
        hold: Option<&Expr>,
    ) -> Built<Expr> {
        let origin = self.here();
        let unit = self.unit_of(&(input * Expr::quantity(1.0, "s")))?;
        self.check_new(name, &origin)?;
        let output = self.hidden_continuous(name, unit.clone(), &origin);
        let zero = input * Expr::quantity(0.0, "s");
        let Some(initial) = initial.or(hold.map(|_| &zero)) else {
            self.relate(&output.der(), input, &origin)?;
            return Ok(output);
        };
        let Some(hold) = hold else {
            self.anchored_integral(&output, input, initial, None)?;
            return Ok(output);
        };
        let state = self.hidden_continuous(&format!("{name}#state"), unit, &origin);
        let rate = hold.select(zero_like(input), input);
        let released = hold.apply(UnaryOp::Not);
        self.anchored_integral(&state, &rate, initial, Some(released))?;
        self.relate(&output, &hold.select(initial, &state), &origin)?;
        Ok(output)
    }

    fn anchored_integral(
        &mut self,
        output: &Expr,
        input: &Expr,
        initial: &Expr,
        reset: Option<Expr>,
    ) -> Built<()> {
        let operator = Operator::Integral { input: input.clone(), initial: initial.clone(), reset };
        self.operator_for(output, &operator)?;
        let id = self.variable_id(output)?;
        self.component.analog.anchored.push(id);
        Ok(())
    }

    /// The time integral of a value, moved by whole multiples of `modulus` so
    /// that it is at least `offset` and less than `offset + modulus`. This
    /// keeps the phase of an oscillator accurate in long simulations.
    ///
    /// It starts from `initial`, or else from zero, also in an operating point.
    /// It moves back within the tolerance for the time of events.
    ///
    /// # Errors
    ///
    /// Fails if the name is invalid or an operand does not fit.
    #[track_caller]
    pub fn circular_integral(
        &mut self,
        name: &str,
        input: &Expr,
        initial: Option<&Expr>,
        modulus: &Expr,
        offset: Option<&Expr>,
    ) -> Built<Expr> {
        let origin = self.here();
        let zero = input * Expr::quantity(0.0, "s");
        let unit = self.unit_of(&zero)?;
        for value in [Some(modulus), initial, offset].into_iter().flatten() {
            let term = self.number(value)?;
            self.component.expect_unit("use in this integral", &unit, &origin, &term)?;
        }
        self.check_new(name, &origin)?;
        let positive = modulus.combine(BinaryOp::Greater, zero_like(modulus));
        self.demand(&positive, "the modulus of a circular integral must be positive", &origin)?;
        let output = self.hidden_continuous(name, unit, &origin);
        let (initial, offset) = (initial.unwrap_or(&zero), offset.unwrap_or(&zero));
        let end = offset + modulus;
        let wrapped = |value: &Expr| {
            let inside = offset + (value - offset).combine(BinaryOp::Modulo, modulus);
            // Rounding can reach the end, which belongs to the next turn.
            inside.combine(BinaryOp::GreaterEqual, &end).select(offset, &inside)
        };
        let outside = output
            .combine(BinaryOp::GreaterEqual, &end)
            .combine(BinaryOp::Or, output.combine(BinaryOp::Less, offset));
        self.anchored_integral(&output, input, &wrapped(initial), Some(outside))?;
        let restart = self.number(&wrapped(&output))?;
        let id = self.variable_id(&output)?;
        self.component.analog.restarts.push((id, restart.id));
        Ok(output)
    }

    /// The value of `input` a time `delay` ago. Before the delay has passed,
    /// it is the value at the start; an operating point passes the input.
    ///
    /// With a maximum, the delay may vary, and the maximum counts where it is
    /// longer. Without one, the delay keeps its first value.
    ///
    /// # Errors
    ///
    /// Fails if the name is invalid, an operand does not fit, or the maximum
    /// depends on more than parameters.
    #[track_caller]
    pub fn absolute_delay(
        &mut self,
        name: &str,
        input: &Expr,
        delay: &Expr,
        maximum: Option<&Expr>,
    ) -> Built<Expr> {
        let origin = self.here();
        self.check_time(delay, &origin)?;
        if let Some(maximum) = maximum {
            let delay = delay.combine(BinaryOp::Minimum, maximum);
            let (input, maximum) = (input.clone(), Some(maximum.clone()));
            return self.operator(name, &Operator::Delay { input, delay, maximum, history: None });
        }
        let term = self.number(delay)?;
        if self.parametric("the delay", &term, false).is_ok() {
            let (input, delay) = (input.clone(), delay.clone());
            let operator = Operator::Delay { input, delay, maximum: None, history: None };
            return self.operator(name, &operator);
        }
        let first = self.hidden_discrete(&format!("{name}#delay"), second(), &origin);
        self.when_started(&[(&first, delay.clone())])?;
        self.check_new(name, &origin)?;
        // The simulator reads the maximum after the start only.
        self.unchecked_delay(name, input, &first, origin)
    }

    /// Turns steps of a value into ramps. A ramp that is interrupted by the
    /// next step goes on with the slope that this step would have from the
    /// target of the ramp, so that turning back takes only a part of the time.
    ///
    /// Without a rise time, steps stay steps; without a fall time, falling
    /// takes as long as rising. An operating point passes the value.
    ///
    /// # Errors
    ///
    /// Fails if the name is invalid or an operand does not fit.
    #[track_caller]
    pub fn proportional_transition(
        &mut self,
        name: &str,
        input: &Expr,
        delay: Option<&Expr>,
        rise: Option<&Expr>,
        fall: Option<&Expr>,
    ) -> Built<Expr> {
        let none = Expr::quantity(0.0, "s");
        let rise = rise.unwrap_or(&none);
        let operator = Operator::Transition {
            input: input.clone(),
            delay: delay.unwrap_or(&none).clone(),
            rise: rise.clone(),
            fall: fall.unwrap_or(rise).clone(),
        };
        let output = self.operator(name, &operator)?;
        let id = self.variable_id(&output)?;
        self.component.analog.proportional.push(id);
        Ok(output)
    }

    /// Follows a value with a limited rate of change. `rise` is the largest
    /// slope and positive, `fall` the smallest and negative; without it, it is
    /// the opposite of `rise`. An operating point passes the value.
    ///
    /// # Errors
    ///
    /// Fails if the name is invalid or an operand does not fit.
    #[track_caller]
    pub fn limited_slope(
        &mut self,
        name: &str,
        input: &Expr,
        rise: &Expr,
        fall: Option<&Expr>,
    ) -> Built<Expr> {
        let fall = fall.map_or_else(|| rise.clone(), |fall| -fall);
        self.operator(name, &Operator::Slew { input: input.clone(), rise: rise.clone(), fall })
    }

    /// The time of the last crossing, or -1 s before the first one.
    ///
    /// # Errors
    ///
    /// Fails if the name is invalid or the crossing watches something that is
    /// no number.
    #[track_caller]
    pub fn last_crossing(&mut self, name: &str, crossing: &Crossing<Expr>) -> Built<Expr> {
        let origin = self.here();
        let last = self.discrete(name, "s", Expr::quantity(-1.0, "s"))?;
        let updates = [(&last, Expr::time())];
        let trigger = crossing.clone().trigger();
        self.whole_clause(&[(trigger, &updates)], &origin, Joint::Clause)?;
        Ok(last)
    }

    /// Filters samples of a value by a rational function of `1 / z`, the delay
    /// by one period.
    ///
    /// Samples are taken at `first`, or else at zero, and then after each
    /// `period`. The result keeps its value between samples and moves to
    /// the next one within `transition`, or at once. An operating point
    /// multiplies by the function at `z = 1`; small signals see the function at `z = exp(s T)`.
    ///
    /// A filter that adds up its input has a pole at `z = 1`. Its operating
    /// point is where the input is zero, like that of an integral, and otherwise
    /// it starts from zero.
    ///
    /// # Errors
    ///
    /// Fails if the name is invalid, a coefficient is no plain number, complex
    /// roots have no conjugates, or the denominator is zero.
    #[track_caller]
    #[allow(clippy::too_many_arguments)]
    pub fn sampled_filter(
        &mut self,
        name: &str,
        input: &Expr,
        numerator: &Polynomial,
        denominator: &Polynomial,
        period: &Expr,
        transition: Option<&Expr>,
        first: Option<&Expr>,
    ) -> Built<Expr> {
        let origin = self.here();
        let (ahead, late) = (zero_roots(numerator), zero_roots(denominator));
        let mut numerator = self.coefficients(numerator, true, &origin)?;
        let denominator = self.coefficients(denominator, true, &origin)?;
        Self::check_divisor(&denominator, &origin)?;
        if ahead > late {
            let text = "with more zeros than poles at zero, a filter needs samples of the future";
            return Err(Diagnostic::error("invalid-filter", text).at(&origin, "this filter"));
        }
        if !numerator.is_empty() {
            numerator.splice(0..0, vec![Expr::from(0.0); late - ahead]);
        }
        let (Some(present), false) = (denominator.first(), numerator.is_empty()) else {
            let text = "a filter needs at least one coefficient on each side";
            return Err(Diagnostic::error("argument-count", text).at(&origin, "this filter"));
        };
        for time in [Some(period), transition, first].into_iter().flatten() {
            self.check_time(time, &origin)?;
        }
        let text = "the first coefficient of the denominator of a sampled filter cannot be zero";
        if known(present) == Some(0.0) {
            return Err(Diagnostic::error("invalid-filter", text).at(&origin, "this filter"));
        }
        self.demand(&present.combine(BinaryOp::NotEqual, 0.0), text, &origin)?;
        let text = "the period of a sampled filter must be positive";
        self.demand(&period.combine(BinaryOp::Greater, zero_like(period)), text, &origin)?;

        let unit = self.unit_of(input)?;
        self.check_new(name, &origin)?;
        let held = if transition.is_some() { format!("{name}#held") } else { name.to_owned() };
        let output = self.hidden_continuous(&held, unit.clone(), &origin);
        let mut hidden = |what: String, unit: &Unit| {
            self.hidden_discrete(&format!("{name}#{what}"), unit.clone(), &origin)
        };
        let running = hidden("runs".to_owned(), &Unit::one());
        let value = hidden("value".to_owned(), &unit);
        let past = |what: &str, count: usize, hidden: &mut dyn FnMut(String, &Unit) -> Expr| {
            (1..count).map(|k| hidden(format!("{what}{k}"), &unit)).collect::<Vec<Expr>>()
        };
        let inputs = past("in", numerator.len(), &mut hidden);
        let outputs = past("out", denominator.len(), &mut hidden);

        // Before the first sample, everything has been at rest for ever.
        let total = |list: &[Expr]| {
            list.iter().skip(1).fold(list[0].clone(), |a, b| fold(BinaryOp::Add, &a, b))
        };
        let rest = if cancels(&denominator) {
            let none = Expr::new(ExprKind::Quantity(0.0, unit.clone()), origin.clone());
            self.initial(&output, none, Priority::Low)?;
            output.der() * period - input * total(&numerator)
        } else {
            &output * total(&denominator) - input * total(&numerator)
        };
        let running_yet = running.combine(BinaryOp::Greater, 0.5);
        let residual = running_yet.select(&output - &value, rest);
        self.relate(&residual, &zero_like(&output), &origin)?;

        let mut start = vec![(&running, Expr::from(1.0)), (&value, output.clone())];
        start.extend(inputs.iter().map(|old| (old, input.clone())));
        start.extend(outputs.iter().map(|old| (old, output.clone())));
        let mut next = input * &numerator[0];
        for (old, factor) in inputs.iter().zip(&numerator[1..]) {
            next = next + old * factor;
        }
        for (old, factor) in outputs.iter().zip(&denominator[1..]) {
            next = next - old * factor;
        }
        let next = next / present;
        let mut sample = vec![(&value, next.clone())];
        for (list, latest) in [(&inputs, input), (&outputs, &next)] {
            for (k, old) in list.iter().enumerate() {
                sample.push((old, if k == 0 { latest.clone() } else { list[k - 1].clone() }));
            }
        }
        let first = first.cloned().unwrap_or_else(|| Expr::quantity(0.0, "s"));
        let timer = Trigger::Timer(first, Some(period.clone()));
        self.whole_clause(&[(Trigger::Start, &start), (timer, &sample)], &origin, Joint::Sequence)?;
        self.add_sampler(&value, input, period, (&numerator, &denominator), &origin)?;
        let Some(transition) = transition else { return Ok(output) };
        let fall = larger(transition, &zero_like(transition));
        let operator = Operator::Transition {
            input: output,
            delay: Expr::quantity(0.0, "s"),
            rise: fall.clone(),
            fall,
        };
        let result = self.hidden_continuous(name, unit, &origin);
        self.operator_for(&result, &operator)?;
        let own = self.variable_id(&result)?;
        self.component.analog.proportional.push(own);
        Ok(result)
    }

    fn add_sampler(
        &mut self,
        output: &Expr,
        input: &Expr,
        period: &Expr,
        (numerator, denominator): (&[Expr], &[Expr]),
        origin: &Origin,
    ) -> Built<()> {
        let mut list = |list: &[Expr]| -> Built<Vec<_>> {
            list.iter().map(|value| Ok(self.number(value)?.id)).collect()
        };
        let (numerator, denominator) = (list(numerator)?, list(denominator)?);
        let sampler = Sampler {
            output: self.variable_id(output)?,
            input: self.number(input)?.id,
            period: self.number(period)?.id,
            numerator,
            denominator,
            origin: origin.clone(),
        };
        self.component.analog.samplers.push(sampler);
        Ok(())
    }

    /// Asks for an initial value of an integral or another variable of this
    /// component only as a hint.
    ///
    /// # Errors
    ///
    /// Fails if the value does not fit the variable.
    pub fn hint(&mut self, variable: &Expr, value: impl Into<Expr>) -> Built<()> {
        self.initial(variable, value, Priority::None)
    }
}
