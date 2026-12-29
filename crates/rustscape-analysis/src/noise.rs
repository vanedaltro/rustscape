//! Noise that a linear model carries to an output, and responses to the sine
//! waves that models bring along.

use std::collections::BTreeMap;
use std::f64::consts::TAU;

use rustscape_compile::NoisePlan;
use rustscape_ir::{Diagnostic, ExprId, NoiseKind};
use rustscape_solve::{Complex, Simulator};

use crate::gradient::Atom;
use crate::linear::{Linear, find_drives, linear_model, symbol_channel};
use crate::names::Channel;
use crate::point::moment;
use crate::response::Pencil;
use crate::{Outcome, error};

/// Where noise comes from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct NoiseSource {
    /// The component. Empty for the model itself.
    pub component: String,
    /// The label, or the name of the source if it has none. Sources of one
    /// component with the same label count as one.
    pub label: String,
}

/// The density of noise over frequency, for positive frequencies only.
#[derive(Debug, Clone, PartialEq)]
pub struct NoiseSpectrum {
    /// The frequencies in Hz.
    pub frequencies: Vec<f64>,
    /// Where the noise is observed.
    pub output: Channel,
    /// Where equivalent noise would have to enter.
    pub input: Option<Channel>,
    /// All sources.
    pub sources: Vec<NoiseSource>,
    /// For each frequency, what each source adds to the density.
    contributions: Vec<Vec<f64>>,
    /// For each frequency, how much an input is amplified.
    gains: Vec<f64>,
}

impl NoiseSpectrum {
    /// The density at every frequency, in the square of the unit of the output
    /// for each hertz.
    #[must_use]
    pub fn density(&self) -> Vec<f64> {
        self.contributions.iter().map(|own| own.iter().fold(0.0, |sum, x| sum + x)).collect()
    }

    /// The root of the density, in the unit of the output by root hertz.
    #[must_use]
    pub fn amplitude(&self) -> Vec<f64> {
        self.density().into_iter().map(f64::sqrt).collect()
    }

    /// What one source adds to the density at every frequency, or nothing if
    /// there is no such source.
    #[must_use]
    pub fn contribution(&self, source: usize) -> Vec<f64> {
        self.contributions.iter().filter_map(|own| own.get(source).copied()).collect()
    }

    /// Sources with their part of the density at one of the frequencies, the
    /// largest first. It is empty if there is no such frequency.
    #[must_use]
    pub fn ranked(&self, frequency: usize) -> Vec<(&NoiseSource, f64)> {
        let own = self.contributions.get(frequency).map_or(&[][..], |own| own);
        rank(&self.sources, own)
    }

    /// The density at the input that would cause the density of the output, in
    /// the square of the unit of the input for each hertz. It is infinite where
    /// the input has no effect.
    #[must_use]
    pub fn input_density(&self) -> Option<Vec<f64>> {
        self.input.as_ref()?;
        let referred = |(density, gain): (f64, &f64)| {
            if density == 0.0 { 0.0 } else { density / (gain * gain) }
        };
        Some(self.density().into_iter().zip(&self.gains).map(referred).collect())
    }
}

/// Noise over a band of frequencies.
#[derive(Debug, Clone, PartialEq)]
pub struct NoiseTotal {
    /// The band in Hz.
    pub band: (f64, f64),
    /// Where the noise is observed.
    pub output: Channel,
    /// All sources.
    pub sources: Vec<NoiseSource>,
    /// The mean square that each source causes, in the square of the unit of the
    /// output.
    pub powers: Vec<f64>,
}

impl NoiseTotal {
    /// The mean square of all noise.
    #[must_use]
    pub fn power(&self) -> f64 {
        self.powers.iter().fold(0.0, |sum, power| sum + power)
    }

    /// The root of the mean square, in the unit of the output.
    #[must_use]
    pub fn rms(&self) -> f64 {
        self.power().sqrt()
    }

