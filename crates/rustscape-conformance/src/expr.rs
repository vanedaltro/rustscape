//! Small arithmetic expressions for closed-form references.

use std::collections::BTreeMap;
use std::f64::consts;

/// Nesting allowed before an expression is rejected.
const MAX_DEPTH: usize = 64;

/// A parsed expression in `t` and the case parameters.
#[derive(Debug, Clone)]
pub struct Expr(Node);

#[derive(Debug, Clone)]
enum Node {
    Number(f64),
    Variable(String),
    Negate(Box<Node>),
    Binary(char, Box<Node>, Box<Node>),
    Call(fn(f64) -> f64, Box<Node>),
    Pair(fn(f64, f64) -> f64, Box<Node>, Box<Node>),
}

impl Expr {
    /// Parses `source`, accepting only `t`, `pi` and the names in `parameters`.
    ///
    /// # Errors
    ///
    /// Returns a message with the position of the first problem.
    pub fn parse(source: &str, parameters: &BTreeMap<String, f64>) -> Result<Self, String> {
        let mut parser = Parser { source, position: 0, depth: 0, parameters };
        let node = parser.sum()?;
        match parser.peek() {
            None => Ok(Self(node)),
            Some(found) => Err(parser.error(&format!("unexpected `{found}`"))),
        }
    }

    /// Evaluates the expression at time `t`.
    #[must_use]
    pub fn evaluate(&self, t: f64, parameters: &BTreeMap<String, f64>) -> f64 {
        self.0.evaluate(t, parameters)
    }
}

impl Node {
    fn evaluate(&self, t: f64, parameters: &BTreeMap<String, f64>) -> f64 {
        match self {
            Self::Number(value) => *value,
            Self::Variable(name) if name == "t" => t,
            Self::Variable(name) => parameters.get(name).copied().unwrap_or(f64::NAN),
            Self::Negate(inner) => -inner.evaluate(t, parameters),
            Self::Call(function, inner) => function(inner.evaluate(t, parameters)),
            Self::Pair(function, left, right) => {
                function(left.evaluate(t, parameters), right.evaluate(t, parameters))
            }
            Self::Binary(operator, left, right) => {
                let (left, right) = (left.evaluate(t, parameters), right.evaluate(t, parameters));
                match operator {
                    '+' => left + right,
                    '-' => left - right,
                    '*' => left * right,
                    '/' => left / right,
                    _ => left.powf(right),
                }
            }
        }
    }
}

/// A result that stays undefined if an argument is, so that a mistake in a
/// formula is noticed.
fn defined(a: f64, b: f64, result: f64) -> f64 {
    if a.is_nan() || b.is_nan() { f64::NAN } else { result }
}

struct Parser<'a> {
    source: &'a str,
    position: usize,
    depth: usize,
    parameters: &'a BTreeMap<String, f64>,
}

