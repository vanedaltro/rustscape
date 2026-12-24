//! Operators with a memory, noise and stimuli.

use rustscape_ir::{BinaryOp, Crossing, Expr, ExprId, NoiseKind, Op, Polynomial, UnaryOp};

use super::Lowering;
use super::frame::Frame;
use super::number::{Num, Truth};
use crate::model::{Access, AnalogOperator as A, Argument, NoiseFunction as N};
use crate::report::Outcome;
use crate::syntax::Place;

/// Charges and the like without a tolerance of their own have this one.
const TOLERANCE: f64 = 1e-14;

/// How many times its tolerance a quantity typically is.
pub(super) const TYPICAL: f64 = 1e6;

impl<'a> Lowering<'a> {
    /// The value of an operator with a memory.
    pub(super) fn operator(
        &mut self,
        frame: &mut Frame<'a>,
        operator: A,
        arguments: &'a [Argument],
        place: Place,
    ) -> Outcome<Num> {
        self.locate(place);
        let mut given = Vec::new();
        for argument in arguments {
            given.push(match argument {
                Argument::Value(id) => Some(self.value(frame, *id)?),
                _ => None,
            });
        }
        match operator {
            A::LaplaceZp | A::LaplaceZd | A::LaplaceNp | A::LaplaceNd => {
                self.laplace(frame, operator, arguments, &given, place)
            }
            A::ZiZp | A::ZiZd | A::ZiNp | A::ZiNd => {
                self.sampled(frame, operator, arguments, &given, place)
            }
            _ => self.apply_operator(operator, &given, place),
        }
    }

    fn laplace(
        &mut self,
        frame: &mut Frame<'a>,
        operator: A,
        arguments: &'a [Argument],
        given: &[Option<Num>],
        place: Place,
    ) -> Outcome<Num> {
        let input = given.first().copied().flatten().unwrap_or(Num::Known(0.0));
        let (upper, lower) = self.fraction(frame, arguments, filter_forms(operator), place)?;
        let name = self.fresh("laplace");
        let input = self.calm_expr(input);
        let made = self.c.laplace(&name, &input, &upper, &lower);
        let made = self.built(place, made)?;
        Ok(Num::Id(self.kept(&made)))
    }

    fn sampled(
        &mut self,
        frame: &mut Frame<'a>,
        operator: A,
        arguments: &'a [Argument],
        given: &[Option<Num>],
        place: Place,
    ) -> Outcome<Num> {
        let at = |index: usize| given.get(index).copied().flatten();
        let (upper, lower) = self.fraction(frame, arguments, filter_forms(operator), place)?;
        let period = at(3).unwrap_or(Num::Known(0.0));
        self.need(period, BinaryOp::Greater, "the period must be positive", place)?;
        let name = self.fresh("zi");
        let input = self.calm_expr(at(0).unwrap_or(Num::Known(0.0)));
        let period = self.seconds(period);
        let ramp = at(4).filter(|time| time.known() != Some(0.0));
        let ramp = ramp.map(|time| self.seconds(time));
        let first = at(5).map(|time| self.seconds(time));
        let made = self.c.sampled_filter(
            &name,
            &input,
            &upper,
            &lower,
            &period,
            ramp.as_ref(),
            first.as_ref(),
        );
        let made = self.built(place, made)?;
        Ok(Num::Id(self.kept(&made)))
    }

