//! S-parameters and noise figures of a simulation.

use std::cell::Cell;
use std::collections::BTreeMap;

use super::{Error, Outcome, Simulation};
use crate::Diagnostic;
use crate::analysis::{self, RadioNoise, RadioPart, RadioResponse, RadioWaves};
use crate::rf::{
    Beyond, Complex, Matrix, Network, NoiseParameters, Place, T0, Touchstone, thermal_waves,
};

/// The relative distance of the frequencies from which a group delay follows.
const NEAR: f64 = 1e-6;

/// A component of a model that stands for a network, such as `rf.two_port`.
#[derive(Debug, Clone, PartialEq)]
pub struct RadioFile {
    /// The component. Its port 1 is that of the network, and so on.
    pub component: String,
    /// The network with its noise, such as from [`Touchstone::open`].
    pub touchstone: Touchstone,
    /// What to take for frequencies that the file does not have. Between its
    /// frequencies, real and imaginary parts lie on straight lines.
    pub beyond: Beyond,
    /// The temperature in K of a passive network whose file has no noise. Without
    /// it, the network has that of [`RadioOptions::temperature`].
    pub temperature: Option<f64>,
}

impl RadioFile {
    /// A network with the settings that are usual.
    #[must_use]
    pub fn new(component: impl Into<String>, touchstone: Touchstone) -> Self {
        Self { component: component.into(), touchstone, beyond: Beyond::Refuse, temperature: None }
    }
}

/// How S-parameters are computed.
#[derive(Debug, Clone, PartialEq)]
pub struct RadioOptions {
    /// Networks for components that stand for them.
    pub files: Vec<RadioFile>,
    /// Whether to compute noise too.
    pub noise: bool,
    /// The temperature in K of resistors and other passive parts. That of the
    /// source to which noise figures refer is always 290 K.
    pub temperature: f64,
    /// Parts with a temperature in K of their own, by their names.
    pub temperatures: BTreeMap<String, f64>,
    /// Whether to compute group delays too, for which each frequency is solved
    /// three times.
    pub group_delay: bool,
}

impl Default for RadioOptions {
    fn default() -> Self {
        Self {
            files: Vec::new(),
            noise: false,
            temperature: T0,
            temperatures: BTreeMap::new(),
            group_delay: false,
        }
    }
}

/// The S-parameters between the ports of a model, with its noise.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct RadioResult {
    /// The components that are the ports 1, 2 and so on.
    pub ports: Vec<String>,
    /// The S-parameters, for the references of the ports.
    pub network: Network,
    /// The noise waves that leave the ports at each frequency while none come in,
    /// as the mean of `c(i) conj(c(j))` in W/Hz. It is empty without noise.
    pub noise_waves: Vec<Matrix>,
    /// What to know about the result, such as frequencies that a file does not
    /// have.
    pub warnings: Vec<Diagnostic>,
    delays: Vec<Matrix>,
}

impl RadioResult {
    /// The noise parameters from port 1 to port 2 at every frequency.
    ///
    /// # Errors
    ///
    /// Fails if noise was not computed, there are no such ports, or nothing passes
    /// from one to the other.
    pub fn noise(&self) -> Outcome<Vec<NoiseParameters>> {
        self.noise_between(2, 1)
    }

