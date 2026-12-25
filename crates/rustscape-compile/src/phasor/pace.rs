//! Warns if angles that a user named as rotating turn with quite another
//! frequency than the nominal one.
//!
//! Nothing is wrong with the equations then, but every wave becomes an
//! oscillation of its amplitude, with steps as short as a part of a nominal
//! period. With `1e6 Hz` in the place of `50 Hz`, a run would seem to hang.

use std::collections::{BTreeSet, HashMap};

use rustscape_ir::{
    Diagnostic, Environment, Graph, HostId, Op, Priority, VariableId, VariableKind,
};

use super::Phasor;
use super::source::{Source, Use};
use super::turning::{Turning, Wave, angle, angles, definitions, hertz, variables};

/// By which factor the frequency at the start may differ. The speed of a
/// machine that runs up or is braked does.
const FAR: f64 = 2.0;

/// Above this, in hertz, no machine turns.
const HIGHEST: f64 = 1e5;

/// The values that variables have at the start for sure. Others are not
/// numbers.
struct Known(HashMap<VariableId, f64>);

impl Environment<f64> for Known {
    fn atom(&self, _: &Graph, atom: &Op, _: u32) -> f64 {
        match atom {
            Op::Variable(id) => self.0.get(id).copied().unwrap_or(f64::NAN),
            _ => f64::NAN,
        }
    }

    fn call(&self, _: HostId, _: &[f64]) -> f64 {
        f64::NAN
    }
}

impl Known {
    fn at_start(source: &Source) -> Self {
        let model = &source.model;
        let mut known = Self(HashMap::new());
        for (index, variable) in model.variables.iter().enumerate() {
            let Some(initial) = variable.initial.as_ref() else { continue };
            // A value of no priority is only where the search begins.
            let sure =
                variable.kind != VariableKind::Continuous || initial.priority != Priority::None;
            if let ([value], true) = (source.elements(initial.value), sure)
                && let Some(value) = source.graph.as_constant(*value)
                && let Ok(index) = u32::try_from(index)
            {
                known.0.insert(VariableId::from_index(index), value);
            }
        }
        // Then those that equations give from them.
        let definitions = definitions(source);
        loop {
            let before = known.0.len();
            for (id, way, value) in &definitions {
                if *way == Use::Value && !known.0.contains_key(id) {
                    let value = source.graph.evaluate(*value, &known);
                    if value.is_finite() {
                        known.0.insert(*id, value);
                    }
                }
            }
            if known.0.len() == before {
                return known;
            }
        }
    }
}

/// Warnings about angles named as rotating that do not turn with about the
/// nominal frequency at the start, or if this is not known, about a frequency
/// that no machine has.
pub(super) fn warnings(source: &Source, turning: &Turning, phasor: &Phasor) -> Vec<Diagnostic> {
    let model = &source.model;
    let asked: BTreeSet<VariableId> =
        phasor.rotating.iter().filter_map(|name| model.variable(name)).collect();
    if asked.is_empty() {
        return Vec::new();
    }
    // Sources with a fixed frequency have been compared already.
    let confirmed = angles(&source.graph).into_iter().any(|(id, argument)| {
        let argument = angle(&source.graph, argument);
        matches!(turning.waves.get(&id), Some(Wave::Nominal { .. }))
            && variables(&source.graph, &[argument]).iter().all(|id| !asked.contains(id))
    });
    if confirmed {
        return Vec::new();
    }
    let known = Known::at_start(source);
    let rates = definitions(source);
    let mut found = Vec::new();
    for id in asked {
        let nominal = turning.rates.get(&id).map_or(turning.speed, |rate| rate.abs());
        let own = rates.iter().find(|(other, way, _)| *other == id && *way == Use::Rate);
        let rate = own.map(|(_, _, value)| source.graph.evaluate(*value, &known).abs());
        let rate = rate.filter(|rate| rate.is_finite() && *rate > 0.0);
        let far = rate.is_some_and(|rate| rate * FAR < nominal || nominal * FAR < rate);
        if !far && (rate.is_some() || phasor.frequency <= HIGHEST) {
            continue;
        }
        let variable = &model.variables[id.index()];
        let frequency = hertz(phasor.frequency);
        // The angle may be that of a rotor with several pairs of poles.
        let own = rate.map(|rate| phasor.frequency * rate / nominal);
        let text = match own {
            Some(own) => format!(
                "`{}` is named as rotating with {frequency}, but turns with {} at the start",
                variable.name,
                hertz(own)
            ),
            None => format!(
                "`{}` is named as rotating with {frequency}, which is more than any machine",
                variable.name
            ),
        };
        let message = Diagnostic::warning("phasor-frequency", text)
            .at(&variable.origin, "declared here")
            .help(format!(
                "choose the nominal frequency that the angle turns with; otherwise steps are as \
                 short as a part of a period, {:.0e} s",
                // The amplitude turns with the difference of both.
                1.0 / own.map_or(phasor.frequency, |own| own.max(phasor.frequency))
            ));
        found.push(message);
    }
    found
}
