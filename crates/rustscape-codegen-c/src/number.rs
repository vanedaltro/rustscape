//! Numbers, names of functions and limits for `double` and `float`.

use rustscape_ir::UnaryOp;

use crate::options::Number;

impl Number {
    /// The C type.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Double => "double",
            Self::Single => "float",
        }
    }

    /// What literals and the names of functions end with.
    pub(crate) fn suffix(self) -> &'static str {
        match self {
            Self::Double => "",
            Self::Single => "f",
        }
    }

    /// The value after rounding to this type.
    pub(crate) fn round(self, value: f64) -> f64 {
        match self {
            Self::Double => value,
            #[allow(clippy::cast_possible_truncation)]
            Self::Single => f64::from(value as f32),
        }
    }

    /// Whether this type is too small or too large for a number. Below the
    /// smallest normal number, digits are missing or everything is lost.
    pub(crate) fn loses(self, value: f64) -> bool {
        let smallest = f64::from(f32::MIN_POSITIVE);
        self == Self::Single
            && value.is_finite()
            && value != 0.0
            && (!self.round(value).is_finite() || value.abs() < smallest)
    }

    /// A number as C source. Reading it back gives the same number.
    pub(crate) fn literal(self, value: f64) -> String {
        if value.is_nan() {
            return "(real)NAN".to_owned();
        }
        if value.is_infinite() {
            return if value > 0.0 { "(real)INFINITY" } else { "(-(real)INFINITY)" }.to_owned();
        }
        let text = match self {
            Self::Double => format!("{value:?}"),
            #[allow(clippy::cast_possible_truncation)]
            Self::Single => format!("{:?}f", value as f32),
        };
        if text.starts_with('-') { format!("({text})") } else { text }
    }

    /// The distance from one to the next number.
    pub(crate) fn epsilon(self) -> f64 {
        match self {
            Self::Double => f64::EPSILON,
            Self::Single => f64::from(f32::EPSILON),
        }
    }

    /// The function of the C library for an operation, if there is one.
    pub(crate) fn function(self, op: UnaryOp) -> Option<String> {
        let name = match op {
            UnaryOp::Abs => "fabs",
            UnaryOp::Floor => "floor",
            UnaryOp::Ceil => "ceil",
            UnaryOp::Sqrt => "sqrt",
            UnaryOp::Exp => "exp",
            UnaryOp::Ln => "log",
            UnaryOp::Log10 => "log10",
            UnaryOp::Sin => "sin",
            UnaryOp::Cos => "cos",
            UnaryOp::Tan => "tan",
            UnaryOp::Asin => "asin",
            UnaryOp::Acos => "acos",
            UnaryOp::Atan => "atan",
            UnaryOp::Sinh => "sinh",
            UnaryOp::Cosh => "cosh",
            UnaryOp::Tanh => "tanh",
            UnaryOp::Asinh => "asinh",
            UnaryOp::Acosh => "acosh",
            UnaryOp::Atanh => "atanh",
            UnaryOp::Erf => "erf",
            UnaryOp::Erfc => "erfc",
            UnaryOp::Quiet | UnaryOp::Negate | UnaryOp::Not | UnaryOp::Sign => return None,
        };
        Some(format!("{name}{}", self.suffix()))
    }
}

#[cfg(test)]
mod tests {
    use crate::Number::{Double, Single};

    #[test]
    fn literals_have_their_type() {
        for (value, double, single) in [
            (1.0, "1.0", "1.0f"),
            (-0.1, "(-0.1)", "(-0.1f)"),
            (1e30, "1e30", "1e30f"),
            (1.5e-9, "1.5e-9", "1.5e-9f"),
            (f64::INFINITY, "(real)INFINITY", "(real)INFINITY"),
        ] {
            assert_eq!(Double.literal(value), double);
            assert_eq!(Single.literal(value), single);
        }
    }

    #[test]
    fn numbers_beyond_the_range_are_found() {
        for (value, lost) in [
            (1e39, true),
            (-1e-50, true),
            (3e-45, true),
            (1.2e-38, false),
            (0.0, false),
            (0.1, false),
        ] {
            assert_eq!(Single.loses(value), lost, "{value}");
            assert!(!Double.loses(value));
        }
        assert!(!Single.loses(f64::INFINITY));
    }
}
