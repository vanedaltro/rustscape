//! Lines for radio circuits: cables, and strips on boards from their dimensions.
//!
//! `docs/radio.md` names the formulas and where they hold.

use std::ffi::{CStr, CString};

use rustscape::rf::{LineOptions, Substrate};
use rustscape::session::{LineLosses, RadioLine};

use crate::foreign::{Give, In, Made, Numbers, RecordIn, RecordOut, Text};
use crate::list::entry;
use crate::message::{Messages, rustscape_messages};
use crate::network::{Held, complex, rustscape_network, rustscape_time_model};
use crate::object::Opaque;
use crate::status::{c_text, call, rustscape_status};

/// A line that is the same everywhere along its length.
pub struct rustscape_line {
    _private: [u8; 0],
}

/// A line with the name of its kind for C.
#[derive(Debug)]
pub struct Named {
    own: RadioLine,
    kind: CString,
}

impl From<RadioLine> for Named {
    fn from(own: RadioLine) -> Self {
        Self { kind: c_text(own.kind()), own }
    }
}

impl Opaque for rustscape_line {
    type Value = Named;
    const NAME: &'static str = "line";
}

/// A board with strips. `rustscape_board_init` sets the values that are not given.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_board {
    /// The size of this struct.
    pub size: usize,
    /// The relative permittivity.
    pub permittivity: f64,
    /// The thickness of the board in metres, or the distance of both planes for strip
    /// lines.
    pub height: f64,
    /// The thickness of the metal in metres. Default: 0 for very thin metal.
    pub thickness: f64,
    /// The loss tangent of the board. Default: 0.
    pub loss_tangent: f64,
    /// The conductivity of the metal in S/m. Default: infinite, for no losses.
    pub conductivity: f64,
    /// The roughness of the metal in metres, as its effective value. Default: 0.
    pub roughness: f64,
}

/// Sets a board without losses and with very thin strips. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_board_init(
    board: RecordOut<rustscape_board>,
    size: usize,
    permittivity: f64,
    height: f64,
) -> rustscape_status {
    call(|| {
        let own = Substrate::new(permittivity, height);
        let defaults = rustscape_board {
            size,
            permittivity: own.permittivity,
            height: own.height,
            thickness: own.thickness,
            loss_tangent: own.loss_tangent,
            conductivity: own.conductivity,
            roughness: own.roughness,
        };
        board.begin(&defaults, size, "board")
    })
}

impl rustscape_board {
    fn substrate(&self) -> Substrate {
        Substrate {
            permittivity: self.permittivity,
            height: self.height,
            thickness: self.thickness,
            loss_tangent: self.loss_tangent,
            conductivity: self.conductivity,
            roughness: self.roughness,
        }
    }
}

/// Makes a line on a board from its width in metres.
///
/// `kind` is `microstrip`, `coupled-microstrip`, `stripline`, `coupled-stripline`,
/// `coplanar`, or `coplanar-backed` with a plane below the board. `gap` is that between
/// two strips, or on both sides of a coplanar one, and 0 for single strips.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_line_on_board(
    kind: Text,
    board: RecordIn<rustscape_board>,
    width: f64,
    gap: f64,
    line: Made<rustscape_line>,
) -> rustscape_status {
    call(|| {
        line.clear("line")?;
        let board = board.get("board")?.substrate();
        let gap = (gap != 0.0).then_some(gap);
        line.put(RadioLine::on_board(kind.get("kind")?, &board, width, gap)?.into());
        Ok(())
    })
}

/// Finds the line on a board that has an impedance in ohms at a frequency in Hz: a
/// `microstrip`, a `stripline`, or a `coupled-microstrip` for two impedances, those of
/// the even and the odd mode.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_line_with_impedances(
    kind: Text,
    board: RecordIn<rustscape_board>,
    impedances: Numbers,
    count: usize,
    frequency: f64,
    line: Made<rustscape_line>,
) -> rustscape_status {
    call(|| {
        line.clear("line")?;
        let board = board.get("board")?.substrate();
        let impedances = impedances.get(count, "impedances")?;
        let kind = kind.get("kind")?;
        line.put(RadioLine::with_impedances(kind, &board, impedances, frequency)?.into());
        Ok(())
    })
}

/// The losses of a line that is given by its impedances.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_line_losses {
    /// The size of this struct.
    pub size: usize,
    /// The resistance of each conductor in ohms for each metre. Default: 0.
    pub resistance: f64,
    /// What the skin effect adds, in ohms for each metre and root of a hertz. Default: 0.
    pub skin: f64,
    /// The conductance of each conductor in siemens for each metre. Default: 0.
    pub conductance: f64,
    /// The loss tangent of the dielectric. Default: 0.
    pub loss_tangent: f64,
    /// The frequency in Hz where it has this loss tangent and the permittivity counts.
    /// Default: 1e9.
    pub frequency: f64,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_line_losses_init(
    losses: RecordOut<rustscape_line_losses>,
    size: usize,
) -> rustscape_status {
    let LineLosses { resistance, skin, conductance, loss_tangent, frequency } =
        LineLosses::default();
    let defaults =
        rustscape_line_losses { size, resistance, skin, conductance, loss_tangent, frequency };
    call(|| losses.begin(&defaults, size, "losses"))
}

