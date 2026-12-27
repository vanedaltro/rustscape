//! Questions about designs, as plain data.

use std::fmt;
use std::sync::Arc;

use crate::measure::Measure;
use crate::sweep::Stop;

/// Something that can be bought or chosen as a whole, such as a motor from a
/// catalogue: a name with the values that belong to it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Part {
    /// Its name in the answer.
    pub name: String,
    /// Parameters and inputs with their values in SI units.
    pub values: Vec<(String, f64)>,
    /// Parameters with values as texts, such as `R` and `4.7 kOhm`. These need a
    /// search that can build models.
    pub settings: Vec<(String, String)>,
}

impl Part {
    /// A part with values in SI units.
    #[must_use]
    pub fn new(name: &str, values: &[(&str, f64)]) -> Self {
        let values = values.iter().map(|(name, value)| ((*name).to_owned(), *value)).collect();
        Self { name: name.to_owned(), values, settings: Vec::new() }
    }

    /// Adds a parameter with a text for its value.
    #[must_use]
    pub fn with(mut self, name: &str, value: &str) -> Self {
        self.settings.push((name.to_owned(), value.to_owned()));
        self
    }
}

/// The values that a parameter of a design can have.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum DesignValues {
    /// Any value from the first to the second, in SI units. If both are positive
    /// and one is at least 100 times the other, equal steps of the search are
    /// equal factors.
    Between(f64, f64),
    /// A whole number from the first to the second.
    Whole(i64, i64),
    /// One of these values in SI units.
    List(Vec<f64>),
    /// One of these parts. The name of the parameter is then only a name.
    Parts(Vec<Part>),
}

/// What can be chosen in a design.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignParameter {
    /// The name of the parameter or input.
    pub name: String,
    /// What it can be.
    pub values: DesignValues,
    /// Where the first start begins, in SI units, or `None` for the value that
    /// the parameter has. For parts, it is their number.
    pub guess: Option<f64>,
}

impl DesignParameter {
    fn new(name: &str, values: DesignValues) -> Self {
        Self { name: name.to_owned(), values, guess: None }
    }

    /// A parameter that can have any value from one to another.
    #[must_use]
    pub fn between(name: &str, lower: f64, upper: f64) -> Self {
        Self::new(name, DesignValues::Between(lower, upper))
    }

    /// A parameter that is a whole number from one to another.
    #[must_use]
    pub fn whole(name: &str, lower: i64, upper: i64) -> Self {
        Self::new(name, DesignValues::Whole(lower, upper))
    }

    /// A parameter that has one of some values.
    #[must_use]
    pub fn list(name: &str, values: &[f64]) -> Self {
        Self::new(name, DesignValues::List(values.to_vec()))
    }

    /// A choice of one of some parts.
    #[must_use]
    pub fn parts(name: &str, parts: Vec<Part>) -> Self {
        Self::new(name, DesignValues::Parts(parts))
    }

    /// Begins from a value.
    #[must_use]
    pub fn from(mut self, guess: f64) -> Self {
        self.guess = Some(guess);
        self
    }
}

/// What a goal means if there are several cases.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[non_exhaustive]
pub enum Over {
    /// The case in which it is worst.
    #[default]
    Worst,
    /// The mean of all cases.
    Mean,
    /// The case with this name.
    Case(String),
}

/// What should be as small or as large as possible.
#[derive(Debug, Clone, PartialEq)]
pub struct Goal {
    /// What is measured.
    pub measure: Measure,
    /// Whether it should be large and not small.
    pub large: bool,
    /// What counts if there are several cases.
    pub over: Over,
}

impl Goal {
    /// A measure that should be as small as possible.
    #[must_use]
    pub fn small(measure: Measure) -> Self {
        Self { measure, large: false, over: Over::Worst }
    }

    /// A measure that should be as large as possible.
    #[must_use]
    pub fn large(measure: Measure) -> Self {
        Self { measure, large: true, over: Over::Worst }
    }

    /// Chooses what counts if there are several cases.
    #[must_use]
    pub fn over(mut self, over: Over) -> Self {
        self.over = over;
        self
    }
}

/// What must hold.
#[derive(Debug, Clone, PartialEq)]
pub struct Limit {
    /// What is measured. A limit during the whole run is one for the largest or
    /// the smallest value.
    pub measure: Measure,
    /// The lowest value allowed in SI units, if there is one.
    pub lower: Option<f64>,
    /// The highest value allowed in SI units, if there is one. A time that never
    /// comes is above every highest value, and not below any lowest one.
    pub upper: Option<f64>,
    /// How far the measure may be beyond a value nevertheless, in SI units.
    /// Without it, this is a part of 1e-5 of the value. If the value is zero, it is
    /// that part of the other value, or else of the typical size of the variable.
    pub tolerance: Option<f64>,
    /// The only case for which this must hold, or `None` for all.
    pub case: Option<String>,
}

impl Limit {
    fn new(measure: Measure, lower: Option<f64>, upper: Option<f64>) -> Self {
        Self { measure, lower, upper, tolerance: None, case: None }
    }

    /// A measure must not be above a value.
    #[must_use]
    pub fn at_most(measure: Measure, upper: f64) -> Self {
        Self::new(measure, None, Some(upper))
    }

