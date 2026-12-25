//! The binary interface, as `docs/references.md` says where it is described.
//!
//! Names are our own, and only what is used has one. A version keeps all
//! fields of the versions before it and adds its own at the end.

use std::ffi::{c_char, c_void};

/// What stands for no node, no offset or the reference node.
pub const NONE: u32 = u32::MAX;

/// The kind of a value, in the lowest bits of its flags.
pub const TYPE: u32 = 3;
pub const REAL: u32 = 0;
pub const WHOLE: u32 = 1;
pub const TEXT: u32 = 2;
/// What a value belongs to, in the highest bits of its flags.
pub const OWNER: u32 = 3 << 30;
pub const OF_MODEL: u32 = 0;
pub const OF_INSTANCE: u32 = 1 << 30;
pub const RESULT: u32 = 2 << 30;

/// How a value is accessed.
pub const SET: u32 = 1;
pub const INSTANCE: u32 = 4;

/// Which parts a slope has, constant or not.
pub const RESISTIVE: u32 = 4;
pub const REACTIVE: u32 = 8;

/// What an evaluation computes.
pub const RESIDUALS: u32 = 1 | 2;
pub const SLOPES: u32 = 4 | 8;
pub const NOISE: u32 = 16;
pub const RESULTS: u32 = 32;
pub const LIMIT: u32 = 256;
/// For which analysis.
pub const FOR_NOISE: u32 = 1024;
pub const FOR_DC: u32 = 2048;
pub const FOR_AC: u32 = 4096;
pub const FOR_TRANSIENT: u32 = 8192;
pub const FOR_START: u32 = 16384;
pub const FOR_STATIC: u32 = 32768;

/// What an evaluation or a setup answers.
pub const FATAL: u32 = 2;
pub const FINISH: u32 = 4;
pub const STOP: u32 = 8;

/// A parameter is outside of its range.
pub const OUT_OF_RANGE: u32 = 1;

/// The level of a message, and whether it could not be written.
pub const LEVEL: u32 = 7;
pub const UNWRITTEN: u32 = 16;

pub const WHITE: u32 = 0;
pub const FLICKER: u32 = 1;
pub const TABLE: u32 = 2;

/// The module reads the time.
pub const READS_TIME: u32 = 1;

