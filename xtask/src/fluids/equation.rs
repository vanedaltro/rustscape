//! States of a fluid from an equation for its Helmholtz energy.

use super::jet::{Jet, sum};

/// A term `n * d^a * t^b`, times `exp(-d^c)` unless `c` is zero.
pub type Term = (f64, f64, f64, i32);

/// The sum of terms with powers of the reduced density and inverse temperature.
pub fn powers(terms: &[Term], d: Jet, t: Jet) -> Jet {
    sum(terms.iter().map(|&(n, a, b, c)| {
        let term = d.power(a) * t.power(b) * n;
        if c == 0 { term } else { term * (d.power(f64::from(c)) * -1.0).exp() }
    }))
}

/// Published correlations for one fluid, in SI units.
pub struct Fluid {
    pub critical_temperature: f64,
    pub critical_pressure: f64,
    pub critical_density: f64,
    /// Specific gas constant.
    pub gas_constant: f64,
    /// The parts of the Helmholtz energy over `R*T`, of the reduced density and
    /// the reduced inverse temperature.
    pub ideal: fn(Jet, Jet) -> Jet,
    pub residual: fn(Jet, Jet) -> Jet,
    /// Of density and temperature.
    pub viscosity: fn(f64, f64) -> f64,
    pub conductivity: fn(f64, f64) -> f64,
}

/// A state with one phase.
#[derive(Debug, Clone, Copy)]
pub struct State {
    pub density: f64,
    pub temperature: f64,
    pub pressure: f64,
    /// Specific internal energy.
    pub energy: f64,
    pub entropy: f64,
    /// Specific Gibbs energy.
    pub gibbs: f64,
    /// Specific heats at constant volume and pressure.
    pub cv: f64,
    pub cp: f64,
    /// Derivatives of the pressure by density and temperature.
    pressure_by_density: f64,
    pressure_by_temperature: f64,
    energy_by_density: f64,
}

/// Rounds after which a search has failed.
const ROUNDS: usize = 100;

impl State {
    /// How much the specific volume shrinks for each pascal while the energy stays.
    pub fn compressibility(&self) -> f64 {
        let rise = self.pressure_by_density
            - self.pressure_by_temperature * self.energy_by_density / self.cv;
        (self.density.powi(2) * rise).recip()
    }
}

impl Fluid {
    pub fn state(&self, density: f64, temperature: f64) -> State {
        let r = self.gas_constant;
        let (delta, tau) =
            (density / self.critical_density, self.critical_temperature / temperature);
        let (d, t) = (Jet::density(delta), Jet::temperature(tau));
        let residual = (self.residual)(d, t);
        let whole = (self.ideal)(d, t) + residual;
        let compressibility = 1.0 + delta * residual.d;
        let pressure_by_density =
            r * temperature * (1.0 + 2.0 * delta * residual.d + delta * delta * residual.dd);
        let pressure_by_temperature =
            density * r * (1.0 + delta * residual.d - delta * tau * residual.dt);
        let cv = -r * tau * tau * whole.tt;
        let stretch = temperature * (pressure_by_temperature / density).powi(2);
        State {
            density,
            temperature,
            pressure: density * r * temperature * compressibility,
            energy: r * temperature * tau * whole.t,
            entropy: r * (tau * whole.t - whole.value),
            gibbs: r * temperature * (whole.value + compressibility),
            cv,
            cp: cv + stretch / pressure_by_density,
            pressure_by_density,
            pressure_by_temperature,
            energy_by_density: r * temperature * tau * residual.dt / self.critical_density,
        }
    }

    /// The state at a pressure and temperature, next to a guess of the density.
    fn at(&self, pressure: f64, temperature: f64, density: f64) -> Result<State, String> {
        let mut state = self.state(density, temperature);
        for _ in 0..ROUNDS {
            let step = (pressure - state.pressure) / state.pressure_by_density;
            let step = step.clamp(-0.3 * state.density, 0.3 * state.density);
            state = self.state(state.density + step, temperature);
            if step.abs() <= 1e-13 * state.density {
                return Ok(state);
            }
        }
        Err(format!("no density at {pressure} Pa and {temperature} K"))
    }

    /// The state at a pressure and energy, next to another state.
    pub fn next(&self, from: &State, pressure: f64, energy: f64) -> Result<State, String> {
        let mut state = *from;
        for _ in 0..ROUNDS {
            let (dp, du) = (pressure - state.pressure, energy - state.energy);
            let determinant = state.pressure_by_density * state.cv
                - state.pressure_by_temperature * state.energy_by_density;
            let density = (dp * state.cv - state.pressure_by_temperature * du) / determinant;
            let temperature =
                (state.pressure_by_density * du - state.energy_by_density * dp) / determinant;
            let share = (0.1 * state.density / density.abs())
                .min(0.1 * state.temperature / temperature.abs())
                .min(1.0);
            state = self
                .state(state.density + share * density, state.temperature + share * temperature);
            if density.abs() <= 1e-12 * state.density
                && temperature.abs() <= 1e-12 * state.temperature
            {
                return Ok(state);
            }
        }
        Err(format!("no state at {pressure} Pa and {energy} J/kg"))
    }

    /// Liquid and vapour in equilibrium: equal pressures, temperatures and Gibbs
    /// energies. Starts from states nearby.
    pub fn saturated(
        &self,
        pressure: f64,
        liquid: &State,
        vapour: &State,
    ) -> Result<(State, State), String> {
        // The slope of the curve says where it goes on: dp/dT = ds/dv.
        let rise =
            (vapour.density.recip() - liquid.density.recip()) / (vapour.entropy - liquid.entropy);
        let ahead = rise * vapour.pressure * (pressure / vapour.pressure).ln();
        let mut temperature = liquid.temperature + ahead;
        // At a constant temperature the vapour would become too dense for one.
        let denser = pressure / vapour.pressure * vapour.temperature / temperature;
        let (mut below, mut above) = (liquid.density, vapour.density * denser);
        for _ in 0..ROUNDS {
            let liquid = self.at(pressure, temperature, below)?;
            let vapour = self.at(pressure, temperature, above)?;
            let step = (liquid.gibbs - vapour.gibbs) / (liquid.entropy - vapour.entropy);
            if step.abs() <= 1e-12 * temperature {
                return Ok((liquid, vapour));
            }
            temperature += step.clamp(-0.02 * temperature, 0.02 * temperature);
            (below, above) = (liquid.density, vapour.density);
        }
        Err(format!("no saturation at {pressure} Pa"))
    }
}
