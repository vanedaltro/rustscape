//! What a split costs in accuracy.

use std::sync::Arc;

use crate::plan::Role;
use crate::split::SplitPlan;
use crate::stepper::Stepper;

/// How a run in parts differs from the same run without a split.
#[derive(Debug, Clone, PartialEq)]
pub struct Difference {
    /// The largest difference of an integrated variable, relative to its largest
    /// value in the run without a split, or to its typical size if it was always
    /// zero there. If no variable is integrated, all others count. Infinite if a
    /// value was not finite.
    pub largest: f64,
    /// The variable with this difference.
    pub variable: String,
    /// When it was that large.
    pub time: f64,
    /// Number of steps whose status was not good, without a split and with it.
    pub flagged: (u32, u32),
}

/// Runs a plan with and without a split and compares each step.
///
/// The error that the split adds comes on top of that of the steps themselves,
/// which [`advise`](crate::advise()) finds.
#[must_use]
pub fn compare(split: &Arc<SplitPlan>, steps: u32) -> Difference {
    let plan = &split.plan;
    let mut whole = Stepper::new(Arc::clone(plan));
    let mut parts = Stepper::split(Arc::clone(split));
    let of = |roles: &[Role]| -> Vec<usize> {
        let all = plan.symbols.iter().enumerate();
        all.filter(|(_, symbol)| roles.contains(&symbol.role)).map(|(k, _)| k).collect()
    };
    let mut symbols = of(&[Role::Integrated]);
    if symbols.is_empty() {
        symbols = of(&[Role::Algebraic, Role::Defined]);
    }
    let start = |k: &usize| whole.values()[*k].abs();
    let mut sizes: Vec<f64> = symbols.iter().map(start).collect();
    let mut worst = vec![(0.0_f64, plan.start); symbols.len()];
    let mut flagged = (0, 0);
    for _ in 0..steps {
        flagged.0 += u32::from(!whole.step().is_good());
        flagged.1 += u32::from(!parts.step().is_good());
        for ((k, size), worst) in symbols.iter().zip(&mut sizes).zip(&mut worst) {
            let (right, own) = (whole.values()[*k], parts.values()[*k]);
            *size = size.max(right.abs());
            let off = (own - right).abs();
            let off = if off.is_finite() { off } else { f64::INFINITY };
            *worst = if off > worst.0 { (off, whole.time()) } else { *worst };
        }
    }
    let mut result =
        Difference { largest: 0.0, variable: String::new(), time: plan.start, flagged };
    for ((k, size), (off, time)) in symbols.iter().zip(sizes).zip(worst) {
        let size = if size > 0.0 { size } else { plan.symbols[*k].nominal };
        // The size can be infinite too.
        let share = if off.is_finite() { off / size } else { f64::INFINITY };
        if share > result.largest || result.variable.is_empty() {
            result.largest = share;
            result.variable.clone_from(&plan.symbols[*k].name);
            result.time = time;
        }
    }
    result
}
