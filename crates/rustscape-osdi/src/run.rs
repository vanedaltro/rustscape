//! The devices of one run.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use rustscape_ir::{Diagnostic, HostError, HostId, Level, Model, Origin, Stop};
use rustscape_solve::{
    Companion, Failure, HostFunctions, ModelMessage, Place, Read, Said, Simulator,
};

use crate::build::{ANALYSIS, UNKNOWN};
use crate::charge::Charge;
use crate::description::NoiseLaw;
use crate::devices::Devices;
use crate::native::callback::Message;
use crate::native::instance::{Instance, Part};
use crate::native::{FATAL, FINISH, NOISE, STOP, VALUES};
use crate::plan::{Function, Plan};

/// Evaluations of a device that are kept. While the solver looks for a
/// solution, it goes back and forth between few points.
const KEPT: usize = 4;

/// Which devices of compiled libraries a model contains, and where.
#[derive(Debug, Clone, Default)]
pub struct Parts {
    /// The plan and the path in the model, by the number of the device.
    members: Vec<(Arc<Plan>, String)>,
    /// What the host functions of the model mean, in their order.
    functions: Arc<[Option<Function>]>,
}

/// The devices of one run, from [`Parts::attach`].
#[derive(Debug, Clone)]
pub struct Attached {
    crew: Arc<Crew>,
    functions: Arc<[Option<Function>]>,
}

/// What a device answered for some values.
struct Evaluated {
    analysis: u32,
    time: f64,
    values: Vec<f64>,
    residuals: [Vec<f64>; 2],
    slopes: [Vec<f64>; 2],
    step: f64,
    delays: Vec<f64>,
    results: Vec<f64>,
    flags: u32,
    messages: Vec<Message>,
}

/// The power densities at three frequencies of all sources of noise for some
/// values.
type NoiseAt = (u32, f64, Vec<f64>, [Vec<f64>; 3]);

/// Frequencies at which noise is read; the power at the first is that at 1 Hz.
const FREQUENCIES: [f64; 3] = [1.0, 10.0, 100.0];

struct Runner {
    plan: Arc<Plan>,
    path: String,
    device: Option<Instance>,
    /// The latest comes first.
    known: Vec<Evaluated>,
    noise: Option<NoiseAt>,
}

struct Crew {
    runners: Vec<Mutex<Runner>>,
    /// For each device, the names of the analysis and of the unknowns.
    names: Vec<(String, Vec<String>)>,
    said: Mutex<Said>,
}

impl Parts {
    /// Finds the devices in a model and numbers them.
    #[must_use]
    pub fn find(model: &mut Model, known: &Devices) -> Self {
        let mut members = Vec::new();
        let mut plans: BTreeMap<String, Arc<Plan>> = BTreeMap::new();
        for parameter in &mut model.parameters {
            let (path, name) = parameter.name.rsplit_once('.').unwrap_or(("", &parameter.name));
            let Some(plan) = known.plan(name) else { continue };
            #[expect(clippy::cast_precision_loss, reason = "it is a small count")]
            let number = model.graph.constant(members.len() as f64);
            plans.insert(name.to_owned(), Arc::clone(&plan));
            members.push((plan, path.to_owned()));
            parameter.value = Some(number);
        }
        let meaning = |host: &str| {
            let (key, function) = host.split_once('.')?;
            let mut functions = plans.get(key)?.functions.iter();
            functions.find(|(name, _)| name == function).map(|(_, function)| *function)
        };
        let functions = model.hosts.iter().map(|host| meaning(&host.name)).collect();
        Self { members, functions }
    }

    /// Whether the model contains none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// Whether a host function of the model, by its position, belongs to a
    /// device.
    #[must_use]
    pub fn supplies(&self, host: usize) -> bool {
        self.functions.get(host).is_some_and(Option::is_some)
    }

    /// The names of the models and their places in the whole.
    pub fn members(&self) -> impl Iterator<Item = (&str, &str)> {
        self.members.iter().map(|(plan, path)| (plan.model.description.name(), &**path))
    }

