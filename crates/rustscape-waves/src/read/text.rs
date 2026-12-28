//! Lines and numbers of text files, as programs in Fortran write them.

use rustscape_ir::Diagnostic;

use crate::coefficients::damaged;

/// The lines of a file, one after the other.
pub(crate) struct Lines<'a> {
    /// What messages call the file.
    file: &'a str,
    all: Vec<&'a str>,
    /// The next line.
    pub at: usize,
}

impl<'a> Lines<'a> {
    pub fn new(file: &'a str, text: &'a str) -> Self {
        Self { file, all: text.lines().collect(), at: 0 }
    }

    /// An error about the line that was read last.
    pub fn wrong(&self, why: impl std::fmt::Display) -> Diagnostic {
        damaged(format!("{}, line {}: {why}", self.file, self.at.clamp(1, self.all.len().max(1))))
    }

    /// The next line, or nothing at the end.
    pub fn next(&mut self) -> Option<&'a str> {
        let line = self.all.get(self.at).copied();
        self.at += usize::from(line.is_some());
        line
    }

    /// The next line, which must be there.
    pub fn line(&mut self) -> Result<&'a str, Diagnostic> {
        self.next().ok_or_else(|| self.wrong("the file ends too early"))
    }

    pub fn peek(&self) -> Option<&'a str> {
        self.all.get(self.at).copied()
    }

    /// Goes to the line after the next one that has a text.
    pub fn find(&mut self, text: &str) -> Result<&'a str, Diagnostic> {
        let rest = self.all.get(self.at..).unwrap_or_default();
        match rest.iter().position(|line| line.contains(text)) {
            Some(place) => {
                self.at += place + 1;
                Ok(rest[place])
            }
            None => Err(damaged(format!("{}: `{text}` is missing", self.file))),
        }
    }

    /// The numbers of the next line, which must be at least so many.
    pub fn numbers(&mut self, least: usize) -> Result<Vec<f64>, Diagnostic> {
        let line = self.line()?;
        self.numbers_of(line, least)
    }

    /// The numbers with which a piece of the last line begins.
    pub fn numbers_of(&self, text: &str, least: usize) -> Result<Vec<f64>, Diagnostic> {
        let list: Vec<f64> = text.split_whitespace().map_while(number).collect();
        if list.len() < least {
            let more = if least == 1 { "a number" } else { &format!("{least} numbers") };
            return Err(self.wrong(format!("{more} should be here")));
        }
        Ok(list)
    }

    /// A number that counts something.
    pub fn count(&self, own: f64, most: usize) -> Result<usize, Diagnostic> {
        whole(own)
            .filter(|own| *own <= most)
            .ok_or_else(|| self.wrong(format!("{own} is no whole number from 0 to {most}")))
    }
}

/// A number without a fraction that is not below zero.
pub(crate) fn whole(own: f64) -> Option<usize> {
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let count = own as usize;
    ((0.0..1e9).contains(&own) && own.fract() == 0.0).then_some(count)
}

/// Reads a number. Fortran may write `1.5D+01`, and `1.5+101` or `1.5-101` if
/// the exponent needs three digits.
pub(crate) fn number(text: &str) -> Option<f64> {
    if let Ok(own) = text.parse::<f64>() {
        // Rust also reads words such as `infinity`.
        let digits = text.bytes().any(|own| own.is_ascii_digit());
        return digits.then_some(own).or_else(|| text.eq_ignore_ascii_case("nan").then_some(own));
    }
    let text = text.replace(['D', 'd'], "E");
    if let Ok(own) = text.parse::<f64>() {
        return Some(own);
    }
    let sign = text.char_indices().skip(1).find(|(_, own)| matches!(own, '+' | '-'))?.0;
    let (digits, exponent) = text.split_at(sign);
    if !digits.ends_with(|own: char| own.is_ascii_digit() || own == '.') {
        return None;
    }
    format!("{digits}E{exponent}").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_fortran() {
        for (text, value) in [
            ("1.5", 1.5),
            ("-0.1570783E+01", -1.570_783),
            ("1.5D+01", 15.0),
            ("1.5-101", 1.5e-101),
            ("-.5+100", -0.5e100),
            ("7", 7.0),
        ] {
            assert_eq!(number(text), Some(value), "{text}");
        }
        for text in ["", "-", "inf", "infinity", "a1", "1.5E", "****", "1-", "E+5", "!"] {
            assert_eq!(number(text), None, "{text}");
        }
        assert!(number("NaN").unwrap().is_nan());
        assert_eq!(whole(3.0), Some(3));
        assert_eq!(
            (whole(-1.0), whole(0.5), whole(1e300), whole(f64::NAN)),
            (None, None, None, None)
        );
    }
}
