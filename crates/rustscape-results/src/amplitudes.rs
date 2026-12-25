//! Amplitudes, phases and waveforms of a model with phasors.

use std::f64::consts::TAU;

use rustscape_compile::PhasorKind;
use rustscape_ir::Diagnostic;
use rustscape_units::Unit;

use crate::names::{error, unknown};
use crate::recorded::Results;

/// The recorded parts of a variable that alternates.
#[derive(Debug, Default)]
struct Parts {
    /// What does not alternate, with the rate at which it grows.
    steady: Option<(Vec<f64>, f64)>,
    real: Option<Vec<f64>>,
    imaginary: Option<Vec<f64>>,
}

impl Results {
    /// The nominal frequency in hertz, if the model was compiled with phasors.
    #[must_use]
    pub fn phasor_frequency(&self) -> Option<f64> {
        self.frequency
    }

    /// The peak amplitude of a variable that alternates, in SI units. The name
    /// is that of the original model, such as `load.i`. An effective value is
    /// smaller by the square root of two.
    ///
    /// # Errors
    ///
    /// Fails if the variable has no amplitude, or it was not recorded.
    pub fn amplitude(&self, name: &str) -> Result<Vec<f64>, Diagnostic> {
        let (re, im) = self.pair(name)?;
        Ok(re.iter().zip(&im).map(|(re, im)| re.hypot(*im)).collect())
    }

    /// The phase of a variable that alternates, in radians from `-pi` to `pi`.
    /// It is zero for `sin(2*pi*f*time)` and positive for what is ahead of it.
    ///
    /// # Errors
    ///
    /// Fails like [`amplitude`](Self::amplitude).
    pub fn phase(&self, name: &str) -> Result<Vec<f64>, Diagnostic> {
        let (re, im) = self.pair(name)?;
        Ok(re.iter().zip(&im).map(|(re, im)| im.atan2(*re)).collect())
    }

    /// The value of a variable of the original model at some times, in SI
    /// units. What was recorded changes slowly and is interpolated linearly
    /// between two moments; the oscillation is added to that. At the time of an
    /// event, the value is that just after it.
    ///
    /// # Errors
    ///
    /// Fails if the variable was not recorded or a time is outside the results.
    pub fn waveform(&self, name: &str, times: &[f64]) -> Result<Vec<f64>, Diagnostic> {
        let parts = if self.parts.iter().flatten().any(|(whole, _)| whole == name) {
            self.gather(name)?
        } else {
            let values = self.series(name)?.si().to_vec();
            Parts { steady: Some((values, 0.0)), ..Parts::default() }
        };
        let recorded = self.times()?;
        let speed = TAU * self.frequency.unwrap_or(0.0);
        let mut made = Vec::with_capacity(times.len());
        for time in times {
            let after = recorded.partition_point(|own| own <= time);
            let inside = after > 0 && recorded.last().is_some_and(|last| time <= last);
            if !inside {
                return Err(
                    error(format!("nothing was recorded at {time} s")).with_code("invalid-request")
                );
            }
            let (left, right) = (after - 1, after.min(recorded.len() - 1));
            let length = recorded[right] - recorded[left];
            let share = if length > 0.0 { (time - recorded[left]) / length } else { 0.0 };
            let at = |list: &[f64]| list[left] + share * (list[right] - list[left]);
            let mean = parts.steady.as_ref().map_or(0.0, |(own, rate)| at(own) + rate * time);
            let real = parts.real.as_deref().map_or(0.0, at);
            let imaginary = parts.imaginary.as_deref().map_or(0.0, at);
            let (sine, cosine) = (speed * time).sin_cos();
            made.push(mean + real * sine + imaginary * cosine);
        }
        Ok(made)
    }

    /// The declared unit of a variable, of which parts can be recorded.
    ///
    /// # Errors
    ///
    /// Fails if nothing of it was recorded.
    pub fn unit_of(&self, name: &str) -> Result<&Unit, Diagnostic> {
        let whole = |part: &Option<(String, PhasorKind)>| {
            part.as_ref().is_some_and(|(whole, _)| whole == name)
        };
        let column = match self.parts.iter().position(whole) {
            Some(column) => column,
            None => self.index(name)?,
        };
        Ok(&self.columns()[column].unit)
    }

    fn pair(&self, name: &str) -> Result<(Vec<f64>, Vec<f64>), Diagnostic> {
        if self.frequency.is_none() {
            self.index(name)?;
            let text = format!("there is no amplitude of `{name}` in a run without phasors");
            return Err(error(text)
                .with_code("invalid-request")
                .help("compile the model with the option `phasor`"));
        }
        let mut own = self.parts.iter().flatten().filter(|(whole, _)| whole == name);
        if own.any(|(_, kind)| matches!(kind, PhasorKind::Offset(_))) {
            let text = format!("`{name}` is an angle that turns, so it has no amplitude");
            return Err(error(text).with_code("invalid-request"));
        }
        let parts = self.gather(name)?;
        match (parts.real, parts.imaginary) {
            (Some(re), Some(im)) => Ok((re, im)),
            _ => Err(error(format!("both parts of the amplitude of `{name}` must be recorded"))
                .with_code("unknown-name")),
        }
    }

    fn gather(&self, name: &str) -> Result<Parts, Diagnostic> {
        let mut parts = Parts::default();
        let mut found = false;
        for (column, part) in self.parts.iter().enumerate() {
            let Some((_, kind)) = part.as_ref().filter(|(whole, _)| whole == name) else {
                continue;
            };
            found = true;
            let values = self.read(column + 1, 0..self.rows())?;
            match kind {
                PhasorKind::Real => parts.real = Some(values),
                PhasorKind::Imaginary => parts.imaginary = Some(values),
                PhasorKind::Offset(rate) => parts.steady = Some((values, *rate)),
                _ => parts.steady = Some((values, 0.0)),
            }
        }
        if found {
            return Ok(parts);
        }
        if self.columns().iter().any(|own| own.name == name) {
            let text = format!("`{name}` does not alternate, so it has no amplitude");
            return Err(error(text).with_code("invalid-request"));
        }
        let known = self.parts.iter().flatten().map(|(whole, _)| whole.as_str());
        Err(unknown("there is no recorded amplitude of", name, known))
    }
}