    /// Makes devices for a run that has not started, together with the other
    /// host functions of the model and beside other companions.
    pub fn attach(&self, run: &mut Simulator, others: Option<HostFunctions>) -> Attached {
        let runner = |(plan, path): &(Arc<Plan>, String)| {
            let (plan, path) = (Arc::clone(plan), path.clone());
            Mutex::new(Runner { plan, path, device: None, known: Vec::new(), noise: None })
        };
        let names = |(plan, path): &(Arc<Plan>, String)| {
            let before = if path.is_empty() { String::new() } else { format!("{path}.") };
            let unknowns =
                (0..plan.groups.len()).map(|k| format!("{before}{UNKNOWN}{k}")).collect();
            (format!("{before}{ANALYSIS}"), unknowns)
        };
        let crew = Arc::new(Crew {
            runners: self.members.iter().map(runner).collect(),
            names: self.members.iter().map(names).collect(),
            said: Mutex::default(),
        });
        let functions = Arc::clone(&self.functions);
        let attached = Attached { crew: Arc::clone(&crew), functions };
        run.set_host_functions(attached.functions(others));
        run.add_companion(crew);
        attached
    }
}

/// A small whole number that went through the equations.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "it is small and not negative"
)]
fn whole(value: f64) -> u32 {
    value.round() as u32
}

impl Attached {
    /// The host functions for the solver, with those that do not belong to
    /// devices. They can replace earlier ones during the run.
    #[must_use]
    pub fn functions(&self, others: Option<HostFunctions>) -> HostFunctions {
        let Self { crew, functions } = self.clone();
        Arc::new(move |id: HostId, arguments: &[f64], time: f64| {
            let Some(Some(function)) = functions.get(id.index()) else {
                return others.as_ref().map_or(Ok(f64::NAN), |others| others(id, arguments, time));
            };
            let [number, analysis, rest @ ..] = arguments else { return Ok(f64::NAN) };
            let Some(runner) = crew.runners.get(whole(*number) as usize) else {
                return Ok(f64::NAN);
            };
            let mut runner = runner.lock().unwrap_or_else(PoisonError::into_inner);
            let result = runner.call(*function, whole(*analysis), rest);
            result.map_err(|message| HostError::from(Failure(message)))
        })
    }
}

fn same(a: f64, b: f64) -> bool {
    a.to_bits() == b.to_bits()
}

impl Runner {
    fn name(&self) -> &str {
        if self.path.is_empty() { self.plan.model.description.name() } else { &self.path }
    }

    fn device(&mut self) -> Result<&Instance, Diagnostic> {
        if self.device.is_none() {
            let made = self.plan.device().map_err(|_| {
                // The same setup has worked when the model was built.
                let text = format!("the device `{}` cannot be set up again", self.name());
                Diagnostic::error("library-failed", text)
            })?;
            self.device = Some(made);
        }
        self.device.as_ref().ok_or_else(|| Diagnostic::error("library-failed", "no device"))
    }

    /// The position of an evaluation for these values, which can be some of all.
    fn find(&self, analysis: u32, time: f64, which: &[usize], values: &[f64]) -> Option<usize> {
        self.known.iter().position(|known| {
            known.analysis == analysis
                && same(known.time, time)
                && which.iter().zip(values).all(|(k, value)| same(known.values[*k], *value))
        })
    }

    /// Evaluates the device unless that has been done. A function only gets the
    /// unknowns that it depends on. The others then have their latest values,
    /// which are most often the right ones for other functions, too.
    fn evaluate(
        &mut self,
        analysis: u32,
        time: f64,
        which: &[usize],
        values: &[f64],
    ) -> Result<&Evaluated, Diagnostic> {
        if let Some(position) = self.find(analysis, time, which, values) {
            // The latest comes first.
            self.known[..=position].rotate_right(1);
            return Ok(&self.known[0]);
        }
        let mut all = self
            .known
            .first()
            .map_or_else(|| vec![0.0; self.plan.groups.len()], |known| known.values.clone());
        for (k, value) in which.iter().zip(values) {
            all[*k] = *value;
        }
        let plan = Arc::clone(&self.plan);
        let device = self.device()?;
        let (flags, heard) = device.evaluate(plan.flags() | analysis, time, &all);
        let evaluated = Evaluated {
            analysis,
            time,
            residuals: [Part::Resistive, Part::Reactive].map(|part| device.residuals(part)),
            slopes: [Part::Resistive, Part::Reactive].map(|part| device.slopes(part)),
            step: device.step_bound().unwrap_or(f64::INFINITY),
            delays: device.delays().into_iter().map(|(time, _)| time).collect(),
            results: plan.results(device),
            values: all,
            flags,
            messages: heard.messages,
        };
        self.known.truncate(KEPT - 1);
        self.known.insert(0, evaluated);
        Ok(&self.known[0])
    }

