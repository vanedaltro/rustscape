//! Noise, and responses to the sources of a model.
//!
//! Every source of noise acts through the linear model of small changes around
//! the present values of a simulation. `rustscape_simulation_operating_point_for`
//! gives a simulation at rest. Densities are for positive frequencies only, in
//! the square of the SI unit for each hertz.

use std::ffi::CString;

use rustscape::analysis::NoiseSource;
use rustscape::session::Channel;

use crate::foreign::{Buffer, Give, In, Made, Numbers, Out, OutNumbers, RecordOut, Text};
use crate::list::{channels, entry, rustscape_channels};
use crate::object::Opaque;
use crate::simulation::{rustscape_simulation, with_simulation};
use crate::status::{c_text, call, invalid, rustscape_status};

/// Noise at an output, with what each source adds.
pub struct rustscape_noise {
    _private: [u8; 0],
}

#[derive(Debug)]
struct Source {
    component: CString,
    label: CString,
    values: Vec<f64>,
}

/// Noise with its texts for C.
#[derive(Debug)]
pub struct Noise {
    channels: Vec<Channel>,
    density: Vec<f64>,
    input_density: Option<Vec<f64>>,
    sources: Vec<Source>,
}

impl Opaque for rustscape_noise {
    type Value = Noise;
    const NAME: &'static str = "noise";
}

/// Joins the sources with their numbers, of which each has the same count.
fn sources(own: &[NoiseSource], values: &[f64], count: usize) -> Vec<Source> {
    let source = |(position, own): (usize, &NoiseSource)| Source {
        component: c_text(&own.component),
        label: c_text(&own.label),
        values: values.iter().skip(position * count).take(count).copied().collect(),
    };
    own.iter().enumerate().map(source).collect()
}

/// Computes the density of the noise at an output.
///
/// `frequencies` are `count` numbers in Hz. `input` can be null; otherwise it is
/// an input or adjustable parameter, and noise is also referred to that.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_noise(
    simulation: In<rustscape_simulation>,
    output: Text,
    input: Text,
    frequencies: Numbers,
    count: usize,
    noise: Made<rustscape_noise>,
) -> rustscape_status {
    call(|| {
        noise.clear("noise")?;
        let (output, input) = (output.get("output")?, input.optional("input")?);
        let frequencies = frequencies.get(count, "frequencies")?;
        let own = with_simulation(simulation, |run| run.noise(output, input, frequencies))?;
        noise.put(Noise {
            sources: sources(&own.sources, &own.contributions.values, count),
            channels: std::iter::once(own.output).chain(own.input).collect(),
            density: own.density,
            input_density: own.input_density,
        });
        Ok(())
    })
}

/// Adds up the noise at an output between two frequencies in Hz. The lower one
/// can be zero.
///
/// `rms` gets the root of the mean square in the SI unit of the output. `noise`
/// can be null; otherwise it gets the mean square itself in the place of the
/// density, as a list with one number, and what each source adds to it.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_noise_total(
    simulation: In<rustscape_simulation>,
    output: Text,
    lowest: f64,
    highest: f64,
    rms: Out<f64>,
    noise: Made<rustscape_noise>,
) -> rustscape_status {
    call(|| {
        if !noise.is_null() {
            noise.clear("noise")?;
        }
        rms.check("rms")?;
        let output = output.get("output")?;
        let own = with_simulation(simulation, |run| run.noise_total(output, lowest, highest))?;
        rms.offer(own.rms);
        noise.put(Noise {
            sources: sources(&own.sources, &own.powers, 1),
            channels: vec![own.output],
            density: vec![own.power],
            input_density: None,
        });
        Ok(())
    })
}

/// Gives the output, and after it the input if there is one.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_noise_channels(
    noise: In<rustscape_noise>,
    list: Made<rustscape_channels>,
) -> rustscape_status {
    call(|| {
        list.clear("list")?;
        list.put(channels(&noise.get()?.channels));
        Ok(())
    })
}

/// Gives the density of all noise at each frequency. The numbers belong to
/// `noise`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_noise_density(
    noise: In<rustscape_noise>,
    values: OutNumbers,
    count: Out<usize>,
) -> rustscape_status {
    call(|| values.put(&noise.get()?.density, &count, "values"))
}

/// Gives the density at the input that would cause that of the output. It is
/// infinite where the input has no effect. Fails if no input was named.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_noise_input_density(
    noise: In<rustscape_noise>,
    values: OutNumbers,
    count: Out<usize>,
) -> rustscape_status {
    call(|| {
        let own = noise.get()?;
        let found = own.input_density.as_ref();
        let found = found.ok_or_else(|| invalid("this noise was not referred to an input"))?;
        values.put(found, &count, "values")
    })
}

/// A source of noise. Set `size` before asking for it. Texts and numbers belong
/// to `noise`.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_noise_source {
    /// The size of this struct.
    pub size: usize,
    /// The component. Empty for the model itself.
    pub component: Text,
    /// Its label, or the name of the source if it has none. Sources of one
    /// component with the same label count as one.
    pub label: Text,
    /// What it adds to each number of the density.
    pub values: Numbers,
    /// How many there are.
    pub value_count: usize,
}

/// Gives the number of sources.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_noise_source_count(
    noise: In<rustscape_noise>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(noise.get()?.sources.len(), "count"))
}

/// Gives a source. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_noise_get_source(
    noise: In<rustscape_noise>,
    index: usize,
    source: RecordOut<rustscape_noise_source>,
) -> rustscape_status {
    call(|| {
        let own = noise.get()?;
        let own = entry(&own.sources, index, "source")?;
        let parts = rustscape_noise_source {
            size: 0,
            component: Text::of(&own.component),
            label: Text::of(&own.label),
            values: Numbers::of(&own.values),
            value_count: own.values.len(),
        };
        source.put(&parts, "source")
    })
}

/// Releases noise.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_noise_release(noise: Give<rustscape_noise>) -> rustscape_status {
    call(|| noise.release())
}

/// Computes the oscillation of an output that the sources of a program in
/// Verilog-A cause together.
///
/// Only those count that act in the named analysis, as in `ac_stim("ac", 1)`;
/// null stands for `ac`. The lists are those of
/// `rustscape_linear_frequency_response`, with amplitudes in the SI unit of the
/// output instead of ratios.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_stimulated(
    simulation: In<rustscape_simulation>,
    output: Text,
    analysis: Text,
    frequencies: Numbers,
    count: usize,
    real: Buffer,
    imaginary: Buffer,
    gain_db: Buffer,
    phase: Buffer,
) -> rustscape_status {
    call(|| {
        let output = output.get("output")?;
        let analysis = analysis.optional("analysis")?.unwrap_or("ac");
        let frequencies = frequencies.get(count, "frequencies")?;
        let found =
            with_simulation(simulation, |run| run.stimulated(output, analysis, frequencies))?;
        real.offer(&found.real);
        imaginary.offer(&found.imaginary);
        gain_db.offer(&found.gain_db);
        phase.offer(&found.phase);
        Ok(())
    })
}
