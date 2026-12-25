//! Linear models.

use rustscape::session::{Channel, Descriptor, Error, Linear, Outcome, StateSpace};

use crate::foreign::{Buffer, Give, In, Made, Numbers, Out, RecordOut, Text, Texts};
use crate::list::{channels, matrix, rustscape_channels, rustscape_matrix};
use crate::message::{Messages, rustscape_messages};
use crate::object::Opaque;
use crate::simulation::{rustscape_simulation, with_simulation};
use crate::status::{call, invalid, rustscape_status};

/// How small changes of outputs follow small changes of inputs.
pub struct rustscape_linear {
    _private: [u8; 0],
}

impl Opaque for rustscape_linear {
    type Value = Linear;
    const NAME: &'static str = "linear model";
}

/// Makes the linear model of small changes around the present values, from
/// inputs or adjustable parameters to variables.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_linearise(
    simulation: In<rustscape_simulation>,
    inputs: Texts,
    input_count: usize,
    outputs: Texts,
    output_count: usize,
    linear: Made<rustscape_linear>,
) -> rustscape_status {
    call(|| {
        linear.clear("linear")?;
        let inputs = inputs.get(input_count, "inputs")?;
        let outputs = outputs.get(output_count, "outputs")?;
        linear.put(with_simulation(simulation, |run| run.linearise(&inputs, &outputs))?);
        Ok(())
    })
}

/// Gives what to know about the point, such as conditions on their threshold.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_linear_warnings(
    linear: In<rustscape_linear>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(linear.get()?.warnings()));
        Ok(())
    })
}

/// Hands complex numbers over as two lists.
fn pairs(
    found: &[(f64, f64)],
    real: &Buffer,
    imaginary: &Buffer,
    capacity: usize,
    count: &Out<usize>,
) -> Outcome<()> {
    let part = |pick: fn(&(f64, f64)) -> f64| found.iter().map(pick).collect::<Vec<_>>();
    real.fill(capacity, count, &part(|own| own.0))?;
    imaginary.fill(capacity, count, &part(|own| own.1))
}

/// Copies the poles in radians per second.
///
/// `real` and `imaginary` each have room for `capacity` numbers, and `count`
/// gets the number of poles. If both are null, only `count` is written.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_linear_poles(
    linear: In<rustscape_linear>,
    real: Buffer,
    imaginary: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| pairs(&linear.get()?.poles()?, &real, &imaginary, capacity, &count))
}

/// Copies the zeros from an input to an output, like `rustscape_linear_poles`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_linear_zeros(
    linear: In<rustscape_linear>,
    output: Text,
    input: Text,
    real: Buffer,
    imaginary: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| {
        let zeros = linear.get()?.zeros(output.get("output")?, input.get("input")?)?;
        pairs(&zeros, &real, &imaginary, capacity, &count)
    })
}

/// Computes the response of an output to small oscillations of an input.
///
/// `frequencies` are `count` numbers in Hz. The four lists after them each have
/// room for as many numbers, or are null if they are not needed: the real and
/// the imaginary part of the ratio in SI units, its size in decibels, and how
/// far the output is ahead in degrees, without jumps by whole turns.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_linear_frequency_response(
    linear: In<rustscape_linear>,
    output: Text,
    input: Text,
    frequencies: Numbers,
    count: usize,
    real: Buffer,
    imaginary: Buffer,
    gain_db: Buffer,
    phase: Buffer,
) -> rustscape_status {
    call(|| {
        let frequencies = frequencies.get(count, "frequencies")?;
        let (output, input) = (output.get("output")?, input.get("input")?);
        let found = linear.get()?.frequency_response(output, input, frequencies)?;
        real.offer(&found.real);
        imaginary.offer(&found.imaginary);
        gain_db.offer(&found.gain_db);
        phase.offer(&found.phase);
        Ok(())
    })
}

/// Releases a linear model.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_linear_release(linear: Give<rustscape_linear>) -> rustscape_status {
    call(|| linear.release())
}

/// A linear model with as few states as possible, in SI units:
/// `dx/dt = A x + B u` and `y = C x + D u`.
pub struct rustscape_state_space {
    _private: [u8; 0],
}

impl Opaque for rustscape_state_space {
    type Value = StateSpace;
    const NAME: &'static str = "state space";
}

/// Gives the matrices of the smallest form. Fails if there is none, for example
/// because an output needs the rate of change of an input.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_linear_state_space(
    linear: In<rustscape_linear>,
    space: Made<rustscape_state_space>,
) -> rustscape_status {
    call(|| {
        space.clear("space")?;
        space.put(linear.get()?.state_space()?);
        Ok(())
    })
}

fn named(
    space: In<rustscape_state_space>,
    list: &Made<rustscape_channels>,
    pick: fn(&StateSpace) -> &[Channel],
) -> rustscape_status {
    call(|| {
        list.clear("list")?;
        list.put(channels(pick(&*space.get()?)));
        Ok(())
    })
}

