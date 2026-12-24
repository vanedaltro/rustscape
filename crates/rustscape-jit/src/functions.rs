//! Functions that native code calls: those of the bytecode, so that both give
//! the same bits.

use rustscape_ir::{BinaryOp, UnaryOp, erf, erfc, modulo};

pub(crate) type Unary = extern "C" fn(f64) -> f64;
pub(crate) type Binary = extern "C" fn(f64, f64) -> f64;

macro_rules! shim {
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
        UnaryOp::Exp => shim!(f64::exp),
        UnaryOp::Ln => shim!(f64::ln),
        UnaryOp::Log10 => shim!(f64::log10),
        UnaryOp::Sin => shim!(f64::sin),
        UnaryOp::Cos => shim!(f64::cos),
        UnaryOp::Tan => shim!(f64::tan),
        UnaryOp::Asin => shim!(f64::asin),
        UnaryOp::Acos => shim!(f64::acos),
        UnaryOp::Atan => shim!(f64::atan),
        UnaryOp::Sinh => shim!(f64::sinh),
        UnaryOp::Cosh => shim!(f64::cosh),
        UnaryOp::Tanh => shim!(f64::tanh),
        UnaryOp::Asinh => shim!(f64::asinh),
        UnaryOp::Acosh => shim!(f64::acosh),
        UnaryOp::Atanh => shim!(f64::atanh),
        UnaryOp::Erf => shim!(erf),
        UnaryOp::Erfc => shim!(erfc),
    })
}

/// The function for an operation on two values that has no instruction.
pub(crate) fn binary(op: BinaryOp) -> Option<Binary> {
    match op {
        BinaryOp::Power => Some(shim!(f64::powf, 2)),
        BinaryOp::Atan2 => Some(shim!(f64::atan2, 2)),
        BinaryOp::Modulo => Some(shim!(modulo, 2)),
        _ => None,
    }
}
