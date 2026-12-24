//! Vectors of bits with four states.

use std::fmt;

/// The bits of one vector at most.
pub const MAX_WIDTH: u32 = 1 << 16;

/// The state of one bit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Bit {
    /// Low or false.
    Zero,
    /// High or true.
    One,
    /// Not known.
    X,
    /// Not driven.
    Z,
}

impl Bit {
    /// The letter or digit that stands for the state.
    #[must_use]
    pub const fn letter(self) -> char {
        match self {
            Self::Zero => '0',
            Self::One => '1',
            Self::X => 'x',
            Self::Z => 'z',
        }
    }

    /// The state for a letter or digit in either case; `?` is another sign for `z`.
    #[must_use]
    pub const fn from_letter(letter: char) -> Option<Self> {
        match letter {
            '0' => Some(Self::Zero),
            '1' => Some(Self::One),
            'x' | 'X' => Some(Self::X),
            'z' | 'Z' | '?' => Some(Self::Z),
            _ => None,
        }
    }

    const fn planes(self) -> [u64; 2] {
        match self {
            Self::Zero => [0, 0],
            Self::One => [1, 0],
            Self::Z => [0, 1],
            Self::X => [1, 1],
        }
    }

    const fn from_planes(value: bool, unknown: bool) -> Self {
        match (value, unknown) {
            (false, false) => Self::Zero,
            (true, false) => Self::One,
            (false, true) => Self::Z,
            (true, true) => Self::X,
        }
    }
}

/// 64 bits: their values, and which of them are `x` or `z`. An unknown bit
/// with the value one is `x`, one with the value zero is `z`.
pub(crate) type Word = [u64; 2];

#[derive(Clone, PartialEq, Eq, Hash)]
enum Words {
    One(Word),
    Many(Box<[Word]>),
}

/// A vector of bits with four states. The bit at position 0 is the least
/// significant one. It has at least one bit.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Bits {
    width: u32,
    words: Words,
}

/// How many words a width needs.
pub(crate) const fn words(width: u32) -> usize {
    width.div_ceil(64) as usize
}

/// The used bits of the last word.
const fn top(width: u32) -> u64 {
    match width % 64 {
        0 => u64::MAX,
        used => (1 << used) - 1,
    }
}

impl Bits {
    /// Makes a vector from a function that gives its words. Bits above the
    /// width are dropped. A width of zero becomes one.
    pub(crate) fn build(width: u32, mut word: impl FnMut(usize) -> Word) -> Self {
        let width = width.max(1);
        let mask = top(width);
        if width <= 64 {
            let [value, unknown] = word(0);
            return Self { width, words: Words::One([value & mask, unknown & mask]) };
        }
        let mut all: Box<[Word]> = (0..words(width)).map(word).collect();
        if let Some(last) = all.last_mut() {
            *last = [last[0] & mask, last[1] & mask];
        }
        Self { width, words: Words::Many(all) }
    }

    /// A vector whose bits are all in one state.
    #[must_use]
    pub fn filled(width: u32, bit: Bit) -> Self {
        let [value, unknown] = bit.planes();
        Self::build(width, |_| [value.wrapping_neg(), unknown.wrapping_neg()])
    }

    /// A vector of zeros.
    #[must_use]
    pub fn zero(width: u32) -> Self {
        Self::build(width, |_| [0, 0])
    }

    /// A vector of unknown bits.
    #[must_use]
    pub fn unknown(width: u32) -> Self {
        Self::filled(width, Bit::X)
    }

    /// One bit.
    #[must_use]
    pub fn single(bit: Bit) -> Self {
        Self::build(1, |_| bit.planes())
    }

    /// One bit, one for true.
    #[must_use]
    pub fn truth(value: bool) -> Self {
        Self::build(1, |_| [u64::from(value), 0])
    }

    /// The lowest bits of a number.
    #[must_use]
    pub fn from_u64(width: u32, number: u64) -> Self {
        Self::build(width, |index| [if index == 0 { number } else { 0 }, 0])
    }

    /// The lowest bits of a number with a sign, which fills the bits above 64.
    #[must_use]
    pub fn from_i64(width: u32, number: i64) -> Self {
        let sign = if number < 0 { u64::MAX } else { 0 };
        Self::build(width, |index| [if index == 0 { number.cast_unsigned() } else { sign }, 0])
    }

