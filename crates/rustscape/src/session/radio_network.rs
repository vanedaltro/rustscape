//! Networks with everything that follows from them, as all languages have them.

use std::path::Path;

use super::{Outcome, RadioOptions, RadioResult, Simulation};
use crate::Diagnostic;
use crate::rf::{
    Complex, Format, FrequencyUnit, Matrix, Network, NoiseParameters, Parameter, Rational,
    RationalOptions, Stability, Touchstone, Version, WriteOptions,
};

/// The S-parameters of a circuit over frequency, from a simulation, a file or numbers.
///
/// ```
/// use rustscape::rf::WriteOptions;
/// use rustscape::session::RadioNetwork;
///
/// // An attenuator with 6 dB, as a file has it.
/// let file = "# MHz S RI R 50\n1 0 0 0.5 0 0.5 0 0 0\n100 0 0 0.5 0 0.5 0 0 0\n";
/// let pad = RadioNetwork::from_text("pad.s2p", file)?;
/// assert_eq!(pad.ports(), ["1", "2"]);
/// let twice = pad.then(&pad)?;
/// assert!((twice.decibels(2, 1)?[0] + 12.04).abs() < 0.01);
/// assert!(twice.text(&WriteOptions::default())?.contains("# Hz S RI R 50"));
/// # Ok::<(), rustscape::session::Error>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct RadioNetwork {
    ports: Vec<String>,
    touchstone: Touchstone,
    /// What a simulation gave, which knows more than a file.
    result: Option<RadioResult>,
    source: String,
}

/// The noise of a two-port at one frequency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NoiseAt {
    /// The frequency in Hz.
    pub frequency: f64,
    /// The noise parameters.
    pub parameters: NoiseParameters,
}

/// A component for runs over time, as text in Scape.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeModel {
    /// The component.
    pub text: String,
    /// The largest difference between an S-parameter and what the model stands for.
    pub error: f64,
    /// The frequency in Hz where it is.
    pub worst: f64,
    /// The number of its states.
    pub states: usize,
    /// The delay in seconds of each mode of a line. A network has none.
    pub delays: Vec<f64>,
}

/// One of some names, whatever the size of the letters.
fn named<T: Copy>(
    what: &str,
    own: &str,
    all: &[T],
    name: impl Fn(T) -> &'static str,
) -> Result<T, Diagnostic> {
    all.iter().copied().find(|one| name(*one).eq_ignore_ascii_case(own)).ok_or_else(|| {
        let names: Vec<&str> = all.iter().map(|one| name(*one)).collect();
        Diagnostic::error("invalid-argument", format!("there is no {what} `{own}`"))
            .help(format!("choose one of {}", names.join(", ")))
    })
}

/// How to write a Touchstone file, from the names that its rules have: the version `1`
/// or `2`, the parameter `S`, `Y`, `Z`, `H` or `G`, the format `RI`, `MA` or `DB`, and
/// the unit `Hz`, `kHz`, `MHz` or `GHz`. What is not given stays as usual: the first of
/// each.
///
/// # Errors
///
/// Fails for other names.
pub fn write_options(
    version: Option<&str>,
    parameter: Option<&str>,
    format: Option<&str>,
    unit: Option<&str>,
    digits: Option<usize>,
) -> Outcome<WriteOptions> {
    let mut own = WriteOptions { digits, ..WriteOptions::default() };
    if let Some(version) = version {
        let number = |own: Version| if own == Version::One { "1" } else { "2" };
        own.version = named("version", version, &[Version::One, Version::Two], number)?;
    }
    if let Some(name) = parameter {
        own.parameter = named("parameter", name, &Parameter::ALL, Parameter::name)?;
    }
    if let Some(name) = format {
        own.format = named("format", name, &Format::ALL, Format::name)?;
    }
    if let Some(name) = unit {
        own.unit = named("unit of frequency", name, &FrequencyUnit::ALL, FrequencyUnit::name)?;
    }
    if digits.is_some_and(|own| !(1..=17).contains(&own)) {
        let text = "a number has from 1 to 17 digits";
        return Err(Diagnostic::error("invalid-argument", text).into());
    }
    Ok(own)
}

