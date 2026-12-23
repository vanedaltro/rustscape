//! The functions that may be called, and the names that may not.

mod arguments;
mod create;
mod fit;
mod matrices;
mod order;
mod reduce;
mod shape;
mod table;
mod text;

use rustscape_ir::{BinaryOp, UnaryOp};

use super::data::Value;
use super::evaluator::Evaluator;
use super::measure::Measure;
use super::operators::{BinaryOperator, UnaryOperator, numeric};
use super::problem::Problem;
use arguments::Call;

/// A function that may be used in constant expressions.
#[derive(Debug, Clone, Copy)]
pub struct Function {
    name: &'static str,
    group: Group,
    usage: &'static str,
    summary: &'static str,
    least: usize,
    most: usize,
    outputs: usize,
    units: UnitRule,
    varying: Varying,
    run: Run,
}

/// What a function is for; the guide has one section for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Group {
    Constants,
    Creation,
    Shape,
    Arithmetic,
    Rounding,
    Exponential,
    Trigonometric,
    Logic,
    Reduction,
    Ordering,
    LinearAlgebra,
    Interpolation,
    Conversion,
}

/// How a function treats the units of its arguments.
///
/// Arguments that give a size, dimension, position or count never have a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnitRule {
    /// Any unit; the result has none.
    Ignored,
    /// Arguments and result have no unit.
    Dimensionless,
    /// The result has the unit of the first argument.
    Same,
    /// Arguments have units that can be converted into each other, and the
    /// result has one of them.
    Common,
    /// Like [`UnitRule::Common`], but the result has no unit.
    CommonToNumber,
    /// The units are multiplied.
    Product,
    /// The units are divided.
    Quotient,
    /// The unit is raised to a constant power.
    Power,
    /// The square root of the unit.
    SquareRoot,
    /// The unit to the power of the number of elements multiplied.
    PowerOfCount,
    /// The inverse of the unit.
    Inverse,
    /// The positions have no unit or share one; the result has the unit of the
    /// values given at those positions.
    Values,
    /// The unit is named by an argument, and the result has none.
    Named,
}

/// Whether a function may be used on values that change with time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Varying {
    /// Only in constant expressions.
    Never,
    /// Also in equations.
    Allowed {
        /// How to express it with operations of the engine.
        lowering: Lowering,
        /// Whether the result or its slope can jump, so that a solver has to
        /// find the moment at which it does.
        discontinuous: bool,
        /// What is not allowed although it is in constant expressions.
        restriction: Option<&'static str>,
    },
}

/// How a function on time-varying values maps to operations of the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lowering {
    /// Depends only on sizes, so the result is a constant.
    Size,
    /// The arguments are constants and so is the result.
    Constant,
    /// Moves elements without changing them.
    Rearrange,
    /// The same value.
    Identity,
    /// An operation on each element.
    Unary(UnaryOp),
    /// An operation on pairs of elements.
    Binary(BinaryOp),
    /// An operation that joins the elements along a dimension one by one.
    Fold(BinaryOp),
    /// A matrix product, or an elementwise one if a side is a scalar.
    MatrixProduct,
    /// Several operations, by this formula.
    Formula(&'static str),
    /// Allowed by the language, but the engine has no operation for it yet.
    Missing,
}

/// An operator whose result depends on time and not only on its arguments. It
/// cannot be used in constant expressions or in functions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeOperator {
    /// How it is written.
    pub name: &'static str,
    /// What it stands for.
    pub summary: &'static str,
}

type Single = fn(&mut Evaluator<'_>, &Call<'_>) -> Result<Value, Problem>;
type Several = fn(&mut Evaluator<'_>, &Call<'_>) -> Result<Vec<Value>, Problem>;

/// How a function is computed.
#[derive(Debug, Clone, Copy)]
enum Run {
    One(Single),
    Many(Several),
    /// A function that accepts everything.
    Total(fn(&[Value]) -> Value),
    Unary(UnaryOperator),
    Binary(BinaryOperator),
    /// A function of each pure number, and the numbers with a real result.
    Map(fn(f64) -> f64, fn(f64) -> bool),
    /// A question about each number, in any unit.
    Test(fn(f64) -> bool),
}

impl Function {
    /// Its name.
    #[must_use]
    pub fn name(&self) -> &'static str {
        self.name
    }

    /// What it is for.
    #[must_use]
    pub fn group(&self) -> Group {
        self.group
    }

    /// The ways to call it.
    #[must_use]
    pub fn usage(&self) -> &'static str {
        self.usage
    }

    /// What it computes.
    #[must_use]
    pub fn summary(&self) -> &'static str {
        self.summary
    }

    /// The smallest and largest number of arguments; no largest number means
    /// that any number is accepted.
    #[must_use]
    pub fn arguments(&self) -> (usize, Option<usize>) {
        (self.least, (self.most != usize::MAX).then_some(self.most))
    }

    /// The largest number of results; `None` for any number.
    #[must_use]
    pub fn outputs(&self) -> Option<usize> {
        (self.outputs != usize::MAX).then_some(self.outputs)
    }

    /// How it treats units.
    #[must_use]
    pub fn units(&self) -> UnitRule {
        self.units
    }

    /// Whether it may be used on time-varying values, and how.
    #[must_use]
    pub fn varying(&self) -> Varying {
        self.varying
    }
}

/// All functions, grouped by purpose.
#[must_use]
pub fn functions() -> &'static [Function] {
    table::FUNCTIONS
}

