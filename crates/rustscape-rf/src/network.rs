//! S-parameters over frequency and their other forms.

use std::f64::consts::TAU;

use rustscape_ir::Diagnostic;
use rustscape_solve::Complex;

use crate::matrix::{Matrix, ONE, ZERO, power, size};
use crate::unusable;

/// The S-parameters of a circuit at some frequencies.
#[derive(Debug, Clone, PartialEq)]
pub struct Network {
    frequencies: Vec<f64>,
    references: Vec<Complex>,
    s: Vec<Matrix>,
}

/// What to take where a file has no data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Beyond {
    /// Nothing: this is an error.
    #[default]
    Refuse,
    /// The values at the nearest end.
    Hold,
}

/// Where a value came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// There is data for this frequency.
    Exact,
    /// It lies on straight lines between the real and the imaginary parts at the
    /// frequencies on both sides.
    Between,
    /// It is that of the nearest end.
    Beyond,
}

/// Voltages and currents of all ports for a wave of size one into each of them.
pub(crate) struct Ends {
    pub v: Matrix,
    pub i: Matrix,
}

/// One over the root of the real part of each reference.
fn roots(references: &[Complex]) -> Vec<Complex> {
    references.iter().map(|own| Complex::from(1.0 / own.re.sqrt())).collect()
}

fn ends(s: &Matrix, references: &[Complex]) -> Ends {
    let one = Matrix::diagonal(&vec![ONE; references.len()]);
    let opposite: Vec<Complex> = references.iter().map(|own| own.conj()).collect();
    let v = Matrix::diagonal(&opposite).plus(&s.clone().scaled_rows(references));
    let roots = roots(references);
    Ends { v: v.scaled_rows(&roots), i: one.minus(s).scaled_rows(&roots) }
}

/// The currents for a wave of size one into each port, each multiplied by the root
/// of the resistance of its port.
fn rest(s: &Matrix) -> Matrix {
    Matrix::diagonal(&vec![ONE; s.rows()]).minus(s)
}

/// The matrix `X` with `X below = above`, where both have a row for each port and
/// `below` came from S-parameters by a difference: what is left of numbers of the
/// size of one after rounding could as well be zero.
fn ratio(above: &Matrix, below: &Matrix, s: &Matrix) -> Option<Matrix> {
    let largest = s.values().iter().map(|own| size(*own)).fold(1.0, f64::max);
    below.divide_above(above, 1e-14 * largest)
}

/// The S-parameters for voltages and currents.
fn waves(ends: &Ends, references: &[Complex]) -> Option<Matrix> {
    let roots: Vec<Complex> = roots(references).iter().map(|own| *own * 0.5).collect();
    let opposite: Vec<Complex> = references.iter().map(|own| own.conj()).collect();
    let a = ends.v.plus(&ends.i.clone().scaled_rows(references)).scaled_rows(&roots);
    let b = ends.v.minus(&ends.i.clone().scaled_rows(&opposite)).scaled_rows(&roots);
    a.divide(&b)
}

fn check_references(references: &[Complex]) -> Result<(), Diagnostic> {
    match references.iter().find(|own| !(own.re > 0.0 && own.is_finite())) {
        Some(own) => Err(unusable(format!("{own} ohms cannot be a reference impedance"))
            .help("its real part must be above zero")),
        None => Ok(()),
    }
}

