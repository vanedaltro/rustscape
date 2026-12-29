//! Memory of the caller.
//!
//! Parameters of exported functions have the types of this module. Each is one
//! pointer that the caller passed. Rust code of other modules cannot make them,
//! so the promise that they are valid is always one of the C program; the
//! header states it. What can be checked is checked here: null, alignment,
//! sizes and UTF-8.

use std::ffi::{CStr, CString, c_char};
use std::mem::MaybeUninit;
use std::ptr;

use rustscape::session::{Error, Outcome};

use crate::object::{self, Opaque, Ref};
use crate::status::invalid;

/// Larger sizes of a struct mean that the program did not set the size.
const LARGEST_RECORD: usize = 4096;

fn null(what: &str) -> Error {
    invalid(format!("`{what}` is a null pointer"))
}

/// A text that ends with a zero byte.
#[derive(Debug, Clone, Copy)]
#[repr(transparent)]
pub struct Text(*const c_char);

impl Text {
    /// No text.
    pub const NONE: Self = Self(ptr::null());

    /// The text, or nothing for a null pointer.
    pub fn optional(&self, what: &str) -> Outcome<Option<&str>> {
        if self.0.is_null() {
            return Ok(None);
        }
        // SAFETY: the pointer is not null, and the caller promises that it leads
        // to a text with a zero byte at the end that stays during the call.
        let text = unsafe { CStr::from_ptr(self.0) };
        text.to_str().map(Some).map_err(|_| invalid(format!("`{what}` is not valid UTF-8")))
    }

    /// The text.
    pub fn get(&self, what: &str) -> Outcome<&str> {
        self.optional(what)?.ok_or_else(|| null(what))
    }

    /// A pointer for a struct that this library fills. The text must belong to
    /// the object that the program asked.
    pub fn of(text: &CStr) -> Self {
        Self(text.as_ptr())
    }

    /// Like [`of`](Self::of), with a null pointer for no text.
    pub fn of_optional(text: Option<&CString>) -> Self {
        text.map_or(Self::NONE, |text| Self::of(text))
    }
}

/// The elements of an array of the caller.
fn array<'a, T>(first: *const T, count: usize, what: &str) -> Outcome<&'a [T]> {
    if count == 0 {
        return Ok(&[]);
    }
    if first.is_null() {
        return Err(null(what));
    }
    let bytes = count.checked_mul(size_of::<T>());
    if !first.is_aligned() || bytes.is_none_or(|bytes| isize::try_from(bytes).is_err()) {
        return Err(invalid(format!("`{what}` is not a list with {count} entries")));
    }
    // SAFETY: the pointer is aligned and not null, the size fits into memory,
    // and the caller promises that so many entries are there during the call.
    // The callers in this module tie the result to a borrowed parameter.
    Ok(unsafe { std::slice::from_raw_parts(first, count) })
}

/// A list of texts.
#[derive(Debug, Clone, Copy)]
#[repr(transparent)]
pub struct Texts(*const Text);

impl Texts {
    /// No list.
    pub const NONE: Self = Self(ptr::null());

    /// Whether the caller passed a null pointer.
    pub fn is_null(&self) -> bool {
        self.0.is_null()
    }

    /// The texts.
    pub fn get(&self, count: usize, what: &str) -> Outcome<Vec<&str>> {
        array(self.0, count, what)?.iter().map(|text| text.get(what)).collect()
    }
}

/// A list of numbers.
#[derive(Debug, Clone, Copy)]
#[repr(transparent)]
pub struct Numbers(*const f64);

impl Numbers {
    /// No list.
    pub const NONE: Self = Self(ptr::null());

    /// The numbers.
    pub fn get(&self, count: usize, what: &str) -> Outcome<&[f64]> {
        array(self.0, count, what)
    }

    /// The numbers, or nothing for a null pointer.
    pub fn optional(&self, count: usize, what: &str) -> Outcome<Option<&[f64]>> {
        if self.0.is_null() { Ok(None) } else { self.get(count, what).map(Some) }
    }

    /// Like [`of`](Self::of), with a null pointer for no numbers.
    pub fn of_optional(numbers: Option<&[f64]>) -> Self {
        numbers.map_or(Self::NONE, Self::of)
    }

    /// A pointer for a struct that this library fills. The numbers must belong
    /// to the object that the program asked.
    pub fn of(numbers: &[f64]) -> Self {
        Self(numbers.as_ptr())
    }
}

/// A list of structs or other plain values.
#[derive(Debug, Clone, Copy)]
#[repr(transparent)]
pub struct Items<T>(*const T);

