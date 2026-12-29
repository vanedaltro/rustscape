//! What was found, with the names and units of the model.

use std::collections::{BTreeMap, HashMap};
use std::f64::consts::TAU;
use std::fmt;
use std::sync::Arc;

use num_complex::Complex64;
use ohmic_device::Tone;
use rustscape_analysis::{Complex, Experiment, Outcome, si_unit};
use rustscape_compile::{CompiledModel, SymbolKind};
use rustscape_ir::Diagnostic;
use rustscape_solve::{InputFunction, Progress, Start};
use rustscape_units::{Dimension, Unit};

use crate::prepare::refused;
use crate::request::Drive;
use crate::solve::Solution;

/// How many moments of the last period are compared with a run over time.
const MOMENTS: u32 = 64;
/// A variable that moves less than this share of its size is at rest.
const STILL: f64 = 1e-9;

/// The product `[a, b]` lies at the frequency `a f1 + b f2`. With one tone, `[k, 0]` is
/// its harmonic `k`, and `[0, 0]` is the mean.
pub type Product = [i32; 2];

/// One frequency in the spectrum of a variable.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    /// Which product of the tones this is.
    pub product: Product,
    /// Its frequency in hertz.
    pub frequency: f64,
    /// The amplitude `X` in SI units, of which the variable has the part
    /// `Re(X exp(j 2 pi f t))`: the peak, not the effective value. That of the
    /// product `[0, 0]` is the mean.
    pub amplitude: Complex,
}

/// The mean power that goes through a port at one frequency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PowerLine {
    /// Which product of the tones this is.
    pub product: Product,
    /// Its frequency in hertz.
    pub frequency: f64,
    /// The power in the product of the units, such as watts.
    pub power: f64,
}

/// The largest error of any variable, relative to how far it moves.
#[derive(Debug, Clone, PartialEq)]
pub struct Share {
    /// The share, 0.01 for one percent.
    pub value: f64,
    /// The variable that has it. Empty if there is none.
    pub variable: String,
}

/// How well a state was computed. The first three are estimates by Ohmic, and there are
/// none if they would take too much memory.
#[derive(Debug, Clone, PartialEq)]
pub struct Accuracy {
    /// The largest amplitude among the harmonics that were left out.
    pub omitted: Option<Share>,
    /// By how much they would change an amplitude that was kept.
    pub truncation: Option<Share>,
    /// By how much more moments in a period would change an amplitude.
    pub aliasing: Option<Share>,
    /// The amplitude of the highest harmonics that were kept, as a share of the largest
    /// harmonic of the same variable. With two tones, those at the end of either tone or
    /// of the highest order count, unless only the first harmonic of a tone is kept.
    pub highest: Share,
    /// The largest error of an equation of the model, relative to its terms, when the
    /// state is put into it. 0 if all of them hold within the tolerance.
    pub residual: f64,
}

/// How a run over time compares with a periodic state that it started from.
#[derive(Debug, Clone, PartialEq)]
pub struct Followed {
    /// The largest difference in the first period, relative to how far the variable
    /// moves.
    pub first: Share,
    /// The same in the last period.
    pub last: Share,
}

/// A periodic steady state.
///
/// It is **a** solution of the equations that repeats. The method cannot know whether
/// there are others, and it cannot know whether a disturbance of this one dies out or
/// grows. [`follow`](Self::follow) helps with the second question.
#[derive(Debug, Clone)]
pub struct PeriodicState {
    model: Arc<CompiledModel>,
    solution: Solution,
    tones: Vec<Tone>,
    /// The time from which on the sources do what this state assumes.
    begins: f64,
    /// The waves that inputs follow.
    drives: Vec<Drive>,
    /// How well it was computed.
    pub accuracy: Accuracy,
    /// What may be wrong with it.
    pub warnings: Vec<Diagnostic>,
    names: HashMap<String, usize>,
}

