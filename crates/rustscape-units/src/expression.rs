//! The syntax of unit expressions.

use std::fmt;

use crate::dimension::Ratio;
use crate::unit::UnitError;

/// Nesting allowed before an expression is rejected.
const MAX_DEPTH: usize = 64;

/// A unit name and where it was written.
#[derive(Debug, Clone, Eq)]
pub struct Symbol {
    /// The name.
    pub name: String,
    /// Byte offset in the source text.
    pub position: usize,
}

/// Two symbols are equal if they have the same name, wherever they are.
impl PartialEq for Symbol {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

/// A parsed unit expression, such as `kg*m^2/s^3`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnitExpr {
    /// The literal `1`.
    One,
    /// A named unit.
    Symbol(Symbol),
    /// A product.
    Multiply(Box<Self>, Box<Self>),
    /// A quotient.
    Divide(Box<Self>, Box<Self>),
    /// A power.
    Power(Box<Self>, Ratio),
}

impl UnitExpr {
    /// Parses text without looking up the symbols.
    ///
    /// # Errors
    ///
    /// Returns the position of the first syntax error.
    pub fn parse(source: &str) -> Result<Self, UnitError> {
        let mut parser = Parser { source, position: 0, depth: 0 };
        let expression = parser.product()?;
        match parser.peek() {
            None => Ok(expression),
            Some(found) => Err(parser.error(format!("unexpected `{found}`"))),
        }
    }
}

/// Writes text that parses back to an equal expression.
impl fmt::Display for UnitExpr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let is_product = |e: &Self| matches!(e, Self::Multiply(..) | Self::Divide(..));
        match self {
            Self::One => f.write_str("1"),
            Self::Symbol(symbol) => f.write_str(&symbol.name),
            Self::Multiply(left, right) | Self::Divide(left, right) => {
                let operator = if matches!(self, Self::Multiply(..)) { '*' } else { '/' };
                write!(f, "{left}{operator}")?;
                if is_product(right) { write!(f, "({right})") } else { write!(f, "{right}") }
            }
            Self::Power(base, exponent) => {
                if is_product(base) || matches!(**base, Self::Power(..)) {
                    write!(f, "({base})^{exponent}")
                } else {
                    write!(f, "{base}^{exponent}")
                }
            }
        }
    }
}

struct Parser<'a> {
    source: &'a str,
    position: usize,
    depth: usize,
}

impl Parser<'_> {
    fn error(&self, message: String) -> UnitError {
        UnitError::Syntax { position: self.position, message }
    }

    fn peek(&mut self) -> Option<char> {
        let rest = &self.source[self.position..];
        self.position += rest.len() - rest.trim_start().len();
        self.source[self.position..].chars().next()
    }

    fn take(&mut self, expected: char) -> bool {
        let found = self.peek() == Some(expected);
        if found {
            self.position += expected.len_utf8();
        }
        found
    }

    fn expect(&mut self, expected: char) -> Result<(), UnitError> {
        if self.take(expected) {
            return Ok(());
        }
        Err(self.error(format!("expected `{expected}`")))
    }

    fn product(&mut self) -> Result<UnitExpr, UnitError> {
        let mut left = self.power()?;
        loop {
            if self.take('*') {
                left = UnitExpr::Multiply(Box::new(left), Box::new(self.power()?));
            } else if self.take('/') {
                left = UnitExpr::Divide(Box::new(left), Box::new(self.power()?));
            } else {
                return Ok(left);
            }
        }
    }

    fn power(&mut self) -> Result<UnitExpr, UnitError> {
        let base = self.atom()?;
        if self.take('^') {
            Ok(UnitExpr::Power(Box::new(base), self.exponent()?))
        } else {
            Ok(base)
        }
    }

    fn atom(&mut self) -> Result<UnitExpr, UnitError> {
        match self.peek() {
            Some('(') => {
                self.depth += 1;
                if self.depth > MAX_DEPTH {
                    return Err(self.error("the unit is nested too deeply".to_owned()));
                }
                self.expect('(')?;
                let inner = self.product()?;
                self.expect(')')?;
                self.depth -= 1;
                Ok(inner)
            }
            Some('1') => {
                self.take('1');
                match self.source[self.position..].chars().next() {
                    Some(c) if c.is_ascii_digit() || c == '.' => {
                        Err(self.error("the only number allowed in a unit is 1".to_owned()))
                    }
                    _ => Ok(UnitExpr::One),
                }
            }
            Some(c) if is_symbol_start(c) => {
                let position = self.position;
                let name: String = self.source[position..]
                    .chars()
                    .take_while(|&c| is_symbol_start(c) || c.is_ascii_digit())
                    .collect();
                self.position += name.len();
                Ok(UnitExpr::Symbol(Symbol { name, position }))
            }
            Some(c) => Err(self.error(format!("unexpected `{c}`"))),
            None => Err(self.error("expected a unit".to_owned())),
        }
    }

    fn exponent(&mut self) -> Result<Ratio, UnitError> {
        self.peek();
        let position = self.position;
        let (numerator, denominator) = if self.take('(') {
            let numerator = self.integer()?;
            let denominator = if self.take('/') { self.integer()? } else { 1 };
            self.expect(')')?;
            (numerator, denominator)
        } else {
            (self.integer()?, 1)
        };
        if denominator == 0 {
            return Err(UnitError::Syntax { position, message: "division by zero".to_owned() });
        }
        Ratio::new(numerator, denominator).ok_or(UnitError::Exponent { position })
    }

    fn integer(&mut self) -> Result<i64, UnitError> {
        let negative = self.take('-');
        self.peek();
        let position = self.position;
        let digits: String =
            self.source[position..].chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            return Err(self.error("expected an integer".to_owned()));
        }
        self.position += digits.len();
        let value: i64 = digits.parse().map_err(|_| UnitError::Exponent { position })?;
        Ok(if negative { -value } else { value })
    }
}

/// Whether a character may start a unit name.
pub(crate) fn is_symbol_start(c: char) -> bool {
    c.is_alphabetic() || c == '_'
}