    /// Operators whose arguments are all numbers.
    fn apply_operator(&mut self, operator: A, given: &[Option<Num>], place: Place) -> Outcome<Num> {
        let at = |index: usize| given.get(index).copied().flatten();
        let input = at(0).unwrap_or(Num::Known(0.0));
        let name = |lowering: &mut Self, what: &str| lowering.fresh(what);
        let result = match operator {
            A::Ddt => return self.rate(input, at(1), place),
            A::Idt => return self.integral(input, (at(1), at(2)), at(3), place),
            A::Idtmod => {
                let Some(modulus) = at(2) else {
                    return self.integral(input, (at(1), None), at(4), place);
                };
                self.need(modulus, BinaryOp::Greater, "the modulus must be positive", place)?;
                let name = name(self, "idtmod");
                // It is about as large as the modulus.
                let size = modulus.known().map(f64::abs);
                let input = self.calm_expr(input);
                let start = self.plain_seconds(at(1).unwrap_or(Num::Known(0.0)));
                let modulus = self.plain_seconds(modulus);
                let offset = at(3).map(|offset| self.plain_seconds(offset));
                let made = self.c.circular_integral(
                    &name,
                    &input,
                    Some(&start),
                    &modulus,
                    offset.as_ref(),
                );
                let made = self.built(place, made)?;
                self.typical(&made, at(4).and_then(Num::known), size, place)?;
                made
            }
            A::AbsDelay => {
                let delay = at(1).unwrap_or(Num::Known(0.0));
                self.need(delay, BinaryOp::GreaterEqual, "a delay cannot be negative", place)?;
                if delay.known() == Some(0.0) {
                    return Ok(input);
                }
                let name = name(self, "absdelay");
                let maximum = at(2);
                let input = self.watched_expr(input);
                let delay = self.seconds(delay);
                let maximum = maximum.map(|maximum| self.seconds(maximum));
                let made = self.c.absolute_delay(&name, &input, &delay, maximum.as_ref());
                self.built(place, made)?
            }
            A::Transition => return self.transition(input, given, place),
            A::Slew => {
                let Some(rise) = at(1) else { return Ok(input) };
                self.need(rise, BinaryOp::Greater, "the largest slope must be positive", place)?;
                if let Some(fall) = at(2) {
                    let text = "the smallest slope must be negative";
                    self.need(fall, BinaryOp::Less, text, place)?;
                }
                let name = name(self, "slew");
                let input = self.watched_expr(input);
                let rise = self.per_second(rise);
                let fall = at(2).map(|fall| self.per_second(fall));
                let made = self.c.limited_slope(&name, &input, &rise, fall.as_ref());
                self.built(place, made)?
            }
            A::LastCrossing => {
                let name = name(self, "last_crossing");
                let crossing = Crossing::of(&self.watched_expr(input));
                let crossing = self.directed(crossing, at(1));
                let made = self.c.last_crossing(&name, &crossing);
                self.built(place, made)?
            }
            A::Limexp => {
                if input.known().is_some() {
                    return Ok(self.unary(UnaryOp::Exp, input));
                }
                let input = self.calm_expr(input);
                let made = self.c.limited_exponential(&input);
                self.built(place, made)?
            }
            // These have been handled before.
            _ => return Ok(input),
        };
        Ok(Num::Id(self.kept(&result)))
    }

    /// Reports an argument that is known and cannot be used.
    fn need(&mut self, value: Num, op: BinaryOp, text: &str, place: Place) -> Outcome {
        match value.known() {
            Some(value) if !rustscape_ir::compare(op, value, 0.0) => {
                Err(self.error(place, "invalid-value", format!("{text}, not {value}")))
            }
            _ => Ok(()),
        }
    }

    /// Gives a hidden variable a typical size by its tolerance, or else the one
    /// that follows from its parts.
    fn typical(
        &mut self,
        variable: &Expr,
        tolerance: Option<f64>,
        size: Option<f64>,
        place: Place,
    ) -> Outcome {
        let size = tolerance.map(|tolerance| tolerance * TYPICAL).or(size);
        let size = size.unwrap_or(TOLERANCE * TYPICAL);
        if size > 0.0 && size.is_finite() {
            let made = self.c.nominal(variable, size);
            self.built(place, made)?;
        }
        Ok(())
    }