impl PeriodicState {
    pub(crate) fn new(
        model: Arc<CompiledModel>,
        mut solution: Solution,
        tones: Vec<Tone>,
        begins: f64,
        drives: Vec<Drive>,
        accuracy: Accuracy,
        warnings: Vec<Diagnostic>,
    ) -> Self {
        let mut names: HashMap<String, usize> =
            (0..model.symbol_count()).map(|k| (model.name(model.symbol_at(k)), k)).collect();
        for (name, symbol) in &model.runtime().inputs {
            names.entry(name.clone()).or_insert(symbol.index());
        }
        for drive in &drives {
            if let Some(symbol) = names.get(&drive.input) {
                let waves = drives.iter().filter(|own| own.input == drive.input);
                solution.symbols[*symbol] = Some(solution.waves(waves));
            }
        }
        Self { model, solution, tones, begins, drives, accuracy, warnings, names }
    }

    /// The frequencies of the tones in hertz. That of an oscillator is the one that was
    /// found.
    #[must_use]
    pub fn tones(&self) -> Vec<f64> {
        self.tones.iter().map(|tone| tone.frequency).collect()
    }

    /// The products of the tones that were kept, with their frequencies in hertz, in
    /// ascending order. The mean comes first.
    #[must_use]
    pub fn products(&self) -> Vec<(Product, f64)> {
        let pairs = self.solution.products.iter().zip(&self.solution.frequencies);
        pairs.map(|(product, frequency)| (*product, *frequency)).collect()
    }

    /// The names of all variables that have a spectrum, sorted.
    #[must_use]
    pub fn names(&self) -> Vec<&str> {
        let known = |(_, symbol): &(&String, &usize)| self.solution.symbols[**symbol].is_some();
        let mut names: Vec<&str> =
            self.names.iter().filter(known).map(|(name, _)| name.as_str()).collect();
        names.sort_unstable();
        names
    }

    fn amplitudes(&self, name: &str) -> Option<&[Complex64]> {
        self.solution.symbols[*self.names.get(name)?].as_deref()
    }

    /// The SI unit of a variable, which its amplitudes are in.
    #[must_use]
    pub fn unit(&self, name: &str) -> Option<Unit> {
        let symbol = self.model.symbol_info(self.model.symbol_at(*self.names.get(name)?));
        Some(si_unit(&self.model.model().variables[symbol.variable.index()].unit, symbol.order))
    }

    /// All frequencies of a variable, input or rate such as `r.i` or `der(c.v)`. `None`
    /// if the model has no such variable, or if the equations contain only its rate, so
    /// that nothing says where it is.
    #[must_use]
    pub fn spectrum(&self, name: &str) -> Option<Vec<Line>> {
        let pairs = self.amplitudes(name)?.iter().zip(self.products());
        let line = |(amplitude, (product, frequency)): (&Complex64, _)| {
            let amplitude = Complex::new(amplitude.re, amplitude.im);
            Line { product, frequency, amplitude }
        };
        Some(pairs.map(line).collect())
    }

    /// The amplitude of one product of the tones in a variable. For one tone, `[k, 0]`
    /// is the harmonic `k`. `[a, b]` and `[-a, -b]` are the same frequency.
    #[must_use]
    pub fn amplitude(&self, name: &str, product: Product) -> Option<Complex> {
        let all = self.amplitudes(name)?;
        let at = |product: Product| self.solution.products.iter().position(|own| *own == product);
        let other = product.map(|factor| -factor);
        let found = at(product).map(|k| all[k]).or_else(|| at(other).map(|k| all[k].conj()))?;
        Some(Complex::new(found.re, found.im))
    }

    /// The mean of a variable.
    #[must_use]
    pub fn mean(&self, name: &str) -> Option<f64> {
        self.amplitude(name, [0, 0]).map(|amplitude| amplitude.re)
    }

    /// The value of a variable at a time in seconds, counted from where the phases of
    /// all sources are what the model says at time zero.
    #[must_use]
    pub fn value(&self, name: &str, time: f64) -> Option<f64> {
        let frequencies: Vec<f64> = self.tones();
        let sum = self.amplitudes(name)?.iter().zip(&self.solution.products);
        let part = |(amplitude, product): (&Complex64, &Product)| {
            // Whole turns are taken off tone by tone, to keep the digits.
            let turns = frequencies.iter().zip(product);
            let turns: f64 =
                turns.map(|(f, factor)| ((f * time).fract() * f64::from(*factor)).fract()).sum();
            let angle = TAU * turns;
            amplitude.re * libm::cos(angle) - amplitude.im * libm::sin(angle)
        };
        Some(sum.map(part).sum())
    }

