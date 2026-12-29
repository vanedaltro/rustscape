//! States that repeat, by harmonic balance.
//!
//! `docs/periodic.md` explains them. Amplitudes are peak values: a variable is the sum of
//! the real parts of `X exp(j 2 pi f t)`, so a cosine has the phase 0. The product `a`,
//! `b` of two tones lies at `a f1 + b f2`; with one tone, `a` is the harmonic and `b` is
//! 0. The product 0, 0 is the mean.

use std::ffi::CString;
use std::sync::{Mutex, PoisonError};

use rustscape::session::{Outcome, SteadyDrive, SteadyRequest, SteadyShare, SteadyState};

use crate::foreign::{
    Buffer, Give, In, Items, Letters, Made, Numbers, Out, OutNumbers, RecordIn, RecordOut, Text,
};
use crate::list::{entry, rustscape_names, texts};
use crate::message::{Messages, rustscape_messages};
use crate::network::hand_over;
use crate::object::Opaque;
use crate::simulation::{rustscape_simulation, with_simulation};
use crate::status::{c_text, call, rustscape_status};

/// A wave for an input of the model, `mean + amplitude cos(2 pi frequency t + phase)`.
/// This struct will never change.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_drive {
    /// The name of the input.
    pub input: Text,
    /// The peak amplitude in the SI unit of the input.
    pub amplitude: f64,
    /// The frequency in Hz: that of a tone or of a harmonic of one.
    pub frequency: f64,
    /// The phase in radians.
    pub phase: f64,
    /// The mean in the SI unit of the input.
    pub mean: f64,
}

/// Which state to look for. `rustscape_periodic_request_init` sets the defaults.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_periodic_request {
    /// The size of this struct.
    pub size: usize,
    /// One frequency in Hz or two with which the sources repeat. For an oscillator, a
    /// guess.
    pub tones: Numbers,
    /// How many there are.
    pub tone_count: usize,
    /// The highest harmonic to keep, for all tones or for each. Default: none, for 20
    /// with one tone and 7 with two.
    pub harmonics: Items<u32>,
    /// How many numbers of harmonics there are.
    pub harmonic_count: usize,
    /// Waves for inputs of the model. Several for one input are added.
    pub drives: Items<rustscape_drive>,
    /// How many there are.
    pub drive_count: usize,
    /// The variable that shows the oscillation of a model that oscillates by itself, or
    /// null.
    pub oscillation: Text,
    /// Of the products of two tones, those with `|a| + |b|` up to this number are kept.
    /// Default: 0, for the highest harmonic.
    pub order: u32,
    /// The most iterations of one attempt. Default: 100.
    pub iterations: u32,
    /// How exact the equations are solved. Default: 1e-9.
    pub tolerance: f64,
    /// Least number of moments in each period at which the equations are evaluated.
    /// Default: 0, for about four for each harmonic.
    pub points: u32,
    /// Must be 0.
    pub reserved: u32,
}

/// Sets the defaults. Pass the size of the struct. The program adds the tones.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_request_init(
    request: RecordOut<rustscape_periodic_request>,
    size: usize,
) -> rustscape_status {
    let own = SteadyRequest::new(&[]);
    let defaults = rustscape_periodic_request {
        size,
        tones: Numbers::NONE,
        tone_count: 0,
        harmonics: Items::NONE,
        harmonic_count: 0,
        drives: Items::NONE,
        drive_count: 0,
        oscillation: Text::NONE,
        order: 0,
        iterations: own.iterations,
        tolerance: own.tolerance,
        points: 0,
        reserved: 0,
    };
    call(|| request.begin(&defaults, size, "request"))
}

fn request(own: RecordIn<rustscape_periodic_request>) -> Outcome<SteadyRequest> {
    let own = own.get("request")?;
    let drive = |own: &rustscape_drive| -> Outcome<SteadyDrive> {
        Ok(SteadyDrive {
            input: own.input.get("input")?.to_owned(),
            amplitude: own.amplitude,
            frequency: own.frequency,
            phase: own.phase,
            mean: own.mean,
        })
    };
    let drives = own.drives.get(own.drive_count, "drives")?;
    Ok(SteadyRequest {
        tones: own.tones.get(own.tone_count, "tones")?.to_vec(),
        harmonics: own.harmonics.get(own.harmonic_count, "harmonics")?.to_vec(),
        order: (own.order > 0).then_some(own.order),
        oscillation: own.oscillation.optional("oscillation")?.map(str::to_owned),
        drives: drives.iter().map(drive).collect::<Outcome<_>>()?,
        tolerance: own.tolerance,
        iterations: own.iterations,
        points: (own.points > 0).then_some(own.points),
    })
}

/// A state that repeats. It is a solution of the equations. There can be others, and it
/// is not known whether a real system would stay in this one.
pub struct rustscape_periodic_state {
    _private: [u8; 0],
}

/// A state with what it has for C.
#[derive(Debug)]
pub struct Held {
    own: SteadyState,
    tones: Vec<f64>,
    products: Vec<([i32; 2], f64)>,
    /// Names of variables that answers point to. They stay as long as the state.
    names: Mutex<Vec<CString>>,
}