impl Network {
    /// A network from its S-parameters at frequencies in Hz that rise. Each
    /// matrix has a row for each port where a wave goes out, and a column for
    /// each where it comes in.
    ///
    /// # Errors
    ///
    /// Fails if sizes do not fit, a number is not finite, frequencies do not
    /// rise, or a reference has no positive real part.
    pub fn new(
        frequencies: Vec<f64>,
        references: Vec<Complex>,
        s: Vec<Matrix>,
    ) -> Result<Self, Diagnostic> {
        check_references(&references)?;
        if references.is_empty() {
            return Err(unusable("a network needs a port"));
        }
        if frequencies.len() != s.len() {
            let text = format!("{} frequencies have {} matrices", frequencies.len(), s.len());
            return Err(unusable(text));
        }
        let ports = references.len();
        if s.iter().any(|own| own.rows() != ports || own.columns() != ports) {
            return Err(unusable(format!("a matrix does not have {ports} rows and columns")));
        }
        if let Some(wrong) = frequencies.iter().find(|own| !(own.is_finite() && **own >= 0.0)) {
            return Err(unusable(format!("{wrong} Hz is not a frequency")));
        }
        let pairs = frequencies.iter().zip(frequencies.iter().skip(1));
        if let Some((low, high)) = pairs.clone().find(|(low, high)| low >= high) {
            let text = format!("frequencies must rise, but {high} Hz follows {low} Hz");
            return Err(unusable(text));
        }
        if let Some(wrong) = s.iter().position(|own| !own.is_finite()) {
            let text = format!("an S-parameter at {} Hz is not finite", frequencies[wrong]);
            return Err(unusable(text));
        }
        Ok(Self { frequencies, references, s })
    }

    /// The frequencies in Hz.
    #[must_use]
    pub fn frequencies(&self) -> &[f64] {
        &self.frequencies
    }

    /// The reference impedance of each port in ohms.
    #[must_use]
    pub fn references(&self) -> &[Complex] {
        &self.references
    }

    /// The number of ports.
    #[must_use]
    pub fn ports(&self) -> usize {
        self.references.len()
    }

    /// The matrix of S-parameters at each frequency.
    #[must_use]
    pub fn matrices(&self) -> &[Matrix] {
        &self.s
    }

    /// One S-parameter at every frequency, as `s(2, 1)` for the wave that leaves
    /// port 2 for one into port 1. It is empty if there is no such port.
    #[must_use]
    pub fn s(&self, to: usize, from: usize) -> Vec<Complex> {
        let (Some(row), Some(column)) = (to.checked_sub(1), from.checked_sub(1)) else {
            return Vec::new();
        };
        self.s.iter().filter_map(|own| own.get(row, column)).collect()
    }

    /// The size of an S-parameter in decibels at every frequency.
    #[must_use]
    pub fn decibels(&self, to: usize, from: usize) -> Vec<f64> {
        self.s(to, from).into_iter().map(|own| 10.0 * libm::log10(power(own))).collect()
    }

    fn mapped(
        &self,
        what: &str,
        map: impl Fn(&Matrix) -> Option<Matrix>,
    ) -> Result<Vec<Matrix>, Diagnostic> {
        let one = |(frequency, s): (&f64, &Matrix)| {
            map(s).ok_or_else(|| {
                let text = format!("the network has no {what} at {frequency} Hz");
                Diagnostic::error("no-such-form", text)
                    .help("its S-parameters exist all the same; other forms may exist too")
            })
        };
        self.frequencies.iter().zip(&self.s).map(one).collect()
    }

    /// The matrix of impedances in ohms at each frequency.
    ///
    /// # Errors
    ///
    /// Fails where there is none, as for a part that only lies in series.
    pub fn impedances(&self) -> Result<Vec<Matrix>, Diagnostic> {
        self.mapped("impedances", |s| {
            let x = ratio(&self.voltages(s), &rest(s), s)?;
            Some(self.with_roots(&x, |_| 1.0))
        })
    }

    /// The matrix of admittances in 1/ohm at each frequency.
    ///
    /// # Errors
    ///
    /// Fails where there is none, as for a part that only lies across.
    pub fn admittances(&self) -> Result<Vec<Matrix>, Diagnostic> {
        self.mapped("admittances", |s| {
            // In units of the references, voltages are numbers of the size of one.
            let units = |k: usize| 1.0 / size(self.references[k]);
            let scale: Vec<Complex> = (0..self.ports()).map(|k| units(k).into()).collect();
            let x = ratio(&rest(s), &self.voltages(s).scaled_rows(&scale), s)?;
            Some(self.with_roots(&x, units))
        })
    }

    /// The voltages for a wave of size one into each port, each multiplied by the
    /// root of the resistance of its port.
    fn voltages(&self, s: &Matrix) -> Matrix {
        let opposite: Vec<Complex> = self.references.iter().map(|own| own.conj()).collect();
        Matrix::diagonal(&opposite).plus(&s.clone().scaled_rows(&self.references))
    }

