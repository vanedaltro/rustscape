//! Radio circuits: S-parameters, stability and noise.
//!
//! `docs/radio.md` explains them. Ports count from 1, and `to` and `from` are ports: the
//! element 2, 1 of the S-parameters is the wave that leaves port 2 for one into port 1.

use std::ffi::CString;

use rustscape::rf::{Beyond, Complex, Matrix, RationalOptions, Stability};
use rustscape::session::{
    NoiseAt, Outcome, RadioFile, RadioNetwork, RadioOptions, TimeModel, write_options,
};

use crate::foreign::{
    Buffer, Give, In, Items, Letters, Made, Numbers, Out, OutNumbers, OutText, RecordIn, RecordOut,
    Text,
};
use crate::list::{entry, texts};
use crate::message::{Messages, rustscape_messages};
use crate::object::Opaque;
use crate::simulation::{rustscape_simulation, with_simulation};
use crate::status::{c_text, call, invalid, rustscape_status};

/// The S-parameters of a circuit over frequency.
pub struct rustscape_network {
    _private: [u8; 0],
}

/// A network with the names of its ports for C.
#[derive(Debug)]
pub struct Held {
    pub own: RadioNetwork,
    ports: Vec<CString>,
}

impl Held {
    pub fn new(own: RadioNetwork) -> Self {
        let ports = texts(own.ports());
        Self { own, ports }
    }
}

impl Opaque for rustscape_network {
    type Value = Held;
    const NAME: &'static str = "network";
}

/// Complex numbers from their parts. Without imaginary parts, all are real.
pub fn complex(
    real: &Numbers,
    imaginary: &Numbers,
    count: usize,
    what: &str,
) -> Outcome<Vec<Complex>> {
    let real = real.get(count, what)?;
    Ok(match imaginary.optional(count, what)? {
        Some(own) => real.iter().zip(own).map(|(re, im)| Complex::new(*re, *im)).collect(),
        None => real.iter().copied().map(Complex::from).collect(),
    })
}

/// Hands complex numbers over as two lists.
pub fn hand_over(
    found: &[Complex],
    real: &Buffer,
    imaginary: &Buffer,
    capacity: usize,
    count: &Out<usize>,
) -> Outcome<()> {
    let part = |pick: fn(&Complex) -> f64| found.iter().map(pick).collect::<Vec<_>>();
    real.fill(capacity, count, &part(|own| own.re))?;
    imaginary.fill(capacity, count, &part(|own| own.im))
}

/// Reads a Touchstone file. The number of ports of an older file is the number in the
/// ending of its name, as in `filter.s2p`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_open(
    path: Text,
    network: Made<rustscape_network>,
) -> rustscape_status {
    call(|| {
        network.clear("network")?;
        network.put(Held::new(RadioNetwork::open(path.get("path")?)?));
        Ok(())
    })
}

/// Reads the text of a Touchstone file with a name such as `filter.s2p`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_from_text(
    name: Text,
    text: Text,
    network: Made<rustscape_network>,
) -> rustscape_status {
    call(|| {
        network.clear("network")?;
        network.put(Held::new(RadioNetwork::from_text(name.get("name")?, text.get("text")?)?));
        Ok(())
    })
}

