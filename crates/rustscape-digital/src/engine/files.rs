//! Files with the contents of memories.

use std::path::Path;
use std::sync::Arc;

use rustscape_ir::Diagnostic;

use super::{Outcome, Run, Stored};
use crate::bits::{Bit, Bits, MAX_WIDTH};
use crate::program::Memory;

/// The largest file that is read, in bytes.
const LARGEST: u64 = 1 << 28;

/// A word in the file.
#[derive(Debug, PartialEq)]
enum Word {
    Address(i64),
    Number(Bits),
}

/// The text without its comments, or a sign that begins none.
fn without_comments(text: &str) -> Result<String, String> {
    let mut plain = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('/') {
        plain += &rest[..start];
        plain.push(' ');
        let comment = &rest[start..];
        let end = if comment.starts_with("//") {
            comment.find('\n')
        } else if comment.starts_with("/*") {
            comment.find("*/").map(|end| end + 2)
        } else {
            return Err("/".to_owned());
        };
        rest = end.map_or("", |end| &comment[end..]);
    }
    plain += rest;
    Ok(plain)
}

/// Reads one word after the other, since all together need much more memory
/// than the text. A word that is neither a number nor an address is an error.
fn words(plain: &str, hexadecimal: bool) -> impl Iterator<Item = Result<Word, String>> {
    plain.split_whitespace().map(move |word| {
        let own = match word.strip_prefix('@') {
            Some(address) => i64::from_str_radix(address, 16).ok().map(Word::Address),
            None => read_number(word, hexadecimal).map(Word::Number),
        };
        own.ok_or_else(|| word.to_owned())
    })
}

fn read_number(word: &str, hexadecimal: bool) -> Option<Bits> {
    let digits: Vec<char> = word.chars().filter(|c| *c != '_').collect();
    let size = if hexadecimal { 4 } else { 1 };
    let width = u32::try_from(digits.len()).ok()?.checked_mul(size)?;
    if width == 0 || width > MAX_WIDTH {
        return None;
    }
    let mut result = Bits::zero(width);
    for (index, digit) in (0..).zip(digits.iter().rev()) {
        if let Some(bit) = Bit::from_letter(*digit) {
            // A digit for all bits, or the lowest one.
            let unknown = matches!(bit, Bit::X | Bit::Z);
            for place in 0..if unknown { size } else { 1 } {
                result.set(index * size + place, bit);
            }
            continue;
        }
        let value = digit.to_digit(1 << size)?;
        let bits = Bits::from_u64(size, u64::from(value));
        result.splice(i64::from(index * size), &bits);
    }
    Some(result)
}

impl Run<'_> {
    fn read_file(&self, name: &str) -> Outcome<String> {
        let unreadable = |problem: &dyn std::fmt::Display| {
            self.failure("unreadable-file", format!("cannot read `{name}`: {problem},"))
        };
        let directories = self.settings.directories.iter();
        let mut paths = directories.map(|directory| directory.join(name));
        let Some(path) = paths.find(|path| Path::is_file(path)) else {
            return Err(unreadable(&"there is no such file"));
        };
        let size = std::fs::metadata(&path).map_err(|problem| unreadable(&problem))?.len();
        if size > LARGEST {
            return Err(unreadable(&"it is too large"));
        }
        let bytes = std::fs::read(&path).map_err(|problem| unreadable(&problem))?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Fills a memory. The limits are the last address and the first one, as
    /// far as they are given.
    pub fn read_memory(&mut self, memory: &Memory, name: &str, limits: &[f64]) -> Outcome {
        let text = self.read_file(name)?;
        let wrong = |word: String| {
            let word: String = word.chars().take(40).collect();
            let base = if memory.hexadecimal { 16 } else { 2 };
            let message = format!("`{word}` in `{name}` is no number with the base {base},");
            self.failure("invalid-number", message)
        };
        let plain = without_comments(&text).map_err(wrong)?;
        drop(text);
        let (low, high) = (memory.range.0.min(memory.range.1), memory.range.0.max(memory.range.1));
        #[expect(clippy::cast_possible_truncation, reason = "far limits are outside anyway")]
        let mut limits = limits.iter().rev().map(|limit| *limit as i64);
        let first = limits.next().unwrap_or(low);
        let last = limits.next().unwrap_or(high);
        let step = if last < first { -1 } else { 1 };
        let outside = |address: i64| -> Diagnostic {
            let message = format!("`{name}` has a value for the address {address}, but");
            let help = format!("the addresses go from {low} to {high}");
            self.failure("out-of-range", message + " the memory has none").help(help)
        };
        let Stored::Array(old) = &self.state.values[memory.signal as usize] else {
            return Ok(());
        };
        let mut new: Vec<Bits> = old.to_vec();
        let mut address = first;
        for word in words(&plain, memory.hexadecimal) {
            match word.map_err(wrong)? {
                Word::Address(next) => address = next,
                Word::Number(bits) => {
                    if !(low..=high).contains(&address) {
                        return Err(outside(address));
                    }
                    let index = (address - memory.range.0).unsigned_abs();
                    let place = &mut new[usize::try_from(index).unwrap_or(0)];
                    *place = bits.resize(place.width(), false);
                    address = address.saturating_add(step);
                }
            }
        }
        self.state.values[memory.signal as usize] = Stored::Array(Arc::new(new));
        self.changed(memory.signal, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_files_apart() {
        let number = |letters| Word::Number(Bits::from_letters(letters).unwrap());
        let words = |text: &str, hexadecimal| -> Result<Vec<Word>, String> {
            words(&without_comments(text)?, hexadecimal).collect()
        };
        let text = "// first\n@1f 0a /* a\n b */ x_1 // end";
        assert_eq!(
            words(text, true).unwrap(),
            [Word::Address(31), number("00001010"), number("xxxx0001")]
        );
        assert_eq!(words("10 z", false).unwrap(), [number("10"), number("z")]);
        assert_eq!(words("12", false), Err("12".to_owned()));
        assert_eq!(words("1 /2", false), Err("/".to_owned()));
        assert_eq!(words("_", false), Err("_".to_owned()));
    }
}
