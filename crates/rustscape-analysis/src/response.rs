//! Responses to small oscillations.

use rustscape_solve::Complex;

use crate::linear::Linear;
use crate::names::Channel;
use crate::random::Draws;
use crate::sparse::Factored;
use crate::{Outcome, error};

/// The response of every output to every input over a range of frequencies.
#[derive(Debug, Clone, PartialEq)]
pub struct FrequencyResponse {
    /// The frequencies in Hz.
    pub frequencies: Vec<f64>,
    /// The inputs.
    pub inputs: Vec<Channel>,
    /// The outputs.
    pub outputs: Vec<Channel>,
    /// For each frequency, the response of each output to each input, output by
    /// output.
    values: Vec<Vec<Complex>>,
}

impl FrequencyResponse {
    /// The complex response at every frequency, or nothing if there is no such
    /// output or input. Its size is the ratio of both amplitudes in SI units,
    /// and its angle how far the output is ahead.
    #[must_use]
    pub fn values(&self, output: usize, input: usize) -> Vec<Complex> {
        if output >= self.outputs.len() || input >= self.inputs.len() {
            return Vec::new();
        }
        self.values.iter().map(|row| row[output * self.inputs.len() + input]).collect()
    }

    /// The ratio of both amplitudes in SI units at every frequency.
    #[must_use]
    pub fn gain(&self, output: usize, input: usize) -> Vec<f64> {
        self.values(output, input).into_iter().map(Complex::abs).collect()
    }

    /// The gain in decibels.
    #[must_use]
    pub fn gain_db(&self, output: usize, input: usize) -> Vec<f64> {
        self.gain(output, input).into_iter().map(|gain| 20.0 * gain.log10()).collect()
    }

    /// How far the output is ahead of the input at every frequency, in degrees.
    ///
    /// The first value is above -180 and at most 180. From there on, whole
    /// turns are added such that no step is larger than half a turn. The
    /// frequencies must be close enough together for that to be right.
    #[must_use]
    pub fn phase(&self, output: usize, input: usize) -> Vec<f64> {
        continuous_phase(&self.values(output, input))
    }
}

/// The angles of a row of responses in degrees, as
/// [`FrequencyResponse::phase`] gives them.
#[must_use]
pub fn continuous_phase(values: &[Complex]) -> Vec<f64> {
    let mut last: Option<f64> = None;
    let unwrap = |value: &Complex| {
        let angle = value.arg().to_degrees();
        let turns = last.map_or(0.0, |last| ((last - angle) / 360.0).round());
        last = Some(angle + 360.0 * turns);
        angle + 360.0 * turns
    };
    values.iter().map(unwrap).collect()
}

/// Frequencies from `from` to `to` in Hz that grow by a constant factor, with
/// about `per_decade` of them for each factor of ten. Both ends are included.
/// The list is empty if the range makes no sense, or if it would have more than
/// ten million entries.
#[must_use]
pub fn logarithmic(from: f64, to: f64, per_decade: u32) -> Vec<f64> {
    if !(from > 0.0 && to > from && to.is_finite() && per_decade > 0) {
        return Vec::new();
    }
    let decades = (to / from).log10();
    let steps = (decades * f64::from(per_decade)).ceil().max(1.0);
    // The ratio of both ends can also be infinite.
    if steps >= 1e7 {
        return Vec::new();
    }
    let mut frequencies = vec![from];
    let mut k = 1.0;
    while k < steps {
        frequencies.push(from * 10.0_f64.powf(decades * k / steps));
        k += 1.0;
    }
    frequencies.push(to);
    frequencies
}

/// The equations at one complex frequency, with a fixed pattern.
pub(crate) struct Pencil<'a> {
    linear: &'a Linear,
    factored: Factored<Complex>,
}

impl<'a> Pencil<'a> {
    pub fn new(linear: &'a Linear) -> Outcome<Self> {
        let fixed = linear.e.entries.iter().chain(&linear.a.entries);
        let fixed = fixed.map(|(row, column, _)| (*row, *column));
        let delayed = linear.delays.iter().flat_map(|delay| {
            let own = delay.variables.iter().chain(&delay.rates);
            own.map(|(column, _)| (delay.row, *column))
        });
        let factored = Factored::new(linear.a.rows, fixed.chain(delayed));
        let factored = factored.map_err(|singular| vec![linear.undetermined(singular.column)])?;
        Ok(Self { linear, factored })
    }

