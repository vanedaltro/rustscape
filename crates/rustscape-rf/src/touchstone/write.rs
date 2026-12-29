//! Writes Touchstone files.

use std::fmt::Write as _;
use std::path::Path;

use rustscape_ir::Diagnostic;
use rustscape_solve::Complex;

use super::{Format, FrequencyUnit, Parameter, Touchstone, Version};
use crate::matrix::Matrix;
use crate::noise::NoiseParameters;
use crate::unusable;

/// How a file is written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WriteOptions {
    /// The version. The first one has one reference for all ports.
    pub version: Version,
    /// What the numbers are.
    pub parameter: Parameter,
    /// How complex numbers are written. Only real and imaginary parts of
    /// S-parameters come back with the same bits.
    pub format: Format,
    /// The unit of the frequencies.
    pub unit: FrequencyUnit,
    /// The number of digits, or all that a number needs to come back as it was.
    pub digits: Option<usize>,
}

impl WriteOptions {
    fn number(&self, value: f64) -> String {
        // Not `-0`.
        let value = value + 0.0;
        match self.digits {
            Some(digits) => format!("{value:.*e}", digits.clamp(1, 17) - 1),
            None if value == 0.0 || (1e-4..1e6).contains(&value.abs()) => format!("{value}"),
            None => format!("{value:e}"),
        }
    }

    /// A frequency in the unit of the file, with all its digits.
    fn frequency(&self, hertz: f64) -> String {
        let own = format!("{hertz:e}");
        let (digits, power) = own.split_once('e').unwrap_or((&own, "0"));
        let power = power.parse::<i32>().unwrap_or(0) - self.unit.power();
        let moved = format!("{digits}e{power}");
        // The short form, if it is the same number for a reader.
        let short = format!("{}", moved.parse::<f64>().unwrap_or(f64::NAN));
        let back = format!("{short}e{}", self.unit.power()).parse::<f64>();
        if back == Ok(hertz) && short.len() <= 20 { short } else { moved }
    }
}

impl Touchstone {
    /// Writes a file. Its name should end in `.sNp`, where `N` is the number of
    /// ports, since other programs know it only from there.
    ///
    /// # Errors
    ///
    /// Fails like [`text`](Self::text), if the ending names another number of
    /// ports, or if the file cannot be written.
    pub fn save(&self, path: impl AsRef<Path>, options: &WriteOptions) -> Result<(), Diagnostic> {
        let path = path.as_ref();
        let shown = path.display();
        let ending = path.extension().and_then(|own| own.to_str()).unwrap_or_default();
        let ports = self.network.ports();
        if super::ports_of(ending).is_some_and(|own| own != ports) {
            let text = format!("`{shown}` is not a name for a network with {ports} ports");
            return Err(unusable(text).help(format!("its ending should be `.s{ports}p`")));
        }
        std::fs::write(path, self.text(options)?).map_err(|problem| {
            Diagnostic::error("unwritable", format!("cannot write `{shown}`: {problem}"))
        })
    }

    /// The text of a file.
    ///
    /// # Errors
    ///
    /// Fails if the version cannot express the network: neither has complex
    /// references, and the first one has the same for all ports. Fails also if
    /// the network has no parameters of the wanted kind.
    pub fn text(&self, options: &WriteOptions) -> Result<String, Diagnostic> {
        let network = &self.network;
        let ports = network.ports();
        if network.frequencies().is_empty() {
            return Err(unusable("a file needs at least one frequency"));
        }
        if let Some(own) = network.references().iter().find(|own| own.im != 0.0) {
            let text = format!("a Touchstone file cannot have the complex reference {own} ohms");
            return Err(unusable(text).help("change the references with `renormalised` first"));
        }
        let references: Vec<f64> = network.references().iter().map(|own| own.re).collect();
        let resistance = references[0];
        if options.version == Version::One && references.iter().any(|own| *own != resistance) {
            let text = "a file of version 1 has the same reference for all ports";
            return Err(unusable(text).help("choose version 2, or change the references first"));
        }
        if matches!(options.parameter, Parameter::H | Parameter::G) {
            network.need_two()?;
        }
        if !self.noise.is_empty() {
            network.need_two()?;
            self.check_noise()?;
        }
        let matrices = options.parameter.matrices(network)?;
        let mut text = String::new();
        self.head(&mut text, options, &references);
        for (frequency, own) in network.frequencies().iter().zip(&matrices) {
            matrix(&mut text, options, *frequency, own, resistance);
        }
        if !self.noise.is_empty() {
            self.noise(&mut text, options, resistance);
        }
        if options.version == Version::Two {
            text += "[End]\n";
        }
        debug_assert_eq!(matrices.len(), network.frequencies().len());
        debug_assert!(ports > 0);
        Ok(text)
    }