    /// The characters of a text with 8 bits each, the last one lowest. An
    /// empty text is one character with the code zero.
    #[must_use]
    pub fn from_text(text: &str) -> Self {
        let mut codes: Vec<u8> = text.chars().map(|c| u8::try_from(c).unwrap_or(b'?')).collect();
        codes.truncate(MAX_WIDTH as usize / 8);
        if codes.is_empty() {
            codes.push(0);
        }
        let width = u32::try_from(codes.len() * 8).unwrap_or(MAX_WIDTH);
        let code = |position: usize| codes.iter().rev().nth(position).copied().unwrap_or(0);
        Self::build(width, |index| {
            let bytes: [u8; 8] = std::array::from_fn(|byte| code(index * 8 + byte));
            [u64::from_le_bytes(bytes), 0]
        })
    }

    /// Reads a vector written with the letters `0`, `1`, `x` and `z`, the
    /// highest bit first. Nothing if there are other letters or none.
    #[must_use]
    pub fn from_letters(text: &str) -> Option<Self> {
        let bits: Option<Vec<Bit>> = text.chars().rev().map(Bit::from_letter).collect();
        let bits = bits.filter(|bits| !bits.is_empty() && bits.len() <= MAX_WIDTH as usize)?;
        let mut result = Self::zero(u32::try_from(bits.len()).ok()?);
        for (index, bit) in (0..).zip(bits) {
            result.set(index, bit);
        }
        Some(result)
    }

    /// How many bits it has.
    #[must_use]
    pub const fn width(&self) -> u32 {
        self.width
    }

    pub(crate) fn words(&self) -> &[Word] {
        match &self.words {
            Words::One(word) => std::slice::from_ref(word),
            Words::Many(all) => all,
        }
    }

    /// The first and the last bit in which two vectors of one width differ.
    pub(crate) fn difference(&self, other: &Self) -> Option<(u32, u32)> {
        let pairs = self.words().iter().zip(other.words());
        let mut changes = (0..).step_by(64).zip(pairs).filter_map(|(start, (a, b))| {
            let changed = (a[0] ^ b[0]) | (a[1] ^ b[1]);
            (changed != 0)
                .then(|| (start + changed.trailing_zeros(), start + 63 - changed.leading_zeros()))
        });
        let first = changes.next()?;
        Some((first.0, changes.last().unwrap_or(first).1))
    }

    fn words_mut(&mut self) -> &mut [Word] {
        match &mut self.words {
            Words::One(word) => std::slice::from_mut(word),
            Words::Many(all) => all,
        }
    }

    pub(crate) fn word(&self, index: usize) -> Word {
        self.words().get(index).copied().unwrap_or([0, 0])
    }

    /// One bit; `x` outside of the vector.
    #[must_use]
    pub fn get(&self, index: u32) -> Bit {
        if index >= self.width {
            return Bit::X;
        }
        let [value, unknown] = self.word(index as usize / 64);
        let bit = index % 64;
        Bit::from_planes(value >> bit & 1 == 1, unknown >> bit & 1 == 1)
    }

    /// Changes one bit. Nothing happens outside of the vector.
    pub fn set(&mut self, index: u32, bit: Bit) {
        if index >= self.width {
            return;
        }
        let [value, unknown] = bit.planes();
        let position = index % 64;
        let word = &mut self.words_mut()[index as usize / 64];
        word[0] = word[0] & !(1 << position) | value << position;
        word[1] = word[1] & !(1 << position) | unknown << position;
    }

    /// Whether no bit is `x` or `z`.
    #[must_use]
    pub fn is_known(&self) -> bool {
        self.words().iter().all(|word| word[1] == 0)
    }

    /// Whether all bits are zero.
    #[must_use]
    pub fn is_zero(&self) -> bool {
        self.words().iter().all(|word| *word == [0, 0])
    }

    /// Whether the vector is true, which some bit with the value one makes
    /// it. Nothing if that is not known.
    #[must_use]
    pub fn is_true(&self) -> Option<bool> {
        if self.words().iter().any(|word| word[0] & !word[1] != 0) {
            Some(true)
        } else if self.is_known() {
            Some(false)
        } else {
            None
        }
    }

    /// The number without a sign, if all bits are known and it fits.
    #[must_use]
    pub fn to_u64(&self) -> Option<u64> {
        let fits = self.words()[1..].iter().all(|word| *word == [0, 0]);
        (fits && self.is_known()).then(|| self.word(0)[0])
    }

    /// The number with the highest bit as its sign, if all bits are known and
    /// it fits.
    #[must_use]
    pub fn to_i64(&self) -> Option<i64> {
        if !self.is_known() {
            return None;
        }
        let wide = self.resize(self.width.max(65), true);
        let low = wide.word(0)[0].cast_signed();
        (wide == Self::from_i64(wide.width, low)).then_some(low)
    }