/// Makes a line from its impedance in ohms and its effective permittivity, or with two
/// conductors from both numbers of the even and then of the odd mode. `count` is 1 or 2,
/// and the losses can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_line_uniform(
    impedances: Numbers,
    permittivities: Numbers,
    count: usize,
    losses: RecordIn<rustscape_line_losses>,
    line: Made<rustscape_line>,
) -> rustscape_status {
    call(|| {
        line.clear("line")?;
        let losses = losses.optional("losses")?.map_or_else(LineLosses::default, |own| {
            let rustscape_line_losses {
                resistance,
                skin,
                conductance,
                loss_tangent,
                frequency,
                ..
            } = own;
            LineLosses { resistance, skin, conductance, loss_tangent, frequency }
        });
        let impedances = impedances.get(count, "impedances")?;
        let permittivities = permittivities.get(count, "permittivities")?;
        line.put(RadioLine::new(impedances, permittivities, &losses)?.into());
        Ok(())
    })
}

/// Releases a line.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_line_release(line: Give<rustscape_line>) -> rustscape_status {
    call(|| line.release())
}

/// What a line is. Set `size` before asking for it. Numbers that it does not have are
/// NaN, and lengths are in metres.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_line_info {
    /// The size of this struct.
    pub size: usize,
    /// Its kind, or `uniform` if it was given by impedances.
    pub kind: Text,
    /// The number of conductors, and of waves that it has.
    pub conductor_count: usize,
    /// The width of a strip.
    pub width: f64,
    /// The gap between two strips, or beside a coplanar one.
    pub gap: f64,
    /// How much longer a microstrip seems that ends open.
    pub open_end: f64,
}

/// Tells what a line is.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_line_get(
    line: In<rustscape_line>,
    info: RecordOut<rustscape_line_info>,
) -> rustscape_status {
    call(|| {
        let line = line.get()?;
        let kind: &CStr = &line.kind;
        let parts = rustscape_line_info {
            size: 0,
            kind: Text::of(kind),
            conductor_count: line.own.conductors(),
            width: line.own.width().unwrap_or(f64::NAN),
            gap: line.own.gap().unwrap_or(f64::NAN),
            open_end: line.own.open_end().unwrap_or(f64::NAN),
        };
        info.put(&parts, "info")
    })
}

/// What a wave on a line does at one frequency. Set `size` before asking for it.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_line_wave {
    /// The size of this struct.
    pub size: usize,
    /// The impedance in ohms, without losses.
    pub impedance: f64,
    /// The effective permittivity.
    pub permittivity: f64,
    /// The attenuation by the metal in nepers for each metre. One neper is 8.686 dB.
    pub conductor: f64,
    /// The attenuation by the dielectric in nepers for each metre.
    pub dielectric: f64,
    /// The length of a wave in metres, infinite at 0 Hz.
    pub wavelength: f64,
}

/// Gives a wave on a line at a frequency in Hz. The index is 0; for two conductors, 0 is
/// the even mode and 1 the odd one.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_line_wave_at(
    line: In<rustscape_line>,
    frequency: f64,
    index: usize,
    wave: RecordOut<rustscape_line_wave>,
) -> rustscape_status {
    call(|| {
        let waves = line.get()?.own.waves(frequency)?;
        let own = entry(&waves, index, "wave")?;
        let parts = rustscape_line_wave {
            size: 0,
            impedance: own.impedance,
            permittivity: own.permittivity,
            conductor: own.conductor,
            dielectric: own.dielectric,
            wavelength: own.wavelength,
        };
        wave.put(&parts, "wave")
    })
}

/// Gives where formulas are used outside of their range, between two frequencies in Hz.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_line_warnings(
    line: In<rustscape_line>,
    lowest: f64,
    highest: f64,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(&line.get()?.own.warnings(lowest, highest)));
        Ok(())
    })
}

/// Computes the S-parameters of a piece with a length in metres. Ports 1 and 2 are the
/// near and the far end of the first conductor, 3 and 4 those of the second.
///
/// There is a reference in ohms for each port, or one for all. The imaginary parts can
/// be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_line_network(
    line: In<rustscape_line>,
    length: f64,
    frequencies: Numbers,
    frequency_count: usize,
    reference_real: Numbers,
    reference_imaginary: Numbers,
    reference_count: usize,
    network: Made<rustscape_network>,
) -> rustscape_status {
    call(|| {
        network.clear("network")?;
        let frequencies = frequencies.get(frequency_count, "frequencies")?;
        let references =
            complex(reference_real, reference_imaginary, reference_count, "references")?;
        network.put(Held::new(line.get()?.own.network(length, frequencies, &references)?));
        Ok(())
    })
}

/// How closely a component for runs over time follows a line.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_line_options {
    /// The size of this struct.
    pub size: usize,
    /// The highest frequency in Hz that matters.
    pub highest: f64,
    /// The frequency in Hz whose impedance and speed a line on a board has over time, or
    /// NaN for the highest one. Default: NaN.
    pub at: f64,
    /// The largest difference that an S-parameter may have. Default: 0.001.
    pub error: f64,
    /// The most poles of each mode. Default: 30.
    pub poles: usize,
}

/// Sets the defaults up to a frequency in Hz. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_line_options_init(
    options: RecordOut<rustscape_line_options>,
    size: usize,
    highest: f64,
) -> rustscape_status {
    let LineOptions { highest, error, poles } = LineOptions::up_to(highest);
    let defaults = rustscape_line_options { size, highest, at: f64::NAN, error, poles };
    call(|| options.begin(&defaults, size, "options"))
}

/// Makes a component with this name for runs over time from a piece with a length in
/// metres.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_line_over_time(
    line: In<rustscape_line>,
    name: Text,
    length: f64,
    options: RecordIn<rustscape_line_options>,
    model: Made<rustscape_time_model>,
) -> rustscape_status {
    call(|| {
        model.clear("model")?;
        let rustscape_line_options { highest, at, error, poles, .. } = options.get("options")?;
        let at = (!at.is_nan()).then_some(at);
        let own = LineOptions { highest, error, poles };
        model.put(line.get()?.own.over_time(name.get("name")?, length, at, &own)?.into());
        Ok(())
    })
}