type Text = *mut c_char;
pub type Address = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Limiter {
    pub name: Text,
    pub count: u32,
    pub function: *const c_void,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SimulatorValues {
    pub names: *mut Text,
    pub values: *mut f64,
    pub text_names: *mut Text,
    pub texts: *mut Text,
}

#[repr(C)]
pub struct Question {
    pub simulator: SimulatorValues,
    pub time: f64,
    pub unknowns: *mut f64,
    pub states: *mut f64,
    pub next_states: *mut f64,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SetupError {
    pub code: u32,
    pub parameter: u32,
}

#[repr(C)]
pub struct SetupAnswer {
    pub flags: u32,
    pub count: u32,
    pub errors: *mut SetupError,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Pair {
    pub first: u32,
    pub second: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Slope {
    pub nodes: Pair,
    pub reactive_pointer: u32,
    pub flags: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Node {
    pub name: Text,
    pub units: Text,
    pub residual_units: Text,
    pub offsets: [u32; 4],
    /// A `bool` of C, but a byte can have any value.
    pub is_flow: u8,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Value {
    /// The name and then the other names.
    pub names: *mut Text,
    pub others: u32,
    pub description: Text,
    pub units: Text,
    pub flags: u32,
    /// How many elements an array has; zero for a single value.
    pub length: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct NoiseSource {
    pub name: Text,
    pub nodes: Pair,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Delay {
    pub input: u32,
    pub output: u32,
    pub time: u32,
    pub longest: u32,
}

pub type Access = unsafe extern "C" fn(Address, Address, u32, u32) -> Address;
pub type SetupModel =
    unsafe extern "C" fn(Address, Address, *mut SimulatorValues, *mut SetupAnswer);
pub type SetupInstance = unsafe extern "C" fn(
    Address,
    Address,
    Address,
    f64,
    u32,
    *mut SimulatorValues,
    *mut SetupAnswer,
);
pub type Evaluate = unsafe extern "C" fn(Address, Address, Address, *mut Question) -> u32;
pub type LoadNoise = unsafe extern "C" fn(Address, Address, f64, *mut f64);
pub type LoadResidual = unsafe extern "C" fn(Address, Address, *mut f64);
pub type LoadSlopes = unsafe extern "C" fn(Address, Address);
pub type LoadScaledSlopes = unsafe extern "C" fn(Address, Address, f64);
pub type IsGiven = unsafe extern "C" fn(Address, u32) -> u32;
type Unused = *const c_void;

/// One model. Functions that are not called have no type.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Descriptor {
    pub name: Text,
    pub node_count: u32,
    pub terminal_count: u32,
    pub nodes: *const Node,
    pub slope_count: u32,
    pub slopes: *const Slope,
    pub collapsible_count: u32,
    pub collapsible: *const Pair,
    pub collapsed: u32,
    pub noise: *const NoiseSource,
    pub noise_count: u32,
    pub parameter_count: u32,
    pub instance_parameter_count: u32,
    pub result_count: u32,
    pub values: *const Value,
    pub node_mapping: u32,
    pub slope_pointers: u32,
    pub state_count: u32,
    pub state_numbers: u32,
    pub step_bound: u32,
    pub instance_size: u32,
    pub model_size: u32,
    pub access: Option<Access>,
    pub setup_model: Option<SetupModel>,
    pub setup_instance: Option<SetupInstance>,
    pub evaluate: Option<Evaluate>,
    pub load_noise: Option<LoadNoise>,
    pub load_residual_resistive: Option<LoadResidual>,
    pub load_residual_reactive: Option<LoadResidual>,
    pub load_limited: [Unused; 4],
    pub load_slopes_resistive: Option<LoadSlopes>,
    pub load_slopes_reactive: Option<LoadScaledSlopes>,
    pub load_slopes_transient: Unused,
    // Since 0.4.
    pub is_given_in_model: Option<IsGiven>,
    pub is_given_in_instance: Option<IsGiven>,
    pub resistive_count: u32,
    pub reactive_count: u32,
    pub write_slopes: [Unused; 2],
    pub input_count: u32,
    pub inputs: *const Pair,
    pub load_slopes_at: [Unused; 2],
    pub natures: [Unused; 2],
    pub noise_kinds: *const u32,
    pub load_noise_parameters: Unused,
    // Since 0.5.
    pub flags: u32,
    pub delay_count: u32,
    pub delays: *const Delay,
    /// Libraries made while 0.5 was new end before this field.
    pub slope_places: Unused,
}

#[cfg(test)]
mod tests {
    use std::mem::{offset_of, size_of};

    use super::*;

    /// Counted by hand for pointers of 64 bits.
    #[test]
    #[cfg(target_pointer_width = "64")]
    fn has_the_layout_of_the_interface() {
        assert_eq!(size_of::<Limiter>(), 24);
        assert_eq!(size_of::<Question>(), 72);
        assert_eq!(size_of::<SetupAnswer>(), 16);
        assert_eq!(size_of::<Slope>(), 16);
        assert_eq!(size_of::<Node>(), 48);
        assert_eq!(size_of::<Value>(), 40);
        assert_eq!(size_of::<NoiseSource>(), 16);
        assert_eq!(offset_of!(Descriptor, access), 128);
        assert_eq!(offset_of!(Descriptor, is_given_in_model), 240);
        assert_eq!(offset_of!(Descriptor, flags), 344);
        assert_eq!(offset_of!(Descriptor, slope_places), 360);
        assert_eq!(size_of::<Descriptor>(), 368);
    }
}
