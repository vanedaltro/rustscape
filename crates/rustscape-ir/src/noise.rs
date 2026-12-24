//! Sources of noise and of small signals, and random numbers.

use crate::analog::{Noise, NoiseKind, Stimulus};
use crate::builder::{Built, ComponentBuilder};
use crate::diagnostic::{Diagnostic, Origin};
use crate::draw::{Draw, Law, MOST};
use crate::expr::{Expr, ExprKind};
use crate::graph::BinaryOp;
use crate::lower::second;
use crate::model::VariableKind;

/// Checks frequencies with densities and sorts them.
fn check_points(
    points: &[(f64, f64)],
    logarithmic: bool,
    origin: &Origin,
) -> Built<Vec<(f64, f64)>> {
    let error =
        |text: String| Err(Diagnostic::error("invalid-noise", text).at(origin, "this source"));
    let mut points = points.to_vec();
    let lowest = if logarithmic { f64::MIN_POSITIVE } else { 0.0 };
    let valid = |x: f64| x.is_finite() && x >= lowest;
    if let Some((frequency, density)) = points.iter().find(|(f, d)| !(valid(*f) && valid(*d))) {
        let least = if logarithmic { "positive" } else { "zero or more" };
        return error(format!(
            "the density {density} at {frequency} Hz is not possible; both must be {least}"
        ));
    }
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    if let Some(pair) = points.windows(2).find(|pair| pair[0].0 >= pair[1].0) {
        return error(format!("there are two densities at {} Hz", pair[0].0));
    }
    if points.is_empty() {
        return error("a table of noise needs at least one frequency".to_owned());
    }
    Ok(points)
}

impl NoiseKind<Expr> {
    /// Reads frequencies with densities from the text of a file: two numbers
    /// in each line, separated by space. A `#` begins a comment.
    ///
    /// # Errors
    ///
    /// Fails if a line has something else. The message names the line.
    pub fn read_points(text: &str) -> Built<Vec<(f64, f64)>> {
        let mut points = Vec::new();
        for (number, line) in (1..).zip(text.lines()) {
            let line = line.split('#').next().unwrap_or("");
            let mut words = line.split_whitespace();
            let Some(first) = words.next() else { continue };
            let parsed = [Some(first), words.next()].map(|word| word?.parse::<f64>().ok());
            let ([Some(frequency), Some(density)], None) = (parsed, words.next()) else {
                let text = format!("line {number} needs a frequency and a density");
                return Err(Diagnostic::error("invalid-noise", text));
            };
            points.push((frequency, density));
        }
        Ok(points)
    }
}

