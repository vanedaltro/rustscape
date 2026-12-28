//! Answers to questions about designs, as plain data.

use std::fmt;

use rustscape_ir::Diagnostic;

use crate::measure::Reading;

/// Why a search ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Ending {
    /// Every combination was computed.
    Complete,
    /// Nothing better was found near the design or by a population.
    Settled,
    /// The number of runs was used up. There may be better designs nearby.
    RunsUsed,
    /// Somebody stopped it.
    Stopped,
}

/// How much of all possible designs was seen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Coverage {
    /// All of so many combinations were computed, so no better one exists, unless
    /// it is among those whose runs failed.
    All(usize),
    /// For each of so many combinations of whole numbers, lists and parts, the
    /// best continuous parameters were searched.
    Each(usize),
    /// Only some designs were computed. A better one can exist.
    Searched,
}

/// An end of the range of a parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeEnd {
    /// The lowest value.
    Lower,
    /// The highest value.
    Upper,
}

/// A design in which only one parameter differs.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Neighbour {
    /// The value of this parameter in SI units, or the number of the part.
    pub value: f64,
    /// The name of the part.
    pub part: Option<String>,
    /// All goals in SI units, or nothing if a run failed or a time never came.
    pub goals: Vec<f64>,
    /// Whether it keeps all limits.
    pub kept: bool,
}

/// A parameter of a design that was found.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FoundParameter {
    /// Its name.
    pub name: String,
    /// Its SI unit.
    pub unit: String,
    /// Its value in that unit, or the number of the part.
    pub value: f64,
    /// The name of the part.
    pub part: Option<String>,
    /// The end of its range at which it is, so that a wider range may give a
    /// better design.
    pub at: Option<RangeEnd>,
    /// How much each goal changes for each unit of the parameter if nothing else
    /// changes. Empty for whole numbers, lists and parts, and if a goal is a time
    /// that never came.
    pub slopes: Vec<f64>,
    /// The nearest other choices of a whole number or from a list, and all other
    /// parts, up to [`MOST_NEIGHBOURS`].
    pub neighbours: Vec<Neighbour>,
}

/// The most neighbours that are computed for a parameter.
pub const MOST_NEIGHBOURS: usize = 20;

/// A goal of a design that was found.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FoundGoal {
    /// Its value in SI units, or `None` for a time that never came.
    pub value: Option<f64>,
    /// The position of the case that it belongs to, or `None` for a mean.
    pub case: Option<usize>,
    /// The measure in each case.
    pub readings: Vec<Reading>,
}

/// A limit of a design that was found.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FoundLimit {
    /// The limit in words.
    pub text: String,
    /// The measure in each case, also in those that the limit does not concern.
    pub readings: Vec<Reading>,
    /// Whether it holds within its tolerance in each case that it concerns.
    pub kept: bool,
    /// The position of the case that decides: the one in which the measure is
    /// closest to a value that is not allowed, or farthest beyond it.
    pub case: usize,
    /// How far the measure is from there, in SI units, or below zero if it is
    /// beyond. There is none for a time that never came.
    pub margin: Option<f64>,
    /// Whether the goal would be better without the limit.
    pub decides: bool,
    /// How much the first goal changes for each unit by which the value of the
    /// limit grows. It is known only after a search with derivatives.
    pub price: Option<f64>,
}

/// A design that was found. All numbers come from an ordinary run for each case
/// with the settings of the experiment.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FoundDesign {
    /// The parameters in the order of the question.
    pub parameters: Vec<FoundParameter>,
    /// The goals.
    pub goals: Vec<FoundGoal>,
    /// The limits.
    pub limits: Vec<FoundLimit>,
    /// Whether it keeps all limits.
    pub kept: bool,
}

impl FoundDesign {
    /// The value of a parameter in SI units.
    #[must_use]
    pub fn value(&self, name: &str) -> Option<f64> {
        self.parameters.iter().find(|own| own.name == name).map(|own| own.value)
    }
}

