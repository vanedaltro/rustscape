//! Numbers in binary files.

use rustscape_ir::Diagnostic;

use crate::coefficients::damaged;

/// A place in a file of which nothing outside can be read.
#[derive(Clone, Copy)]
pub(crate) struct Cursor<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Cursor<'a> {
    /// The bytes from a place on.
    pub fn at(bytes: &'a [u8], at: u64) -> Result<Self, Diagnostic> {
        match usize::try_from(at) {
            Ok(at) if at <= bytes.len() => Ok(Self { bytes, at }),
            _ => Err(damaged("the file is not complete, or a place in it is wrong")),
        }
    }

    pub fn rest(&self) -> usize {
        self.bytes.len() - self.at
    }

    pub fn take(&mut self, count: usize) -> Result<&'a [u8], Diagnostic> {
        let end = self.at.checked_add(count).filter(|end| *end <= self.bytes.len());
        let end = end.ok_or_else(|| damaged("the file ends too early"))?;
        let own = &self.bytes[self.at..end];
        self.at = end;
        Ok(own)
    }

    pub fn skip(&mut self, count: usize) -> Result<(), Diagnostic> {
        self.take(count).map(|_| ())
    }

    /// A number without a sign that begins with its lowest byte.
    pub fn little(&mut self, count: usize) -> Result<u64, Diagnostic> {
        let add = |sum: u64, own: &u8| (sum << 8) | u64::from(*own);
        Ok(self.take(count)?.iter().rev().fold(0, add))
    }

    /// A number without a sign that begins with its highest byte.
    pub fn big(&mut self, count: usize) -> Result<u64, Diagnostic> {
        Ok(self.take(count)?.iter().fold(0, |sum, own| (sum << 8) | u64::from(*own)))
    }

    pub fn byte(&mut self) -> Result<u8, Diagnostic> {
        Ok(self.take(1)?[0])
    }

    /// Fails unless the next bytes are these.
    pub fn expect(&mut self, word: &[u8]) -> Result<(), Diagnostic> {
        if self.take(word.len())? == word {
            Ok(())
        } else {
            let word = String::from_utf8_lossy(word);
            Err(damaged(format!("a part of the file that begins with `{word}` is missing")))
        }
    }
}

/// A size in memory.
pub(crate) fn size(own: u64) -> Result<usize, Diagnostic> {
    usize::try_from(own).map_err(|_| damaged("a size in the file is too large"))
}
