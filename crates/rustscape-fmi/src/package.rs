//! What a unit stores about its model.

use std::collections::BTreeMap;

use rustscape_compile::InputDerivative;
use rustscape_ir::{Diagnostic, Model};
use rustscape_solve::{Layout, Method, Settings};
use rustscape_units::Unit;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Where the package is in a unit.
pub const PATH: &str = "resources/model.json";
/// Raised when the meaning of the package changes.
const FORMAT: u32 = 1;

/// Everything that the runtime needs to run a model as the engine would.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Package {
    format: u32,
    /// The version of rustscape that wrote it.
    pub engine: String,
    pub compiler: Compiler,
    pub solver: Solver,
    /// Length of a run in seconds, if the importing tool names none.
    pub stop: f64,
    /// Names of variables that are outputs.
    pub outputs: Vec<String>,
    /// Whether the unit can be used for Co-Simulation.
    pub simulation: bool,
    /// The states for Model Exchange, if it can be used for that.
    pub exchange: Option<States>,
    pub model: Model,
}

/// The states and event indicators of a model.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct States {
    pub names: Vec<String>,
    pub numbered: bool,
    pub indicators: usize,
}

impl States {
    pub fn layout(&self) -> Layout {
        Layout { names: self.names.clone(), numbered: self.numbered }
    }
}

/// Options of the compiler.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Compiler {
    adjustable: Vec<String>,
    tearing: bool,
    share_flows: bool,
    pivot_tolerance: f64,
    input_derivatives: BTreeMap<String, Derivative>,
    nominals: Vec<(f64, Unit)>,
    /// Not in units of older versions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    phasor: Option<Amplitudes>,
}

/// Rewriting around one frequency.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Amplitudes {
    frequency: f64,
    rotating: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Derivative {
    Zero,
    Supplied,
    Filtered(f64),
}

impl From<&rustscape_compile::Options> for Compiler {
    fn from(options: &rustscape_compile::Options) -> Self {
        let derivatives = options.input_derivatives.iter().map(|(name, known)| {
            let known = match known {
                InputDerivative::Zero => Derivative::Zero,
                InputDerivative::Supplied => Derivative::Supplied,
                InputDerivative::Filtered(time) => Derivative::Filtered(*time),
            };
            (name.clone(), known)
        });
        Self {
            adjustable: options.adjustable.clone(),
            tearing: options.tearing,
            share_flows: options.share_flows,
            pivot_tolerance: options.pivot_tolerance,
            input_derivatives: derivatives.collect(),
            nominals: options.nominals.clone(),
            phasor: options
                .phasor
                .as_ref()
                .map(|own| Amplitudes { frequency: own.frequency, rotating: own.rotating.clone() }),
        }
    }
}

impl Compiler {
    /// Whether an input comes with its rate of change.
    pub fn is_rate_supplied(&self, input: &str) -> bool {
        self.input_derivatives.get(input) == Some(&Derivative::Supplied)
    }

    pub fn options(&self) -> rustscape_compile::Options {
        let derivatives = self.input_derivatives.iter().map(|(name, known)| {
            let known = match known {
                Derivative::Zero => InputDerivative::Zero,
                Derivative::Supplied => InputDerivative::Supplied,
                Derivative::Filtered(time) => InputDerivative::Filtered(*time),
            };
            (name.clone(), known)
        });
        rustscape_compile::Options {
            adjustable: self.adjustable.clone(),
            tearing: self.tearing,
            share_flows: self.share_flows,
            pivot_tolerance: self.pivot_tolerance,
            input_derivatives: derivatives.collect(),
            nominals: self.nominals.clone(),
            phasor: self.phasor.as_ref().map(|own| rustscape_compile::Phasor {
                frequency: own.frequency,
                rotating: own.rotating.clone(),
            }),
        }
    }
}

/// Settings of the solver.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Solver {
    method: Integration,
    pub relative_tolerance: f64,
    pub absolute_tolerance: f64,
    fixed_step: Option<f64>,
    max_step: Option<f64>,
    event_tolerance: f64,
    micro_step_limit: usize,
    conserve_impulses: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Integration {
    Bdf(usize),
    Trapezoidal,
    BackwardEuler,
}