    /// The times and values of a variable over one period of the slowest tone. With two
    /// tones, the next period looks different.
    #[must_use]
    pub fn waveform(&self, name: &str, points: u32) -> Option<Vec<(f64, f64)>> {
        let slowest = self.tones().into_iter().fold(f64::INFINITY, f64::min);
        let time = |k: u32| f64::from(k) / f64::from(points) / slowest;
        (0..points).map(|k| Some((time(k), self.value(name, time(k))?))).collect()
    }

    /// The mean power at each frequency from a voltage and a current, or from any other
    /// pair whose product is a power. It has the sign of that product: with the current
    /// into a part and the voltage across it, power that the part takes is positive.
    #[must_use]
    pub fn power(&self, across: &str, through: &str) -> Option<Vec<PowerLine>> {
        let (across, through) = (self.amplitudes(across)?, self.amplitudes(through)?);
        let list = across.iter().zip(through).zip(self.products());
        let line = |((a, b), (product, frequency)): (_, (Product, f64))| {
            let (a, b): (&Complex64, &Complex64) = (a, b);
            let share = if product == [0, 0] { 1.0 } else { 0.5 };
            PowerLine { product, frequency, power: share * (a * b.conj()).re }
        };
        Some(list.map(line).collect())
    }

    /// The amplitude of a product in one variable, divided by that of a product in
    /// another: the gain of an amplifier, or the conversion gain of a mixer. `None` if a
    /// variable or product is missing, or if the second amplitude is zero.
    #[must_use]
    pub fn gain(&self, output: (&str, Product), input: (&str, Product)) -> Option<Complex> {
        let (top, bottom) =
            (self.amplitude(output.0, output.1)?, self.amplitude(input.0, input.1)?);
        (bottom.abs() > 0.0).then(|| top / bottom)
    }

    /// Runs the model over time from this state, and says how far it moves away. If the
    /// difference grows from the first period to the last, a disturbance grows: the state
    /// is there, but a real system would leave it. A difference that stays small says
    /// only that nothing has grown within these periods.
    ///
    /// The experiment should be the one that the state was computed for. Its settings
    /// decide how exact the run is.
    ///
    /// # Errors
    ///
    /// Fails if a source begins only after a delay, because the run would then have to
    /// begin elsewhere, if the model ends the run, or if the run fails.
    pub fn follow(&self, experiment: &Experiment, periods: u32) -> Outcome<Followed> {
        if self.begins > 0.0 {
            let text = format!(
                "the sources reach their steady state only after {} s, so a run over time cannot \
                 start with it",
                self.begins
            );
            return Err(vec![refused(text)]);
        }
        let mut start: BTreeMap<String, Vec<f64>> = BTreeMap::new();
        for symbol in 0..self.model.symbol_count() {
            let info = self.model.symbol_info(self.model.symbol_at(symbol));
            // What the model sets at the start belongs to it, because nothing sets it again.
            if info.order > 0
                || !matches!(info.kind, SymbolKind::Unknown | SymbolKind::Discrete)
                || self.model.runtime().phases.contains(&self.model.symbol_at(symbol))
            {
                continue;
            }
            let Some(value) = self.value_of(symbol, 0.0) else { continue };
            let variable = &self.model.model().variables[info.variable.index()];
            let own = start.entry(variable.name.clone());
            let own = own.or_insert_with(|| vec![0.0; variable.shape.count()]);
            own[info.element as usize] = value;
        }
        let mut experiment = experiment.clone();
        for (k, drive) in self.drives.iter().enumerate() {
            if self.drives[..k].iter().any(|own| own.input == drive.input) {
                continue;
            }
            let of_it = self.drives[k..].iter().filter(|own| own.input == drive.input);
            let all: Vec<Drive> = of_it.cloned().collect();
            let sum = move |time| Ok(all.iter().map(|own| own.value(time)).sum());
            let wave = InputFunction::continuous(Arc::new(sum));
            // A constant for the same input would take the place of the wave.
            experiment.values.retain(|(name, _)| *name != drive.input);
            experiment = experiment.with_input(&drive.input, wave);
        }
        let mut run = experiment.simulator()?;
        run.start(&Start::From(start))?;
        let slowest = self.tones().into_iter().fold(f64::INFINITY, f64::min);
        let mut first = Share { value: 0.0, variable: String::new() };
        let mut last = first.clone();
        let moves = self.moves();
        for period in 0..periods.max(1) {
            let is_last = period + 1 == periods.max(1);
            for moment in 1..=MOMENTS {
                let time = f64::from(period * MOMENTS + moment) / f64::from(MOMENTS) / slowest;
                while run.advance(time)? == Progress::Paused {}
                if run.is_finished() {
                    let text = format!("the model ended the run at {} s", run.time());
                    return Err(vec![Diagnostic::error("stopped-by-model", text)]);
                }
                if period > 0 && !is_last {
                    continue;
                }
                for (symbol, swing) in &moves {
                    let Some(own) = self.value_of(*symbol, time) else { continue };
                    let away = (run.value_at(self.model.symbol_at(*symbol)) - own).abs() / swing;
                    for (worst, counts) in [(&mut first, period == 0), (&mut last, is_last)] {
                        if counts && away > worst.value {
                            let variable = self.model.name(self.model.symbol_at(*symbol));
                            *worst = Share { value: away, variable };
                        }
                    }
                }
            }
        }
        Ok(Followed { first, last })
    }

