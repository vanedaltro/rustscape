//! Functions that the standard wants to exist, for abilities that the
//! description of these units does not claim.

use std::ffi::c_void;

use rustscape_fmi::standard::Status;

use crate::table::{Handle, with, wrong};

macro_rules! refused {
    ($($name:ident ($($argument:ident: $type:ty),*);)+) => {$(
        /// For an ability that these units do not have.
        #[unsafe(no_mangle)]
        pub extern "C" fn $name(instance: Handle, $($argument: $type),*) -> Status {
            $(let _ = $argument;)*
            with(instance, |_| {
                let name = stringify!($name);
                Err(wrong(format!("the description does not offer what `{name}` needs")))
            })
        }
    )+};
}

refused! {
    fmi3GetNumberOfVariableDependencies(_reference: u32, _count: *mut usize);
    fmi3GetVariableDependencies(_dependent: u32, _elements: *mut usize, _independents: *mut u32,
        _independent_elements: *mut usize, _kinds: *mut c_void, _count: usize);
    fmi3SerializedFMUStateSize(_state: Handle, _size: *mut usize);
    fmi3SerializeFMUState(_state: Handle, _bytes: *mut u8, _size: usize);
    fmi3DeserializeFMUState(_bytes: *const u8, _size: usize, _state: *mut Handle);
    fmi3GetDirectionalDerivative(_unknowns: *const u32, _unknown_count: usize,
        _knowns: *const u32, _known_count: usize, _seed: *const f64, _seed_count: usize,
        _sensitivity: *mut f64, _sensitivity_count: usize);
    fmi3GetAdjointDerivative(_unknowns: *const u32, _unknown_count: usize,
        _knowns: *const u32, _known_count: usize, _seed: *const f64, _seed_count: usize,
        _sensitivity: *mut f64, _sensitivity_count: usize);
    fmi3EnterConfigurationMode();
    fmi3ExitConfigurationMode();
    fmi3EvaluateDiscreteStates();
    fmi3EnterStepMode();
    fmi3GetOutputDerivatives(_references: *const u32, _reference_count: usize,
        _orders: *const i32, _values: *mut f64, _count: usize);
    fmi3ActivateModelPartition(_clock: u32, _time: f64);
}