    /// Sources with their mean square, the largest first.
    #[must_use]
    pub fn ranked(&self) -> Vec<(&NoiseSource, f64)> {
        rank(&self.sources, &self.powers)
    }
}

fn rank<'a>(sources: &'a [NoiseSource], values: &[f64]) -> Vec<(&'a NoiseSource, f64)> {
    let mut ranked: Vec<_> = sources.iter().zip(values.iter().copied()).collect();
    ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
    ranked
}

/// A line through points, constant beyond them. The frequencies rise.
fn between(points: &[(f64, f64)], x: f64) -> f64 {
    let above = points.partition_point(|point| point.0 <= x);
    match (above.checked_sub(1).and_then(|k| points.get(k)), points.get(above)) {
        (Some((_, y)), None) | (None, Some((_, y))) => *y,
        (Some((x0, y0)), Some((x1, y1))) => y0 + (y1 - y0) * ((x - x0) / (x1 - x0)),
        (None, None) => 0.0,
    }
}

/// The density of a source at a frequency.
pub(crate) fn density(kind: &NoiseKind<f64>, frequency: f64) -> f64 {
    match kind {
        NoiseKind::White(power) => *power,
        // Not a number at zero hertz without power, unless this is said.
        NoiseKind::Flicker(power, _) if *power == 0.0 => 0.0,
        NoiseKind::Flicker(power, exponent) => power / frequency.powf(*exponent),
        NoiseKind::Table(points) => between(points, frequency),
        NoiseKind::LogTable(points) => {
            // Zero has no logarithm: below the first point nothing changes.
            let logs = points.iter().map(|(f, density)| (f.log10(), density.log10()));
            10.0_f64.powf(between(&logs.collect::<Vec<_>>(), frequency.log10()))
        }
    }
}

/// Everything needed to compute noise at an output.
struct Carrier {
    linear: Linear,
    kinds: Vec<NoiseKind<f64>>,
    names: Vec<String>,
    /// The position in `sources` for each drive.
    owners: Vec<usize>,
    sources: Vec<NoiseSource>,
    referred: bool,
}

impl Carrier {
    fn new(run: &Simulator, output: &str, input: Option<&str>) -> Outcome<Self> {
        let model = run.model();
        let plans = &model.runtime().noises;
        let kinds = strengths(run, plans)?;
        let mut drives: Vec<Atom> = plans.iter().map(|p| Atom::Symbol(p.symbol.index())).collect();
        let mut channels: Vec<Channel> =
            plans.iter().map(|p| symbol_channel(model, p.symbol.index())).collect();
        let names: Vec<String> = channels.iter().map(|channel| channel.name.clone()).collect();
        if let Some(name) = input {
            let (drive, channel) = find_drives(model, &[name])?;
            drives.extend(drive);
            channels.extend(channel);
        }
        let labels = plans.iter().zip(&names).map(|(plan, name)| {
            let own = name.strip_suffix("#noise").unwrap_or(name);
            let own = own.strip_prefix(&format!("{}.", plan.owner)).unwrap_or(own);
            let label = if plan.label.is_empty() { own } else { &plan.label };
            NoiseSource { component: plan.owner.clone(), label: label.to_owned() }
        });
        let labels: Vec<NoiseSource> = labels.collect();
        let mut positions: BTreeMap<&NoiseSource, usize> = BTreeMap::new();
        let mut sources: Vec<NoiseSource> = Vec::new();
        let mut owners = Vec::new();
        for label in &labels {
            let position = *positions.entry(label).or_insert_with(|| {
                sources.push(label.clone());
                sources.len() - 1
            });
            owners.push(position);
        }
        let linear = linear_model(run, &drives, channels, &[output])?.0;
        Ok(Self { linear, kinds, names, owners, sources, referred: input.is_some() })
    }

