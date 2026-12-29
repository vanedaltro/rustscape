//! Periodic steady states as all languages have them.
//!
//! These types are in every build. Without the feature `periodic`, nothing here can
//! find a state, and the error says so. So a program that asks does not depend on how
//! this crate was built, and the engines of the pages carry no solver.
#![cfg_attr(
    not(feature = "periodic"),
    allow(unused_variables, clippy::unused_self, reason = "there is never a state to ask")
)]

#[cfg(feature = "periodic")]
use super::{Error, quantity};
use super::{MixedModel, Options, Outcome, Simulation};
use crate::Diagnostic;
use crate::solver::Complex;

/// A wave for an input of the model: `mean + amplitude cos(2 pi frequency t + phase)`.
#[derive(Debug, Clone, PartialEq)]
pub struct SteadyDrive {
    /// The name of the input.
    pub input: String,
    /// The peak amplitude in the SI unit of the input.
    pub amplitude: f64,
    /// The frequency in hertz: that of a tone or of a harmonic of one.
    pub frequency: f64,
    /// The phase in radians.
    pub phase: f64,
    /// The mean in the SI unit of the input.
    pub mean: f64,
}

/// Which state that repeats to look for.
#[derive(Debug, Clone, PartialEq)]
pub struct SteadyRequest {
    /// One frequency in hertz or two. For an oscillator, the first guess.
    pub tones: Vec<f64>,
    /// The highest harmonic that is kept, for all tones or for each. Without it, 20 for
    /// one tone and 7 for two.
    pub harmonics: Vec<u32>,
    /// Of the products `a f1 + b f2` of two tones, those with `|a| + |b|` up to this
    /// number are kept. Without it, this is the highest harmonic of any tone.
    pub order: Option<u32>,
    /// The variable that shows the oscillation of a model that oscillates by itself.
    pub oscillation: Option<String>,
    /// Waves for inputs of the model, besides the sources that it contains. Several for one
    /// input are added.
    pub drives: Vec<SteadyDrive>,
    /// How exact the equations are solved, relative to the size of their terms.
    pub tolerance: f64,
    /// Most iterations of Newton's method in one attempt.
    pub iterations: u32,
    /// Least number of moments in each period at which the equations are evaluated.
    pub points: Option<u32>,
}

impl SteadyRequest {
    /// A request with one tone or two, in hertz, and the usual settings.
    #[must_use]
    pub fn new(tones: &[f64]) -> Self {
        Self {
            tones: tones.to_vec(),
            harmonics: Vec::new(),
            order: None,
            oscillation: None,
            drives: Vec::new(),
            tolerance: 1e-9,
            iterations: 100,
            points: None,
        }
    }
}

/// One frequency in the spectrum of a variable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SteadyLine {
    /// The product `[a, b]` of the tones, at `a f1 + b f2`. `[0, 0]` is the mean.
    pub product: [i32; 2],
    /// Its frequency in hertz.
    pub frequency: f64,
    /// The peak amplitude `X`, of which the variable has the part
    /// `Re(X exp(j 2 pi f t))`.
    pub amplitude: Complex,
}

/// The mean power at one frequency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SteadyPower {
    /// The product of the tones.
    pub product: [i32; 2],
    /// Its frequency in hertz.
    pub frequency: f64,
    /// The power in SI units, such as watts.
    pub power: f64,
}

/// An error relative to how far a variable moves, and the variable that has it. The name
/// is empty if there is none.
#[derive(Debug, Clone, PartialEq)]
pub struct SteadyShare {
    /// The share, 0.01 for one percent.
    pub value: f64,
    /// The variable.
    pub variable: String,
}

/// How well a state was computed.
#[derive(Debug, Clone, PartialEq)]
pub struct SteadyAccuracy {
    /// The largest amplitude among the harmonics that were left out, if it is known.
    pub omitted: Option<SteadyShare>,
    /// By how much they would change an amplitude that was kept.
    pub truncation: Option<SteadyShare>,
    /// By how much more moments in a period would change an amplitude.
    pub aliasing: Option<SteadyShare>,
    /// The amplitude of the highest harmonics that were kept, as a share of the largest.
    pub highest: SteadyShare,
    /// The largest error of an equation of the model, relative to its terms. 0 if all
    /// hold within the tolerance.
    pub residual: f64,
}

