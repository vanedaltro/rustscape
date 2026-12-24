//! Memory of the caller.
//!
//! The types here have the layout of C pointers and are the parameters of
//! exported functions. The standard makes the caller responsible for them: a
//! pointer is null or points at as many values as the call says, and nothing
//! else uses these during the call. Nothing in this crate makes such a value
//! itself, except from addresses of its own variables in tests.

use std::ffi::{CStr, c_char};
use std::marker::PhantomData;

/// Values that a function reads.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct In<T>(pub *const T);

/// Values that a function writes.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Out<T>(pub *mut T);

/// A text that ends with a zero.
#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Text(pub *const c_char, PhantomData<c_char>);

/// Whether an array of this length can exist.
fn fits<T>(count: usize) -> bool {
    count.checked_mul(size_of::<T>()).is_some_and(|size| isize::try_from(size).is_ok())
}

impl<T: Copy> In<T> {
    /// Copies the values. A null pointer is allowed if there are none.
    pub fn read(self, count: usize) -> Result<Vec<T>, String> {
        if count == 0 {
            return Ok(Vec::new());
        }
        if self.0.is_null() || !self.0.is_aligned() || !fits::<T>(count) {
            return Err(format!("the pointer to {count} values is not valid"));
        }
        // SAFETY: the pointer is not null and aligned, and the caller says that
        // it points at `count` values, which nobody changes during the call.
        Ok(unsafe { std::slice::from_raw_parts(self.0, count) }.to_vec())
    }
}

impl<T: Copy> Out<T> {
    /// Stores the values, for which the caller has reserved `count` places.
    pub fn write(self, values: &[T], count: usize) -> Result<(), String> {
        if values.len() != count {
            return Err(format!("there are {} values, not {count}", values.len()));
        }
        if count == 0 {
            return Ok(());
        }
        if self.0.is_null() || !self.0.is_aligned() || !fits::<T>(count) {
            return Err(format!("the pointer for {count} values is not valid"));
        }
        // SAFETY: the pointer is not null and aligned, and the caller says that
        // it has room for `count` values, which are not those copied here.
        unsafe { std::ptr::copy_nonoverlapping(values.as_ptr(), self.0, count) };
        Ok(())
    }

    /// Stores one value.
    pub fn set(self, value: T) -> Result<(), String> {
        self.write(&[value], 1)
    }

    /// The value that is there already.
    pub fn get(self) -> Result<T, String> {
        In(self.0.cast_const()).read(1).map(|list| list[0])
    }
}

impl Text {
    #[cfg(test)]
    pub fn new(text: &CStr) -> Self {
        Self(text.as_ptr(), PhantomData)
    }

    /// The text, or none for a null pointer. What is not UTF-8 is replaced.
    pub fn read(self) -> Option<String> {
        if self.0.is_null() {
            return None;
        }
        // SAFETY: the pointer is not null, and the caller says that it points at
        // a text that ends with a zero and does not change during the call.
        let text = unsafe { CStr::from_ptr(self.0) };
        Some(text.to_string_lossy().into_owned())
    }
}