impl Held {
    /// A share for C.
    fn share(&self, own: Option<&SteadyShare>) -> (f64, Text) {
        let Some(own) = own else { return (f64::NAN, Text::NONE) };
        if own.variable.is_empty() {
            return (own.value, Text::NONE);
        }
        let mut names = self.names.lock().unwrap_or_else(PoisonError::into_inner);
        let name = c_text(&own.variable);
        // The letters stay where they are when the list grows.
        let place = names.iter().position(|own| *own == name).unwrap_or_else(|| {
            names.push(name);
            names.len() - 1
        });
        (own.value, Text::of(&names[place]))
    }
}

impl Opaque for rustscape_periodic_state {
    type Value = Held;
    const NAME: &'static str = "periodic state";
}

/// Finds a state that repeats, with the present inputs and parameters of a simulation,
/// which stays as it is.
///
/// Fails with the code `no-periodic-form` if the model has a part that the method cannot
/// take, with `no-periodic-state` if none was found, and with `not-in-this-build` if the
/// library was built without it.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_periodic_state(
    simulation: In<rustscape_simulation>,
    request: RecordIn<rustscape_periodic_request>,
    state: Made<rustscape_periodic_state>,
) -> rustscape_status {
    call(|| {
        state.clear("state")?;
        let request = self::request(request)?;
        let own = with_simulation(simulation, |run| run.steady_state(&request))?;
        let (tones, products) = (own.tones(), own.products());
        state.put(Held { own, tones, products, names: Mutex::default() });
        Ok(())
    })
}

/// Releases a periodic state.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_state_release(
    state: Give<rustscape_periodic_state>,
) -> rustscape_status {
    call(|| state.release())
}

/// Gives the frequencies of the tones in Hz. That of an oscillator is the one that was
/// found.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_state_tones(
    state: In<rustscape_periodic_state>,
    tones: OutNumbers,
    count: Out<usize>,
) -> rustscape_status {
    call(|| tones.put(&state.get()?.tones, &count, "tones"))
}

/// Gives the number of products of the tones that were kept.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_state_product_count(
    state: In<rustscape_periodic_state>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(state.get()?.products.len(), "count"))
}

/// Gives a product and its frequency in Hz. Frequencies rise, and the index 0 is the
/// mean. Each of the last three can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_state_product(
    state: In<rustscape_periodic_state>,
    index: usize,
    a: Out<i32>,
    b: Out<i32>,
    frequency: Out<f64>,
) -> rustscape_status {
    call(|| {
        let state = state.get()?;
        let (product, own) = entry(&state.products, index, "product")?;
        a.offer(product[0]);
        b.offer(product[1]);
        frequency.offer(*own);
        Ok(())
    })
}

/// Gives the names of all variables that have a spectrum.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_state_names(
    state: In<rustscape_periodic_state>,
    names: Made<rustscape_names>,
) -> rustscape_status {
    call(|| {
        names.clear("names")?;
        names.put(texts(&state.get()?.own.names()));
        Ok(())
    })
}

/// Copies the SI unit of a variable.
///
/// `unit` has room for `capacity` bytes, and `length` gets the number of bytes without
/// the zero at the end. If `unit` is null, only `length` is written.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_state_unit(
    state: In<rustscape_periodic_state>,
    name: Text,
    unit: Letters,
    capacity: usize,
    length: Out<usize>,
) -> rustscape_status {
    call(|| {
        let own = state.get()?.own.unit(name.get("name")?)?;
        unit.fill(capacity, &length, &c_text(&own))
    })
}

/// Copies the amplitudes of a variable for all products in their order, in a unit or in
/// SI units if it is null.
///
/// `real` and `imaginary` each have room for `capacity` numbers, and `count` gets the
/// number of products. If both are null, only `count` is written.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_state_spectrum(
    state: In<rustscape_periodic_state>,
    name: Text,
    unit: Text,
    real: Buffer,
    imaginary: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| {
        let found = state.get()?.own.spectrum(name.get("name")?, unit.optional("unit")?)?;
        let amplitudes: Vec<_> = found.iter().map(|own| own.amplitude).collect();
        hand_over(&amplitudes, &real, &imaginary, capacity, &count)
    })
}

/// Gives the amplitude of the product `a`, `b` in a variable. Each of the last two can be
/// null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_state_amplitude(
    state: In<rustscape_periodic_state>,
    name: Text,
    a: i32,
    b: i32,
    unit: Text,
    real: Out<f64>,
    imaginary: Out<f64>,
) -> rustscape_status {
    call(|| {
        let (name, unit) = (name.get("name")?, unit.optional("unit")?);
        let found = state.get()?.own.amplitude(name, [a, b], unit)?;
        real.offer(found.re);
        imaginary.offer(found.im);
        Ok(())
    })
}

/// Gives the value of a variable at a time in seconds.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_state_value(
    state: In<rustscape_periodic_state>,
    name: Text,
    time: f64,
    unit: Text,
    value: Out<f64>,
) -> rustscape_status {
    call(|| {
        let (name, unit) = (name.get("name")?, unit.optional("unit")?);
        value.put(state.get()?.own.value(name, time, unit)?, "value")
    })
}