/// Makes a network from numbers.
///
/// `frequencies` are `frequency_count` numbers in Hz that rise. The references of the
/// `port_count` ports are in ohms; their imaginary parts can be null. `parameter` is
/// `S`, `Y`, `Z`, `H`, `G` or `ABCD`. The matrices follow each other, each row by row,
/// so both lists have `frequency_count * port_count * port_count` numbers.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_from_matrices(
    frequencies: Numbers,
    frequency_count: usize,
    reference_real: Numbers,
    reference_imaginary: Numbers,
    port_count: usize,
    parameter: Text,
    real: Numbers,
    imaginary: Numbers,
    network: Made<rustscape_network>,
) -> rustscape_status {
    call(|| {
        network.clear("network")?;
        let frequencies = frequencies.get(frequency_count, "frequencies")?;
        let references = complex(&reference_real, &reference_imaginary, port_count, "references")?;
        let each = port_count.checked_mul(port_count).filter(|own| *own > 0);
        let all = each.and_then(|own| own.checked_mul(frequency_count));
        let (Some(each), Some(all)) = (each, all) else {
            return Err(invalid("a network needs from one to a sensible number of ports"));
        };
        let values = complex(&real, &imaginary, all, "matrices")?;
        let matrix = |own: &[Complex]| Matrix::from_rows(port_count, port_count, own.to_vec());
        let matrices = values.chunks_exact(each).filter_map(matrix).collect();
        let kind = parameter.get("parameter")?;
        let own = RadioNetwork::new(frequencies.to_vec(), references, kind, matrices)?;
        network.put(Held::new(own));
        Ok(())
    })
}

/// Releases a network.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_release(network: Give<rustscape_network>) -> rustscape_status {
    call(|| network.release())
}

/// Gives the number of ports.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_port_count(
    network: In<rustscape_network>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(network.get()?.ports.len(), "count"))
}

/// Gives the name of a port: that of a component for a model, and its number otherwise.
/// The port 1 has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_port_name(
    network: In<rustscape_network>,
    index: usize,
    name: OutText,
) -> rustscape_status {
    call(|| name.put(entry(&network.get()?.ports, index, "port")?, "name"))
}

/// Gives the frequencies in Hz.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_frequencies(
    network: In<rustscape_network>,
    frequencies: OutNumbers,
    count: Out<usize>,
) -> rustscape_status {
    call(|| frequencies.put(network.get()?.own.frequencies(), &count, "frequencies"))
}

/// Copies the reference impedances of the ports in ohms.
///
/// `real` and `imaginary` each have room for `capacity` numbers, and `count` gets the
/// number of ports. If both are null, only `count` is written.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_references(
    network: In<rustscape_network>,
    real: Buffer,
    imaginary: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| hand_over(network.get()?.own.references(), &real, &imaginary, capacity, &count))
}

/// Copies one element of the matrices at every frequency, like
/// `rustscape_network_references`. `parameter` is `S`, `Y`, `Z`, `H`, `G` or `ABCD`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_element(
    network: In<rustscape_network>,
    parameter: Text,
    to: usize,
    from: usize,
    real: Buffer,
    imaginary: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| {
        let found = network.get()?.own.element(parameter.get("parameter")?, to, from)?;
        hand_over(&found, &real, &imaginary, capacity, &count)
    })
}

/// Copies the size of an S-parameter in decibels at every frequency. If `decibels` is
/// null, only `count` is written.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_decibels(
    network: In<rustscape_network>,
    to: usize,
    from: usize,
    decibels: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| decibels.fill(capacity, &count, &network.get()?.own.decibels(to, from)?))
}

/// Copies the delay of a group of waves in seconds at every frequency. It is NaN where
/// nothing passes. If a simulation was asked for it, it is exact, and otherwise it
/// follows from neighbouring frequencies.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_group_delay(
    network: In<rustscape_network>,
    to: usize,
    from: usize,
    delays: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| delays.fill(capacity, &count, &network.get()?.own.group_delay(to, from)?))
}

/// Copies the largest factor between waves that go out and that come in, at every
/// frequency. Above 1, the network gives out power.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_largest_gains(
    network: In<rustscape_network>,
    gains: Buffer,
    capacity: usize,
    count: Out<usize>,
) -> rustscape_status {
    call(|| gains.fill(capacity, &count, &network.get()?.own.largest_gains()))
}

/// The stability of a two-port at each frequency.
pub struct rustscape_stability_list {
    _private: [u8; 0],
}