impl<T: Copy> Items<T> {
    /// No list.
    pub const NONE: Self = Self(ptr::null());

    /// The entries.
    pub fn get(&self, count: usize, what: &str) -> Outcome<&[T]> {
        array(self.0, count, what)
    }

    /// A pointer for a struct that this library fills. The entries must belong to
    /// the object that the program asked.
    pub fn of(list: &[T]) -> Self {
        Self(list.as_ptr())
    }
}

/// Room for one plain value that the library writes.
#[derive(Debug)]
#[repr(transparent)]
pub struct Out<T>(*mut T);

impl<T: Copy> Out<T> {
    /// Fails for a null pointer. Functions that change something ask first.
    pub fn check(&self, what: &str) -> Outcome<()> {
        if self.0.is_null() { Err(null(what)) } else { Ok(()) }
    }

    /// Writes the value.
    pub fn put(&self, value: T, what: &str) -> Outcome<()> {
        self.check(what)?;
        self.offer(value);
        Ok(())
    }

    /// Writes the value, unless the caller does not want it.
    pub fn offer(&self, value: T) {
        if !self.0.is_null() {
            // SAFETY: the pointer is not null, and the caller promises that it
            // leads to room for this value. It need not be aligned.
            unsafe { self.0.write_unaligned(value) }
        }
    }
}

/// Room for a text of an object.
#[derive(Debug)]
#[repr(transparent)]
pub struct OutText(*mut Text);

impl OutText {
    /// Writes a pointer to a text, which must belong to the object that the
    /// program asked.
    pub fn put(&self, text: &CStr, what: &str) -> Outcome<()> {
        Out(self.0).put(Text::of(text), what)
    }
}

/// Room for a list of numbers of an object.
#[derive(Debug)]
#[repr(transparent)]
pub struct OutNumbers(*mut Numbers);

impl OutNumbers {
    /// Writes a pointer to numbers, which must belong to the object that the
    /// program asked, and their count.
    pub fn put(&self, numbers: &[f64], count: &Out<usize>, what: &str) -> Outcome<()> {
        Out(self.0).check(what)?;
        count.put(numbers.len(), "count")?;
        Out(self.0).put(Numbers::of(numbers), what)
    }
}

/// Room for many numbers that the library writes.
#[derive(Debug)]
#[repr(transparent)]
pub struct Buffer(*mut f64);

impl Buffer {
    /// Fails for a null pointer, where the numbers are all that is asked for.
    pub fn check(&self, what: &str) -> Outcome<()> {
        if self.0.is_null() { Err(null(what)) } else { Ok(()) }
    }

    /// Copies all numbers, unless the caller does not want them.
    pub fn offer(&self, numbers: &[f64]) {
        if !self.0.is_null() {
            // SAFETY: the caller promises room for as many numbers. Bytes are
            // copied, so it need not be aligned, and it cannot overlap with
            // memory of this library.
            unsafe {
                ptr::copy_nonoverlapping(
                    numbers.as_ptr().cast::<u8>(),
                    self.0.cast::<u8>(),
                    size_of_val(numbers),
                );
            }
        }
    }

    /// Copies numbers into room for `capacity` of them, and says how many there
    /// are. With a null pointer it only does the latter.
    pub fn fill(&self, capacity: usize, count: &Out<usize>, numbers: &[f64]) -> Outcome<()> {
        count.offer(numbers.len());
        if self.0.is_null() {
            return count.check("count");
        }
        if capacity < numbers.len() {
            let wanted = numbers.len();
            return Err(invalid(format!("there is room for {capacity} of {wanted} numbers")));
        }
        self.offer(numbers);
        Ok(())
    }
}

/// Room for a text that the library writes.
#[derive(Debug)]
#[repr(transparent)]
pub struct Letters(*mut c_char);

impl Letters {
    /// Copies a text with a zero byte at its end into room for `capacity`
    /// bytes, and says how many bytes it has without the zero. With a null
    /// pointer it only does the latter.
    pub fn fill(&self, capacity: usize, length: &Out<usize>, text: &CStr) -> Outcome<()> {
        let bytes = text.to_bytes_with_nul();
        length.offer(text.count_bytes());
        if self.0.is_null() {
            return length.check("length");
        }
        if capacity < bytes.len() {
            let wanted = bytes.len();
            return Err(invalid(format!("there is room for {capacity} of {wanted} bytes")));
        }
        // SAFETY: the pointer is not null, and the caller promises room for
        // `capacity` bytes, which are enough. The text belongs to this library,
        // so both cannot overlap.
        unsafe { ptr::copy_nonoverlapping(bytes.as_ptr(), self.0.cast::<u8>(), bytes.len()) }
        Ok(())
    }
}