    /// What each source adds to the density at a frequency, and the gain of the
    /// input.
    fn at(&self, pencil: &mut Pencil, frequency: f64) -> Outcome<(Vec<f64>, f64)> {
        let s = Complex::new(0.0, TAU * frequency);
        let response = pencil.solve(s).map_err(|column| vec![self.linear.unbounded(s, column)])?;
        let mut result = vec![0.0; self.sources.len()];
        for (k, kind) in self.kinds.iter().enumerate() {
            let own = density(kind, frequency);
            if !own.is_finite() {
                let text = format!("`{}` has no finite density at {frequency} Hz", self.names[k]);
                return Err(vec![
                    Diagnostic::error("invalid-noise", text)
                        .help("begin at a frequency above zero"),
                ]);
            }
            let gain = response[k].abs();
            result[self.owners[k]] += own * gain * gain;
        }
        let gain = if self.referred { response[self.kinds.len()].abs() } else { 0.0 };
        Ok((result, gain))
    }

    /// Checks that no source is without limit in a band that begins at zero.
    fn check_start(&self) -> Outcome<()> {
        let endless = |kind: &NoiseKind<f64>| matches!(kind, NoiseKind::Flicker(power, exponent) if *power > 0.0 && *exponent >= 1.0);
        let Some(k) = self.kinds.iter().position(endless) else { return Ok(()) };
        let text = format!("the noise of `{}` has no limit in a band from 0 Hz", self.names[k]);
        let help = "begin at a frequency above zero";
        Err(vec![Diagnostic::error("invalid-noise", text).help(help)])
    }

    /// Frequencies near which the density may change fast.
    fn places(&self, run: &Simulator) -> Vec<f64> {
        let mut places = Vec::new();
        for kind in &self.kinds {
            if let NoiseKind::Table(points) | NoiseKind::LogTable(points) = kind {
                places.extend(points.iter().map(|point| point.0));
            }
        }
        let own = crate::linearise(run, &[], &[]).and_then(|linear| linear.poles());
        for pole in own.unwrap_or_default() {
            let (middle, width) = (pole.im.abs() / TAU, pole.re.abs() / TAU);
            places.push(pole.abs() / TAU);
            for factor in [0.0, 1.0, 5.0, 25.0, 125.0] {
                places.extend([middle - factor * width, middle + factor * width]);
            }
        }
        places
    }
}

/// The densities of all sources at the current point.
pub(crate) fn strengths(run: &Simulator, plans: &[NoisePlan]) -> Outcome<Vec<NoiseKind<f64>>> {
    let moment = moment(run)?;
    let roots: Vec<ExprId> = plans.iter().flat_map(|plan| plan.kind.operands()).copied().collect();
    let mut values = moment.evaluate(run.model().graph(), &roots).into_iter();
    run.check_host()?;
    let mut errors = Vec::new();
    let mut kinds = Vec::new();
    for plan in plans {
        let mut next = |_: &ExprId| Ok::<f64, Diagnostic>(values.next().unwrap_or(f64::NAN));
        let kind = plan.kind.try_map(&mut next).map_err(|error| vec![error])?;
        let wrong = match kind {
            NoiseKind::White(power) => !(power >= 0.0 && power.is_finite()),
            NoiseKind::Flicker(power, exponent) => {
                !(power >= 0.0 && power.is_finite() && exponent.is_finite())
            }
            NoiseKind::Table(_) | NoiseKind::LogTable(_) => false,
        };
        if wrong {
            let name = run.model().name(plan.symbol);
            let text = format!("the density of `{name}` is not a positive number at this point");
            errors.push(Diagnostic::error("invalid-noise", text).at(&plan.origin, "this source"));
        }
        kinds.push(kind);
    }
    if errors.is_empty() { Ok(kinds) } else { Err(errors) }
}