    /// The noise parameters from a port to another at every frequency. All other
    /// ports have their references, whose own noise does not count.
    ///
    /// # Errors
    ///
    /// Fails like [`noise`](Self::noise).
    pub fn noise_between(&self, to: usize, from: usize) -> Outcome<Vec<NoiseParameters>> {
        let count = self.ports.len();
        if to == from || !(1..=count).contains(&to) || !(1..=count).contains(&from) {
            let text = format!("there is no way from port {from} to port {to}");
            return Err(Diagnostic::error("unknown-name", text).into());
        }
        if self.noise_waves.is_empty() && !self.network.frequencies().is_empty() {
            let own = Diagnostic::error("invalid-request", "noise was not computed");
            return Err(own.help("ask for it in the options").into());
        }
        let places = [from - 1, to - 1];
        let part = |own: &Matrix| {
            let mut small = Matrix::zeros(2, 2);
            for (i, row) in places.iter().enumerate() {
                for (j, column) in places.iter().enumerate() {
                    small[(i, j)] = own[(*row, *column)];
                }
            }
            small
        };
        let reference = self.network.references()[from - 1];
        let mut found = Vec::new();
        let list = self.network.matrices().iter().zip(&self.noise_waves);
        for ((s, waves), frequency) in list.zip(self.network.frequencies()) {
            let own = NoiseParameters::from_waves(&part(s), &part(waves), reference);
            found.push(own.map_err(|error| also(error, &format!("at {frequency} Hz")))?);
        }
        Ok(found)
    }

    /// The delay of a group of waves in seconds at every frequency, from
    /// solutions close to it. It is empty if it was not asked for, and not a
    /// number where nothing passes, or where a file has no other frequency.
    #[must_use]
    pub fn group_delay(&self, to: usize, from: usize) -> Vec<f64> {
        let (Some(row), Some(column)) = (to.checked_sub(1), from.checked_sub(1)) else {
            return Vec::new();
        };
        self.delays.iter().filter_map(|own| own.get(row, column)).map(|own| own.re).collect()
    }

    /// What a Touchstone file is to have, with the noise of a two-port if it was
    /// computed.
    ///
    /// # Errors
    ///
    /// Fails like [`noise`](Self::noise).
    pub fn touchstone(&self) -> Outcome<Touchstone> {
        let mut own = Touchstone::new(self.network.clone());
        if self.ports.len() == 2 && !self.noise_waves.is_empty() {
            let frequencies = self.network.frequencies().iter().copied();
            own.noise = frequencies.zip(self.noise()?).collect();
        }
        Ok(own)
    }
}

/// A number of frequencies in words.
fn frequencies(count: usize) -> String {
    if count == 1 { "one frequency".to_owned() } else { format!("{count} frequencies") }
}

/// Adds a place to a message.
fn also(mut error: Diagnostic, place: &str) -> Diagnostic {
    error.message = format!("{}, {place}", error.message);
    error
}

/// How often a file was asked for frequencies that it does not have.
#[derive(Default)]
struct Asked {
    between: Cell<usize>,
    beyond: Cell<usize>,
}

impl Asked {
    fn count(&self, place: Place) {
        let own = match place {
            Place::Exact => return,
            Place::Between => &self.between,
            Place::Beyond => &self.beyond,
        };
        own.set(own.get() + 1);
    }

    fn warnings(&self, name: &str) -> impl Iterator<Item = Diagnostic> {
        let between = format!(
            "at {}, `{name}` has values on straight lines between those of its file",
            frequencies(self.between.get())
        );
        let beyond = format!(
            "at {} beyond its file, `{name}` has the values of the nearest end",
            frequencies(self.beyond.get())
        );
        [(self.between.get(), between), (self.beyond.get(), beyond)]
            .into_iter()
            .filter(|own| own.0 > 0)
            .map(|own| Diagnostic::warning("between-data", own.1))
    }
}

/// Noise parameters at a frequency, on straight lines between those of a file.
fn noise_at(
    list: &[(f64, NoiseParameters)],
    frequency: f64,
    beyond: Beyond,
) -> Result<(NoiseParameters, Place), Diagnostic> {
    let above = list.partition_point(|own| own.0 < frequency);
    match (above.checked_sub(1).and_then(|k| list.get(k)), list.get(above)) {
        (_, Some((own, parameters))) if *own == frequency => Ok((*parameters, Place::Exact)),
        (Some((low, a)), Some((high, b))) => {
            let part = (frequency - low) / (high - low);
            let mix = |a: f64, b: f64| a + (b - a) * part;
            // A line between numbers of files, which have the resistance.
            let own = NoiseParameters::new(
                mix(a.minimum, b.minimum),
                a.best_source + (b.best_source - a.best_source) * part,
                mix(a.resistance(), b.resistance()),
                a.reference,
            )?;
            Ok((own, Place::Between))
        }
        (Some((_, own)), None) | (None, Some((_, own))) if beyond == Beyond::Hold => {
            Ok((*own, Place::Beyond))
        }
        _ => {
            let text = format!("there is no noise data for {frequency} Hz");
            Err(Diagnostic::error("outside-data", text)
                .help("choose other frequencies, or allow the values at the nearest end"))
        }
    }
}

