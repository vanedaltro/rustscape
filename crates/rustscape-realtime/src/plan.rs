//! The description of one step as plain data.

use rustscape_ir::Diagnostic;
use rustscape_ir::{Origin, Severity, Table};

use crate::order::Elimination;
use crate::program::{Operand, Program};
use crate::settings::Settings;

/// The length of the short step in which a jump happens, relative to that of
/// normal steps.
pub const JUMP: f64 = 1.0 / 1024.0;

/// Over how many steps the forces of a jump are spread to decide whether a
/// chart can bear them.
pub const SPREAD: f64 = 10.0;

/// How many integrations can lie between an unknown and a symbol.
pub(crate) const MOST_INTEGRATIONS: u32 = 8;

/// A pivot of the kernel this small relative to its column counts as zero.
pub const SINGULAR: f64 = 1e-13;

/// Everything needed to compute steps, without references to the model.
///
/// The [crate documentation](crate) describes how the parts work together.
/// Positions in lists have the type `u32`.
#[derive(Debug, Clone, PartialEq)]
pub struct StepPlan {
    /// The name of the model.
    pub model: String,
    /// Length and effort of a step. The number of iterations over conditions is
    /// one here if there are no conditions.
    pub settings: Settings,
    /// The time at which the run starts.
    pub start: f64,
    /// Every variable and derivative.
    pub symbols: Vec<SymbolEntry>,
    /// Numbers that events remember, with their first values.
    pub latches: Vec<f64>,
    /// Adjustable parameters with their values at the start.
    pub parameters: Vec<(String, f64)>,
    /// What the user supplies.
    pub inputs: Vec<InputEntry>,
    /// The tables that programs use.
    pub tables: Vec<Table>,
    /// The first values of what is held while equations are solved.
    pub held: Vec<f64>,
    /// Computes what is held from the present values. Reads no held values.
    pub conditions: Program,
    /// The unknowns of the matrix, by column.
    pub unknowns: Vec<UnknownEntry>,
    /// The symbols that follow from rates by the formula of the step, in an
    /// order in which each rate is known when it is needed.
    pub integrals: Vec<IntegralEntry>,
    /// The equations, by row.
    pub equations: Vec<EquationEntry>,
    /// The errors of the equations, which must become zero.
    pub residuals: Program,
    /// The same results, followed by the slopes that [`entries`](Self::entries)
    /// refer to.
    pub linearised: Program,
    /// How to fill the matrix.
    pub entries: Vec<MatrixEntry>,
    /// How to solve linear equations with the matrix.
    pub elimination: Elimination,
    /// Computes the variables that are not unknowns.
    pub definitions: Program,
    /// The symbols that receive the results of `definitions`.
    pub defined: Vec<u32>,
    /// What happens at the end of a step, if the model has events.
    pub events: Option<EventPlan>,
    /// Computes one number for each of the first entries of
    /// [`checks`](Self::checks); zero means violated.
    pub watch: Program,
    /// Conditions that should hold. Those after the results of `watch` belong to
    /// events; see [`EventPlan::violations`].
    pub checks: Vec<CheckEntry>,
    /// Things the user should know.
    pub notes: Vec<Diagnostic>,
}

/// What determines a symbol.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// It is an unknown of the matrix.
    Algebraic,
    /// It is the value of one of [`StepPlan::integrals`]. It can be the rate of
    /// another one, as a velocity is.
    Integrated,
    /// It is an unknown of the matrix and the derivative of another symbol.
    Rate,
    /// It is one of the results of [`StepPlan::definitions`].
    Defined,
    /// Events change it.
    Discrete,
    /// The user supplies it.
    Input,
    /// Nothing changes it, because nothing needs it.
    Unused,
}

/// A variable or a derivative.
#[derive(Debug, Clone, PartialEq)]
pub struct SymbolEntry {
    /// The full name, such as `r.i` or `der(x)`. A `#` marks variables that the
    /// compiler added.
    pub name: String,
    /// What determines it.
    pub role: Role,
    /// Value at the start.
    pub first: f64,
    /// Typical size in SI units; for a derivative, that of the variable.
    pub nominal: f64,
    /// The declaration.
    pub origin: Origin,
}

