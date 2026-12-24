//! Programs in a form that can be turned into native code.
//!
//! The solvers evaluate expressions with bytecode. An [`Accelerator`] turns the
//! same programs into something faster. It is chosen when a run is set up, and
//! where it cannot do its work the bytecode is used and a note says why.

use std::fmt::Debug;
use std::sync::Arc;
use std::time::Duration;

use rustscape_ir::{BinaryOp, Diagnostic, Draw, HostId, Partial, Table, UnaryOp};

use crate::scalar::Host;

/// Where a number comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Operand {
    /// A number that is only read: which of the lists that a run receives, and the
    /// position in it.
    Given(u32, u32),
    /// The number at a place in the memory of the run.
    Place(u32),
    /// A number.
    Constant(f64),
    /// The result of an earlier step.
    Step(u32),
}

/// One operation. True is one and false is zero.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// An operation on one value; see [`rustscape_ir::Number::unary`].
    Unary(UnaryOp, Operand),
    /// An operation on two values; see [`rustscape_ir::Number::binary`].
    Binary(BinaryOp, Operand, Operand),
    /// The second if the first is not zero, otherwise the third.
    Select(Operand, Operand, Operand),
    /// A function of the host program.
    Call(HostId, Vec<Operand>),
    /// The derivative of a host function by the argument with this position,
    /// from two values close by.
    CallDifference(HostId, usize, Vec<Operand>),
    /// The value or a derivative of a table, given by its position in
    /// [`Listing::tables`].
    Lookup(u32, Partial, Vec<Operand>),
    /// Whether a point lies within the data of a table.
    Inside(u32, Vec<Operand>),
    /// A random number or the next seed, from a seed and the arguments.
    Draw(Draw, Vec<Operand>),
}

/// A program without branches or loops. It reads lists of given numbers, and
/// works on another list, the memory.
///
/// Steps and results read only places that the program does not write.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Listing {
    /// The tables that steps use.
    pub tables: Vec<Table>,
    /// What to compute, in order.
    pub steps: Vec<Step>,
    /// What to write to which place. No two have the same place.
    pub results: Vec<(Operand, u32)>,
    /// Places from here on may be used for intermediate values, at most one for
    /// each step.
    pub scratch: u32,
}

/// What it took to translate programs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cost {
    /// Number of steps in the listings.
    pub steps: usize,
    /// Memory for the code in bytes.
    pub bytes: usize,
    /// Time that the translation took.
    pub time: Duration,
}

/// A translated [`Listing`].
pub trait Native: Debug + Send + Sync {
    /// How long the memory must be at least.
    fn room(&self) -> usize;

    /// Runs the program.
    ///
    /// # Panics
    ///
    /// Panics if the memory is shorter than [`room`](Self::room), or if a given
    /// list is missing or shorter than the program needs.
    fn run(&self, given: &[&[f64]], memory: &mut [f64], host: Option<Host>);

    /// What the translation took.
    fn cost(&self) -> Cost;
}

/// Translates listings into something that runs faster than bytecode.
///
/// The results must agree with those of [`rustscape_ir::Number`] within 4 units
/// in the last place for each operation.
pub trait Accelerator: Debug + Send + Sync {
    /// Translates a program.
    ///
    /// # Errors
    ///
    /// Fails if the program or the computer is not supported. The bytecode is
    /// then used instead.
    fn compile(&self, listing: &Listing) -> Result<Arc<dyn Native>, Diagnostic>;
}

/// How much of a run is accelerated.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Acceleration {
    /// Number of programs that run as native code.
    pub programs: usize,
    /// Number of programs that run as bytecode, because they could not be
    /// translated.
    pub refused: usize,
    /// What the translation took in total.
    pub cost: Cost,
    /// Why programs could not be translated, each reason once.
    pub notes: Vec<Diagnostic>,
}

impl Acceleration {
    /// Translates a program and keeps account of it. Returns nothing if the
    /// bytecode has to be used. A program without steps is left alone.
    pub fn translate(
        &mut self,
        accelerator: &dyn Accelerator,
        listing: &Listing,
    ) -> Option<Arc<dyn Native>> {
        if listing.steps.is_empty() {
            return None;
        }
        match accelerator.compile(listing) {
            Ok(native) => {
                let cost = native.cost();
                self.programs += 1;
                self.cost.steps += cost.steps;
                self.cost.bytes += cost.bytes;
                self.cost.time += cost.time;
                Some(native)
            }
            Err(reason) => {
                self.refused += 1;
                if !self.notes.contains(&reason) {
                    self.notes.push(reason);
                }
                None
            }
        }
    }
}

/// Native code for a program that also exists as bytecode, if there is any.
///
/// It does not count when programs are compared, because it does the same.
#[derive(Debug, Clone, Default)]
pub struct Fast(pub Option<Arc<dyn Native>>);

impl PartialEq for Fast {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}