impl Parser<'_> {
    fn error(&self, message: &str) -> String {
        format!("{message} at character {} of `{}`", self.position + 1, self.source)
    }

    fn rest(&self) -> &str {
        &self.source[self.position..]
    }

    fn peek(&mut self) -> Option<char> {
        let trimmed = self.rest().trim_start().len();
        self.position = self.source.len() - trimmed;
        self.rest().chars().next()
    }

    fn take(&mut self, accepted: &[char]) -> Option<char> {
        let next = self.peek().filter(|c| accepted.contains(c))?;
        self.position += next.len_utf8();
        Some(next)
    }

    fn take_while(&mut self, accept: impl Fn(char) -> bool) -> String {
        let taken: String = self.rest().chars().take_while(|c| accept(*c)).collect();
        self.position += taken.len();
        taken
    }

    fn sum(&mut self) -> Result<Node, String> {
        let mut left = self.product()?;
        while let Some(operator) = self.take(&['+', '-']) {
            left = Node::Binary(operator, Box::new(left), Box::new(self.product()?));
        }
        Ok(left)
    }

    fn product(&mut self) -> Result<Node, String> {
        let mut left = self.unary()?;
        while let Some(operator) = self.take(&['*', '/']) {
            left = Node::Binary(operator, Box::new(left), Box::new(self.unary()?));
        }
        Ok(left)
    }

    /// Unary minus binds less tightly than `^`, so `-t^2` is `-(t^2)`.
    fn unary(&mut self) -> Result<Node, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err(self.error("expression is nested too deeply"));
        }
        let node = if self.take(&['-']).is_some() {
            Node::Negate(Box::new(self.unary()?))
        } else {
            let base = self.atom()?;
            if self.take(&['^']).is_some() {
                Node::Binary('^', Box::new(base), Box::new(self.unary()?))
            } else {
                base
            }
        };
        self.depth -= 1;
        Ok(node)
    }

    fn atom(&mut self) -> Result<Node, String> {
        match self.peek() {
            Some('(') => self.group(),
            Some(c) if c.is_ascii_digit() || c == '.' => self.number(),
            Some(c) if c.is_ascii_alphabetic() => self.name(),
            Some(c) => Err(self.error(&format!("unexpected `{c}`"))),
            None => Err(self.error("unexpected end")),
        }
    }

    fn group(&mut self) -> Result<Node, String> {
        if self.take(&['(']).is_none() {
            return Err(self.error("expected `(`"));
        }
        let inner = self.sum()?;
        if self.take(&[')']).is_none() {
            return Err(self.error("expected `)`"));
        }
        Ok(inner)
    }

    fn pair(&mut self) -> Result<(Node, Node), String> {
        self.take(&['(']);
        let left = self.sum()?;
        if self.take(&[',']).is_none() {
            return Err(self.error("expected `,`"));
        }
        let right = self.sum()?;
        if self.take(&[')']).is_none() {
            return Err(self.error("expected `)`"));
        }
        Ok((left, right))
    }

    fn number(&mut self) -> Result<Node, String> {
        let mut text = self.take_while(|c| c.is_ascii_digit() || c == '.');
        if self.rest().starts_with(['e', 'E']) {
            text.push_str(&self.take_while(|c| c == 'e' || c == 'E'));
            if let Some(sign) = self.rest().chars().next().filter(|c| matches!(c, '+' | '-')) {
                text.push(sign);
                self.position += 1;
            }
            text.push_str(&self.take_while(|c| c.is_ascii_digit()));
        }
        text.parse().map(Node::Number).map_err(|_| self.error(&format!("invalid number `{text}`")))
    }

    fn name(&mut self) -> Result<Node, String> {
        let name = self.take_while(|c| c.is_ascii_alphanumeric() || c == '_');
        if self.peek() == Some('(') {
            let pair: Option<fn(f64, f64) -> f64> = match name.as_str() {
                "min" => Some(|a, b| defined(a, b, a.min(b))),
                "max" => Some(|a, b| defined(a, b, a.max(b))),
                _ => None,
            };
            if let Some(function) = pair {
                let (left, right) = self.pair()?;
                return Ok(Node::Pair(function, Box::new(left), Box::new(right)));
            }
            let function: fn(f64) -> f64 = match name.as_str() {
                "sin" => f64::sin,
                "cos" => f64::cos,
                "tan" => f64::tan,
                "sinh" => f64::sinh,
                "cosh" => f64::cosh,
                "tanh" => f64::tanh,
                "exp" => f64::exp,
                "ln" => f64::ln,
                "sqrt" => f64::sqrt,
                "abs" => f64::abs,
                "atan" => f64::atan,
                "floor" => f64::floor,
                "step" => |x| defined(x, x, if x < 0.0 { 0.0 } else { 1.0 }),
                _ => return Err(self.error(&format!("unknown function `{name}`"))),
            };
            return Ok(Node::Call(function, Box::new(self.group()?)));
        }
        if name == "pi" {
            Ok(Node::Number(consts::PI))
        } else if name == "t" || self.parameters.contains_key(&name) {
            Ok(Node::Variable(name))
        } else {
            Err(self.error(&format!("unknown name `{name}`")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(source: &str, t: f64) -> f64 {
        let parameters = BTreeMap::from([("tau".to_owned(), 2.0)]);
        Expr::parse(source, &parameters).unwrap().evaluate(t, &parameters)
    }

    #[test]
    fn follows_usual_precedence() {
        assert_eq!(value("1 + 2 * 3", 0.0), 7.0);
        assert_eq!(value("8 - 3 - 2", 0.0), 3.0);
        assert_eq!(value("2 ^ 3 ^ 2", 0.0), 512.0);
        assert_eq!(value("-t^2", 3.0), -9.0);
        assert_eq!(value("2^-1", 0.0), 0.5);
    }

    #[test]
    fn evaluates_functions_and_parameters() {
        assert_eq!(value("5 * (1 - exp(-t/tau))", 2.0), 5.0 * (1.0 - (-1.0_f64).exp()));
        assert!((value("sin(pi/2)", 0.0) - 1.0).abs() < 1e-15);
        assert_eq!(value("1.5e-3 + 2E2", 0.0), 200.0015);
        assert_eq!(value("max(t, 1) - min(t, tau*2) + floor(t/2)", 5.0), 3.0);
        assert_eq!(value("step(t - 1) + 2*step(1 - t) + 4*step(t - 1.5)", 1.0), 3.0);
    }

    #[test]
    fn an_undefined_part_is_not_hidden() {
        for source in ["max(0, sqrt(t - 1))", "min(ln(-1), 2)", "max(0/0, 1)", "step(sqrt(-1))"] {
            assert!(value(source, 0.0).is_nan(), "{source}");
        }
    }

    #[test]
    fn rejects_malformed_input() {
        let none = BTreeMap::new();
        for source in [
            "", "1 +", "(1", "1 2", "foo(1)", "speed", "1..2", "1e", "3 $ 4", "é", "min(1)",
            "max(1, 2",
        ] {
            assert!(Expr::parse(source, &none).is_err(), "accepted `{source}`");
        }
        assert!(Expr::parse(&"(".repeat(10_000), &none).unwrap_err().contains("nested"));
        assert!(Expr::parse(&"-".repeat(10_000), &none).unwrap_err().contains("nested"));
    }
}