    /// Puts the roots of the resistances back: a row is divided by that of its port,
    /// and a column multiplied by that of its port and by `unit`.
    fn with_roots(&self, own: &Matrix, unit: impl Fn(usize) -> f64) -> Matrix {
        let root = |k: usize| self.references[k].re.sqrt();
        let mut own = own.clone();
        for i in 0..self.ports() {
            for j in 0..self.ports() {
                own[(i, j)] = own[(i, j)] * (root(j) * unit(j) / root(i));
            }
        }
        own
    }

    /// The matrix `[A, B; C, D]` of a two-port at each frequency, with
    /// `v1 = A v2 + B i` and `i1 = C v2 + D i`, where `i` leaves port 2.
    ///
    /// # Errors
    ///
    /// Fails for other numbers of ports, and where nothing reaches port 2.
    pub fn chains(&self) -> Result<Vec<Matrix>, Diagnostic> {
        self.need_two()?;
        self.mapped("matrix ABCD", |s| {
            // The first column belongs to a wave that makes one of size one leave port
            // 2. Then the matrix at port 2 is never singular, however little passes.
            let through = s[(1, 0)];
            if through == ZERO {
                return None;
            }
            let own = ends(s, &self.references);
            let unit = ONE / through;
            let root = 1.0 / self.references[1].re.sqrt();
            let far = [self.references[1] * root, own.v[(1, 1)], root.into(), -own.i[(1, 1)]];
            let near = [own.v[(0, 0)] * unit, own.v[(0, 1)], own.i[(0, 0)] * unit, own.i[(0, 1)]];
            Matrix::from_rows(2, 2, far.to_vec())?.divide(&Matrix::from_rows(2, 2, near.to_vec())?)
        })
    }

    pub(crate) fn need_two(&self) -> Result<(), Diagnostic> {
        if self.ports() == 2 {
            return Ok(());
        }
        Err(unusable(format!("this is known for two ports only, and there are {}", self.ports())))
    }

    /// A network from the voltages and currents of all ports in as many cases as
    /// there are ports.
    pub(crate) fn from_ends(
        frequencies: Vec<f64>,
        references: Vec<Complex>,
        list: &[Ends],
    ) -> Result<Self, Diagnostic> {
        check_references(&references)?;
        let fits =
            |own: &Matrix| (own.rows(), own.columns()) == (references.len(), references.len());
        if !list.iter().all(|own| fits(&own.v) && fits(&own.i)) {
            return Err(unusable(format!("a matrix does not fit {} ports", references.len())));
        }
        let mut s = Vec::new();
        for (k, own) in list.iter().enumerate() {
            s.push(waves(own, &references).ok_or_else(|| {
                let place = frequencies.get(k).copied().unwrap_or(f64::NAN);
                let text = format!("there are no S-parameters for these numbers at {place} Hz");
                Diagnostic::error("no-such-form", text)
            })?);
        }
        Self::new(frequencies, references, s)
    }

    /// A network from its impedances in ohms.
    ///
    /// # Errors
    ///
    /// Fails like [`new`](Self::new), or if there are no S-parameters, which
    /// happens only for parts that can oscillate at the references.
    pub fn from_impedances(
        frequencies: Vec<f64>,
        references: Vec<Complex>,
        z: Vec<Matrix>,
    ) -> Result<Self, Diagnostic> {
        let one = Matrix::diagonal(&vec![ONE; references.len()]);
        let list: Vec<Ends> = z.into_iter().map(|v| Ends { v, i: one.clone() }).collect();
        Self::from_ends(frequencies, references, &list)
    }

    /// A network from its admittances in 1/ohm.
    ///
    /// # Errors
    ///
    /// Fails like [`from_impedances`](Self::from_impedances).
    pub fn from_admittances(
        frequencies: Vec<f64>,
        references: Vec<Complex>,
        y: Vec<Matrix>,
    ) -> Result<Self, Diagnostic> {
        let one = Matrix::diagonal(&vec![ONE; references.len()]);
        let list: Vec<Ends> = y.into_iter().map(|i| Ends { v: one.clone(), i }).collect();
        Self::from_ends(frequencies, references, &list)
    }