/// An object that the caller uses.
#[repr(transparent)]
pub struct In<T>(*const T);

/// An object that a function changes. The header has no `const` for it.
pub type Use<T> = In<T>;

// Not derived, because `T` itself has none of these.
impl<T> std::fmt::Debug for In<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

impl<T> Clone for In<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for In<T> {}

impl<T: Opaque> In<T> {
    /// No object.
    pub const NONE: Self = Self(ptr::null());

    /// The object, which stays alive as long as the result.
    pub fn get(&self) -> Outcome<Ref<T::Value>> {
        object::find::<T>(self.0.addr())
    }

    /// Keeps an object that the library lends to a function of the program.
    pub fn lend(value: T::Value) -> Self {
        Self(ptr::without_provenance(object::add::<T>(value)))
    }

    /// Takes back what was lent.
    pub fn take_back(&self) -> Outcome<()> {
        object::remove::<T>(self.0.addr())
    }

    /// The object, or nothing for a null pointer.
    pub fn optional(&self) -> Outcome<Option<Ref<T::Value>>> {
        if self.0.is_null() { Ok(None) } else { self.get().map(Some) }
    }

    /// Whether both are the same object.
    pub fn is_same(&self, other: &Self) -> bool {
        ptr::addr_eq(self.0, other.0)
    }
}

/// An object that the caller gives back.
#[derive(Debug)]
#[repr(transparent)]
pub struct Give<T>(*mut T);

impl<T: Opaque> Give<T> {
    /// Forgets the object. A null pointer is allowed.
    pub fn release(&self) -> Outcome<()> {
        if self.0.is_null() { Ok(()) } else { object::remove::<T>(self.0.addr()) }
    }
}

/// Room for an object that the library makes.
#[derive(Debug)]
#[repr(transparent)]
pub struct Made<T>(*mut *mut T);

impl<T: Opaque> Made<T> {
    /// Writes a null pointer, which stays there if the function fails. Fails if
    /// there is no room, before anything is computed.
    pub fn clear(&self, what: &str) -> Outcome<()> {
        if self.0.is_null() {
            return Err(null(what));
        }
        self.write(ptr::null_mut());
        Ok(())
    }

    /// Whether the caller does not want the object.
    pub fn is_null(&self) -> bool {
        self.0.is_null()
    }

    /// Hands an object over to the caller.
    pub fn put(&self, value: T::Value) {
        if !self.0.is_null() {
            self.write(ptr::without_provenance_mut(object::add::<T>(value)));
        }
    }

    fn write(&self, object: *mut T) {
        // SAFETY: both callers check that the pointer is not null, and the C
        // program promises that it leads to room for a pointer.
        unsafe { self.0.write_unaligned(object) }
    }
}

/// A struct that begins with its size, so that later versions can add fields at
/// its end.
///
/// # Safety
///
/// Every pattern of bits must be a valid value, and the first field must be the
/// size as a `usize`.
pub unsafe trait Record: Copy {
    /// The size that the struct had in version 1.0 of the interface.
    const FIRST: usize;
}

/// Where a field ends that begins at an offset. The function only names the
/// type of the field.
pub const fn end<T, F>(offset: usize, _: fn(&T) -> &F) -> usize {
    offset + size_of::<F>()
}

/// Lists all structs with a size and the last field that each had in version
/// 1.0. When a struct grows, `.. newest` follows with its last field now; the
/// first name stays as it is.
macro_rules! records {
    ($($name:path { .. $last:ident $(.. $newest:ident)? })*) => {$(
        // SAFETY: the struct has only integers, numbers, pointers and optional
        // function pointers, for which every pattern of bits is allowed; the
        // first of them is the size.
        unsafe impl $crate::foreign::Record for $name {
            const FIRST: usize = $crate::foreign::records!(@end $name, $last);
        }
        // Without a gap at the end, a new field cannot fall into bytes that
        // older programs left open.
        #[cfg(target_pointer_width = "64")]
        const _: () = {
            let ends = [
                $crate::foreign::records!(@end $name, $last),
                $($crate::foreign::records!(@end $name, $newest),)?
            ];
            assert!(ends[0].is_multiple_of(align_of::<$name>()));
            assert!(ends[ends.len() - 1] == size_of::<$name>());
        };
    )*};
    (@end $name:path, $field:ident) => {
        $crate::foreign::end::<$name, _>(std::mem::offset_of!($name, $field), |own| &own.$field)
    };
}
pub(crate) use records;