    /// The response at `s`, or the variable that is not determined there.
    pub fn solve(&mut self, s: Complex) -> Result<Vec<Complex>, usize> {
        let linear = self.linear;
        let lag = |seconds: f64| (s * -seconds).exp();
        let rates = linear.e.entries.iter().map(|entry| s * entry.2);
        let own = linear.a.entries.iter().map(|entry| Complex::from(-entry.2));
        let delayed = linear.delays.iter().flat_map(|delay| {
            let factor = -lag(delay.seconds);
            let variables = delay.variables.iter().map(move |(_, value)| factor * *value);
            variables.chain(delay.rates.iter().map(move |(_, value)| factor * s * *value))
        });
        self.factored.load(rates.chain(own).chain(delayed)).map_err(|error| error.column)?;

        let (inputs, outputs) = (linear.inputs.len(), linear.outputs.len());
        let mut result = vec![Complex::default(); inputs * outputs];
        for input in 0..inputs {
            let mut right = vec![Complex::default(); linear.a.rows];
            for (row, _, value) in linear.b.entries.iter().filter(|entry| entry.1 == input) {
                right[*row] += Complex::from(*value);
            }
            for delay in &linear.delays {
                for (_, value) in delay.inputs.iter().filter(|(own, _)| *own == input) {
                    right[delay.row] += lag(delay.seconds) * *value;
                }
            }
            let solution = self.factored.solve(&right);
            for (output, column, value) in &linear.c.entries {
                result[output * inputs + input] += solution[*column] * *value;
            }
            for (output, _, value) in linear.d.entries.iter().filter(|entry| entry.1 == input) {
                result[output * inputs + input] += Complex::from(*value);
            }
        }
        if result.iter().all(|value| value.is_finite()) { Ok(result) } else { Err(0) }
    }
}

impl Linear {
    fn undetermined(&self, column: usize) -> rustscape_ir::Diagnostic {
        let name = self.variables.get(column).map_or("a variable", |own| &own.name);
        error(format!("no linear equation determines `{name}`"))
            .help("the equations are singular at this point; linearise one nearby")
    }

    /// The response of each output to each input at a complex frequency in
    /// radians per second, output by output.
    ///
    /// # Errors
    ///
    /// Fails if the response is unbounded there, as at a pole.
    pub fn transfer(&self, s: Complex) -> Outcome<Vec<Complex>> {
        Pencil::new(self)?.solve(s).map_err(|column| vec![self.unbounded(s, column)])
    }

    /// How uncertain a response is because the entries of the matrices are
    /// rounded, with a wide margin. It is found from what small changes of the
    /// entries do.
    pub(crate) fn rounding(&self, s: Complex, at: usize) -> f64 {
        const CHANGE: f64 = 1e-9;
        const MARGIN: f64 = 1e-12;
        let Ok(exact) = self.transfer(s) else { return f64::INFINITY };
        let mut largest = 0.0_f64;
        for run in 0..3 {
            let mut draws = Draws::new(0, run);
            let mut moved = self.clone();
            for matrix in [&mut moved.e, &mut moved.a, &mut moved.b, &mut moved.c, &mut moved.d] {
                for (_, _, value) in &mut matrix.entries {
                    *value *= 1.0 + CHANGE * (2.0 * draws.number() - 1.0);
                }
            }
            let Ok(moved) = moved.transfer(s) else { return f64::INFINITY };
            largest = largest.max((moved[at] - exact[at]).abs());
        }
        largest / CHANGE * MARGIN
    }

    pub(crate) fn unbounded(&self, s: Complex, column: usize) -> rustscape_ir::Diagnostic {
        let name = self.variables.get(column).map_or("a variable", |own| &own.name);
        error(format!("the response is unbounded at {s} rad/s"))
            .help(format!("`{name}` grows without limit there; choose other frequencies"))
    }

    /// The response to small oscillations at each frequency, given in Hz.
    ///
    /// The sparse equations are solved for each frequency with one ordering, so
    /// large networks need not be reduced first.
    ///
    /// # Errors
    ///
    /// Fails if a frequency is negative or not finite, or the response is
    /// unbounded there, such as that of an integrator at zero.
    pub fn frequency_response(&self, frequencies: &[f64]) -> Outcome<FrequencyResponse> {
        let valid = |frequency: &&f64| frequency.is_finite() && **frequency >= 0.0;
        if let Some(wrong) = frequencies.iter().find(|frequency| !valid(frequency)) {
            return Err(vec![error(format!("{wrong} Hz is not a frequency"))]);
        }
        let mut pencil = Pencil::new(self)?;
        let mut values = Vec::with_capacity(frequencies.len());
        for frequency in frequencies {
            let s = Complex::new(0.0, std::f64::consts::TAU * frequency);
            values.push(pencil.solve(s).map_err(|column| vec![self.unbounded(s, column)])?);
        }
        Ok(FrequencyResponse {
            frequencies: frequencies.to_vec(),
            inputs: self.inputs.clone(),
            outputs: self.outputs.clone(),
            values,
        })
    }
}