/// The names of ports without a model.
fn numbers(count: usize) -> Vec<String> {
    (1..=count).map(|own| own.to_string()).collect()
}

impl From<Touchstone> for RadioNetwork {
    fn from(touchstone: Touchstone) -> Self {
        let ports = numbers(touchstone.network.ports());
        Self { ports, touchstone, result: None, source: "numbers".to_owned() }
    }
}

impl From<Network> for RadioNetwork {
    fn from(network: Network) -> Self {
        Touchstone::new(network).into()
    }
}

impl RadioNetwork {
    /// A network from matrices of S-, Y-, Z-, H-, G- or ABCD-parameters at frequencies
    /// in Hz that rise, with a reference in ohms for each port.
    ///
    /// # Errors
    ///
    /// Fails for another `kind`, if sizes do not fit or a number is not finite, and if
    /// there are no S-parameters for these numbers.
    pub fn new(
        frequencies: Vec<f64>,
        references: Vec<Complex>,
        kind: &str,
        matrices: Vec<Matrix>,
    ) -> Outcome<Self> {
        let own = match Self::kind(kind)? {
            Some(kind) => kind.network(frequencies, references, matrices)?,
            None => {
                let two = references.try_into().map_err(|_| {
                    Diagnostic::error("invalid-argument", "ABCD-parameters need two references")
                })?;
                Network::from_chains(frequencies, two, &matrices)?
            }
        };
        Ok(own.into())
    }

    /// Reads a [Touchstone] file. The number of ports of an older file is the number in
    /// the ending of its name, as in `filter.s2p`.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read or has a mistake. The message names the line.
    pub fn open(path: impl AsRef<Path>) -> Outcome<Self> {
        let path = path.as_ref();
        let file = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        Ok(Self { source: file, ..Touchstone::open(path)?.into() })
    }

    /// Reads the text of a Touchstone file with a name such as `filter.s2p`, whose
    /// ending says how many ports an older file has.
    ///
    /// # Errors
    ///
    /// Fails if the text has a mistake. The message has the name and the line.
    pub fn from_text(name: &str, text: &str) -> Outcome<Self> {
        let ending = Path::new(name).extension().and_then(|own| own.to_str()).unwrap_or_default();
        let ports = ending
            .to_ascii_lowercase()
            .strip_prefix('s')
            .and_then(|own| own.strip_suffix('p')?.parse().ok())
            .filter(|count: &usize| *count > 0);
        let own = Touchstone::parse(name, text, ports)?;
        Ok(Self { source: name.to_owned(), ..own.into() })
    }

    /// `None` stands for ABCD.
    fn kind(name: &str) -> Outcome<Option<Parameter>> {
        if name.eq_ignore_ascii_case("ABCD") {
            return Ok(None);
        }
        let found = named("parameter", name, &Parameter::ALL, Parameter::name);
        Ok(Some(found.map_err(|error| error.help("choose one of S, Y, Z, H, G, ABCD"))?))
    }

    /// The names of the ports 1, 2 and so on: the components of a model, or numbers.
    #[must_use]
    pub fn ports(&self) -> &[String] {
        &self.ports
    }

    /// The frequencies in Hz.
    #[must_use]
    pub fn frequencies(&self) -> &[f64] {
        self.network().frequencies()
    }

    /// The reference impedance of each port in ohms.
    #[must_use]
    pub fn references(&self) -> &[Complex] {
        self.network().references()
    }

    /// The network itself.
    #[must_use]
    pub fn network(&self) -> &Network {
        &self.touchstone.network
    }

    /// The network as a part of a model has it, with the noise of a two-port.
    #[must_use]
    pub fn touchstone(&self) -> &Touchstone {
        &self.touchstone
    }