/// Copies a variable over one period of the slowest tone. `times` and `values` each have
/// room for `points` numbers, or are null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_state_waveform(
    state: In<rustscape_periodic_state>,
    name: Text,
    unit: Text,
    points: u32,
    times: Buffer,
    values: Buffer,
) -> rustscape_status {
    call(|| {
        let (name, unit) = (name.get("name")?, unit.optional("unit")?);
        let found = state.get()?.own.waveform(name, points, unit)?;
        times.offer(&found.0);
        values.offer(&found.1);
        Ok(())
    })
}

/// Copies the mean power of a voltage and a current, or of any other pair whose product
/// is a power, for all products in their order, in SI units.
///
/// `power` has room for `capacity` numbers, and `count` gets the number of products. If
/// `power` is null, only `count` is written.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_state_power(
    state: In<rustscape_periodic_state>,
    across: Text,
    through: Text,
    power: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| {
        let found = state.get()?.own.power(across.get("across")?, through.get("through")?)?;
        let list: Vec<f64> = found.iter().map(|own| own.power).collect();
        power.fill(capacity, &count, &list)
    })
}

/// Gives the amplitude of a product in one variable divided by that of a product in
/// another, in SI units: the gain of an amplifier or of a conversion.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_state_gain(
    state: In<rustscape_periodic_state>,
    output: Text,
    output_a: i32,
    output_b: i32,
    input: Text,
    input_a: i32,
    input_b: i32,
    real: Out<f64>,
    imaginary: Out<f64>,
) -> rustscape_status {
    call(|| {
        let output = (output.get("output")?, [output_a, output_b]);
        let input = (input.get("input")?, [input_a, input_b]);
        let found = state.get()?.own.gain(output, input)?;
        real.offer(found.re);
        imaginary.offer(found.im);
        Ok(())
    })
}

/// How well a state was computed. Set `size` before asking for it. Errors are relative to
/// how far a variable moves, and each has the variable where it is, or null. Numbers that
/// are not known are NaN. The texts belong to the state.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_periodic_accuracy {
    /// The size of this struct.
    pub size: usize,
    /// The largest amplitude among the harmonics that were left out.
    pub omitted: f64,
    /// Its variable.
    pub omitted_variable: Text,
    /// By how much they would change an amplitude that was kept.
    pub truncation: f64,
    /// Its variable.
    pub truncation_variable: Text,
    /// By how much more moments in a period would change an amplitude.
    pub aliasing: f64,
    /// Its variable.
    pub aliasing_variable: Text,
    /// The amplitude of the highest harmonics that were kept.
    pub highest: f64,
    /// Its variable.
    pub highest_variable: Text,
    /// The largest error of an equation of the model, relative to its terms. 0 if all
    /// hold within the tolerance.
    pub residual: f64,
}

/// Tells how well a state was computed.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_state_accuracy(
    state: In<rustscape_periodic_state>,
    accuracy: RecordOut<rustscape_periodic_accuracy>,
) -> rustscape_status {
    call(|| {
        let state = state.get()?;
        let own = state.own.accuracy();
        let (omitted, omitted_variable) = state.share(own.omitted.as_ref());
        let (truncation, truncation_variable) = state.share(own.truncation.as_ref());
        let (aliasing, aliasing_variable) = state.share(own.aliasing.as_ref());
        let (highest, highest_variable) = state.share(Some(&own.highest));
        let parts = rustscape_periodic_accuracy {
            size: 0,
            omitted,
            omitted_variable,
            truncation,
            truncation_variable,
            aliasing,
            aliasing_variable,
            highest,
            highest_variable,
            residual: own.residual,
        };
        accuracy.put(&parts, "accuracy")
    })
}

/// Gives what may be wrong with a state.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_periodic_state_warnings(
    state: In<rustscape_periodic_state>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(&state.get()?.own.warnings()));
        Ok(())
    })
}

/// How far a run over time moved away from a periodic state, relative to how far each
/// variable moves. Set `size` before asking for it. The texts belong to the state.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_followed {
    /// The size of this struct.
    pub size: usize,
    /// The largest difference in the first period.
    pub first: f64,
    /// The variable that has it, or null if there is none.
    pub first_variable: Text,
    /// The largest difference in the last period.
    pub last: f64,
    /// The variable that has it, or null if there is none.
    pub last_variable: Text,
}

/// Runs the model over time from a state for some periods. If the difference grows, a
/// real system would leave the state. The simulation stays as it is.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_follow_periodic(
    simulation: In<rustscape_simulation>,
    state: In<rustscape_periodic_state>,
    periods: u32,
    followed: RecordOut<rustscape_followed>,
) -> rustscape_status {
    call(|| {
        let state = state.get()?;
        let own = with_simulation(simulation, |run| run.follow_steady(&state.own, periods))?;
        let (first, first_variable) = state.share(Some(&own.first));
        let (last, last_variable) = state.share(Some(&own.last));
        let parts = rustscape_followed { size: 0, first, first_variable, last, last_variable };
        followed.put(&parts, "followed")
    })
}
