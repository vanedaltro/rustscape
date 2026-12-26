//! The mathematical functions of the engine under C names.
//!
//! Generated code calls the functions of the system it runs on, whose last
//! digits can differ from those of the engine. `cargo xtask generated-code`
//! compiles it with these instead, so that every difference it finds comes
//! from the generated code itself.

#![allow(unsafe_code, reason = "exported names, and nothing else")]

use rustscape_ir::{BinaryOp, Number, UnaryOp};

macro_rules! functions {
    ($($name:ident = $op:ident),* $(,)?) => {
        $(
            /// The function of the engine for this operation.
            #[unsafe(no_mangle)]
            pub extern "C" fn $name(x: f64) -> f64 {
                x.unary(UnaryOp::$op)
            }
        )*
    };
}

functions! {
    rustscape_exp = Exp,
    rustscape_log = Ln,
    rustscape_log10 = Log10,
    rustscape_sin = Sin,
    rustscape_cos = Cos,
    rustscape_tan = Tan,
    rustscape_asin = Asin,
    rustscape_acos = Acos,
    rustscape_atan = Atan,
    rustscape_sinh = Sinh,
    rustscape_cosh = Cosh,
    rustscape_tanh = Tanh,
    rustscape_asinh = Asinh,
    rustscape_acosh = Acosh,
    rustscape_atanh = Atanh,
    rustscape_erf = Erf,
    rustscape_erfc = Erfc,
}

/// Raises `x` to the power `y` as the engine does.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_pow(x: f64, y: f64) -> f64 {
    x.binary(BinaryOp::Power, y)
}

/// The angle of the point (`x`, `y`) as the engine calculates it.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_atan2(y: f64, x: f64) -> f64 {
    y.binary(BinaryOp::Atan2, x)
}
