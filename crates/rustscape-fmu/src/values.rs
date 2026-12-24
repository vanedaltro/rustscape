//! Reading and setting variables. All variables of these units are of the type
//! `Float64`.

use std::ffi::c_void;

use rustscape_fmi::standard::Status;

use crate::foreign::{In, Out};
use crate::table::{Handle, with, wrong};

/// Reads variables.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3GetFloat64(
    instance: Handle,
    references: In<u32>,
    reference_count: usize,
    values: Out<f64>,
    count: usize,
) -> Status {
    with(instance, |own| {
        let found = own.get(&references.read(reference_count).map_err(wrong)?)?;
        values.write(&found, count).map_err(wrong)
    })
}

/// Sets variables.
#[unsafe(no_mangle)]
pub extern "C" fn fmi3SetFloat64(
    instance: Handle,
    references: In<u32>,
    reference_count: usize,
    values: In<f64>,
    count: usize,
) -> Status {
    with(instance, |own| {
        if reference_count != count {
            return Err(wrong(format!("{reference_count} variables cannot have {count} values")));
        }
        let references = references.read(reference_count).map_err(wrong)?;
        own.set(&references, &values.read(count).map_err(wrong)?)
    })
}

/// Functions for types that no variable has.
macro_rules! absent {
    ($($name:ident $type:literal ($($more:ident: $kind:ty),*);)+) => {$(
        /// For a type that no variable of these units has.
        #[unsafe(no_mangle)]
        pub extern "C" fn $name(
            instance: Handle,
            _references: *const c_void,
            count: usize,
            $($more: $kind),*
        ) -> Status {
            $(let _ = $more;)*
            with(instance, |_| match count {
                0 => Ok(()),
                _ => Err(wrong(concat!("no variable has the type ", $type).to_owned())),
            })
        }
    )+};
}

absent! {
    fmi3GetFloat32 "Float32" (_values: *mut c_void, _size: usize);
    fmi3GetInt8 "Int8" (_values: *mut c_void, _size: usize);
    fmi3GetUInt8 "UInt8" (_values: *mut c_void, _size: usize);
    fmi3GetInt16 "Int16" (_values: *mut c_void, _size: usize);
    fmi3GetUInt16 "UInt16" (_values: *mut c_void, _size: usize);
    fmi3GetInt32 "Int32" (_values: *mut c_void, _size: usize);
    fmi3GetUInt32 "UInt32" (_values: *mut c_void, _size: usize);
    fmi3GetInt64 "Int64" (_values: *mut c_void, _size: usize);
    fmi3GetUInt64 "UInt64" (_values: *mut c_void, _size: usize);
    fmi3GetBoolean "Boolean" (_values: *mut c_void, _size: usize);
    fmi3GetString "String" (_values: *mut c_void, _size: usize);
    fmi3GetBinary "Binary" (_sizes: *mut usize, _values: *mut c_void, _size: usize);
    fmi3GetClock "Clock" (_values: *mut c_void);
    fmi3SetFloat32 "Float32" (_values: *const c_void, _size: usize);
    fmi3SetInt8 "Int8" (_values: *const c_void, _size: usize);
    fmi3SetUInt8 "UInt8" (_values: *const c_void, _size: usize);
    fmi3SetInt16 "Int16" (_values: *const c_void, _size: usize);
    fmi3SetUInt16 "UInt16" (_values: *const c_void, _size: usize);
    fmi3SetInt32 "Int32" (_values: *const c_void, _size: usize);
    fmi3SetUInt32 "UInt32" (_values: *const c_void, _size: usize);
    fmi3SetInt64 "Int64" (_values: *const c_void, _size: usize);
    fmi3SetUInt64 "UInt64" (_values: *const c_void, _size: usize);
    fmi3SetBoolean "Boolean" (_values: *const c_void, _size: usize);
    fmi3SetString "String" (_values: *const c_void, _size: usize);
    fmi3SetBinary "Binary" (_sizes: *const usize, _values: *const c_void, _size: usize);
    fmi3SetClock "Clock" (_values: *const c_void);
    fmi3GetIntervalDecimal "Clock" (_intervals: *mut f64, _qualifiers: *mut c_void);
    fmi3GetIntervalFraction "Clock"
        (_counters: *mut u64, _resolutions: *mut u64, _qualifiers: *mut c_void);
    fmi3GetShiftDecimal "Clock" (_shifts: *mut f64);
    fmi3GetShiftFraction "Clock" (_counters: *mut u64, _resolutions: *mut u64);
    fmi3SetIntervalDecimal "Clock" (_intervals: *const f64);
    fmi3SetIntervalFraction "Clock" (_counters: *const u64, _resolutions: *const u64);
    fmi3SetShiftDecimal "Clock" (_shifts: *const f64);
    fmi3SetShiftFraction "Clock" (_counters: *const u64, _resolutions: *const u64);
}