records! {
    crate::assembly::rustscape_assembly_options { .. mass_count }
    crate::assembly::rustscape_assembly_part { .. inertia }
    crate::assembly::rustscape_assembly_feature { .. area }
    crate::assembly::rustscape_assembly_body { .. rotation }
    crate::assembly::rustscape_assembly_joint { .. other_count }
    crate::assembly::rustscape_assembly_change { .. body_count }
    crate::callback::rustscape_input_function { .. unit }
    crate::digital::rustscape_digital_options { .. without_count }
    crate::digital::rustscape_digital_signal { .. last_element }
    crate::explain::rustscape_answer { .. reason_count }
    crate::explain::rustscape_reason { .. reserved }
    crate::faults::rustscape_fault { .. parameter_count }
    crate::faults::rustscape_fault_case { .. reserved }
    crate::faults::rustscape_fault_change { .. reserved }
    crate::watch::rustscape_watch_options { .. reserved }
    crate::watch::rustscape_moment { .. reserved }
    crate::watch::rustscape_input_change { .. value }
    crate::faults::rustscape_fault_study { .. output_count }
    crate::fit::rustscape_estimate { .. upper }
    crate::fit::rustscape_fit_options { .. confidence }
    crate::fit::rustscape_fit_outcome { .. evaluations }
    crate::fit::rustscape_residual { .. computed }
    crate::line::rustscape_board { .. roughness }
    crate::line::rustscape_line_info { .. open_end }
    crate::line::rustscape_line_losses { .. frequency }
    crate::line::rustscape_line_options { .. poles }
    crate::line::rustscape_line_wave { .. wavelength }
    crate::list::rustscape_channel { .. si_unit }
    crate::list::rustscape_signature { .. result }
    crate::list::rustscape_matrix { .. values }
    crate::mixed::rustscape_converter { .. parameter_count }
    crate::mixed::rustscape_end { .. high }
    crate::mixed::rustscape_mixed_options { .. rules }
    crate::netlist::rustscape_netlist_options { .. parameter_count }
    crate::unit::rustscape_export_options { .. runtime_count }
    crate::unit::rustscape_unit_options { .. time_limit }
    crate::message::rustscape_message { .. place_count }
    crate::message::rustscape_place { .. text }
    crate::network::rustscape_noise_parameters { .. resistance }
    crate::network::rustscape_radio_options { .. temperature_count }
    crate::network::rustscape_stability { .. stable_gain }
    crate::network::rustscape_time_model_info { .. delay_count }
    crate::network::rustscape_time_options { .. gain }
    crate::network::rustscape_touchstone_options { .. digits }
    crate::noise::rustscape_noise_source { .. value_count }
    crate::options::rustscape_compile_options { .. input_derivative_count .. rotating_count }
    crate::options::rustscape_options { .. memory_limit .. threads }
    crate::options::rustscape_unknowns { .. count }
    crate::optimise::rustscape_design_goal { .. case_index }
    crate::optimise::rustscape_design_limit { .. decides }
    crate::optimise::rustscape_design_neighbour { .. reserved }
    crate::optimise::rustscape_design_parameter { .. reserved }
    crate::optimise::rustscape_failed_design { .. case_index }
    crate::optimise::rustscape_measure { .. level }
    crate::optimise::rustscape_optimise_options { .. user }
    crate::optimise::rustscape_optimum_summary { .. coverage }
    crate::optimise::rustscape_search_progress { .. kept }
    crate::output::rustscape_model_message { .. text }
    crate::periodic::rustscape_followed { .. last_variable }
    crate::periodic::rustscape_periodic_accuracy { .. residual }
    crate::periodic::rustscape_periodic_request { .. reserved }
    crate::point::rustscape_equation { .. relative_error }
    crate::point::rustscape_quantity { .. value }
    crate::point::rustscape_trim_request { .. free }
    crate::report::rustscape_energy_account { .. heat }
    crate::report::rustscape_event_source { .. text }
    crate::report::rustscape_work { .. elapsed }
    crate::results::rustscape_mode_change { .. to }
    crate::split::rustscape_coupler { .. largest }
    crate::split::rustscape_split_place { .. gain }
    crate::status::rustscape_error_info { .. original }
    crate::sweep::rustscape_sample { .. output_count }
    crate::sweep::rustscape_sweep_options { .. user }
}

fn check_size<T: Record>(size: usize, what: &str) -> Outcome<()> {
    if (T::FIRST..=LARGEST_RECORD).contains(&size) {
        return Ok(());
    }
    let text = format!("the size in `{what}` is {size}, which is not the size of this struct");
    Err(invalid(text))
}