/// The density of noise at an output around the current point of a run, at
/// frequencies in Hz.
///
/// Every source acts through the linear model of the point, and different
/// sources are independent. The strength of a source may depend on the point.
/// With an `input`, which is an input of the model, an adjustable parameter or a
/// stimulus, noise is also referred to that.
///
/// Start the run with [`small_signal_point`](crate::small_signal_point) if the
/// model asks for the kind of analysis.
///
/// # Errors
///
/// Fails for the reasons of [`linearise`](crate::linearise), if a frequency is
/// invalid or the response is unbounded there, or if a density is negative or
/// infinite.
pub fn noise(
    run: &Simulator,
    output: &str,
    input: Option<&str>,
    frequencies: &[f64],
) -> Outcome<NoiseSpectrum> {
    let carrier = Carrier::new(run, output, input)?;
    let mut pencil = Pencil::new(&carrier.linear)?;
    let (mut contributions, mut gains) = (Vec::new(), Vec::new());
    for frequency in frequencies {
        if !(frequency.is_finite() && *frequency >= 0.0) {
            return Err(vec![error(format!("{frequency} Hz is not a frequency"))]);
        }
        let (own, gain) = carrier.at(&mut pencil, *frequency)?;
        contributions.push(own);
        gains.push(gain);
    }
    let input = carrier.referred.then(|| carrier.linear.inputs.last().cloned()).flatten();
    Ok(NoiseSpectrum {
        frequencies: frequencies.to_vec(),
        output: carrier.linear.outputs[0].clone(),
        input,
        sources: carrier.sources,
        contributions,
        gains,
    })
}

/// How closely noise is added up, relative to its total.
const CLOSE: f64 = 1e-7;

/// Most parts of a band.
const PARTS: usize = 4000;

/// Points and weights of the rules by Gauss and Kronrod with 7 and 15 points.
/// The other half is symmetric.
const RULE: [(f64, f64, f64); 8] = [
    (0.0, 0.209_482_141_084_727_83, 0.417_959_183_673_469_4),
    (0.207_784_955_007_898_47, 0.204_432_940_075_298_9, 0.0),
    (0.405_845_151_377_397_2, 0.190_350_578_064_785_4, 0.381_830_050_505_118_9),
    (0.586_087_235_467_691_1, 0.169_004_726_639_267_9, 0.0),
    (0.741_531_185_599_394_4, 0.140_653_259_715_525_92, 0.279_705_391_489_276_67),
    (0.864_864_423_359_769_1, 0.104_790_010_322_250_18, 0.0),
    (0.949_107_912_342_758_5, 0.063_092_092_629_978_56, 0.129_484_966_168_869_7),
    (0.991_455_371_120_812_6, 0.022_935_322_010_529_225, 0.0),
];

/// A part of a band with what was found there.
struct Part {
    from: f64,
    to: f64,
    powers: Vec<f64>,
    error: f64,
}

fn add_up(carrier: &Carrier, pencil: &mut Pencil, from: f64, to: f64) -> Outcome<Part> {
    let mut powers = vec![0.0; carrier.sources.len()];
    let mut rough = 0.0;
    let (middle, half) = (f64::midpoint(from, to), 0.5 * (to - from));
    for (place, weight, rough_weight) in RULE {
        let places = [middle - half * place, middle + half * place];
        for frequency in &places[..if place == 0.0 { 1 } else { 2 }] {
            let (own, _) = carrier.at(pencil, *frequency)?;
            rough += rough_weight * half * own.iter().sum::<f64>();
            powers.iter_mut().zip(own).for_each(|(sum, value)| *sum += weight * half * value);
        }
    }
    let error = (powers.iter().sum::<f64>() - rough).abs();
    Ok(Part { from, to, powers, error })
}

