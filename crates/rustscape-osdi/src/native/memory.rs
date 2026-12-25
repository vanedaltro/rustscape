//! Memory that a library writes to.

#![allow(unsafe_code, reason = "memory shared with native code")]
#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]

use std::ptr::NonNull;

/// What a library sees as one unit of memory; as aligned as anything in C.
type Word = u128;
const WORD: usize = size_of::<Word>();

/// Words after the memory that nobody may write to.
const GUARD: usize = 4;
const PATTERN: u8 = 0x5a;

/// Some bytes at an address that does not change. Everything goes through
/// pointers, so that the library may keep some.
#[derive(Debug)]
pub struct Memory {
    start: NonNull<Word>,
    words: usize,
    size: usize,
}

// SAFETY: the memory belongs to this value alone, and nothing in it is tied to a
// thread. The library gets pointers to it only during calls that the owner
// makes.
unsafe impl Send for Memory {}

/// Plain values that can have any bits.
pub trait Plain: Copy {}
impl Plain for f64 {}
impl Plain for u32 {}
impl Plain for i32 {}
impl Plain for u8 {}
impl Plain for *mut f64 {}
impl Plain for *const std::ffi::c_char {}

impl Memory {
    pub fn new(size: usize) -> Self {
        let words = size.div_ceil(WORD) + GUARD;
        let list: Box<[Word]> = vec![0; words].into_boxed_slice();
        let start = NonNull::from(Box::leak(list)).cast();
        let own = Self { start, words, size };
        for place in own.behind() {
            // SAFETY: the byte is one of those that were just made.
            unsafe { place.write(PATTERN) };
        }
        own
    }

    /// Room for some numbers.
    pub fn numbers(count: usize) -> Self {
        Self::new(count * size_of::<f64>())
    }

    pub fn address<T>(&self) -> *mut T {
        self.start.as_ptr().cast()
    }

    /// Whether nothing was written behind the end.
    pub fn is_intact(&self) -> bool {
        // SAFETY: these bytes are some of those that `new` made and wrote.
        self.behind().all(|place| unsafe { place.read() } == PATTERN)
    }

    /// The bytes that nobody may write to.
    fn behind(&self) -> impl Iterator<Item = *mut u8> {
        (self.size..self.words * WORD).map(|k| self.address::<u8>().wrapping_add(k))
    }

    /// The position of some values if they lie within the memory.
    pub fn offset_of<T: Plain>(&self, place: *const T, count: usize) -> Option<usize> {
        let offset = place.addr().checked_sub(self.address::<u8>().addr())?;
        self.fits::<T>(offset, count).then_some(offset)
    }

    fn fits<T: Plain>(&self, offset: usize, count: usize) -> bool {
        let end = size_of::<T>().checked_mul(count).and_then(|size| offset.checked_add(size));
        offset.is_multiple_of(align_of::<T>()) && end.is_some_and(|end| end <= self.size)
    }

    /// Reads the value at an offset in bytes.
    ///
    /// # Panics
    ///
    /// Panics if it does not lie within the memory. Offsets of a library are
    /// checked when it is loaded.
    pub fn read<T: Plain>(&self, offset: usize) -> T {
        assert!(self.fits::<T>(offset, 1), "an offset was not checked");
        // SAFETY: the value lies within the memory and is aligned, as was just
        // checked. All bytes were written by `new` at least, and a `Plain` type
        // allows any.
        unsafe { self.address::<u8>().add(offset).cast::<T>().read() }
    }

    /// Writes a value at an offset in bytes.
    ///
    /// # Panics
    ///
    /// Panics like [`Memory::read`].
    pub fn write<T: Plain>(&self, offset: usize, value: T) {
        assert!(self.fits::<T>(offset, 1), "an offset was not checked");
        // SAFETY: as for `read`. No reference to the memory ever exists.
        unsafe { self.address::<u8>().add(offset).cast::<T>().write(value) }
    }

    pub fn number(&self, index: usize) -> f64 {
        self.read(index * size_of::<f64>())
    }

    pub fn set_number(&self, index: usize, value: f64) {
        self.write(index * size_of::<f64>(), value);
    }

    /// How many numbers it can hold.
    pub fn count(&self) -> usize {
        self.size / size_of::<f64>()
    }

    pub fn clear_numbers(&self) {
        (0..self.count()).for_each(|k| self.set_number(k, 0.0));
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        let list = std::ptr::slice_from_raw_parts_mut(self.start.as_ptr(), self.words);
        // SAFETY: this is the box that `new` gave away, and nothing uses it
        // any more.
        drop(unsafe { Box::from_raw(list) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_its_limits() {
        let memory = Memory::new(20);
        assert!(memory.address::<u8>().addr().is_multiple_of(16));
        memory.write(8, 2.5_f64);
        memory.write(16, 7_u32);
        assert_eq!((memory.read::<f64>(8), memory.read::<u32>(16)), (2.5, 7));
        assert_eq!(memory.read::<f64>(0), 0.0);
        let at = |offset: usize| memory.address::<u8>().wrapping_add(offset).cast::<f64>();
        assert_eq!(memory.offset_of(at(8), 1), Some(8));
        for (offset, count) in [(16, 1), (4, 1), (8, 2), (8, usize::MAX)] {
            assert_eq!(memory.offset_of(at(offset), count), None, "{offset}, {count}");
        }
        assert_eq!(memory.offset_of(std::ptr::null::<f64>(), 1), None);
        assert!(std::panic::catch_unwind(|| Memory::new(20).read::<f64>(16)).is_err());
        assert!(memory.is_intact());
        // SAFETY: the byte lies in the guard, which belongs to the memory.
        unsafe { memory.address::<u8>().add(32).write(1) };
        assert!(!memory.is_intact());
    }
}