impl From<&Settings> for Solver {
    fn from(settings: &Settings) -> Self {
        Self {
            method: match settings.method {
                Method::Bdf { max_order } => Integration::Bdf(max_order),
                Method::Trapezoidal => Integration::Trapezoidal,
                Method::BackwardEuler => Integration::BackwardEuler,
            },
            relative_tolerance: settings.relative_tolerance,
            absolute_tolerance: settings.absolute_tolerance,
            fixed_step: settings.fixed_step,
            max_step: settings.max_step,
            event_tolerance: settings.event_tolerance,
            micro_step_limit: settings.micro_step_limit,
            conserve_impulses: settings.conserve_impulses,
        }
    }
}

impl Solver {
    pub fn settings(&self) -> Settings {
        Settings {
            method: match self.method {
                Integration::Bdf(max_order) => Method::Bdf { max_order },
                Integration::Trapezoidal => Method::Trapezoidal,
                Integration::BackwardEuler => Method::BackwardEuler,
            },
            relative_tolerance: self.relative_tolerance,
            absolute_tolerance: self.absolute_tolerance,
            fixed_step: self.fixed_step,
            max_step: self.max_step,
            event_tolerance: self.event_tolerance,
            micro_step_limit: self.micro_step_limit,
            conserve_impulses: self.conserve_impulses,
        }
    }
}

impl Package {
    pub fn new(model: &Model, compiler: Compiler, solver: Solver, stop: f64) -> Self {
        let mut model = model.clone();
        // They were shown to whoever exports, and can quote files.
        model.warnings.clear();
        Self {
            format: FORMAT,
            engine: env!("CARGO_PKG_VERSION").to_owned(),
            compiler,
            solver,
            stop,
            outputs: Vec::new(),
            simulation: false,
            exchange: None,
            model,
        }
    }

    /// The text for the archive, and the package that the runtime will read
    /// from it.
    pub fn store(&self) -> Result<(String, Self), Diagnostic> {
        let problem = |problem: serde_json::Error| {
            Diagnostic::error("internal", format!("the model cannot be stored: {problem}"))
        };
        let mut value = serde_json::to_value(self).map_err(problem)?;
        shorten_places(&mut value);
        let text = value.to_string();
        let back = serde_json::from_str(&text).map_err(problem)?;
        Ok((text, back))
    }

    pub fn read(text: &str) -> Result<Self, String> {
        // Its format decides whether the rest can be understood.
        #[derive(Deserialize)]
        struct Head {
            format: u32,
        }
        let head: Head = serde_json::from_str(text).map_err(|problem| problem.to_string())?;
        if head.format != FORMAT {
            return Err(format!(
                "it has format {}, and this library reads format {FORMAT}",
                head.format
            ));
        }
        serde_json::from_str(text).map_err(|problem| problem.to_string())
    }
}

/// Leaves only the names of source files, without their directories, which can
/// tell who made the model.
fn shorten_places(value: &mut Value) {
    match value {
        Value::Array(list) => list.iter_mut().for_each(shorten_places),
        Value::Object(map) => {
            if let Some(Value::Object(source)) = map.get_mut("Source")
                && let Some(Value::String(file)) = source.get_mut("file")
                && let Some((_, name)) = file.rsplit_once(['/', '\\'])
            {
                *file = name.to_owned();
            }
            map.values_mut().for_each(shorten_places);
        }
        _ => {}
    }
}

/// Identifies a stored package, so that a description never meets another
/// model. This is the function FNV-1a with 128 bits; it does not protect from
/// anybody who wants to deceive.
pub fn token(text: &str) -> String {
    let start = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128;
    let prime = 0x0000_0000_0100_0000_0000_0000_0000_013b_u128;
    let hash = text.bytes().fold(start, |hash, byte| (hash ^ u128::from(byte)).wrapping_mul(prime));
    format!("{hash:032x}")
}

#[cfg(test)]
mod tests {
    use super::token;

    /// Test values published with the function (draft-eastlake-fnv).
    #[test]
    fn tokens_follow_the_published_function() {
        assert_eq!(token(""), "6c62272e07bb014262b821756295c58d");
        assert_eq!(token("a"), "d228cb696f1a8caf78912b704e4a8964");
        assert_eq!(token("foobar"), "343e1662793c64bf6f0d3597ba446f18");
    }
}