/// Adds up the noise at an output over a band of frequencies in Hz, which may
/// begin at zero. The result has about six correct digits.
///
/// Narrow resonances are found from the poles of the model. If it has none that
/// can be computed, as with delayed signals, they could be missed where they are
/// narrower than about a hundredth of their frequency.
///
/// # Errors
///
/// Fails for the reasons of [`noise`], if the band is invalid, or if the sum
/// does not converge.
pub fn noise_total(run: &Simulator, output: &str, band: (f64, f64)) -> Outcome<NoiseTotal> {
    let (from, to) = band;
    if !(from >= 0.0 && to > from && to.is_finite()) {
        return Err(vec![error(format!("there is no band from {from} to {to} Hz"))]);
    }
    let carrier = Carrier::new(run, output, None)?;
    if from == 0.0 {
        carrier.check_start()?;
    }
    let mut pencil = Pencil::new(&carrier.linear)?;
    // Ten parts in each decade, and the rest down to zero in one.
    let mut edges = vec![from, to];
    let lowest = from.max(1e-15 * to);
    let mut edge = to;
    while edge > lowest {
        edges.push(edge);
        edge /= 10.0_f64.powf(0.1);
    }
    edges.extend(carrier.places(run).into_iter().filter(|place| from < *place && *place < to));
    edges.sort_by(f64::total_cmp);
    edges.dedup();
    let mut parts = Vec::new();
    for pair in edges.windows(2) {
        parts.push(add_up(&carrier, &mut pencil, pair[0], pair[1])?);
    }
    let limit = parts.len() + PARTS;
    loop {
        let total: f64 = parts.iter().flat_map(|part| &part.powers).sum();
        if parts.iter().map(|part| part.error).sum::<f64>() <= CLOSE * total {
            break;
        }
        let worst = (0..parts.len()).max_by(|a, b| parts[*a].error.total_cmp(&parts[*b].error));
        let Some(worst) = worst.filter(|_| parts.len() < limit && total.is_finite()) else {
            let text = format!("the noise from {from} to {to} Hz cannot be added up");
            return Err(vec![error(text).help("choose a smaller band without resonances")]);
        };
        let part = parts.swap_remove(worst);
        let middle = f64::midpoint(part.from, part.to);
        parts.push(add_up(&carrier, &mut pencil, part.from, middle)?);
        parts.push(add_up(&carrier, &mut pencil, middle, part.to)?);
    }
    parts.sort_by(|a, b| a.from.total_cmp(&b.from));
    let mut powers = vec![0.0; carrier.sources.len()];
    for part in &parts {
        powers.iter_mut().zip(&part.powers).for_each(|(sum, power)| *sum += power);
    }
    let output = carrier.linear.outputs[0].clone();
    Ok(NoiseTotal { band, output, sources: carrier.sources, powers })
}

/// The oscillation of each output at each frequency in Hz that the stimuli of
/// the model cause together. Only those count that act in the named analysis,
/// such as `ac`.
///
/// The result has a list for each output. A value has the amplitude as its size,
/// in SI units, and the phase as its angle.
///
/// # Errors
///
/// Fails for the reasons of [`linearise`](crate::linearise), or if a frequency
/// is invalid or the response is unbounded there.
pub fn stimulated(
    run: &Simulator,
    analysis: &str,
    outputs: &[&str],
    frequencies: &[f64],
) -> Outcome<Vec<Vec<Complex>>> {
    let model = run.model();
    let plans: Vec<_> =
        model.runtime().stimuli.iter().filter(|plan| plan.analysis == analysis).collect();
    let roots: Vec<ExprId> = plans.iter().flat_map(|plan| [plan.magnitude, plan.phase]).collect();
    let sizes = moment(run)?.evaluate(model.graph(), &roots);
    let drives: Vec<Atom> = plans.iter().map(|plan| Atom::Symbol(plan.symbol.index())).collect();
    let channels = plans.iter().map(|plan| symbol_channel(model, plan.symbol.index())).collect();
    let linear = linear_model(run, &drives, channels, outputs)?.0;
    let response = linear.frequency_response(frequencies)?;
    let mut result = vec![vec![Complex::default(); frequencies.len()]; outputs.len()];
    for (output, sums) in result.iter_mut().enumerate() {
        for (input, size) in sizes.chunks(2).enumerate() {
            let drive = Complex::new(size[0] * size[1].cos(), size[0] * size[1].sin());
            for (sum, own) in sums.iter_mut().zip(response.values(output, input)) {
                *sum += own * drive;
            }
        }
    }
    Ok(result)
}