    fn call(&mut self, function: Function, analysis: u32, rest: &[f64]) -> Result<f64, Diagnostic> {
        let plan = Arc::clone(&self.plan);
        let (time, values) = match rest {
            [time, values @ ..] if plan.model.description.reads_time => (*time, values),
            _ => (0.0, rest),
        };
        if let Function::NoisePower(k) | Function::NoiseExponent(k) = function {
            let (power, exponent) = self.noise(k, analysis, time, values)?;
            let is_power = matches!(function, Function::NoisePower(_));
            return Ok(if is_power { power } else { exponent });
        }
        let which = plan.arguments(function);
        let known = self.evaluate(analysis, time, &which, values)?;
        Ok(match function {
            Function::Residual(part, row) => known.residuals[part as usize][row],
            Function::Slope(part, row, column) => {
                plan.slope(&known.slopes[part as usize], row, column)
            }
            // The solver takes no number that is none.
            Function::StepBound if known.step.is_nan() => f64::INFINITY,
            Function::StepBound => known.step,
            Function::DelayTime(k) => known.delays[k],
            Function::Shown(k) => known.results[k],
            Function::NoisePower(_) | Function::NoiseExponent(_) => f64::NAN,
        })
    }

    /// The power density of a source at 1 Hz, and by which power of the
    /// frequency it falls.
    fn noise(
        &mut self,
        source: usize,
        analysis: u32,
        time: f64,
        values: &[f64],
    ) -> Result<(f64, f64), Diagnostic> {
        let known = self.noise.as_ref().is_some_and(|(for_analysis, at, known, _)| {
            *for_analysis == analysis
                && same(*at, time)
                && known.iter().zip(values).all(|(a, b)| same(*a, *b))
        });
        if !known {
            let device = self.device()?;
            let _ = device.evaluate(VALUES | NOISE | analysis, time, values);
            let powers = FREQUENCIES.map(|frequency| device.noise(frequency));
            self.noise = Some((analysis, time, values.to_vec(), powers));
        }
        let noise = &self.plan.model.description.noise[source];
        let refuse = |text: &str| {
            let text = format!("the noise `{}` of `{}` {text}", noise.name, self.name());
            Err(Diagnostic::error("unsupported", text))
        };
        let Some((.., powers)) = &self.noise else { return refuse("has no value") };
        let at = [0, 1, 2].map(|which: usize| powers[which][source]);
        match noise.law {
            NoiseLaw::Table => refuse("is a table over the frequency, which cannot be read"),
            _ if at.iter().all(|power| *power == 0.0) => Ok((0.0, 0.0)),
            NoiseLaw::White if (at[0] - at[2]).abs() <= 1e-9 * at[0] => Ok((at[0], 0.0)),
            NoiseLaw::White => refuse("depends on the frequency, but should not"),
            NoiseLaw::Flicker => {
                let exponent = (at[0] / at[1]).log10();
                let next = (at[1] / at[2]).log10();
                if (exponent - next).abs() > 1e-6 || !exponent.is_finite() {
                    return refuse("does not follow a power of the frequency");
                }
                Ok((at[0], exponent))
            }
        }
    }

