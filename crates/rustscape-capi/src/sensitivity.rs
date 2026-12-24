//! Sensitivities: how outputs depend on parameters.

use rustscape::session::Sensitivities;

use crate::foreign::{Buffer, Give, In, Made, Numbers, Out, RecordOut, Text, Texts};
use crate::list::{channels, entry, matrix, rustscape_channels, rustscape_matrix};
use crate::message::{Messages, rustscape_messages};
use crate::object::Opaque;
use crate::simulation::{rustscape_simulation, with_simulation};
use crate::status::{call, rustscape_status};

/// Outputs at chosen times, and their derivatives by parameters.
pub struct rustscape_sensitivities {
    _private: [u8; 0],
}

impl Opaque for rustscape_sensitivities {
    type Value = Sensitivities;
    const NAME: &'static str = "list of sensitivities";
}

/// Computes how outputs along a run depend on adjustable parameters and inputs.
/// The times are in seconds and must not decrease.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_sensitivities(
    simulation: In<rustscape_simulation>,
    outputs: Texts,
    output_count: usize,
    parameters: Texts,
    parameter_count: usize,
    times: Numbers,
    time_count: usize,
    sensitivities: Made<rustscape_sensitivities>,
) -> rustscape_status {
    call(|| {
        sensitivities.clear("sensitivities")?;
        let outputs = outputs.get(output_count, "outputs")?;
        let parameters = parameters.get(parameter_count, "parameters")?;
        let times = times.get(time_count, "times")?;
        let found =
            with_simulation(simulation, |run| run.sensitivities(&outputs, &parameters, times))?;
        sensitivities.put(found);
        Ok(())
    })
}

/// Gives the outputs in SI units: a row for each time and a column for each
/// output. The numbers belong to the sensitivities.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_sensitivities_values(
    sensitivities: In<rustscape_sensitivities>,
    values: RecordOut<rustscape_matrix>,
) -> rustscape_status {
    call(|| values.put(&matrix(&sensitivities.get()?.values), "values"))
}

/// Gives the derivatives at one of the times: a row for each output and a column
/// for each parameter. The numbers belong to the sensitivities.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_sensitivities_slopes(
    sensitivities: In<rustscape_sensitivities>,
    time_index: usize,
    slopes: RecordOut<rustscape_matrix>,
) -> rustscape_status {
    call(|| {
        let own = sensitivities.get()?;
        slopes.put(&matrix(entry(&own.slopes, time_index, "time")?), "slopes")
    })
}

/// Copies the derivative of an output by a parameter at every time. `slopes` has
/// room for `capacity` numbers, and `count` gets the number of times. If
/// `slopes` is null, only `count` is written.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_sensitivities_of(
    sensitivities: In<rustscape_sensitivities>,
    output: Text,
    parameter: Text,
    slopes: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| {
        let (output, parameter) = (output.get("output")?, parameter.get("parameter")?);
        slopes.fill(capacity, &count, &sensitivities.get()?.of(output, parameter)?)
    })
}

/// Gives the outputs with their units.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_sensitivities_outputs(
    sensitivities: In<rustscape_sensitivities>,
    outputs: Made<rustscape_channels>,
) -> rustscape_status {
    call(|| {
        outputs.clear("outputs")?;
        outputs.put(channels(&sensitivities.get()?.outputs));
        Ok(())
    })
}

/// Gives the parameters with their units.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_sensitivities_parameters(
    sensitivities: In<rustscape_sensitivities>,
    parameters: Made<rustscape_channels>,
) -> rustscape_status {
    call(|| {
        parameters.clear("parameters")?;
        parameters.put(channels(&sensitivities.get()?.parameters));
        Ok(())
    })
}

/// Gives what to know about the derivatives.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_sensitivities_warnings(
    sensitivities: In<rustscape_sensitivities>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(&sensitivities.get()?.warnings));
        Ok(())
    })
}

/// Releases sensitivities.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_sensitivities_release(
    sensitivities: Give<rustscape_sensitivities>,
) -> rustscape_status {
    call(|| sensitivities.release())
}