/// Reads the size with which a struct begins.
fn size_of_record<T: Record>(record: *const T, what: &str) -> Outcome<usize> {
    if record.is_null() {
        return Err(null(what));
    }
    // SAFETY: the pointer is not null, and the caller promises that it leads to
    // a struct that begins with its size.
    let size = unsafe { record.cast::<usize>().read_unaligned() };
    check_size::<T>(size, what)?;
    Ok(size)
}

/// A struct with a size that the caller filled.
#[derive(Debug, Clone, Copy)]
#[repr(transparent)]
pub struct RecordIn<T>(*const T);

impl<T: Record> RecordIn<T> {
    /// No struct.
    pub const NONE: Self = Self(ptr::null());

    /// The struct. Fields that the program does not know yet are zero, and
    /// those that this version does not know must be.
    pub fn get(&self, what: &str) -> Outcome<T> {
        let size = size_of_record(self.0, what)?;
        let mut record = MaybeUninit::<T>::zeroed();
        // SAFETY: the caller promises that `size` bytes are there, of which no
        // more are copied than fit into the new struct.
        unsafe {
            let known = size.min(size_of::<T>());
            ptr::copy_nonoverlapping(self.0.cast::<u8>(), record.as_mut_ptr().cast::<u8>(), known);
        }
        for offset in size_of::<T>()..size {
            // SAFETY: the byte is one of the `size` bytes of the caller.
            if unsafe { self.0.cast::<u8>().add(offset).read() } != 0 {
                let text = format!("`{what}` has an option that this version does not know");
                return Err(invalid(text));
            }
        }
        // SAFETY: every pattern of bits is a valid `T`, as `Record` demands.
        Ok(unsafe { record.assume_init() })
    }

    /// Whether the caller passed a null pointer.
    pub fn is_null(&self) -> bool {
        self.0.is_null()
    }

    /// The struct, or nothing for a null pointer.
    pub fn optional(&self, what: &str) -> Outcome<Option<T>> {
        if self.0.is_null() { Ok(None) } else { self.get(what).map(Some) }
    }
}

/// A struct with a size that the library fills.
#[derive(Debug)]
#[repr(transparent)]
pub struct RecordOut<T>(*mut T);

impl<T: Record> RecordOut<T> {
    /// Writes the fields that the program knows, without the size. Fields that
    /// only the program knows become zero.
    pub fn put(&self, value: &T, what: &str) -> Outcome<()> {
        let size = size_of_record(self.0, what)?;
        self.write(value, size);
        Ok(())
    }

    /// Writes a struct for the first time, with the size that the program has
    /// for it.
    pub fn begin(&self, value: &T, size: usize, what: &str) -> Outcome<()> {
        if self.0.is_null() {
            return Err(null(what));
        }
        check_size::<T>(size, what)?;
        // SAFETY: the caller promises room for `size` bytes, and `check_size`
        // that they begin with the size.
        unsafe { self.0.cast::<usize>().write_unaligned(size) }
        self.write(value, size);
        Ok(())
    }

    fn write(&self, value: &T, size: usize) {
        let first = size_of::<usize>();
        let known = size.min(size_of::<T>());
        // SAFETY: both callers checked the size, which is at least that of the
        // first field, and the C program promises room for so many bytes. Only
        // bytes inside `value` are read.
        unsafe {
            let target = self.0.cast::<u8>();
            target.add(first).write_bytes(0, size - first);
            let source = ptr::from_ref(value).cast::<u8>();
            ptr::copy_nonoverlapping(source.add(first), target.add(first), known - first);
        }
    }
}

/// Pointers as a C program would pass them.
#[cfg(test)]
pub mod testing {
    use super::{Give, In, Made, Out, OutText, RecordIn, RecordOut, Text};

    impl OutText {
        /// Like `test` of the others.
        pub fn test(pointer: *mut Text) -> Self {
            Self(pointer)
        }
    }

    macro_rules! makes {
        ($($name:ident <$t:ident> ($pointer:ty);)*) => {$(
            impl<$t> $name<$t> {
                /// The tests pass pointers that fit, or that must be refused.
                pub fn test(pointer: $pointer) -> Self {
                    Self(pointer)
                }
            }
        )*};
    }

    makes! {
        Out<T>(*mut T);
        In<T>(*const T);
        Give<T>(*mut T);
        Made<T>(*mut *mut T);
        RecordIn<T>(*const T);
        RecordOut<T>(*mut T);
    }
}
