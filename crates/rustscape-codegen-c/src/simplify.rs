//! Leaves out logic that is decided beforehand. Programs of events have much
//! of it, such as `false or a > b`, which would make them hard to read.

use rustscape_ir::{BinaryOp, Number, UnaryOp};
use rustscape_realtime::{Operand, Operation, Program, StepPlan};

/// Simplifies all programs of a plan. Their results stay the same.
pub(crate) fn simplify(plan: &StepPlan) -> StepPlan {
    let mut plan = plan.clone();
    for one in [
        &mut plan.conditions,
        &mut plan.residuals,
        &mut plan.linearised,
        &mut plan.definitions,
        &mut plan.watch,
    ] {
        *one = program(one);
    }
    if let Some(events) = &mut plan.events {
        events.react = program(&events.react);
        if let Some(overload) = &mut events.overload {
            for one in [&mut overload.during, &mut overload.decide, &mut overload.follow] {
                *one = program(one);
            }
        }
    }
    plan
}

/// What is left of an operation.
enum Rest {
    Operand(Operand),
    Operation(Operation),
}

/// Operations keep their numbers. Those that nothing needs any more stay in the
/// list, but nothing reads them.
fn program(old: &Program) -> Program {
    let mut places: Vec<Operand> = Vec::with_capacity(old.operations.len());
    let mut operations: Vec<Operation> = Vec::with_capacity(old.operations.len());
    let place = |places: &[Operand], operand: Operand| match operand {
        Operand::Work(k) => places[k as usize],
        other => other,
    };
    for operation in &old.operations {
        let get = |operand: &Operand| place(&places, *operand);
        let operation = match operation {
            Operation::Unary(op, a) => Operation::Unary(*op, get(a)),
            Operation::Binary(op, a, b) => Operation::Binary(*op, get(a), get(b)),
            Operation::Select(c, a, b) => Operation::Select(get(c), get(a), get(b)),
            Operation::Lookup { table, partial, point } => Operation::Lookup {
                table: *table,
                partial: *partial,
                point: point.iter().map(get).collect(),
            },
            Operation::Inside { table, point } => {
                Operation::Inside { table: *table, point: point.iter().map(get).collect() }
            }
        };
        let own = Operand::Work(u32::try_from(operations.len()).unwrap_or(u32::MAX));
        let (own, operation) = match decide(&operation, &operations) {
            Rest::Operand(operand) => (operand, operation),
            Rest::Operation(operation) => (own, operation),
        };
        places.push(own);
        operations.push(operation);
    }
    let results = old.results.iter().map(|result| place(&places, *result)).collect();
    Program { operations, results }
}

fn decide(operation: &Operation, before: &[Operation]) -> Rest {
    use Operand::Constant;
    match *operation {
        Operation::Unary(UnaryOp::Not, Constant(a)) => {
            Rest::Operand(Constant(a.unary(UnaryOp::Not)))
        }
        Operation::Binary(op, Constant(a), Constant(b)) if is_truth(op) => {
            Rest::Operand(Constant(a.binary(op, b)))
        }
        Operation::Binary(op @ (BinaryOp::And | BinaryOp::Or), Constant(a), b)
        | Operation::Binary(op @ (BinaryOp::And | BinaryOp::Or), b, Constant(a)) => {
            let known = a != 0.0;
            if known == (op == BinaryOp::Or) {
                Rest::Operand(Constant(f64::from(known)))
            } else if gives_truth(b, before) {
                Rest::Operand(b)
            } else {
                Rest::Operation(Operation::Binary(BinaryOp::NotEqual, b, Constant(0.0)))
            }
        }
        Operation::Select(Constant(c), a, b) => Rest::Operand(if c == 0.0 { b } else { a }),
        _ => Rest::Operation(operation.clone()),
    }
}

fn is_truth(op: BinaryOp) -> bool {
    use BinaryOp::{And, Equal, Greater, GreaterEqual, Less, LessEqual, NotEqual, Or};
    matches!(op, Less | LessEqual | Greater | GreaterEqual | Equal | NotEqual | And | Or)
}

/// Whether an operand is certainly one or zero.
fn gives_truth(operand: Operand, before: &[Operation]) -> bool {
    let Operand::Work(k) = operand else { return false };
    match &before[k as usize] {
        Operation::Unary(UnaryOp::Not, _) | Operation::Inside { .. } => true,
        Operation::Binary(op, ..) => is_truth(*op),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use rustscape_ir::BinaryOp::{And, Greater, NotEqual, Or};
    use rustscape_realtime::Operand::{Constant, Symbol, Work};
    use rustscape_realtime::{Operation, Program};

    #[test]
    fn only_what_is_open_stays() {
        let old = Program {
            operations: vec![
                Operation::Binary(Greater, Symbol(0), Constant(1.0)),
                Operation::Binary(Or, Constant(0.0), Work(0)),
                Operation::Binary(And, Work(1), Constant(2.0)),
                Operation::Binary(And, Constant(0.0), Work(0)),
                Operation::Select(Work(3), Symbol(1), Symbol(2)),
                // A number that is not a truth value becomes one.
                Operation::Binary(Or, Symbol(3), Constant(0.0)),
            ],
            results: vec![Work(2), Work(3), Work(4), Work(5)],
        };
        let new = super::program(&old);
        assert_eq!(new.results, [Work(0), Constant(0.0), Symbol(2), Work(5)]);
        assert_eq!(new.operations[5], Operation::Binary(NotEqual, Symbol(3), Constant(0.0)));
    }
}