    fn value_of(&self, symbol: usize, time: f64) -> Option<f64> {
        self.value(&self.model.name(self.model.symbol_at(symbol)), time)
    }

    /// How far each variable of the model moves in a period, without those that stand
    /// still: for them, all that moves is nothing beside others with the same unit.
    fn moves(&self) -> Vec<(usize, f64)> {
        let mut list = Vec::new();
        let mut largest: Vec<(Dimension, f64)> = Vec::new();
        for symbol in 0..self.model.symbol_count() {
            let info = self.model.symbol_info(self.model.symbol_at(symbol));
            if info.order > 0 || info.kind != SymbolKind::Unknown {
                continue;
            }
            let Some(amplitudes) = &self.solution.symbols[symbol] else { continue };
            let dimension = self.model.model().variables[info.variable.index()].unit.dimension();
            let pairs = amplitudes.iter().zip(&self.solution.products);
            let moving = pairs.filter(|(_, product)| **product != [0, 0]);
            let swing: f64 = moving.map(|(amplitude, _)| amplitude.norm()).sum();
            let all: f64 = amplitudes.iter().map(|amplitude| amplitude.norm()).sum();
            match largest.iter_mut().find(|(own, _)| *own == dimension) {
                Some((_, largest)) => *largest = largest.max(all),
                None => largest.push((dimension, all)),
            }
            list.push((symbol, dimension, swing));
        }
        let size = |wanted: Dimension| {
            largest.iter().find(|(own, _)| *own == wanted).map_or(0.0, |(_, size)| *size)
        };
        let moving = list.into_iter().filter(|(_, unit, swing)| *swing > STILL * size(*unit));
        moving.map(|(symbol, _, swing)| (symbol, swing)).collect()
    }
}

impl fmt::Display for PeriodicState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tones: Vec<String> = self.tones().iter().map(|tone| format!("{tone} Hz")).collect();
        writeln!(
            f,
            "periodic with {}, {} frequencies kept",
            tones.join(" and "),
            self.solution.products.len()
        )?;
        writeln!(
            f,
            "in the highest harmonics: {:.1e} of the largest; error of the equations: {:.1e}",
            self.accuracy.highest.value, self.accuracy.residual
        )?;
        for warning in &self.warnings {
            writeln!(f, "{warning}")?;
        }
        writeln!(f, "other periodic states, and whether this one is stable, are not known")
    }
}