/// An input and the symbols that receive its value and its rate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputEntry {
    /// The full name.
    pub name: String,
    /// Receives the value.
    pub symbol: u32,
    /// Receives the time derivative, if the model uses it.
    pub rate: Option<u32>,
}

/// An unknown of the matrix.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnknownEntry {
    /// The symbol that is solved for: an algebraic variable or a rate.
    pub symbol: u32,
    /// The symbol whose rate it is.
    pub integrated: Option<u32>,
    /// One unit of the solution stands for this change of the symbol.
    pub scale: f64,
}

/// A symbol that is integrated: `value = old value + length * (rate + w * old
/// rate)`, where `w` is 0 for backward Euler and 1 for the trapezoidal rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntegralEntry {
    /// The symbol.
    pub value: u32,
    /// Its rate: an unknown, or the value of an integral before this one.
    pub rate: u32,
}

/// An equation of the matrix.
#[derive(Debug, Clone, PartialEq)]
pub struct EquationEntry {
    /// The component it belongs to; empty for one of the top component.
    pub owner: String,
    /// The equation as it was written, if it can be shown. For the equations of
    /// a chart this is that of the first mode.
    pub text: Option<String>,
    /// Where it was written.
    pub origin: Option<Origin>,
    /// Its error is multiplied by this, so that errors can be compared.
    pub scale: f64,
}

/// A contribution to the matrix: `cells[cell] += slope * factor`, and also
/// times the length that multiplies new rates in the formula of the step, once
/// for each of `integrations`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MatrixEntry {
    /// The equation.
    pub row: u32,
    /// The unknown.
    pub column: u32,
    /// Where it is added.
    pub cell: u32,
    /// Position among the slopes, which are the results of
    /// [`StepPlan::linearised`] after the errors of the equations.
    pub slope: u32,
    /// The scales of the equation and the unknown, multiplied.
    pub factor: f64,
    /// How many integrations lead from the unknown to the symbol by which the
    /// slope is taken: 0 for the unknown itself, 1 for a value whose rate it
    /// is, 2 for a position if the unknown is an acceleration.
    pub integrations: u32,
}

/// What happens at the end of a step.
#[derive(Debug, Clone, PartialEq)]
pub struct EventPlan {
    /// Computes everything that is due from the present values. The first
    /// result is whether anything is. Then come new values for `targets`,
    /// which are the old ones for all that does not change, and then the
    /// `violations`.
    pub react: Program,
    /// Symbols and latches that receive results.
    pub targets: Vec<Operand>,
    /// For the results of `react` after those for the targets: the position in
    /// [`StepPlan::checks`] of the check that is violated if it is not zero.
    pub violations: Vec<u32>,
    /// What charts do if they cannot bear the forces of a jump, or `None` if
    /// there are no transitions.
    pub overload: Option<OverloadPlan>,
}

/// Transitions that the forces of a jump cause, although the values after it
/// do not.
#[derive(Debug, Clone, PartialEq)]
pub struct OverloadPlan {
    /// With the values during a jump: whether each transition is possible.
    pub during: Program,
    /// With the values after it: whether any transition must be taken because of
    /// the jump, and then the same for each.
    pub decide: Program,
    /// The latches that receive the results of both.
    pub latches: Vec<u32>,
    /// With the values before the jump: new values for `targets`.
    pub follow: Program,
    /// Symbols and latches that receive the results.
    pub targets: Vec<Operand>,
}

/// A condition that should hold.
#[derive(Debug, Clone, PartialEq)]
pub struct CheckEntry {
    /// What is wrong if it does not.
    pub message: String,
    /// Whether the variable-step solver would stop or only warn.
    pub severity: Severity,
    /// Where it was written.
    pub origin: Origin,
}

impl StepPlan {
    /// Every program.
    pub(crate) fn programs(&self) -> Vec<&Program> {
        let mut list = vec![
            &self.conditions,
            &self.residuals,
            &self.linearised,
            &self.definitions,
            &self.watch,
        ];
        if let Some(events) = &self.events {
            list.push(&events.react);
            if let Some(overload) = &events.overload {
                list.extend([&overload.during, &overload.decide, &overload.follow]);
            }
        }
        list
    }

    /// The position of a symbol by its name.
    #[must_use]
    pub fn symbol(&self, name: &str) -> Option<usize> {
        self.symbols.iter().position(|symbol| symbol.name == name)
    }
}
