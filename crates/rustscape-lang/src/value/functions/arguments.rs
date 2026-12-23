//! Reading the arguments of a call.

use rustscape_units::Unit;

use crate::value::array::Array;
use crate::value::data::Value;
use crate::value::evaluator::Evaluator;
use crate::value::measure::{Measure, Quantity};
use crate::value::number::{to_integer, to_size};
use crate::value::operators::numeric;
use crate::value::problem::Problem;

/// One call of a function.
pub(super) struct Call<'a> {
    pub name: &'a str,
    pub arguments: &'a [Value],
    /// Number of results asked for; at least one.
    pub outputs: usize,
}

/// The dimension a function works along.
pub(super) enum Along {
    /// Counted from zero.
    Dimension(usize),
    /// Over all elements at once.
    All,
}

impl Call<'_> {
    pub fn len(&self) -> usize {
        self.arguments.len()
    }

    /// Whether an argument was given that is not `[]`.
    pub fn has(&self, index: usize) -> bool {
        self.arguments.get(index).is_some_and(|value| value.dims() != [0, 0])
    }

    /// The numbers of an argument, with their unit.
    pub fn quantity(&self, index: usize) -> Result<Quantity, Problem> {
        numeric(&self.arguments[index], index)
    }

    /// Like [`Call::quantity`], with temperatures on a scale in kelvin.
    pub fn linear(&self, index: usize) -> Result<(Array<f64>, Unit), Problem> {
        Ok(self.quantity(index)?.linear())
    }

    /// The numbers of an argument that must not have a unit.
    pub fn pure(&self, index: usize) -> Result<Array<f64>, Problem> {
        let quantity = self.quantity(index)?;
        if quantity.measure.is_dimensionless() {
            return Ok(quantity.to_si());
        }
        Err(Problem::new(format!(
            "argument {} of `{}` must be dimensionless",
            index + 1,
            self.name
        ))
        .code("unit-mismatch")
        .on(index, format!("has unit {}", quantity.measure))
        .help("divide it by a quantity with the same unit, or use `value`"))
    }

    /// A single number without a unit.
    pub fn number(&self, index: usize) -> Result<f64, Problem> {
        self.pure(index)?.single().copied().ok_or_else(|| {
            self.wrong(index, "a single number")
                .on(index, format!("is {}", self.arguments[index].describe()))
        })
    }

    /// A single whole number.
    pub fn integer(&self, index: usize) -> Result<i64, Problem> {
        let number = self.number(index)?;
        to_integer(number)
            .ok_or_else(|| self.wrong(index, "a whole number").on(index, format!("is {number}")))
    }

    /// A dimension, counted from one in the source and from zero here.
    pub fn dimension(&self, index: usize) -> Result<usize, Problem> {
        let number = self.integer(index)?;
        // Higher dimensions cannot exist, whatever the limit on elements.
        usize::try_from(number).ok().filter(|d| (1..=32).contains(d)).map(|d| d - 1).ok_or_else(
            || self.wrong(index, "a dimension from 1 to 32").on(index, format!("is {number}")),
        )
    }

    /// The dimension to work along: the one given, or the first whose size is
    /// not one.
    pub fn along(&self, index: usize, default: usize) -> Result<Along, Problem> {
        if !self.has(index) {
            return Ok(Along::Dimension(default));
        }
        if let Some(option) = self.arguments[index].as_text() {
            return if option == "all" { Ok(Along::All) } else { Err(self.option(index, &option)) };
        }
        self.dimension(index).map(Along::Dimension)
    }

    /// Sizes given as separate arguments, as one vector, or as one number for
    /// a square matrix.
    pub fn sizes(&self, from: usize) -> Result<Vec<usize>, Problem> {
        let size = |index: usize, number: f64| {
            to_size(number).ok_or_else(|| {
                self.wrong(index, "a whole number").on(index, format!("is {number}"))
            })
        };
        match self.arguments.len().saturating_sub(from) {
            0 => Ok(vec![1, 1]),
            1 => {
                let numbers = self.pure(from)?;
                if !numbers.is_vector() || numbers.is_empty() {
                    return Err(self
                        .wrong(from, "a number or a vector of sizes")
                        .on(from, format!("is {}", self.arguments[from].describe())));
                }
                let mut sizes = Vec::with_capacity(numbers.len());
                for number in numbers.items() {
                    sizes.push(size(from, *number)?);
                }
                if sizes.len() == 1 {
                    sizes.push(sizes[0]);
                }
                Ok(sizes)
            }
            _ => (from..self.arguments.len()).map(|i| size(i, self.number(i)?)).collect(),
        }
    }

    /// Text such as the name of an option.
    pub fn text(&self, index: usize) -> Result<String, Problem> {
        self.arguments[index].as_text().ok_or_else(|| {
            self.wrong(index, "text").on(index, format!("is {}", self.arguments[index].describe()))
        })
    }

    /// An argument that is not what it should be.
    pub fn wrong(&self, index: usize, expected: &str) -> Problem {
        Problem::new(format!("argument {} of `{}` must be {expected}", index + 1, self.name))
    }

    /// An option that is not supported.
    pub fn option(&self, index: usize, found: &str) -> Problem {
        Problem::new(format!("`{}` does not support the option '{found}'", self.name))
            .on(index, "is not supported")
    }

    /// Two arguments in a common unit.
    pub fn pair(
        &self,
        evaluator: &mut Evaluator<'_>,
        (first, second): (usize, usize),
    ) -> Result<(Array<f64>, Array<f64>, Measure), Problem> {
        let (a, b) = (self.quantity(first)?, self.quantity(second)?);
        evaluator.unify("combine", (first, second), &a, &b)
    }

    /// Two arguments in a common unit, with temperatures on a scale in kelvin.
    pub fn linear_pair(
        &self,
        evaluator: &mut Evaluator<'_>,
    ) -> Result<(Array<f64>, Array<f64>, Unit), Problem> {
        let (a, a_unit) = self.linear(0)?;
        let (b, b_unit) = self.linear(1)?;
        let a = Quantity { values: a, measure: Measure::linear(a_unit) };
        let b = Quantity { values: b, measure: Measure::linear(b_unit) };
        let (a, b, measure) = evaluator.unify("combine", (0, 1), &a, &b)?;
        Ok((a, b, measure.unit().clone()))
    }
}