    /// A measure must not be below a value.
    #[must_use]
    pub fn at_least(measure: Measure, lower: f64) -> Self {
        Self::new(measure, Some(lower), None)
    }

    /// A measure must be between two values. They can be equal, but a search
    /// without derivatives hardly finds such designs; [`within`](Self::within)
    /// helps there.
    #[must_use]
    pub fn between(measure: Measure, lower: f64, upper: f64) -> Self {
        Self::new(measure, Some(lower), Some(upper))
    }

    /// Chooses how far the measure may be beyond a value.
    #[must_use]
    pub fn within(mut self, tolerance: f64) -> Self {
        self.tolerance = Some(tolerance);
        self
    }

    /// Applies the limit to one case only.
    #[must_use]
    pub fn only_in(mut self, case: &str) -> Self {
        self.case = Some(case.to_owned());
        self
    }
}

/// Says in words what must hold.
impl fmt::Display for Limit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.measure)?;
        match (self.lower, self.upper) {
            (Some(lower), Some(upper)) if lower == upper => write!(f, " = {lower}")?,
            (Some(lower), Some(upper)) => write!(f, " from {lower} to {upper}")?,
            (Some(lower), None) => write!(f, " >= {lower}")?,
            (None, Some(upper)) => write!(f, " <= {upper}")?,
            (None, None) => {}
        }
        match &self.case {
            Some(case) => write!(f, " in the case `{case}`"),
            None => Ok(()),
        }
    }
}

/// A situation in which a design has to work, such as a heavy load.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DesignCase {
    /// Its name.
    pub name: String,
    /// Parameters and inputs with their values in this case, in SI units.
    pub values: Vec<(String, f64)>,
}

impl DesignCase {
    /// A case with values in SI units.
    #[must_use]
    pub fn new(name: &str, values: &[(&str, f64)]) -> Self {
        let values = values.iter().map(|(name, value)| ((*name).to_owned(), *value)).collect();
        Self { name: name.to_owned(), values }
    }
}

/// A question about a design: what can be chosen, what it is for, and what must
/// hold.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DesignProblem {
    /// What can be chosen.
    pub parameters: Vec<DesignParameter>,
    /// One goal, or two for a curve of compromises.
    pub goals: Vec<Goal>,
    /// What must hold.
    pub limits: Vec<Limit>,
    /// The cases in which it must hold. Without any, there is one with the values
    /// that the model has.
    pub cases: Vec<DesignCase>,
}

impl DesignProblem {
    /// A question with one goal and no limits.
    #[must_use]
    pub fn new(parameters: Vec<DesignParameter>, goal: Goal) -> Self {
        Self { parameters, goals: vec![goal], limits: Vec::new(), cases: Vec::new() }
    }

    /// Adds a second goal. The answer is then a curve of designs of which none is
    /// better than another in both.
    #[must_use]
    pub fn and(mut self, goal: Goal) -> Self {
        self.goals.push(goal);
        self
    }

    /// Adds something that must hold.
    #[must_use]
    pub fn subject_to(mut self, limit: Limit) -> Self {
        self.limits.push(limit);
        self
    }

    /// Adds a case.
    #[must_use]
    pub fn in_case(mut self, case: DesignCase) -> Self {
        self.cases.push(case);
        self
    }
}

/// How far a search has come.
#[derive(Debug, Clone, PartialEq, Default)]
#[non_exhaustive]
pub struct SearchProgress {
    /// How many runs have ended.
    pub runs: usize,
    /// How many runs failed.
    pub failed: usize,
    /// The first goal of the best design so far, in SI units, or `None` for a time
    /// that never came.
    pub goal: Option<f64>,
    /// Whether this design keeps all limits.
    pub kept: bool,
    /// The parameters of this design in the order of the question, in SI units.
    /// For parts, it is their number. Empty before the first design.
    pub design: Vec<f64>,
}

/// Is told how far a search has come, by one thread at a time.
pub type SearchReport = Arc<dyn Fn(&SearchProgress) + Send + Sync>;

/// How to search. `threads`, `progress` and `stop` do not change the answer,
/// unless the search is stopped.
#[derive(Clone)]
pub struct OptimiseOptions {
    /// From how many places the search with derivatives starts. A search without
    /// derivatives has a population for every four of them.
    pub starts: usize,
    /// Chooses the random numbers.
    pub seed: u64,
    /// About how many runs the search may take. They are divided among the starts,
    /// each of which can finish a short search in any case.
    pub runs: usize,
    /// Up to so many combinations of whole numbers, lists and parts are all
    /// computed, so that the answer is the best one for certain. More than a
    /// million are never all computed.
    pub combinations: usize,
    /// How many designs a curve of compromises has.
    pub points: usize,
    /// A search ends when parameters change by less than this part of their range.
    pub tolerance: f64,
    /// Number of threads, or zero for one on each processor.
    pub threads: usize,
    /// Stops the search early. The best design so far is then the answer, after
    /// one more run of it for each case.
    pub stop: Stop,
    /// Is told how far the search has come.
    pub progress: Option<SearchReport>,
}

impl Default for OptimiseOptions {
    fn default() -> Self {
        Self {
            starts: 8,
            seed: 1,
            runs: 20_000,
            combinations: 10_000,
            points: 11,
            tolerance: 1e-6,
            threads: 0,
            stop: Stop::default(),
            progress: None,
        }
    }
}