/// What a file does at a frequency.
fn waves(
    file: &RadioFile,
    noise: Option<f64>,
    asked: &Asked,
    frequency: f64,
) -> Result<RadioWaves, Diagnostic> {
    let name = |error: Diagnostic| also(error, &format!("for `{}`", file.component));
    let own = &file.touchstone;
    let (s, place) = own.network.at(frequency, file.beyond).map_err(name)?;
    asked.count(place);
    let mut waves = RadioWaves { s: s.values().to_vec(), noise: Vec::new() };
    let Some(temperature) = noise else { return Ok(waves) };
    if !own.noise.is_empty() {
        let (own, place) = noise_at(&own.noise, frequency, file.beyond).map_err(name)?;
        asked.count(place);
        let own = own.renormalised(file.touchstone.network.references()[0]);
        waves.noise = own.waves(&s).values().to_vec();
    } else if s.largest_gain() <= 1.0 + 1e-3 {
        waves.noise = thermal_waves(&s, file.temperature.unwrap_or(temperature)).values().to_vec();
    }
    Ok(waves)
}

/// What is to know about the noise of a file.
fn noise_warnings(file: &RadioFile) -> Vec<Diagnostic> {
    let own = &file.touchstone;
    if own.noise.is_empty() && own.network.largest_gains().iter().any(|own| *own > 1.0 + 1e-3) {
        let text = format!(
            "`{}` gives out power and its file has no noise, so it adds none where it does",
            file.component
        );
        return vec![Diagnostic::warning("no-noise-data", text).help("the true noise is higher")];
    }
    let Some((frequency, _)) = own.noise.iter().find(|own| !own.1.is_possible()) else {
        return Vec::new();
    };
    let text = format!(
        "no circuit can have the noise parameters of `{}` at {frequency} Hz",
        file.component
    );
    vec![Diagnostic::warning("impossible-noise", text).help(
        "the least noise factor less one is at most 4 times the noise resistance times the \
         conductance of the best source",
    )]
}