    /// `ddt`
    fn rate(&mut self, input: Num, tolerance: Option<Num>, place: Place) -> Outcome<Num> {
        let Num::Id(id) = input else { return Ok(Num::Known(0.0)) };
        let terms = self.linear(id);
        match terms.as_deref() {
            Some([]) => return Ok(Num::Known(0.0)),
            Some([(atom, factor)]) => {
                let rate = self.c.graph_mut().derivative(*atom);
                self.at_rest(rate, place)?;
                return Ok(self.multiply(Num::Known(*factor), Num::Id(rate)));
            }
            _ => {}
        }
        // A sum is a quantity of its own, such as the charge between two nodes.
        // It stays the same when the potentials of both jump, which the sum of
        // the derivatives would not say.
        let name = self.fresh("ddt");
        let made = self.c.variable(&name, "1");
        let store = self.built(place, made)?;
        let size = |(atom, factor): &(ExprId, f64)| Some(self.sizes.get(atom)? * factor.abs());
        let size = terms.and_then(|terms| terms.iter().map(size).sum::<Option<f64>>());
        self.typical(&store, tolerance.and_then(Num::known), size, place)?;
        let input = self.calm_expr(input);
        let made = self.c.equation(&store, &input);
        self.built(place, made)?;
        let store = self.kept(&store);
        let rate = self.c.graph_mut().derivative(store);
        self.at_rest(rate, place)?;
        Ok(Num::Id(rate))
    }

    /// Lets a derivative start at zero, unless something in another language
    /// asks for more. A program alone starts from its operating point without
    /// this, but what starts together with others needs a wish of its own.
    fn at_rest(&mut self, rate: ExprId, place: Place) -> Outcome {
        if !self.outside.composed || !self.resting.insert(rate) {
            return Ok(());
        }
        let name = self.fresh("rate");
        let made = self.c.variable(&name, "1");
        let own = self.built(place, made)?;
        let rate = self.plain(Num::Id(rate));
        let made = self.c.equation(&own, &rate);
        self.built(place, made)?;
        let made = self.c.initial(&own, 0.0, rustscape_ir::Priority::Low);
        self.built(place, made)
    }

    /// The factors of variables in a sum of them, if it is one.
    fn linear(&mut self, id: ExprId) -> Option<Vec<(ExprId, f64)>> {
        const MOST: usize = 16;
        let mut result: Vec<(ExprId, f64)> = Vec::new();
        let mut waiting = vec![(id, 1.0)];
        while let Some((id, factor)) = waiting.pop() {
            let op = self.c.graph().op(id).clone();
            let number = |id| self.c.graph().as_constant(id);
            match op {
                Op::Constant(_) => {}
                Op::Variable(variable) if self.still.contains(&variable) => return None,
                Op::Variable(_) | Op::Across(..) => {
                    match result.iter_mut().find(|(other, _)| *other == id) {
                        Some((_, sum)) => *sum += factor,
                        None => result.push((id, factor)),
                    }
                }
                Op::Unary(UnaryOp::Negate, a) => waiting.push((a, -factor)),
                Op::Binary(BinaryOp::Add, a, b) => waiting.extend([(b, factor), (a, factor)]),
                Op::Binary(BinaryOp::Subtract, a, b) => {
                    waiting.extend([(b, -factor), (a, factor)]);
                }
                Op::Binary(BinaryOp::Multiply, a, b) => match (number(a), number(b)) {
                    (Some(a), _) => waiting.push((b, a * factor)),
                    (_, Some(b)) => waiting.push((a, b * factor)),
                    _ => return None,
                },
                Op::Binary(BinaryOp::Divide, a, b) => {
                    waiting.push((a, factor / number(b)?));
                }
                _ => return None,
            }
            if result.len() + waiting.len() > MOST {
                return None;
            }
        }
        result.retain(|(_, factor)| *factor != 0.0);
        result.iter().all(|(_, factor)| factor.is_finite()).then_some(result)
    }

    /// `idt`
    fn integral(
        &mut self,
        input: Num,
        (start, reset): (Option<Num>, Option<Num>),
        tolerance: Option<Num>,
        place: Place,
    ) -> Outcome<Num> {
        let reset = reset.map(|reset| self.truth(reset));
        let reset = match reset.map(|reset| self.settled(reset)) {
            Some(Truth::Known(true)) => return Ok(start.unwrap_or(Num::Known(0.0))),
            Some(reset @ Truth::Id(_)) => Some(self.condition_expr(reset)),
            _ => None,
        };
        let name = self.fresh("idt");
        let input = self.calm_expr(input);
        let start = start.or(reset.is_some().then_some(Num::Known(0.0)));
        let start = start.map(|start| self.plain_seconds(start));
        let made = self.c.integral(&name, &input, start.as_ref(), reset.as_ref());
        let made = self.built(place, made)?;
        self.typical(&made, tolerance.and_then(Num::known), None, place)?;
        Ok(Num::Id(self.kept(&made)))
    }