    /// Looks at the solution at the end of a step.
    fn accept(
        &mut self,
        now: f64,
        analysis: u32,
        values: &[f64],
        said: &mut Said,
    ) -> Result<(), Diagnostic> {
        let plan = Arc::clone(&self.plan);
        let time = if plan.model.description.reads_time { now } else { 0.0 };
        let all: Vec<usize> = (0..values.len()).collect();
        let name = self.name().to_owned();
        let known = self.evaluate(analysis, time, &all, values)?;
        if known.flags & FATAL != 0 {
            let reasons: Vec<&str> = known.messages.iter().map(|own| own.text.trim()).collect();
            let text = format!("`{name}` ended the simulation at {now} s: {}", reasons.join("; "));
            return Err(Diagnostic::error("stopped-by-model", text)
                .at(&origin(&plan), "the model is in this library"));
        }
        check_charges(&plan, known, &name)?;
        said.messages.extend(known.messages.iter().map(|own| ModelMessage {
            time: now,
            level: own.level,
            text: own.text.clone(),
            origin: origin(&plan),
        }));
        let asked = [(STOP, Stop::Pause, "$stop"), (FINISH, Stop::Finish, "$finish")];
        for (flag, stop, task) in asked {
            if known.flags & flag != 0 {
                said.stop = Some(stop);
                said.messages.push(ModelMessage {
                    time: now,
                    level: Level::Info,
                    text: format!("{task} in `{name}`"),
                    origin: origin(&plan),
                });
            }
        }
        Ok(())
    }
}

/// The place of a model in messages.
fn origin(plan: &Plan) -> Origin {
    crate::devices::place(&plan.model.library.path)
}

/// When a device was made, some charges did not change, or were sums of others,
/// at all points that were tried. The equations rely on it.
fn check_charges(plan: &Plan, known: &Evaluated, name: &str) -> Result<(), Diagnostic> {
    let slopes = &known.slopes[Part::Reactive as usize];
    for (row, charge) in plan.charges.iter().enumerate() {
        let no_parts = Vec::new();
        let parts = match charge {
            Charge::Own => continue,
            Charge::None => &no_parts,
            Charge::Sum(parts) => parts,
        };
        let holds = (0..plan.groups.len()).all(|column| {
            let own = plan.slope(slopes, row, column);
            let (mut sum, mut size) = (0.0, own.abs());
            for (other, factor) in parts {
                let term = factor * plan.slope(slopes, *other, column);
                sum += term;
                size += term.abs();
            }
            (own - sum).abs() <= 1e-6 * size || !size.is_finite()
        });
        if !holds || !plan.keeps_offset(row, &known.residuals[Part::Reactive as usize]) {
            let node = &plan.model.description.nodes[plan.groups[row].nodes[0]].name;
            let text = format!(
                "the charge of `{name}` at `{node}` changes here, but it did not when the device \
                 was examined"
            );
            return Err(Diagnostic::error("unsupported", text)
                .help("such a model needs a charge at every voltage; please report it"));
        }
    }
    Ok(())
}

impl fmt::Debug for Crew {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Crew").field("names", &self.names).finish_non_exhaustive()
    }
}

impl Crew {
    fn look(&self, time: f64, read: Read<'_>) -> Result<(), Diagnostic> {
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        for (runner, (analysis, unknowns)) in self.runners.iter().zip(&self.names) {
            let mut runner = runner.lock().unwrap_or_else(PoisonError::into_inner);
            let values: Vec<f64> = unknowns.iter().map(|name| read(name)).collect();
            runner.accept(time, whole(read(analysis)), &values, &mut said)?;
        }
        Ok(())
    }
}

/// The functions depend on nothing but their arguments, so there is no place to
/// return to.
impl Companion for Crew {
    fn begin(&self) {
        *self.said.lock().unwrap_or_else(PoisonError::into_inner) = Said::default();
    }

    fn mark(&self) -> Place {
        Arc::new(())
    }

    fn rewind(&self, _place: &Place) -> Result<(), Diagnostic> {
        *self.said.lock().unwrap_or_else(PoisonError::into_inner) = Said::default();
        Ok(())
    }

    fn horizon(&self, _time: f64, _read: Read<'_>) -> Result<f64, Diagnostic> {
        Ok(f64::INFINITY)
    }

    fn accept(&self, time: f64, read: Read<'_>) -> Result<bool, Diagnostic> {
        self.look(time, read).map(|()| false)
    }

    fn started(&self, time: f64, read: Read<'_>) -> Result<(), Diagnostic> {
        self.look(time, read)
    }

    fn said(&self) -> Said {
        std::mem::take(&mut self.said.lock().unwrap_or_else(PoisonError::into_inner))
    }
}