/// What is known at each frequency.
#[derive(Debug)]
pub struct Stable {
    frequencies: Vec<f64>,
    list: Vec<Stability>,
}

impl Opaque for rustscape_stability_list {
    type Value = Stable;
    const NAME: &'static str = "list about stability";
}

/// The stability and the largest gains at one frequency. Set `size` before asking for
/// it. Gains are ratios of powers.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_stability {
    /// The size of this struct.
    pub size: usize,
    /// The frequency in Hz.
    pub frequency: f64,
    /// The factor K of Rollett.
    pub k: f64,
    /// The size of the determinant of the S-parameters.
    pub delta: f64,
    /// The factor mu for loads at port 2. If it is above 1, no passive parts at the ports
    /// can cause oscillation at this frequency.
    pub mu: f64,
    /// The same for sources at port 1.
    pub mu_source: f64,
    /// The largest gain with both ports matched, or NaN if `mu` is not above 1.
    pub available_gain: f64,
    /// `|S21/S12|`, which is infinite if nothing comes back.
    pub stable_gain: f64,
}

/// Computes the stability of a two-port at every frequency.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_list_stability(
    network: In<rustscape_network>,
    stability: Made<rustscape_stability_list>,
) -> rustscape_status {
    call(|| {
        stability.clear("stability")?;
        let own = network.get()?;
        let list = own.own.stability()?;
        stability.put(Stable { frequencies: own.own.frequencies().to_vec(), list });
        Ok(())
    })
}

/// Gives the number of frequencies.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_stability_list_count(
    stability: In<rustscape_stability_list>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(stability.get()?.list.len(), "count"))
}

/// Gives what is known at a frequency. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_stability_list_get(
    stability: In<rustscape_stability_list>,
    index: usize,
    point: RecordOut<rustscape_stability>,
) -> rustscape_status {
    call(|| {
        let all = stability.get()?;
        let own = entry(&all.list, index, "frequency")?;
        let parts = rustscape_stability {
            size: 0,
            frequency: *entry(&all.frequencies, index, "frequency")?,
            k: own.k,
            delta: own.delta,
            mu: own.mu,
            mu_source: own.mu_source,
            available_gain: own.available_gain.unwrap_or(f64::NAN),
            stable_gain: own.stable_gain,
        };
        point.put(&parts, "point")
    })
}

/// Releases a list about stability.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_stability_list_release(
    stability: Give<rustscape_stability_list>,
) -> rustscape_status {
    call(|| stability.release())
}

/// The noise parameters at each frequency.
pub struct rustscape_noise_list {
    _private: [u8; 0],
}

impl Opaque for rustscape_noise_list {
    type Value = Vec<NoiseAt>;
    const NAME: &'static str = "list of noise parameters";
}

/// The noise that a two-port adds at one frequency, for a source with 290 K. Set `size`
/// before asking for it.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_noise_parameters {
    /// The size of this struct.
    pub size: usize,
    /// The frequency in Hz.
    pub frequency: f64,
    /// The noise figure in decibels for a source with the reference of the port.
    pub figure: f64,
    /// The least noise figure of any source in decibels.
    pub minimum_figure: f64,
    /// The least noise factor, as a ratio.
    pub minimum: f64,
    /// The reflection of the source that gives it: the real part.
    pub best_source_real: f64,
    /// The imaginary part.
    pub best_source_imaginary: f64,
    /// The equivalent noise resistance in ohms.
    pub resistance: f64,
}

/// Gives the noise from a port to another: at every frequency for a simulation that was
/// asked for noise, and at those of its noise data for a file.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_list_noise(
    network: In<rustscape_network>,
    to: usize,
    from: usize,
    noise: Made<rustscape_noise_list>,
) -> rustscape_status {
    call(|| {
        noise.clear("noise")?;
        noise.put(network.get()?.own.noise(to, from)?);
        Ok(())
    })
}