    fn transition(&mut self, input: Num, given: &[Option<Num>], place: Place) -> Outcome<Num> {
        let at = |index: usize| given.get(index).copied().flatten();
        for index in 1..=3 {
            if let Some(time) = at(index) {
                let text = "a time of `transition` cannot be negative";
                self.need(time, BinaryOp::GreaterEqual, text, place)?;
            }
        }
        if input.known().is_some() {
            return Ok(input);
        }
        let used = |time: Option<Num>| time.filter(|time| time.known() != Some(0.0));
        // A time of zero stands for the one that a directive gives.
        let usual = self.module().default_transition.filter(|time| *time > 0.0).map(Num::Known);
        let rise = used(at(2)).or(usual);
        let fall = used(at(3)).or(rise);
        let name = self.fresh("transition");
        let input = self.watched_expr(input);
        let [delay, rise, fall] =
            [used(at(1)), rise, fall].map(|time| time.map(|time| self.seconds(time)));
        let made = self.c.proportional_transition(
            &name,
            &input,
            delay.as_ref(),
            rise.as_ref(),
            fall.as_ref(),
        );
        let made = self.built(place, made)?;
        Ok(Num::Id(self.kept(&made)))
    }

    // --- Filters

    /// Numerator and denominator of a filter.
    fn fraction(
        &mut self,
        frame: &mut Frame<'a>,
        arguments: &'a [Argument],
        (zeros, poles): (bool, bool),
        place: Place,
    ) -> Outcome<(Polynomial, Polynomial)> {
        let upper = self.polynomial(frame, arguments.get(1), zeros, place)?;
        let lower = self.polynomial(frame, arguments.get(2), poles, place)?;
        Ok((upper, lower))
    }

    fn polynomial(
        &mut self,
        frame: &mut Frame<'a>,
        argument: Option<&'a Argument>,
        roots: bool,
        place: Place,
    ) -> Outcome<Polynomial> {
        let values = match argument {
            Some(Argument::List(list)) => self.values(frame, list)?,
            _ => Vec::new(),
        };
        let mut list = Vec::with_capacity(values.len());
        for value in values {
            if let Num::Id(id) = value
                && !self.is_steady(id)
            {
                return Err(self.not_known(place, "a coefficient of a filter"));
            }
            list.push(self.plain(value));
        }
        if !roots {
            if list.is_empty() {
                list.push(Expr::from(1.0));
            }
            return Ok(Polynomial::Coefficients(list));
        }
        let pairs = list.chunks(2).map(|pair| {
            let imaginary = pair.get(1).cloned().unwrap_or_else(|| Expr::from(0.0));
            (pair[0].clone(), imaginary)
        });
        Ok(Polynomial::Roots(pairs.collect()))
    }

    /// Whether something stays the same during a whole analysis.
    fn is_steady(&self, id: ExprId) -> bool {
        self.c.graph().reachable(&[id]).into_iter().all(|id| match self.c.graph().op(id) {
            Op::Variable(variable) => self.phases.contains(variable),
            Op::Time => false,
            _ => true,
        })
    }

    // --- Small signals

    /// `ddx`
    pub(super) fn derivative(&mut self, of: Num, access: Access, place: Place) -> Outcome<Num> {
        let by = self.probe(access, place)?;
        let (Num::Id(of), Num::Id(by)) = (of, by) else { return Ok(Num::Known(0.0)) };
        // The probe of a flow is a part of the whole flow, and one against the
        // usual direction has the opposite sign.
        let parts = self.linear(by);
        let Some(&[(atom, factor)]) = parts.as_deref() else {
            let message = "the derivative needs the potential of one net or the flow of a branch";
            return Err(self.error(place, "wrong-access", message));
        };
        let limit = rustscape_ir::DEFAULT_SIZE_LIMIT;
        let made = self.c.graph_mut().differentiate(of, atom, &[], limit);
        let made = self.built(place, made)?;
        let slope = made.expression.map_or(Num::Known(0.0), |id| self.as_num(id));
        Ok(self.divide(slope, Num::Known(factor)))
    }