impl ComponentBuilder<'_> {
    /// An input that only analyses drive.
    fn source(&mut self, name: &str, unit: &str, what: &str, origin: &Origin) -> Built<Expr> {
        self.check_new(name, origin)?;
        let unit = self.library.units.parse(unit).map_err(|error| {
            Diagnostic::error("invalid-unit", error.to_string()).at(origin, unit)
        })?;
        let source = self.hidden_discrete(&format!("{name}#{what}"), unit, origin);
        if let Some(variable) = self.component.variables.last_mut() {
            variable.kind = VariableKind::Input;
        }
        Ok(source)
    }

    /// A source of noise with the given unit: a value to add to a flow, a
    /// potential or any other quantity. It is zero except in noise analyses.
    ///
    /// Densities have the square of the unit per hertz, such as `A^2/Hz`, and
    /// count positive frequencies only. A resistor, for example, has a current
    /// with the density `4 k T / R`. They may depend on the operating point.
    ///
    /// Each call makes an independent source. Use the result in several places
    /// where the noise there has a common cause. Sources of one component with the same
    /// `label` appear together in reports.
    ///
    /// # Errors
    ///
    /// Fails if the name or unit is invalid, a density has another unit, or
    /// the points of a table make no sense.
    #[track_caller]
    pub fn noise(
        &mut self,
        name: &str,
        unit: &str,
        label: &str,
        kind: &NoiseKind<Expr>,
    ) -> Built<Expr> {
        let origin = self.here();
        let source = self.source(name, unit, "noise", &origin)?;
        let variable = self.variable_id(&source)?;
        let density = self.component.variables[variable.index()].unit.clone();
        let density = density.multiply(&density).and_then(|unit| unit.multiply(&second()));
        let density = density.ok_or_else(|| {
            Diagnostic::error("unit-too-large", "the unit is too large").at(&origin, "here")
        })?;
        if let NoiseKind::Flicker(_, exponent) = kind {
            let term = self.number(exponent)?;
            let one = rustscape_units::Unit::one();
            self.component.expect_unit("use as an exponent", &one, &origin, &term)?;
        }
        let mut first = true;
        let kind = match kind {
            NoiseKind::Table(list) => NoiseKind::Table(check_points(list, false, &origin)?),
            NoiseKind::LogTable(list) => NoiseKind::LogTable(check_points(list, true, &origin)?),
            kind => kind.try_map(|expr| {
                let term = self.number(expr)?;
                if std::mem::take(&mut first) {
                    let what = "use as a density of noise";
                    self.component.expect_unit(what, &density, &origin, &term)?;
                }
                Ok::<_, Diagnostic>(term.id)
            })?,
        };
        let (owner, label) = (String::new(), label.to_owned());
        self.component.analog.noises.push(Noise { variable, owner, label, kind, origin });
        Ok(source)
    }

    /// A sine wave with the given unit for small-signal analyses that go by a
    /// name, such as `ac`. It is zero in all others. `phase` is in radians.
    ///
    /// # Errors
    ///
    /// Fails if the name or unit is invalid or an operand does not fit.
    #[track_caller]
    pub fn stimulus(
        &mut self,
        name: &str,
        unit: &str,
        analysis: &str,
        magnitude: &Expr,
        phase: &Expr,
    ) -> Built<Expr> {
        let origin = self.here();
        let source = self.source(name, unit, "stimulus", &origin)?;
        let variable = self.variable_id(&source)?;
        let unit = self.component.variables[variable.index()].unit.clone();
        let magnitude = self.number(magnitude)?;
        self.component.expect_unit("use as a size", &unit, &origin, &magnitude)?;
        let phase = self.number(phase)?;
        let one = rustscape_units::Unit::one();
        self.component.expect_unit("use as a phase", &one, &origin, &phase)?;
        let (analysis, magnitude, phase) = (analysis.to_owned(), magnitude.id, phase.id);
        let stimulus = Stimulus { variable, analysis, magnitude, phase, origin };
        self.component.analog.stimuli.push(stimulus);
        Ok(source)
    }

    /// A random number and the seed for the next one, from a seed and the
    /// arguments of a distribution, all plain numbers. The same seed gives the
    /// same number on every computer.
    ///
    /// Assign both to discrete variables at an event; elsewhere the number
    /// would only be a jumpy function of the seed.
    ///
    /// # Errors
    ///
    /// Fails if the number of arguments is wrong or one of them does not fit.
    #[track_caller]
    pub fn draw(&mut self, law: Law, seed: &Expr, arguments: &[Expr]) -> Built<(Expr, Expr)> {
        let origin = self.here();
        let operands: Vec<Expr> = std::iter::once(seed).chain(arguments).cloned().collect();
        let [value, next] = [false, true].map(|seed| {
            Expr::new(ExprKind::Draw(Draw { law, seed }, operands.clone()), origin.clone())
        });
        // Conditions hold at all times, not only at events.
        let present = Expr::at_present(&[vec![value.clone()], arguments.to_vec()].concat());
        self.number(&present[0])?;
        let positive = |value: &Expr| value.combine(BinaryOp::Greater, 0.0);
        let countable = |value: &Expr| {
            positive(value).combine(BinaryOp::And, value.combine(BinaryOp::LessEqual, MOST))
        };
        let whole = |value: &Expr| {
            let enough = value.combine(BinaryOp::GreaterEqual, 1.0);
            enough.combine(BinaryOp::And, value.combine(BinaryOp::LessEqual, MOST))
        };
        let (condition, text) = match (law, &present[1..]) {
            (Law::Uniform, [start, end]) => (
                start.combine(BinaryOp::Less, end),
                "a uniform distribution must start below its end",
            ),
            (Law::Exponential, [mean]) => {
                (positive(mean), "the mean of an exponential distribution must be positive")
            }
            (Law::Poisson, [mean]) => (
                countable(mean),
                "the mean of a Poisson distribution must be positive and at most 1e6",
            ),
            (Law::ChiSquare | Law::Student, [freedom]) => {
                (whole(freedom), "the degrees of freedom of a distribution must be from 1 to 1e6")
            }
            (Law::Erlang, [stages, mean]) => (
                whole(stages).combine(BinaryOp::And, positive(mean)),
                "an Erlang distribution needs a positive mean and from 1 to 1e6 stages",
            ),
            _ => return Ok((value, next)),
        };
        self.demand(&condition, text, &origin)?;
        Ok((value, next))
    }
}