/// Gives the names of the states x.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_state_space_states(
    space: In<rustscape_state_space>,
    list: Made<rustscape_channels>,
) -> rustscape_status {
    named(space, &list, |own| &own.states)
}

/// Gives the names of the inputs u.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_state_space_inputs(
    space: In<rustscape_state_space>,
    list: Made<rustscape_channels>,
) -> rustscape_status {
    named(space, &list, |own| &own.inputs)
}

/// Gives the names of the outputs y.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_state_space_outputs(
    space: In<rustscape_state_space>,
    list: Made<rustscape_channels>,
) -> rustscape_status {
    named(space, &list, |own| &own.outputs)
}

/// The matrices of a linear model.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum rustscape_state_matrix {
    /// How states change with states.
    A = 0,
    /// How states change with inputs.
    B = 1,
    /// How outputs depend on states.
    C = 2,
    /// How outputs depend directly on inputs.
    D = 3,
    /// Factors of the rates of change, which only a descriptor form has.
    E = 4,
}

const A: i32 = rustscape_state_matrix::A as i32;
const B: i32 = rustscape_state_matrix::B as i32;
const C: i32 = rustscape_state_matrix::C as i32;
const D: i32 = rustscape_state_matrix::D as i32;
const E: i32 = rustscape_state_matrix::E as i32;

fn no_matrix(which: i32) -> Error {
    invalid(format!("{which} is not one of `rustscape_state_matrix`"))
}

/// Gives a matrix, whose numbers belong to the state space. `which` is one of
/// `rustscape_state_matrix`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_state_space_matrix(
    space: In<rustscape_state_space>,
    which: i32,
    matrix: RecordOut<rustscape_matrix>,
) -> rustscape_status {
    call(|| {
        let own = space.get()?;
        let found = match which {
            A => &own.a,
            B => &own.b,
            C => &own.c,
            D => &own.d,
            E => return Err(invalid("a state space has no matrix E, which would be the identity")),
            _ => return Err(no_matrix(which)),
        };
        matrix.put(&self::matrix(found), "matrix")
    })
}

/// Releases a state space.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_state_space_release(
    space: Give<rustscape_state_space>,
) -> rustscape_status {
    call(|| space.release())
}

/// A linear model with all variables of the equations, in SI units:
/// `E dx/dt = A x + B u` and `y = C x + D u`. It exists also where there is no
/// state space.
pub struct rustscape_descriptor {
    _private: [u8; 0],
}

impl Opaque for rustscape_descriptor {
    type Value = Descriptor;
    const NAME: &'static str = "descriptor form";
}

/// Gives the matrices with all variables of the equations. Fails if a signal is
/// delayed, and above 4000 variables.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_linear_descriptor(
    linear: In<rustscape_linear>,
    descriptor: Made<rustscape_descriptor>,
) -> rustscape_status {
    call(|| {
        descriptor.clear("descriptor")?;
        descriptor.put(linear.get()?.descriptor()?);
        Ok(())
    })
}

/// Gives the names of the variables x.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_descriptor_variables(
    descriptor: In<rustscape_descriptor>,
    list: Made<rustscape_channels>,
) -> rustscape_status {
    call(|| {
        list.clear("list")?;
        list.put(channels(&descriptor.get()?.variables));
        Ok(())
    })
}

/// Gives a matrix, whose numbers belong to the descriptor form. `which` is one of
/// `rustscape_state_matrix`. Inputs and outputs are in the order of the linear
/// model.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_descriptor_matrix(
    descriptor: In<rustscape_descriptor>,
    which: i32,
    matrix: RecordOut<rustscape_matrix>,
) -> rustscape_status {
    call(|| {
        let own = descriptor.get()?;
        let found = match which {
            A => &own.a,
            B => &own.b,
            C => &own.c,
            D => &own.d,
            E => &own.e,
            _ => return Err(no_matrix(which)),
        };
        matrix.put(&self::matrix(found), "matrix")
    })
}

/// Releases a descriptor form.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_descriptor_release(
    descriptor: Give<rustscape_descriptor>,
) -> rustscape_status {
    call(|| descriptor.release())
}

/// Computes frequencies from `from` to `to` in Hz that grow by a constant
/// factor, with about `per_decade` of them for each factor of ten.
///
/// `frequencies` has room for `capacity` numbers, and `count` gets how many
/// there are. If `frequencies` is null, only `count` is written. Fails if the
/// range makes no sense or there would be more than ten million.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_logarithmic(
    from: f64,
    to: f64,
    per_decade: u32,
    frequencies: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| {
        let list = rustscape::session::logarithmic(from, to, per_decade)?;
        frequencies.fill(capacity, &count, &list)
    })
}