    /// A two-port from its matrices `[A, B; C, D]`, as [`chains`](Self::chains)
    /// gives them.
    ///
    /// # Errors
    ///
    /// Fails like [`from_impedances`](Self::from_impedances).
    pub fn from_chains(
        frequencies: Vec<f64>,
        references: [Complex; 2],
        chains: &[Matrix],
    ) -> Result<Self, Diagnostic> {
        if chains.iter().any(|own| (own.rows(), own.columns()) != (2, 2)) {
            return Err(unusable("a matrix ABCD has two rows and two columns"));
        }
        // The columns are a voltage at port 2 and a current out of it.
        let ends = |own: &Matrix| {
            let v = vec![own[(0, 0)], own[(0, 1)], ONE, ZERO];
            let i = vec![own[(1, 0)], own[(1, 1)], ZERO, -ONE];
            Some(Ends { v: Matrix::from_rows(2, 2, v)?, i: Matrix::from_rows(2, 2, i)? })
        };
        let list: Vec<Ends> = chains.iter().filter_map(ends).collect();
        Self::from_ends(frequencies, references.to_vec(), &list)
    }

    /// A two-port from its hybrid parameters: `v1 = h11 i1 + h12 v2` and
    /// `i2 = h21 i1 + h22 v2`.
    pub(crate) fn from_hybrids(
        frequencies: Vec<f64>,
        references: Vec<Complex>,
        hybrids: &[Matrix],
        inverse: bool,
    ) -> Result<Self, Diagnostic> {
        let ends = |own: &Matrix| {
            let first = Matrix::from_rows(2, 2, vec![own[(0, 0)], own[(0, 1)], ZERO, ONE])?;
            let second = Matrix::from_rows(2, 2, vec![ONE, ZERO, own[(1, 0)], own[(1, 1)]])?;
            // The parameters G exchange voltage and current everywhere.
            Some(if inverse { Ends { v: second, i: first } } else { Ends { v: first, i: second } })
        };
        let list: Vec<Ends> = hybrids.iter().filter_map(ends).collect();
        Self::from_ends(frequencies, references, &list)
    }

    /// The same network for other reference impedances.
    ///
    /// # Errors
    ///
    /// Fails if their number does not fit or one has no positive real part.
    pub fn renormalised(&self, references: &[Complex]) -> Result<Self, Diagnostic> {
        if references.len() != self.ports() {
            let text = format!("{} ports need as many references", self.ports());
            return Err(unusable(text));
        }
        if references == self.references {
            return Ok(self.clone());
        }
        let list: Vec<Ends> = self.s.iter().map(|s| ends(s, &self.references)).collect();
        Self::from_ends(self.frequencies.clone(), references.to_vec(), &list)
    }

    /// Two two-ports one after the other: port 2 of the first is connected with
    /// port 1 of the second.
    ///
    /// # Errors
    ///
    /// Fails for other numbers of ports, if the frequencies differ, or if both together
    /// have no answer, as two circuits that amplify can.
    pub fn then(&self, next: &Self) -> Result<Self, Diagnostic> {
        if self.frequencies != next.frequencies {
            return Err(unusable("both networks need the same frequencies"));
        }
        self.need_two()?;
        next.need_two()?;
        // Waves pass from one to the other where both have the same real reference. The
        // matrices ABCD would lose all digits of what hardly passes.
        let middle = Complex::from(self.references[1].re);
        let between = |own: &Self, references: [Complex; 2]| {
            if own.references == references {
                Ok(own.clone())
            } else {
                own.renormalised(&references)
            }
        };
        let first = between(self, [self.references[0], middle])?;
        let second = between(next, [middle, next.references[1]])?;
        let mut list = Vec::new();
        for ((a, b), frequency) in first.s.iter().zip(&second.s).zip(&self.frequencies) {
            let below = ONE - a[(1, 1)] * b[(0, 0)];
            if below == ZERO {
                return Err(unusable(format!("both networks have no answer at {frequency} Hz")));
            }
            let echo = ONE / below;
            list.push(
                Matrix::from_rows(
                    2,
                    2,
                    vec![
                        a[(0, 0)] + a[(0, 1)] * b[(0, 0)] * a[(1, 0)] * echo,
                        a[(0, 1)] * b[(0, 1)] * echo,
                        b[(1, 0)] * a[(1, 0)] * echo,
                        b[(1, 1)] + b[(1, 0)] * a[(1, 1)] * b[(0, 1)] * echo,
                    ],
                )
                .ok_or_else(|| unusable("the networks have no matrix"))?,
            );
        }
        Self::new(self.frequencies.clone(), vec![self.references[0], next.references[1]], list)
    }