/// A design that could not be computed.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct FailedDesign {
    /// Its parameters in the order of the question, in SI units, or the numbers of
    /// parts.
    pub values: Vec<f64>,
    /// The position of the case.
    pub case: usize,
    /// Why the run failed.
    pub errors: Vec<Diagnostic>,
}

/// The answer to a question about a design.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Optimum {
    /// The best design. With two goals, designs of which none is better than
    /// another in both, in the order of the first goal, from good to bad. If no
    /// design keeps all limits, it is the one that comes closest: its largest
    /// violation, relative to the value of the limit, is the smallest.
    pub designs: Vec<FoundDesign>,
    /// Limits that cannot all be kept together, by their positions, if no design
    /// was found that does. If it is only one, it conflicts with the ranges of the
    /// parameters.
    pub conflict: Vec<usize>,
    /// Why the search ended.
    pub ending: Ending,
    /// How much of all possible designs was seen.
    pub coverage: Coverage,
    /// How many searches were started. For a curve, this is about its first design.
    pub starts: usize,
    /// How many of them ended at a design as good as the answer.
    pub reached: usize,
    /// How many runs were made for the search and the answer.
    pub runs: usize,
    /// How many of them failed.
    pub failed: usize,
    /// Some of the designs that failed, at most [`MOST_FAILURES`].
    pub failures: Vec<FailedDesign>,
    /// What to know about the answer.
    pub notes: Vec<Diagnostic>,
}

/// The most failed designs that an answer describes.
pub const MOST_FAILURES: usize = 10;

impl Optimum {
    /// The best design. With two goals, it is the one with the best first goal.
    #[must_use]
    pub fn best(&self) -> &FoundDesign {
        &self.designs[0]
    }

    /// Whether the best design keeps all limits.
    #[must_use]
    pub fn kept(&self) -> bool {
        self.best().kept
    }
}

fn write_reading(f: &mut fmt::Formatter<'_>, value: Option<f64>) -> fmt::Result {
    match value {
        Some(value) => write!(f, "{value}"),
        None => write!(f, "never"),
    }
}

/// Writes parameters, goals and limits, each in a line.
impl fmt::Display for FoundDesign {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for own in &self.parameters {
            match &own.part {
                Some(part) => write!(f, "{} = {part}", own.name)?,
                None => write!(f, "{} = {} {}", own.name, own.value, own.unit)?,
            }
            match own.at {
                Some(RangeEnd::Lower) => writeln!(f, ", at its lowest value")?,
                Some(RangeEnd::Upper) => writeln!(f, ", at its highest value")?,
                None => writeln!(f)?,
            }
        }
        for own in &self.goals {
            write!(f, "goal: ")?;
            write_reading(f, own.value)?;
            writeln!(f)?;
        }
        for own in &self.limits {
            write!(f, "{}: ", own.text)?;
            write_reading(f, own.readings[own.case].value)?;
            let state = match (own.kept, own.decides) {
                (false, _) => ", not kept",
                (true, true) => ", decides",
                (true, false) => "",
            };
            writeln!(f, "{state}")?;
        }
        Ok(())
    }
}

/// Writes all designs and how they were found.
impl fmt::Display for Optimum {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for design in &self.designs {
            writeln!(f, "{design}")?;
        }
        match self.coverage {
            Coverage::All(count) => write!(f, "the best of all {count} combinations")?,
            Coverage::Each(count) => {
                write!(f, "searched for each of {count} combinations")?;
            }
            Coverage::Searched => write!(f, "searched, so a better design can exist")?,
        }
        writeln!(f, "; {} of {} searches ended here", self.reached, self.starts)?;
        writeln!(f, "{} runs, of which {} failed", self.runs, self.failed)?;
        self.notes.iter().try_for_each(|note| writeln!(f, "{note}"))
    }
}