/// Gives the number of frequencies.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_noise_list_count(
    noise: In<rustscape_noise_list>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(noise.get()?.len(), "count"))
}

/// Gives the noise at a frequency. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_noise_list_get(
    noise: In<rustscape_noise_list>,
    index: usize,
    point: RecordOut<rustscape_noise_parameters>,
) -> rustscape_status {
    call(|| {
        let all = noise.get()?;
        let NoiseAt { frequency, parameters: own } = entry(&all, index, "frequency")?;
        let parts = rustscape_noise_parameters {
            size: 0,
            frequency: *frequency,
            figure: own.figure(),
            minimum_figure: own.minimum_figure(),
            minimum: own.minimum,
            best_source_real: own.best_source.re,
            best_source_imaginary: own.best_source.im,
            resistance: own.resistance(),
        };
        point.put(&parts, "point")
    })
}

/// Releases a list of noise parameters.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_noise_list_release(
    noise: Give<rustscape_noise_list>,
) -> rustscape_status {
    call(|| noise.release())
}

/// Gives the same circuit for other references in ohms, with the noise of a two-port.
/// One reference counts for all ports. The imaginary parts can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_renormalised(
    network: In<rustscape_network>,
    reference_real: Numbers,
    reference_imaginary: Numbers,
    reference_count: usize,
    result: Made<rustscape_network>,
) -> rustscape_status {
    call(|| {
        result.clear("result")?;
        let references =
            complex(&reference_real, &reference_imaginary, reference_count, "references")?;
        result.put(Held::new(network.get()?.own.renormalised(&references)?));
        Ok(())
    })
}

/// Connects port 2 of a two-port with port 1 of the next one. The result has no noise.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_then(
    network: In<rustscape_network>,
    next: In<rustscape_network>,
    result: Made<rustscape_network>,
) -> rustscape_status {
    call(|| {
        result.clear("result")?;
        result.put(Held::new(network.get()?.own.then(&next.get()?.own)?));
        Ok(())
    })
}

/// Gives what to know about a network, such as frequencies that a file does not have.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_warnings(
    network: In<rustscape_network>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(network.get()?.own.warnings()));
        Ok(())
    })
}

/// How a Touchstone file is written. Null stands for the first of each choice.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_touchstone_options {
    /// The size of this struct.
    pub size: usize,
    /// The version: `1`, with one reference for all ports, or `2`.
    pub version: Text,
    /// What the numbers are: `S`, `Y`, `Z`, `H` or `G`.
    pub parameter: Text,
    /// `RI` for real and imaginary parts, `MA` for size and angle, or `DB` for decibels
    /// and angle.
    pub format: Text,
    /// The unit of the frequencies: `Hz`, `kHz`, `MHz` or `GHz`.
    pub unit: Text,
    /// The number of digits, or 0 for all that a number needs to come back as it was.
    pub digits: usize,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_touchstone_options_init(
    options: RecordOut<rustscape_touchstone_options>,
    size: usize,
) -> rustscape_status {
    let defaults = rustscape_touchstone_options {
        size,
        version: Text::NONE,
        parameter: Text::NONE,
        format: Text::NONE,
        unit: Text::NONE,
        digits: 0,
    };
    call(|| options.begin(&defaults, size, "options"))
}

fn writing(own: RecordIn<rustscape_touchstone_options>) -> Outcome<rustscape::rf::WriteOptions> {
    let Some(own) = own.optional("options")? else {
        return write_options(None, None, None, None, None);
    };
    write_options(
        own.version.optional("version")?,
        own.parameter.optional("parameter")?,
        own.format.optional("format")?,
        own.unit.optional("unit")?,
        (own.digits > 0).then_some(own.digits),
    )
}