impl Simulation {
    /// The S-parameters between the ports of the model for small changes around
    /// the present values, at frequencies in Hz, and its noise.
    ///
    /// A port is a component `rf.port` of the package `rf`, or any other with the
    /// parameters `port_number`, `R` and possibly `X`, a voltage `v` and a current
    /// `i`. The [waves](crate::rf) are those of Kurokawa. `docs/radio.md` has
    /// examples.
    ///
    /// # Errors
    ///
    /// Fails if the model has no ports, a file does not fit its component or has no
    /// data for a frequency, a response is unbounded, or for the reasons of
    /// [`linearise`](Self::linearise).
    pub fn s_parameters(
        &self,
        frequencies: &[f64],
        options: &RadioOptions,
    ) -> Outcome<RadioResult> {
        for file in &options.files {
            if file.touchstone.network.frequencies().is_empty() {
                let text = format!("the network for `{}` has no frequencies", file.component);
                return Err(Diagnostic::error("invalid-argument", text).into());
            }
            let own = file.temperature.unwrap_or(0.0);
            if !(own >= 0.0 && own.is_finite()) {
                let text = format!("`{}` has a temperature of {own} K", file.component);
                return Err(Diagnostic::error("invalid-argument", text).into());
            }
        }
        if !(options.temperature >= 0.0 && options.temperature.is_finite()) {
            let text = format!("{} K is not a temperature", options.temperature);
            return Err(Diagnostic::error("invalid-argument", text).into());
        }
        let asked: Vec<Asked> = options.files.iter().map(|_| Asked::default()).collect();
        let noise = options.noise.then(|| RadioNoise {
            temperature: options.temperature,
            parts: options.temperatures.clone(),
        });
        let main = self.radio(frequencies, options, noise.as_ref(), &asked)?;
        let mut warnings = main.warnings;
        for (file, asked) in options.files.iter().zip(&asked) {
            warnings.extend(asked.warnings(&file.component));
            if options.noise {
                warnings.extend(noise_warnings(file));
            }
        }
        let count = main.ports.len();
        let matrix = |own: Vec<Complex>| Matrix::from_rows(count, count, own).unwrap_or_default();
        let network = Network::new(
            frequencies.to_vec(),
            main.ports.iter().map(|own| own.reference).collect(),
            main.s.into_iter().map(matrix).collect(),
        )?;
        let delays = if options.group_delay { self.delays(&network, options)? } else { Vec::new() };
        Ok(RadioResult {
            ports: main.ports.into_iter().map(|own| own.name).collect(),
            network,
            noise_waves: main.noise.into_iter().map(matrix).collect(),
            warnings,
            delays,
        })
    }

    fn radio(
        &self,
        frequencies: &[f64],
        options: &RadioOptions,
        noise: Option<&RadioNoise>,
        asked: &[Asked],
    ) -> Outcome<RadioResponse> {
        let parts: Vec<RadioPart> = options
            .files
            .iter()
            .zip(asked)
            .map(|(file, asked)| RadioPart {
                component: file.component.clone(),
                references: file.touchstone.network.references().to_vec(),
                waves: Box::new(move |frequency| {
                    waves(file, noise.map(|own| own.temperature), asked, frequency)
                }),
            })
            .collect();
        analysis::radio(&self.run, frequencies, &parts, noise)
            .map_err(|errors: Vec<Diagnostic>| -> Error { self.explain(errors) })
    }

    /// Group delays from the slope between two frequencies close to each other.
    fn delays(&self, network: &Network, options: &RadioOptions) -> Outcome<Vec<Matrix>> {
        let mut near = Vec::new();
        // At zero only one side exists, and the next frequency says what is close.
        let next = network.frequencies().iter().copied().find(|own| *own > 0.0).unwrap_or(1.0);
        for frequency in network.frequencies() {
            let step = NEAR * if *frequency > 0.0 { *frequency } else { next };
            let (mut low, mut high) = ((frequency - step).max(0.0), frequency + step);
            // At the end of a file, only the side with data has a slope.
            for file in &options.files {
                let data = file.touchstone.network.frequencies();
                let (Some(first), Some(last)) = (data.first(), data.last()) else { continue };
                if (*first..=*last).contains(frequency) {
                    (low, high) = (low.max(*first), high.min(*last));
                }
            }
            near.extend([low, high]);
        }
        // The frequencies themselves can lie beyond a file if it allows that.
        let mut options = options.clone();
        for file in &mut options.files {
            file.beyond = Beyond::Hold;
        }
        let asked: Vec<Asked> = options.files.iter().map(|_| Asked::default()).collect();
        let found = self.radio(&near, &options, None, &asked)?;
        let count = network.ports();
        let one = |(k, s): (usize, &Matrix)| {
            let turn = std::f64::consts::TAU * (near[2 * k + 1] - near[2 * k]);
            let slope = |at: usize| {
                let own = (found.s[2 * k + 1][at] - found.s[2 * k][at]) / s.values()[at];
                Complex::from(-own.im / turn)
            };
            Matrix::from_rows(count, count, (0..count * count).map(slope).collect())
                .unwrap_or_default()
        };
        Ok(network.matrices().iter().enumerate().map(one).collect())
    }
}