/// How far a run over time moved away from a state that it began with.
#[derive(Debug, Clone, PartialEq)]
pub struct SteadyFollowed {
    /// The largest difference in the first period.
    pub first: SteadyShare,
    /// The same in the last period.
    pub last: SteadyShare,
}

/// A state that repeats.
///
/// It is **a** solution of the equations. There can be others, and nothing says whether
/// a real system would stay in this one; [`Simulation::follow_steady`] helps with that.
#[derive(Debug, Clone)]
pub struct SteadyState(Own);

#[cfg(feature = "periodic")]
type Own = Box<crate::periodic::PeriodicState>;
/// There is no such state in a build without a solver.
#[cfg(not(feature = "periodic"))]
type Own = std::convert::Infallible;

/// What a method gives if there is a solver, and nothing otherwise.
macro_rules! of_state {
    ($state:expr, $own:ident => $result:expr) => {{
        #[cfg(feature = "periodic")]
        {
            let $own = &$state.0;
            $result
        }
        #[cfg(not(feature = "periodic"))]
        match $state.0 {}
    }};
}

#[cfg(feature = "periodic")]
fn share(own: &crate::periodic::Share) -> SteadyShare {
    SteadyShare { value: own.value, variable: own.variable.clone() }
}

#[cfg(feature = "periodic")]
fn missing(name: &str) -> Error {
    let text = format!("the state has no spectrum for `{name}`");
    Diagnostic::error("unknown-name", text).help("see the names of the state").into()
}

#[cfg(feature = "periodic")]
fn no_product(product: [i32; 2]) -> Error {
    let text = format!("the state has no product {} f1 + {} f2", product[0], product[1]);
    Diagnostic::error("unknown-name", text).help("ask for more harmonics or a higher order").into()
}

impl SteadyState {
    /// The frequencies of the tones in hertz. That of an oscillator is the one that was
    /// found.
    #[must_use]
    pub fn tones(&self) -> Vec<f64> {
        of_state!(self, own => own.tones())
    }

    /// The products of the tones that were kept, with their frequencies in hertz, in
    /// ascending order. The mean comes first.
    #[must_use]
    pub fn products(&self) -> Vec<([i32; 2], f64)> {
        of_state!(self, own => own.products())
    }