/// Copies the text of a Touchstone file, with the noise of a two-port. The options can
/// be null.
///
/// `text` has room for `capacity` bytes, and `length` gets the number of bytes without
/// the zero at the end. If `text` is null, only `length` is written.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_text(
    network: In<rustscape_network>,
    options: RecordIn<rustscape_touchstone_options>,
    text: Letters,
    capacity: usize,
    length: Out<usize>,
) -> rustscape_status {
    call(|| {
        let own = network.get()?.own.text(&writing(options)?)?;
        text.fill(capacity, &length, &c_text(&own))
    })
}

/// Writes a Touchstone file, whose name should end in `.s2p` for two ports. The options
/// can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_save(
    network: In<rustscape_network>,
    path: Text,
    options: RecordIn<rustscape_touchstone_options>,
) -> rustscape_status {
    call(|| network.get()?.own.save(path.get("path")?, &writing(options)?))
}

/// How closely a model over time follows a network.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_time_options {
    /// The size of this struct.
    pub size: usize,
    /// The largest difference that an S-parameter may have. Default: 0.005.
    pub error: f64,
    /// The most poles. Default: 40.
    pub poles: usize,
    /// How far above 1 the largest gain of the network may be, such as by errors of
    /// measurement. Default: 0.001.
    pub gain: f64,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_time_options_init(
    options: RecordOut<rustscape_time_options>,
    size: usize,
) -> rustscape_status {
    let RationalOptions { error, poles, gain } = RationalOptions::default();
    let defaults = rustscape_time_options { size, error, poles, gain };
    call(|| options.begin(&defaults, size, "options"))
}

/// A component for runs over time.
pub struct rustscape_time_model {
    _private: [u8; 0],
}

/// A component with its text for C.
#[derive(Debug)]
pub struct Component {
    text: CString,
    own: TimeModel,
}

impl From<TimeModel> for Component {
    fn from(own: TimeModel) -> Self {
        Self { text: c_text(&own.text), own }
    }
}

impl Opaque for rustscape_time_model {
    type Value = Component;
    const NAME: &'static str = "model over time";
}

/// What to know about a component for runs over time. Set `size` before asking for it.
/// The numbers and the text belong to the model.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_time_model_info {
    /// The size of this struct.
    pub size: usize,
    /// The text of the component in Scape.
    pub text: Text,
    /// The largest difference of an S-parameter from what the model stands for.
    pub error: f64,
    /// The frequency in Hz where it is.
    pub worst: f64,
    /// The number of its states.
    pub states: usize,
    /// The delay of each mode of a line in seconds. A network has none.
    pub delays: Numbers,
    /// How many there are.
    pub delay_count: usize,
}

/// Makes a component with this name for runs over time from a network, which must not
/// give out power. It is causal and never gives out more energy than it got. The options
/// can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_network_over_time(
    network: In<rustscape_network>,
    name: Text,
    options: RecordIn<rustscape_time_options>,
    model: Made<rustscape_time_model>,
) -> rustscape_status {
    call(|| {
        model.clear("model")?;
        let options = options.optional("options")?.map_or_else(RationalOptions::default, |own| {
            RationalOptions { error: own.error, poles: own.poles, gain: own.gain }
        });
        model.put(network.get()?.own.over_time(name.get("name")?, &options)?.into());
        Ok(())
    })
}

/// Gives the text of a component and what to know about it.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_time_model_get(
    model: In<rustscape_time_model>,
    info: RecordOut<rustscape_time_model_info>,
) -> rustscape_status {
    call(|| {
        let model = model.get()?;
        let parts = rustscape_time_model_info {
            size: 0,
            text: Text::of(&model.text),
            error: model.own.error,
            worst: model.own.worst,
            states: model.own.states,
            delays: Numbers::of(&model.own.delays),
            delay_count: model.own.delays.len(),
        };
        info.put(&parts, "info")
    })
}

/// Releases a component for runs over time.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_time_model_release(
    model: Give<rustscape_time_model>,
) -> rustscape_status {
    call(|| model.release())
}