    /// What to know about it, such as frequencies that a file does not have.
    #[must_use]
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.touchstone.warnings
    }

    /// The comments of the file that it came from.
    #[must_use]
    pub fn comments(&self) -> &[String] {
        &self.touchstone.comments
    }

    /// The matrices of one kind at each frequency: `S`, `Y`, `Z`, `H`, `G` or `ABCD`.
    ///
    /// # Errors
    ///
    /// Fails for another name, and where the network has no such matrix.
    pub fn matrices(&self, kind: &str) -> Outcome<Vec<Matrix>> {
        Ok(match Self::kind(kind)? {
            Some(kind) => kind.matrices(self.network())?,
            None => self.network().chains()?,
        })
    }

    /// Checks the numbers of ports, which count from 1.
    fn way(&self, to: usize, from: usize) -> Outcome<()> {
        let count = self.ports.len();
        match [to, from].into_iter().find(|own| !(1..=count).contains(own)) {
            Some(own) => {
                let text = format!("there is no port {own}; the last one is {count}");
                Err(Diagnostic::error("unknown-name", text).into())
            }
            None => Ok(()),
        }
    }

    /// One element of the matrices of a kind at every frequency, such as `S(2, 1)`: the
    /// wave that leaves port 2 for one into port 1.
    ///
    /// # Errors
    ///
    /// Fails like [`matrices`](Self::matrices), and if there is no such port.
    pub fn element(&self, kind: &str, to: usize, from: usize) -> Outcome<Vec<Complex>> {
        self.way(to, from)?;
        let all = self.matrices(kind)?;
        Ok(all.iter().filter_map(|own| own.get(to - 1, from - 1)).collect())
    }

    /// The size of an S-parameter in decibels at every frequency.
    ///
    /// # Errors
    ///
    /// Fails if there is no such port.
    pub fn decibels(&self, to: usize, from: usize) -> Outcome<Vec<f64>> {
        self.way(to, from)?;
        Ok(self.network().decibels(to, from))
    }

    /// The delay of a group of waves in seconds at every frequency. If a simulation was
    /// asked for group delays, they come from solutions close to each frequency, and
    /// otherwise from the slope between neighbouring frequencies.
    ///
    /// # Errors
    ///
    /// Fails if there is no such port, or if there is only one frequency.
    pub fn group_delay(&self, to: usize, from: usize) -> Outcome<Vec<f64>> {
        self.way(to, from)?;
        let exact = self.result.as_ref().map(|own| own.group_delay(to, from)).unwrap_or_default();
        if !exact.is_empty() {
            return Ok(exact);
        }
        let own = self.network().group_delay(to, from);
        if own.is_empty() && !self.frequencies().is_empty() {
            let text = "a group delay needs two frequencies or more";
            return Err(Diagnostic::error("invalid-request", text)
                .help("a simulation computes it at single frequencies if it is asked to")
                .into());
        }
        Ok(own)
    }

    /// The largest factor between waves that go out and that come in, at every
    /// frequency. Above one, the network gives out power.
    #[must_use]
    pub fn largest_gains(&self) -> Vec<f64> {
        self.network().largest_gains()
    }

    /// The stability and the largest gains of a two-port at every frequency.
    ///
    /// # Errors
    ///
    /// Fails for other numbers of ports.
    pub fn stability(&self) -> Outcome<Vec<Stability>> {
        Ok(self.network().stability()?)
    }

    /// Whether it has noise data.
    #[must_use]
    pub fn has_noise(&self) -> bool {
        let computed = self.result.as_ref().is_some_and(|own| !own.noise_waves.is_empty());
        computed || !self.touchstone.noise.is_empty()
    }

    /// The noise parameters from a port to another: at every frequency for a
    /// simulation, and at those of its noise data for a file.
    ///
    /// # Errors
    ///
    /// Fails if there are no such ports or no noise data, or if nothing passes. A file
    /// has noise from port 1 to port 2 only.
    pub fn noise(&self, to: usize, from: usize) -> Outcome<Vec<NoiseAt>> {
        self.way(to, from)?;
        let one = |(frequency, parameters)| NoiseAt { frequency, parameters };
        if let Some(own) = &self.result {
            let found = own.noise_between(to, from)?;
            return Ok(self.frequencies().iter().copied().zip(found).map(one).collect());
        }
        if self.touchstone.noise.is_empty() || (to, from) != (2, 1) {
            let text = format!("there is no noise data from port {from} to port {to}");
            return Err(Diagnostic::error("no-noise-data", text).into());
        }
        Ok(self.touchstone.noise.iter().copied().map(one).collect())
    }

    /// The same circuit for other references in ohms, with the noise of a two-port. One
    /// reference counts for all ports. Group delays then follow from neighbouring
    /// frequencies.
    ///
    /// # Errors
    ///
    /// Fails if their number does not fit or one has no positive real part.
    pub fn renormalised(&self, references: &[Complex]) -> Outcome<Self> {
        let all = match references {
            [one] => vec![*one; self.ports.len()],
            all => all.to_vec(),
        };
        let mut touchstone = self.touchstone.clone();
        touchstone.network = touchstone.network.renormalised(&all)?;
        for (_, own) in &mut touchstone.noise {
            *own = own.renormalised(all[0]);
        }
        let source = self.source.clone();
        Ok(Self { ports: self.ports.clone(), touchstone, result: None, source })
    }

    /// Two two-ports one after the other, without their noise: port 2 of this one is
    /// connected with port 1 of the next. For the noise of a chain, let a simulation
    /// have both as parts.
    ///
    /// # Errors
    ///
    /// Fails for other numbers of ports, if the frequencies differ, or if both together
    /// have no answer.
    pub fn then(&self, next: &Self) -> Outcome<Self> {
        Ok(self.network().then(next.network())?.into())
    }

    /// The text of a Touchstone file, with the noise of a two-port.
    ///
    /// # Errors
    ///
    /// Fails if a file of this version cannot express the network. Neither has complex
    /// references, and version 1 has the same for all ports.
    pub fn text(&self, options: &WriteOptions) -> Outcome<String> {
        Ok(self.touchstone.text(options)?)
    }

    /// Writes a Touchstone file. Its name should end in `.sNp`, where `N` is the number
    /// of ports.
    ///
    /// # Errors
    ///
    /// Fails like [`text`](Self::text), if the ending names another number of ports, or
    /// if the file cannot be written.
    pub fn save(&self, path: impl AsRef<Path>, options: &WriteOptions) -> Outcome<()> {
        Ok(self.touchstone.save(path, options)?)
    }

    /// A component `name` for runs over time. It is causal and never gives out more
    /// energy than it got.
    ///
    /// # Errors
    ///
    /// Fails if the network gives out power itself, if no model is close enough, or if a
    /// component cannot have this name.
    pub fn over_time(&self, name: &str, options: &RationalOptions) -> Outcome<TimeModel> {
        let own = Rational::new(self.network(), options)?;
        Ok(TimeModel {
            text: own.text(name, &self.source)?,
            error: own.error,
            worst: own.worst,
            states: own.states(),
            delays: Vec::new(),
        })
    }

    /// Adds what is to know, and where it came from.
    pub(super) fn with(mut self, source: &str, warnings: Vec<Diagnostic>) -> Self {
        source.clone_into(&mut self.source);
        self.touchstone.warnings = warnings;
        self
    }
}

impl From<RadioResult> for RadioNetwork {
    fn from(result: RadioResult) -> Self {
        let mut touchstone = Touchstone::new(result.network.clone());
        let mut warnings = result.warnings.clone();
        // A network has S-parameters also if there is no noise parameter for it.
        match result.touchstone() {
            Ok(own) => touchstone.noise = own.noise,
            Err(error) => {
                let text = format!("there are no noise parameters: {}", error.message());
                warnings.push(Diagnostic::warning("no-noise-data", text));
            }
        }
        touchstone.warnings = warnings;
        let source = "an analysis of a model".to_owned();
        Self { ports: result.ports.clone(), touchstone, result: Some(result), source }
    }
}

impl Simulation {
    /// The network between the ports of the model for small changes around the present
    /// values. This is [`s_parameters`](Self::s_parameters) for those who want to go on
    /// with the result.
    ///
    /// # Errors
    ///
    /// Fails like [`s_parameters`](Self::s_parameters).
    pub fn radio_network(
        &self,
        frequencies: &[f64],
        options: &RadioOptions,
    ) -> Outcome<RadioNetwork> {
        Ok(self.s_parameters(frequencies, options)?.into())
    }
}