/// The function with a name. Upper and lower case differ.
#[must_use]
pub fn function(name: &str) -> Option<&'static Function> {
    functions().iter().find(|function| function.name == name)
}

/// The operators that depend on time.
#[must_use]
pub fn time_operators() -> &'static [TimeOperator] {
    table::TIME_OPERATORS
}

/// The time-dependent operator with a name.
#[must_use]
pub fn time_operator(name: &str) -> Option<&'static TimeOperator> {
    time_operators().iter().find(|operator| operator.name == name)
}

/// The function or time-dependent operator whose name is spelled most like
/// this one, if any is close.
#[must_use]
pub fn suggest(name: &str) -> Option<&'static str> {
    let length = name.chars().count();
    if length > 32 {
        return None;
    }
    let allowed = match length {
        0..=2 => 0,
        3..=5 => 1,
        _ => 2,
    };
    let lower = name.to_lowercase();
    let names = functions().iter().map(|f| f.name).chain(time_operators().iter().map(|o| o.name));
    names
        .map(|candidate| (distance(&lower, &candidate.to_lowercase()), candidate))
        .filter(|(distance, _)| *distance <= allowed)
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, candidate)| candidate)
}

/// Number of letters to insert, drop, replace or swap with a neighbour.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut before: Vec<usize> = Vec::new();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let replace = previous[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut best = replace.min(previous[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(before[j - 2] + 1);
            }
            row.push(best);
        }
        before = std::mem::replace(&mut previous, row);
    }
    previous[b.len()]
}

impl Evaluator<'_> {
    /// Calls a function that returns one value.
    ///
    /// # Errors
    ///
    /// Fails if there is no such function or it does not accept the arguments.
    pub fn call(&mut self, name: &str, arguments: &[Value]) -> Result<Value, Problem> {
        let mut results = self.call_multiple(name, arguments, 1)?;
        results.pop().ok_or_else(|| Problem::new(format!("`{name}` returns nothing")))
    }

    /// Calls a function for several results, as `[m, i] = max(a)` does.
    ///
    /// # Errors
    ///
    /// Fails like [`Evaluator::call`], and if the function has fewer results.
    pub fn call_multiple(
        &mut self,
        name: &str,
        arguments: &[Value],
        outputs: usize,
    ) -> Result<Vec<Value>, Problem> {
        let function = function(name).ok_or_else(|| unknown(name))?;
        let (least, most) = (function.least, function.most);
        if arguments.len() < least || arguments.len() > most {
            let expected = match (least, most) {
                (0, 0) => "no arguments".to_owned(),
                (1, 1) => "1 argument".to_owned(),
                (a, b) if a == b => format!("{a} arguments"),
                (a, usize::MAX) => {
                    format!("at least {a} argument{}", if a == 1 { "" } else { "s" })
                }
                (a, b) => format!("{a} to {b} arguments"),
            };
            return Err(Problem::new(format!(
                "`{name}` takes {expected}, not {}",
                arguments.len()
            ))
            .code("argument-count")
            .help(format!("usage: {}", function.usage)));
        }
        if outputs == 0 || outputs > function.outputs.min(64) {
            return Err(Problem::new(format!("`{name}` cannot return {outputs} values")));
        }
        let call = Call { name, arguments, outputs };
        let mut results = match function.run {
            Run::One(run) => vec![run(self, &call)?],
            Run::Many(run) => run(self, &call)?,
            Run::Total(run) => vec![run(arguments)],
            Run::Unary(operator) => vec![self.unary(operator, &arguments[0])?],
            Run::Binary(operator) => vec![self.binary(operator, &arguments[0], &arguments[1])?],
            Run::Map(run, real) => {
                let values = call.pure(0)?;
                if let Some(outside) = values.items().iter().find(|x| !x.is_nan() && !real(**x)) {
                    return Err(complex(name, *outside));
                }
                vec![Value::number(values.map(|x| run(*x)))]
            }
            Run::Test(test) => {
                let quantity = numeric(&arguments[0], 0)?;
                vec![Value::Logical(quantity.values.map(|x| test(*x)))]
            }
        };
        results.truncate(outputs);
        Ok(results)
    }
}

/// A result that is not a real number.
fn complex(name: &str, argument: f64) -> Problem {
    Problem::new(format!("`{name}` of {argument} is not a real number"))
        .on(0, "is outside the range with real results")
        .help("complex numbers are not supported")
}

fn unknown(name: &str) -> Problem {
    if let Some(operator) = time_operator(name) {
        return Problem::new(format!(
            "`{name}` depends on time and cannot be used in a constant expression or a function"
        ))
        .code("time-dependent")
        .help(format!("it stands for {}; use it in an equation", operator.summary));
    }
    if let Some((_, reason)) = table::ELSEWHERE.iter().find(|(other, _)| *other == name) {
        return Problem::new(format!("`{name}` cannot be used in a constant expression"))
            .help(*reason);
    }
    let problem = Problem::new(format!("`{name}` is not a function that can be used here"))
        .code("unknown-function");
    problem.help(match suggest(name) {
        Some(near) => format!("did you mean `{near}`?"),
        None => "the supported functions are listed in docs/language/functions.md".to_owned(),
    })
}

/// A unit whose numbers are not points on a temperature scale.
fn linear(values: super::array::Array<f64>, unit: rustscape_units::Unit) -> Value {
    Value::Real(super::measure::Quantity { values, measure: Measure::linear(unit) })
}