/// A part of a model, such as `rf.two_port`, that does what a network says. This struct
/// will never change.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_radio_file {
    /// The name of the part.
    pub component: Text,
    /// The network, such as from `rustscape_network_open`.
    pub network: In<rustscape_network>,
    /// 1 to take the values at the ends of the network beyond its frequencies, and 0 to
    /// fail there.
    pub hold: i32,
    /// Must be 0.
    pub reserved: i32,
    /// The temperature in K of a passive network without noise data, or 0 for that of the
    /// options.
    pub temperature: f64,
}

/// A part with a temperature of its own. This struct will never change.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_part_temperature {
    /// The name of the part.
    pub component: Text,
    /// Its temperature in K.
    pub temperature: f64,
}

/// How S-parameters are computed. `rustscape_radio_options_init` sets the defaults.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_radio_options {
    /// The size of this struct.
    pub size: usize,
    /// Parts that do what a network says.
    pub files: Items<rustscape_radio_file>,
    /// How many there are.
    pub file_count: usize,
    /// 1 to compute noise too. Default: 0.
    pub noise: i32,
    /// 1 to compute exact group delays too. Default: 0.
    pub group_delay: i32,
    /// The temperature of parts with losses in K. Default: 290.
    pub temperature: f64,
    /// Parts with a temperature of their own.
    pub temperatures: Items<rustscape_part_temperature>,
    /// How many there are.
    pub temperature_count: usize,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_radio_options_init(
    options: RecordOut<rustscape_radio_options>,
    size: usize,
) -> rustscape_status {
    let defaults = rustscape_radio_options {
        size,
        files: Items::NONE,
        file_count: 0,
        noise: 0,
        group_delay: 0,
        temperature: RadioOptions::default().temperature,
        temperatures: Items::NONE,
        temperature_count: 0,
    };
    call(|| options.begin(&defaults, size, "options"))
}

fn file(own: &rustscape_radio_file) -> Outcome<RadioFile> {
    let touchstone = own.network.get()?.own.touchstone().clone();
    let mut file = RadioFile::new(own.component.get("component")?, touchstone);
    if own.hold != 0 {
        file.beyond = Beyond::Hold;
    }
    file.temperature = (own.temperature != 0.0).then_some(own.temperature);
    Ok(file)
}

fn options(own: RecordIn<rustscape_radio_options>) -> Outcome<RadioOptions> {
    let Some(own) = own.optional("options")? else { return Ok(RadioOptions::default()) };
    let files = own.files.get(own.file_count, "files")?;
    let temperatures = own.temperatures.get(own.temperature_count, "temperatures")?;
    let pair = |own: &rustscape_part_temperature| -> Outcome<(String, f64)> {
        Ok((own.component.get("component")?.to_owned(), own.temperature))
    };
    Ok(RadioOptions {
        files: files.iter().map(file).collect::<Outcome<_>>()?,
        noise: own.noise != 0,
        temperature: own.temperature,
        temperatures: temperatures.iter().map(pair).collect::<Outcome<_>>()?,
        group_delay: own.group_delay != 0,
    })
}

/// Computes the network between the ports of a model for small changes around the
/// present values, at `count` frequencies in Hz that rise. A port is a component
/// `rf.port` of the package `rf`, or another one with the parameters `port_number` and
/// `R`. The options can be null.
///
/// Ask the simulation that `rustscape_simulation_operating_point` gives.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_simulation_s_parameters(
    simulation: In<rustscape_simulation>,
    frequencies: Numbers,
    count: usize,
    options: RecordIn<rustscape_radio_options>,
    network: Made<rustscape_network>,
) -> rustscape_status {
    call(|| {
        network.clear("network")?;
        let frequencies = frequencies.get(count, "frequencies")?;
        let options = self::options(options)?;
        let found = with_simulation(simulation, |run| run.radio_network(frequencies, &options))?;
        network.put(Held::new(found));
        Ok(())
    })
}