    /// Whether the highest bit is one.
    pub(crate) fn is_negative(&self) -> bool {
        self.get(self.width - 1) == Bit::One
    }

    /// Drops the highest bits or adds some. The new ones are copies of the
    /// highest bit if the vector has a sign, otherwise zero.
    #[must_use]
    pub fn resize(&self, width: u32, signed: bool) -> Self {
        if width <= self.width || !signed || self.get(self.width - 1) == Bit::Zero {
            return if width == self.width {
                self.clone()
            } else {
                Self::build(width, |index| self.word(index))
            };
        }
        let [value, unknown] = self.get(self.width - 1).planes();
        let sign = [value.wrapping_neg(), unknown.wrapping_neg()];
        let last = words(self.width) - 1;
        let mask = top(self.width);
        Self::build(width, |index| match index.cmp(&last) {
            std::cmp::Ordering::Less => self.word(index),
            std::cmp::Ordering::Equal => {
                let word = self.word(index);
                [word[0] | sign[0] & !mask, word[1] | sign[1] & !mask]
            }
            std::cmp::Ordering::Greater => sign,
        })
    }

    /// The word that begins at a bit, which must not be negative. Bits above
    /// the vector are zero.
    fn word_at(&self, start: u64) -> Word {
        let Ok(index) = usize::try_from(start / 64) else { return [0, 0] };
        let shift = start % 64;
        let low = self.word(index);
        if shift == 0 {
            return low;
        }
        let high = self.word(index + 1);
        [low[0] >> shift | high[0] << (64 - shift), low[1] >> shift | high[1] << (64 - shift)]
    }

    /// Some bits from a position on. Those outside of the vector are `x`.
    #[must_use]
    pub fn slice(&self, offset: i64, width: u32) -> Self {
        let inside = offset >= 0
            && offset.checked_add(i64::from(width)).is_some_and(|end| end <= i64::from(self.width));
        if inside {
            let offset = offset.cast_unsigned();
            return Self::build(width, |index| self.word_at(offset + index as u64 * 64));
        }
        let mut result = Self::unknown(width);
        let first = 0.max(offset.saturating_neg());
        let end = i64::from(self.width).saturating_sub(offset).min(i64::from(width));
        for index in first..end {
            if let (Ok(to), Ok(from)) = (u32::try_from(index), u32::try_from(index + offset)) {
                result.set(to, self.get(from));
            }
        }
        result
    }

    /// Replaces the bits from a position on. Those outside of the vector are
    /// dropped.
    pub fn splice(&mut self, offset: i64, bits: &Self) {
        if offset == 0 && bits.width == self.width {
            self.clone_from(bits);
            return;
        }
        if offset >= i64::from(self.width) || offset <= -i64::from(bits.width) {
            return;
        }
        let skipped = offset.min(0).unsigned_abs();
        let start = offset.max(0).unsigned_abs();
        let count = (u64::from(bits.width) - skipped).min(u64::from(self.width) - start);
        let mut done = 0;
        while done < count {
            let position = start + done;
            let shift = position % 64;
            let part = (64 - shift).min(count - done);
            let mask = (u64::MAX >> (64 - part)) << shift;
            let source = bits.word_at(skipped + done);
            let Ok(index) = usize::try_from(position / 64) else { return };
            let word = &mut self.words_mut()[index];
            for plane in 0..2 {
                word[plane] = word[plane] & !mask | source[plane] << shift & mask;
            }
            done += part;
        }
    }

    /// Joins vectors, the highest bits first. The width must fit
    /// [`MAX_WIDTH`]; more bits are dropped.
    #[must_use]
    pub fn concat(parts: &[Self]) -> Self {
        let width: u64 = parts.iter().map(|part| u64::from(part.width)).sum();
        let width = u32::try_from(width).unwrap_or(MAX_WIDTH).min(MAX_WIDTH);
        let mut result = Self::zero(width);
        let mut offset = 0;
        for part in parts.iter().rev() {
            result.splice(offset, part);
            offset += i64::from(part.width);
        }
        result
    }

    /// The bits as letters, the highest first.
    #[must_use]
    pub fn to_letters(&self) -> String {
        (0..self.width).rev().map(|index| self.get(index).letter()).collect()
    }
}

impl fmt::Debug for Bits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}'b{}", self.width, self.to_letters())
    }
}