    fn check_noise(&self) -> Result<(), Diagnostic> {
        let rises = self.noise.windows(2).all(|pair| pair[0].0 < pair[1].0);
        let highest = self.network.frequencies().last().copied().unwrap_or(0.0);
        if !rises || self.noise[0].0 > highest {
            let text =
                "the frequencies of the noise must rise and begin within those of the network";
            return Err(unusable(text));
        }
        let finite = self.noise.iter().all(|(_, own)| {
            // The resistance of a file says nothing about a short circuit.
            NoiseParameters::new(own.minimum, own.best_source, own.resistance(), own.reference)
                .is_ok_and(|back| (back.growth - own.growth).abs() <= 1e-3 * own.growth)
        });
        if finite {
            return Ok(());
        }
        Err(unusable("a file cannot have the noise of this two-port")
            .help("its best source is a short circuit, for which files have no number; leave out the noise"))
    }

    fn head(&self, text: &mut String, options: &WriteOptions, references: &[f64]) {
        for own in self.comments.iter().flat_map(|own| own.lines()) {
            let _ = writeln!(text, "! {}", own.replace('\r', " "));
        }
        let two = options.version == Version::Two;
        if two {
            *text += "[Version] 2.0\n";
        }
        let _ = writeln!(
            text,
            "# {} {} {} R {}",
            options.unit.name(),
            options.parameter.name(),
            options.format.name(),
            references[0]
        );
        if !two {
            return;
        }
        let _ = writeln!(text, "[Number of Ports] {}", references.len());
        if references.len() == 2 {
            *text += "[Two-Port Data Order] 12_21\n";
        }
        let _ = writeln!(text, "[Number of Frequencies] {}", self.network.frequencies().len());
        if !self.noise.is_empty() {
            let _ = writeln!(text, "[Number of Noise Frequencies] {}", self.noise.len());
        }
        let list: Vec<String> = references.iter().map(f64::to_string).collect();
        let _ = writeln!(text, "[Reference] {}", list.join(" "));
        *text += "[Network Data]\n";
    }

    fn noise(&self, text: &mut String, options: &WriteOptions, resistance: f64) {
        let two = options.version == Version::Two;
        *text += if two { "[Noise Data]\n" } else { "! Noise parameters\n" };
        for (frequency, own) in &self.noise {
            let own = own.renormalised(Complex::from(resistance));
            let (size, angle) = Format::MagnitudeAngle.write(own.best_source);
            let unit = if two { 1.0 } else { resistance };
            let list = [own.minimum_figure(), size.min(1.0), angle, own.resistance() / unit];
            let list = list.map(|value| options.number(value));
            let _ = writeln!(text, "{} {}", options.frequency(*frequency), list.join(" "));
        }
    }
}

/// The lines for one frequency.
fn matrix(text: &mut String, options: &WriteOptions, frequency: f64, own: &Matrix, r: f64) {
    let ports = own.rows();
    *text += &options.frequency(frequency);
    let pair = |text: &mut String, row: usize, column: usize| {
        let unit = match options.version {
            Version::One => options.parameter.unit(row, column, r),
            Version::Two => 1.0,
        };
        let (a, b) = options.format.write(own[(row, column)] * (1.0 / unit));
        let _ = write!(text, " {} {}", options.number(a), options.number(b));
    };
    if ports == 2 {
        // Version 1 has the way forth before the way back.
        let turned = options.version == Version::One;
        for (i, j) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
            if turned { pair(text, j, i) } else { pair(text, i, j) }
        }
        *text += "\n";
        return;
    }
    for i in 0..ports {
        for j in 0..ports {
            pair(text, i, j);
            if j + 1 < ports && j % 4 == 3 {
                *text += "\n ";
            }
        }
        *text += "\n";
    }
}
