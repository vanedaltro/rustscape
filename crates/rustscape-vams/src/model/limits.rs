//! Limits for the arguments of operators, events and tasks.
//!
//! Only values that are written as numbers are checked here. A value that
//! depends on a parameter may stand under a condition that keeps it from being
//! used, so it can only be checked when the design runs.

use super::expression::{Argument, ExpressionId};
use super::instance::is_fixed;
use super::unit::Unit;
use super::value::Value;
use crate::report::Outcome;
use crate::syntax::{Kind, Leaf, Node};

/// What a value must be.
#[derive(Clone, Copy)]
enum Limit {
    Positive,
    Negative,
    NotNegative,
    Between(f64, f64),
}

impl Limit {
    fn permits(self, value: f64) -> bool {
        match self {
            Self::Positive => value > 0.0,
            Self::Negative => value < 0.0,
            Self::NotNegative => value >= 0.0,
            Self::Between(low, high) => (low..=high).contains(&value),
        }
    }
}

impl std::fmt::Display for Limit {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Positive => write!(f, "positive"),
            Self::Negative => write!(f, "negative"),
            Self::NotNegative => write!(f, "zero or positive"),
            Self::Between(low, high) => write!(f, "from {low} to {high}"),
        }
    }
}

/// The limits of a function with the positions of the arguments.
fn limits(name: &str) -> &'static [(usize, Limit)] {
    use Limit::{Between, Negative, NotNegative, Positive};
    const DIRECTION: Limit = Between(-1.0, 1.0);
    match name {
        "ddt" => &[(1, Positive)],
        "idt" | "laplace_zp" | "laplace_zd" | "laplace_np" | "laplace_nd" => &[(3, Positive)],
        "idtmod" => &[(2, Positive), (4, Positive)],
        "absdelay" | "above" => &[(1, NotNegative), (2, NotNegative)],
        "transition" => &[(1, NotNegative), (2, NotNegative), (3, NotNegative), (4, NotNegative)],
        "slew" => &[(1, Positive), (2, Negative)],
        "last_crossing" => &[(1, DIRECTION)],
        "zi_zp" | "zi_zd" | "zi_np" | "zi_nd" => &[(3, Positive), (4, NotNegative)],
        "cross" => &[(1, DIRECTION), (2, NotNegative), (3, NotNegative)],
        "timer" => &[(2, NotNegative)],
        "white_noise" | "flicker_noise" | "$bound_step" => &[(0, NotNegative)],
        "$finish" | "$stop" | "$fatal" => &[(0, Between(0.0, 2.0))],
        "$discontinuity" => &[(0, Between(-1.0, f64::MAX))],
        _ => &[],
    }
}

/// Whether an expression has neither names nor calls, such as `$abstime`, whose
/// value may not be known.
fn is_number(node: Node<'_>) -> bool {
    let mut waiting = vec![node];
    while let Some(node) = waiting.pop() {
        if node.kind() == Kind::Call {
            return false;
        }
        waiting.extend(node.nodes());
    }
    is_fixed(node)
}

impl<'t> Unit<'_, 't> {
    /// Checks the arguments of a call that are written as numbers.
    pub fn check_limits(&self, name: Leaf<'t>, nodes: &[Node<'t>], values: &[Argument]) -> Outcome {
        let word = name.raw();
        for (index, limit) in limits(word) {
            let (Some(node), Some(Argument::Value(id))) = (nodes.get(*index), values.get(*index))
            else {
                continue;
            };
            if is_number(*node)
                && let Some(value) = self.evaluate(*id)?.real()
                && !limit.permits(value)
            {
                let message = format!("this argument of `{word}` must be {limit}, not {value}");
                return Err(self.error(node.place(), "invalid-value", message));
            }
        }
        // Lists of zeros and poles have the real and imaginary parts in turn.
        let filter = word.strip_prefix("laplace_").or_else(|| word.strip_prefix("zi_"));
        let Some(filter) = filter else { return Ok(()) };
        for (index, form) in filter.chars().enumerate() {
            let (Some(node), Some(Argument::List(list))) =
                (nodes.get(index + 1), values.get(index + 1))
            else {
                continue;
            };
            if matches!(form, 'z' | 'p') && list.len() % 2 == 1 {
                let message = "zeros and poles are pairs of a real and an imaginary part";
                return Err(self.error(node.place(), "wrong-size", message));
            }
            let polynomial = index == 1 && form == 'd';
            if polynomial && is_number(*node) && self.all_zero(list)? {
                let message = "the denominator must not be zero";
                return Err(self.error(node.place(), "invalid-value", message));
            }
        }
        Ok(())
    }

    fn all_zero(&self, list: &[ExpressionId]) -> Outcome<bool> {
        for id in list {
            if self.evaluate(*id)?.real() != Some(0.0) {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Checks the control text of `$table_model` if it is written there.
    pub fn check_table_control(&self, node: Node<'t>, id: ExpressionId, inputs: usize) -> Outcome {
        if !is_fixed(node) {
            return Ok(());
        }
        let Value::String(text) = self.evaluate(id)? else { return Ok(()) };
        if table_control(&text, inputs) {
            return Ok(());
        }
        let message = format!("\"{text}\" is no control text for a table with {inputs} inputs");
        let help = "each input has an interpolation `I`, `D`, `1`, `2` or `3` and up to two \
            extrapolations `C`, `L` or `E`, as in \"1L,3CE;1\"";
        Err(self.error_help(node.place(), "invalid-value", message, help))
    }
}

/// Whether a control text has the form of `$table_model`.
fn table_control(text: &str, inputs: usize) -> bool {
    let (parts, output) = match text.split_once(';') {
        Some((parts, output)) => (parts, Some(output)),
        None => (text, None),
    };
    if output.is_some_and(|output| output.trim().parse::<u32>().is_ok_and(|number| number > 0)) {
        // The column is a number from one on.
    } else if output.is_some() {
        return false;
    }
    let mut used = 0;
    for part in parts.split(',') {
        let part = part.trim();
        let rest = part.strip_prefix(['I', 'D', '1', '2', '3']).unwrap_or(part);
        if rest.len() > 2 || rest.chars().any(|c| !matches!(c, 'C' | 'L' | 'E')) {
            return false;
        }
        used += usize::from(!part.starts_with('I'));
    }
    // Inputs without a control text have the usual one.
    used <= inputs || parts.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_control_texts() {
        for text in ["", "1L", "1LL,3CE", ",2", "D,1;2", "I,1CC,1CC;3", ";1", " 1C , E "] {
            assert!(table_control(text, 2), "{text}");
        }
        for text in ["9", "1LLL", "1,1,1", "1;0", "1;x", "L1", "1;", "c"] {
            assert!(!table_control(text, 2), "{text}");
        }
    }
}