impl fmt::Display for Bits {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_letters())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits(text: &str) -> Bits {
        Bits::from_letters(text).unwrap()
    }

    #[test]
    fn finds_the_bits_that_differ() {
        let mut other = Bits::unknown(200);
        assert_eq!(other.difference(&Bits::unknown(200)), None);
        other.set(130, Bit::Z);
        assert_eq!(other.difference(&Bits::unknown(200)), Some((130, 130)));
        other.set(3, Bit::One);
        other.set(199, Bit::Zero);
        assert_eq!(Bits::unknown(200).difference(&other), Some((3, 199)));
        assert_eq!(Bits::from_u64(8, 0x14).difference(&Bits::from_u64(8, 0)), Some((2, 4)));
    }

    #[test]
    fn keeps_all_four_states() {
        let mut value = bits("01xz");
        assert_eq!(
            [value.get(3), value.get(2), value.get(1), value.get(0), value.get(4)],
            [Bit::Zero, Bit::One, Bit::X, Bit::Z, Bit::X]
        );
        value.set(0, Bit::One);
        value.set(9, Bit::One);
        assert_eq!(value.to_letters(), "01x1");
        assert_eq!(Bits::filled(70, Bit::Z).to_letters(), "z".repeat(70));
        assert_eq!(Bits::from_letters("012"), None);
        assert_eq!(Bits::from_letters(""), None);
    }

    #[test]
    fn converts_numbers() {
        assert_eq!(Bits::from_i64(4, -3).to_letters(), "1101");
        assert_eq!(bits("1101").to_i64(), Some(-3));
        assert_eq!(bits("1101").to_u64(), Some(13));
        assert_eq!(bits("11x1").to_u64(), None);
        assert_eq!(Bits::from_i64(100, -5).to_i64(), Some(-5));
        assert_eq!(Bits::from_i64(100, -5).to_u64(), None);
        assert_eq!(Bits::from_u64(100, u64::MAX).to_i64(), None);
        assert_eq!(Bits::from_u64(64, u64::MAX).to_i64(), Some(-1));
        assert_eq!(Bits::from_text("AB").to_u64(), Some(0x4142));
        assert_eq!(Bits::from_text("").width(), 8);
    }

    #[test]
    fn extends_by_sign_or_zero() {
        for (text, signed, expected) in [
            ("10", false, "000010"),
            ("10", true, "111110"),
            ("01", true, "000001"),
            ("x1", true, "xxxxx1"),
            ("z1", true, "zzzzz1"),
            ("x1", false, "0000x1"),
        ] {
            assert_eq!(bits(text).resize(6, signed).to_letters(), expected, "{text} {signed}");
        }
        let wide = bits("10").resize(130, true);
        assert_eq!(wide.to_letters(), format!("{}0", "1".repeat(129)));
        assert_eq!(wide.resize(2, true), bits("10"));
    }

    /// Compares with a list of single bits.
    #[test]
    fn slices_and_splices_at_any_place() {
        let text: String =
            (0..150_u32).map(|i| ['0', '1', 'x', 'z'][(i * i / 3 % 4) as usize]).collect();
        let value = bits(&text);
        let letter = |index: i64| match usize::try_from(index) {
            Ok(index) if index < 150 => text.as_bytes()[149 - index] as char,
            _ => 'x',
        };
        for offset in [-200, -65, -3, 0, 1, 63, 64, 70, 140, 149, 150, i64::MAX, i64::MIN] {
            for width in [1, 5, 64, 65, 150] {
                let expected: String = (0..i64::from(width))
                    .rev()
                    .map(|index| letter(offset.saturating_add(index)))
                    .collect();
                let slice = value.slice(offset, width);
                assert_eq!(slice.to_letters(), expected, "{offset} {width}");
                let part = Bits::filled(width, Bit::One);
                let mut changed = value.clone();
                changed.splice(offset, &part);
                let expected: String = (0..150)
                    .rev()
                    .map(|index| {
                        let end = offset.saturating_add(i64::from(width));
                        if (offset..end).contains(&index) { '1' } else { letter(index) }
                    })
                    .collect();
                assert_eq!(changed.to_letters(), expected, "{offset} {width}");
            }
        }
    }

    #[test]
    fn joins_the_highest_first() {
        assert_eq!(Bits::concat(&[bits("1"), bits("0x"), bits("zz")]).to_letters(), "10xzz");
        let long = Bits::concat(&[bits("1"), Bits::zero(64), bits("x")]);
        assert_eq!(long.to_letters(), format!("1{}x", "0".repeat(64)));
    }

    #[test]
    fn knows_what_is_true() {
        for (text, truth) in [("00", Some(false)), ("x1", Some(true)), ("x0", None), ("z", None)] {
            assert_eq!(bits(text).is_true(), truth, "{text}");
        }
    }
}