    /// The names of all variables that have a spectrum, sorted.
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        of_state!(self, own => own.names().into_iter().map(str::to_owned).collect())
    }

    /// The SI unit of a variable.
    ///
    /// # Errors
    ///
    /// Fails if it has no spectrum.
    pub fn unit(&self, name: &str) -> Outcome<String> {
        of_state!(self, own => Ok(own.unit(name).ok_or_else(|| missing(name))?.to_string()))
    }

    /// Converts a mean, which can be a point on a scale, or an amplitude, which cannot.
    #[cfg(feature = "periodic")]
    fn convert(
        &self,
        name: &str,
        [a, b]: [i32; 2],
        value: Complex,
        unit: Option<&str>,
    ) -> Outcome<Complex> {
        if unit.is_none() {
            return Ok(value);
        }
        let own = self.0.unit(name).ok_or_else(|| missing(name))?;
        if (a, b) == (0, 0) {
            return Ok(quantity::from_si(name, &own, value.re, unit)?.into());
        }
        let part = |part: f64| quantity::amplitude_from_si(name, &own, part, unit);
        Ok(Complex::new(part(value.re)?, part(value.im)?))
    }

    /// All frequencies of a variable, input or rate such as `r.i` or `der(c.v)`, in a
    /// unit or in SI units without one.
    ///
    /// # Errors
    ///
    /// Fails if it has no spectrum, or if the unit does not fit.
    pub fn spectrum(&self, name: &str, unit: Option<&str>) -> Outcome<Vec<SteadyLine>> {
        of_state!(self, own => {
            let all = own.spectrum(name).ok_or_else(|| missing(name))?;
            all.into_iter()
                .map(|line| {
                    let (product, frequency) = (line.product, line.frequency);
                    let amplitude = self.convert(name, product, line.amplitude, unit)?;
                    Ok(SteadyLine { product, frequency, amplitude })
                })
                .collect()
        })
    }

    /// The amplitude of one product of the tones in a variable. For one tone, `[k, 0]` is
    /// the harmonic `k`.
    ///
    /// # Errors
    ///
    /// Fails like [`spectrum`](Self::spectrum), and if the product was not kept.
    pub fn amplitude(&self, name: &str, product: [i32; 2], unit: Option<&str>) -> Outcome<Complex> {
        of_state!(self, own => {
            own.unit(name).ok_or_else(|| missing(name))?;
            let found = own.amplitude(name, product).ok_or_else(|| no_product(product))?;
            self.convert(name, product, found, unit)
        })
    }

    /// The value of a variable at a time in seconds.
    ///
    /// # Errors
    ///
    /// Fails like [`spectrum`](Self::spectrum).
    pub fn value(&self, name: &str, time: f64, unit: Option<&str>) -> Outcome<f64> {
        of_state!(self, own => {
            let found = own.value(name, time).ok_or_else(|| missing(name))?;
            Ok(self.convert(name, [0, 0], found.into(), unit)?.re)
        })
    }

    /// The times and the values of a variable over one period of the slowest tone.
    ///
    /// # Errors
    ///
    /// Fails like [`spectrum`](Self::spectrum), and for no points or more than ten
    /// million.
    pub fn waveform(
        &self,
        name: &str,
        points: u32,
        unit: Option<&str>,
    ) -> Outcome<(Vec<f64>, Vec<f64>)> {
        of_state!(self, own => {
            if !(1..=10_000_000).contains(&points) {
                let text = "a waveform has from one to ten million points";
                return Err(Diagnostic::error("invalid-argument", text).into());
            }
            let (times, values): (Vec<f64>, Vec<f64>) =
                own.waveform(name, points).ok_or_else(|| missing(name))?.into_iter().unzip();
            let convert = |own: f64| Ok(self.convert(name, [0, 0], own.into(), unit)?.re);
            Ok((times, values.into_iter().map(convert).collect::<Outcome<_>>()?))
        })
    }

    /// The mean power at each frequency from a voltage and a current, or from any other
    /// pair whose product is a power, in SI units. It is positive for power that a part
    /// takes, if both have the directions of this part.
    ///
    /// # Errors
    ///
    /// Fails if one of them has no spectrum, or if their product is no power.
    pub fn power(&self, across: &str, through: &str) -> Outcome<Vec<SteadyPower>> {
        of_state!(self, own => {
            let of = |name: &str| own.unit(name).ok_or_else(|| missing(name));
            let (one, other) = (of(across)?, of(through)?);
            let watt = quantity::parse("W")?;
            if !one.multiply(&other).is_some_and(|own| own.is_commensurate(&watt)) {
                let text = format!(
                    "`{across}` in `{one}` times `{through}` in `{other}` is not a power"
                );
                let help = "name a voltage and a current, or another pair with a power";
                return Err(Diagnostic::error("unit-mismatch", text).help(help).into());
            }
            let all = own.power(across, through).ok_or_else(|| missing(across))?;
            let line = |own: crate::periodic::PowerLine| SteadyPower {
                product: own.product,
                frequency: own.frequency,
                power: own.power,
            };
            Ok(all.into_iter().map(line).collect())
        })
    }

    /// The amplitude of a product in one variable divided by that of a product in
    /// another, in SI units: the gain of an amplifier, or that of the conversion of a
    /// mixer.
    ///
    /// # Errors
    ///
    /// Fails like [`amplitude`](Self::amplitude), and if the second amplitude is zero.
    pub fn gain(&self, output: (&str, [i32; 2]), input: (&str, [i32; 2])) -> Outcome<Complex> {
        of_state!(self, own => {
            self.amplitude(output.0, output.1, None)?;
            self.amplitude(input.0, input.1, None)?;
            Ok(own.gain(output, input).ok_or_else(|| {
                let text = format!("`{}` has nothing at this product to compare with", input.0);
                Diagnostic::error("invalid-request", text)
            })?)
        })
    }

    /// How well it was computed.
    #[must_use]
    pub fn accuracy(&self) -> SteadyAccuracy {
        of_state!(self, own => {
            let own = &own.accuracy;
            SteadyAccuracy {
                omitted: own.omitted.as_ref().map(share),
                truncation: own.truncation.as_ref().map(share),
                aliasing: own.aliasing.as_ref().map(share),
                highest: share(&own.highest),
                residual: own.residual,
            }
        })
    }

    /// What may be wrong with it.
    #[must_use]
    pub fn warnings(&self) -> Vec<Diagnostic> {
        of_state!(self, own => own.warnings.clone())
    }
}