    /// A source of noise. That of several equal devices in parallel is
    /// smaller in each one's share of the flow.
    pub(super) fn noise(
        &mut self,
        frame: &mut Frame<'a>,
        function: N,
        arguments: &'a [Argument],
        place: Place,
    ) -> Outcome<Num> {
        self.locate(place);
        let devices = Num::Known(self.multiplicity());
        let (kind, label) = match function {
            N::White => {
                let power = self.optional(frame, arguments, 0)?.unwrap_or(Num::Known(0.0));
                let power = self.divide(power, devices);
                (NoiseKind::White(self.density(power)), 1)
            }
            N::Flicker => {
                let power = self.optional(frame, arguments, 0)?.unwrap_or(Num::Known(0.0));
                let power = self.divide(power, devices);
                let exponent = self.optional(frame, arguments, 1)?.unwrap_or(Num::Known(1.0));
                (NoiseKind::Flicker(self.density(power), self.plain(exponent)), 2)
            }
            N::Table | N::TableLog => {
                let mut points = self.noise_points(frame, arguments, place)?;
                for (_, power) in &mut points {
                    *power /= self.multiplicity();
                }
                let kind = if function == N::Table {
                    NoiseKind::Table(points)
                } else {
                    NoiseKind::LogTable(points)
                };
                (kind, 1)
            }
        };
        let label = self.optional(frame, arguments, label)?;
        let label = label.and_then(|label| self.text(label)).unwrap_or_default().to_owned();
        let name = self.fresh("noise");
        let made = self.c.noise(&name, "1", &label, &kind);
        let made = self.built(place, made)?;
        Ok(Num::Id(self.kept(&made)))
    }

    /// Frequencies and densities from a list or file.
    fn noise_points(
        &mut self,
        frame: &mut Frame<'a>,
        arguments: &'a [Argument],
        place: Place,
    ) -> Outcome<Vec<(f64, f64)>> {
        if let Some(Argument::List(list)) = arguments.first() {
            let values = self.values(frame, list)?;
            let known: Option<Vec<f64>> = values.into_iter().map(Num::known).collect();
            let Some(known) = known else {
                return Err(self.not_known(place, "a table of noise"));
            };
            return Ok(known.as_chunks().0.iter().map(|&[f, power]| (f, power)).collect());
        }
        let name = self.optional(frame, arguments, 0)?;
        let Some(name) = name.and_then(|name| self.text(name)).map(str::to_owned) else {
            return Err(self.not_known(place, "the name of a file"));
        };
        let (text, _) = self.data_file(&name, place)?;
        let points = NoiseKind::read_points(&text);
        self.built(place, points)
    }

    /// `ac_stim`
    pub(super) fn stimulus(
        &mut self,
        frame: &mut Frame<'a>,
        arguments: &'a [Argument],
        place: Place,
    ) -> Outcome<Num> {
        self.locate(place);
        let analysis = self.optional(frame, arguments, 0)?;
        let analysis = match analysis {
            Some(name) => match self.text(name) {
                Some(name) => name.to_owned(),
                None => return Err(self.not_known(place, "the name of an analysis")),
            },
            None => "ac".to_owned(),
        };
        let magnitude = self.optional(frame, arguments, 1)?.unwrap_or(Num::Known(1.0));
        let phase = self.optional(frame, arguments, 2)?.unwrap_or(Num::Known(0.0));
        let (magnitude, phase) = (self.plain(magnitude), self.plain(phase));
        let name = self.fresh("ac_stim");
        let made = self.c.stimulus(&name, "1", &analysis, &magnitude, &phase);
        let made = self.built(place, made)?;
        Ok(Num::Id(self.kept(&made)))
    }
}

/// Whether numerator and denominator are given by their zeros.
const fn filter_forms(operator: A) -> (bool, bool) {
    match operator {
        A::LaplaceZp | A::ZiZp => (true, true),
        A::LaplaceZd | A::ZiZd => (true, false),
        A::LaplaceNp | A::ZiNp => (false, true),
        _ => (false, false),
    }
}
