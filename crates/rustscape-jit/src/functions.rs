//! Functions that native code calls: those of the bytecode, so that both give
//! the same bits.

use rustscape_ir::{BinaryOp, Number, UnaryOp, erf, erfc, modulo};

pub(crate) type Unary = extern "C" fn(f64) -> f64;
pub(crate) type Binary = extern "C" fn(f64, f64) -> f64;

macro_rules! shim {
    (op $op:ident) => {
        shim!(|x: f64| x.unary(UnaryOp::$op))
    };
    ($function:expr) => {{
        extern "C" fn shim(x: f64) -> f64 {
            $function(x)
        }
        shim
    }};
    ($function:expr, 2) => {{
        extern "C" fn shim(x: f64, y: f64) -> f64 {
            $function(x, y)
        }
        shim
    }};
}

/// The function for an operation that has no instruction.
pub(crate) fn unary(op: UnaryOp) -> Option<Unary> {
    Some(match op {
        UnaryOp::Quiet
        | UnaryOp::Negate
        | UnaryOp::Not
        | UnaryOp::Abs
        | UnaryOp::Sign
        | UnaryOp::Sqrt => return None,
        UnaryOp::Floor => shim!(f64::floor),
        UnaryOp::Ceil => shim!(f64::ceil),
        UnaryOp::Exp => shim!(op Exp),
        UnaryOp::Ln => shim!(op Ln),
        UnaryOp::Log10 => shim!(op Log10),
        UnaryOp::Sin => shim!(op Sin),
        UnaryOp::Cos => shim!(op Cos),
        UnaryOp::Tan => shim!(op Tan),
        UnaryOp::Asin => shim!(op Asin),
        UnaryOp::Acos => shim!(op Acos),
        UnaryOp::Atan => shim!(op Atan),
        UnaryOp::Sinh => shim!(op Sinh),
        UnaryOp::Cosh => shim!(op Cosh),
        UnaryOp::Tanh => shim!(op Tanh),
        UnaryOp::Asinh => shim!(op Asinh),
        UnaryOp::Acosh => shim!(op Acosh),
        UnaryOp::Atanh => shim!(op Atanh),
        UnaryOp::Erf => shim!(erf),
        UnaryOp::Erfc => shim!(erfc),
    })
}

/// The function for an operation on two values that has no instruction.
pub(crate) fn binary(op: BinaryOp) -> Option<Binary> {
    match op {
        BinaryOp::Power => Some(shim!(|x: f64, y| x.binary(BinaryOp::Power, y), 2)),
        BinaryOp::Atan2 => Some(shim!(|x: f64, y| x.binary(BinaryOp::Atan2, y), 2)),
        BinaryOp::Modulo => Some(shim!(modulo, 2)),
        _ => None,
    }
}