/// Why a build finds no states.
#[cfg(not(feature = "periodic"))]
fn absent<T>() -> Outcome<T> {
    let text = "this build of the engine cannot look for states that repeat";
    let error = Diagnostic::error("not-in-this-build", text);
    Err(error.help("build it with the feature `periodic`").into())
}

#[cfg(feature = "periodic")]
impl TryFrom<&SteadyRequest> for crate::periodic::Request {
    type Error = Diagnostic;

    fn try_from(own: &SteadyRequest) -> Result<Self, Diagnostic> {
        use crate::periodic::Drive;
        let wrong = |text: &str| Err(Diagnostic::error("invalid-setting", text));
        let mut request = match own.tones.as_slice() {
            [one] => Self::one_tone(*one),
            [first, second] => Self::two_tones(*first, *second),
            _ => return wrong("give one tone or two"),
        };
        match own.harmonics.as_slice() {
            [] => {}
            [all] => request = request.with_harmonics(*all),
            each if each.len() == request.tones.len() => {
                for (tone, count) in request.tones.iter_mut().zip(each) {
                    tone.harmonics = *count;
                }
                request.order = each.iter().copied().max().unwrap_or(request.order);
            }
            _ => return wrong("give one number of harmonics, or one for each tone"),
        }
        request.order = own.order.unwrap_or(request.order);
        request.oscillation.clone_from(&own.oscillation);
        request.tolerance = own.tolerance;
        request.iterations = own.iterations;
        request.points = own.points;
        request.drives = own
            .drives
            .iter()
            .map(|own| Drive {
                input: own.input.clone(),
                mean: own.mean,
                amplitude: own.amplitude,
                frequency: own.frequency,
                phase: own.phase,
            })
            .collect();
        Ok(request)
    }
}

impl Simulation {
    /// Finds a state that repeats, by harmonic balance, in the form that the command
    /// line and all languages use. `docs/periodic.md` describes the method.
    ///
    /// # Errors
    ///
    /// Fails with the code `not-in-this-build` without the feature `periodic`, with
    /// `no-periodic-form` if the model has a part that the method cannot take, and with
    /// `no-periodic-state` if none was found, which does not mean that there is none.
    pub fn steady_state(&self, request: &SteadyRequest) -> Outcome<SteadyState> {
        #[cfg(feature = "periodic")]
        return Ok(SteadyState(Box::new(self.periodic_state(&request.try_into()?)?)));
        #[cfg(not(feature = "periodic"))]
        absent()
    }

    /// Runs the model over time from a state, and says how far it moves away within some
    /// periods. If that grows, a real system would leave the state.
    ///
    /// # Errors
    ///
    /// Fails if the state is one of another model, or if the run fails.
    pub fn follow_steady(&self, state: &SteadyState, periods: u32) -> Outcome<SteadyFollowed> {
        of_state!(state, own => {
            let found = self.follow_periodic(own, periods)?;
            Ok(SteadyFollowed { first: share(&found.first), last: share(&found.last) })
        })
    }
}

impl MixedModel {
    /// A simulation of the analog part, if the model has no digital part and no pins of a
    /// program. Harmonic balance cannot take those: they decide at moments, and remember.
    ///
    /// # Errors
    ///
    /// Fails with the code `no-periodic-form` if there is a digital part, and names it,
    /// and for the reasons of [`CompiledModel::simulate`](super::CompiledModel::simulate).
    pub fn without_digital(&self, options: &Options) -> Outcome<Simulation> {
        let refused = |text: String| {
            let help = "use a run over time, or replace the digital part by sources";
            Diagnostic::error("no-periodic-form", text).help(help)
        };
        if let Some(converter) = self.converters().first() {
            let text = format!(
                "the net `{}` leads to the digital part at `{}` through `{}`, which harmonic \
                 balance cannot follow",
                converter.above,
                converter.below.join("`, `"),
                converter.module
            );
            return Err(refused(text).at(&converter.origin, "converted by this rule").into());
        }
        if let Some(digital) = self.digital() {
            let program = digital.program();
            let own = program.items.first().map(|item| format!(" with `{}`", program.path(item)));
            let own = own.unwrap_or_default();
            let text =
                format!("the model has a digital part{own}, which harmonic balance cannot follow");
            return Err(refused(text).into());
        }
        if let Some(pin) = self.pins().first() {
            let text = format!("a program drives or reads the pin `{pin}` of the model");
            return Err(refused(text).into());
        }
        self.analog().simulate(options)
    }
}