    /// The S-parameters at any frequency in Hz, and where they came from.
    ///
    /// # Errors
    ///
    /// Fails outside of the data unless `beyond` says what to take, and if there
    /// is no data.
    pub fn at(&self, frequency: f64, beyond: Beyond) -> Result<(Matrix, Place), Diagnostic> {
        let above = self.frequencies.partition_point(|own| *own < frequency);
        if self.frequencies.get(above) == Some(&frequency) {
            return Ok((self.s[above].clone(), Place::Exact));
        }
        let (Some(first), Some(last)) = (self.frequencies.first(), self.frequencies.last()) else {
            return Err(unusable("the network has no frequencies"));
        };
        if above > 0 && above < self.frequencies.len() {
            let (low, high) = (self.frequencies[above - 1], self.frequencies[above]);
            let part = (frequency - low) / (high - low);
            let own = self.s[above - 1].clone().scaled(1.0 - part);
            return Ok((own.plus(&self.s[above].clone().scaled(part)), Place::Between));
        }
        if beyond == Beyond::Refuse || !frequency.is_finite() {
            let text =
                format!("there is no data for {frequency} Hz, only from {first} to {last} Hz");
            return Err(Diagnostic::error("outside-data", text)
                .help("choose other frequencies, or allow the values at the nearest end"));
        }
        Ok((self.s[if above == 0 { 0 } else { above - 1 }].clone(), Place::Beyond))
    }

    /// The delay of a group of waves, `-d(phase)/d(angular frequency)`, in
    /// seconds at every frequency.
    ///
    /// The slope is that of a parabola through three frequencies next to each
    /// other, so they must lie close together. Where nothing passes it is not a
    /// number. The list is empty for less than two frequencies.
    #[must_use]
    pub fn group_delay(&self, to: usize, from: usize) -> Vec<f64> {
        let s = self.s(to, from);
        let count = s.len();
        if count < 2 {
            return Vec::new();
        }
        let slope = |k: usize| {
            if count == 2 {
                return (s[1] - s[0]) * (1.0 / (self.frequencies[1] - self.frequencies[0]));
            }
            let first = k.saturating_sub(1).min(count - 3);
            let x: Vec<f64> = (first..first + 3).map(|j| self.frequencies[j]).collect();
            (0..3).fold(ZERO, |sum, j| {
                let (a, b) = (x[(j + 1) % 3], x[(j + 2) % 3]);
                let weight = (2.0 * self.frequencies[k] - a - b) / ((x[j] - a) * (x[j] - b));
                sum + s[first + j] * weight
            })
        };
        (0..count).map(|k| -(slope(k) / s[k]).im / TAU).collect()
    }

    /// The largest factor between waves that go out and waves that come in, at
    /// every frequency. Above one, the network gives out power.
    #[must_use]
    pub fn largest_gains(&self) -> Vec<f64> {
        self.s.iter().map(Matrix::largest_gain).collect()
    }

    /// The largest difference between `S(i, j)` and `S(j, i)`. It is zero for a
    /// reciprocal network.
    #[must_use]
    pub fn asymmetry(&self) -> f64 {
        let one = |own: &Matrix| {
            let left = own.minus(&own.transpose());
            left.values().iter().map(|own| power(*own)).fold(0.0, f64::max)
        };
        self.s.iter().map(one).fold(0.0, f64::max).sqrt()
    }
}
