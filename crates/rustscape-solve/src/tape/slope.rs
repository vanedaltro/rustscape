//! How the results of a tape change in one direction.

use rustscape_ir::{HostFunction, HostId, MAX_AXES, Number};

use super::{Inputs, Instruction, Tape, call};
use crate::dual::Dual;

/// How fast everything that expressions depend on changes.
#[derive(Clone, Copy)]
pub(crate) struct Direction<'a> {
    pub time: f64,
    pub symbols: &'a [f64],
    pub parameters: &'a [f64],
}

/// The slope of a host function: from its derivatives where it has them, and
/// otherwise by differencing.
fn call_slope(inputs: &Inputs, hosts: &[HostFunction], host: HostId, arguments: &[Dual]) -> f64 {
    let values: Vec<f64> = arguments.iter().map(|a| a.value).collect();
    let mut sum = 0.0;
    for (index, argument) in arguments.iter().enumerate() {
        if argument.slope == 0.0 {
            continue;
        }
        let partial = hosts.get(host.index()).and_then(|host| *host.partials.get(index)?);
        let slope = match partial {
            Some(partial) => call(inputs, partial, &values),
            None => difference(inputs, host, index, values.clone()),
        };
        sum += slope * argument.slope;
    }
    sum
}

/// The derivative of a host function by one argument from two values close by.
pub(super) fn difference(
    inputs: &Inputs,
    host: HostId,
    index: usize,
    mut arguments: Vec<f64>,
) -> f64 {
    let center = arguments[index];
    let step = f64::EPSILON.cbrt() * center.abs().max(1.0);
    let (above, below) = (center + step, center - step);
    arguments[index] = above;
    let high = call(inputs, host, &arguments);
    arguments[index] = below;
    (high - call(inputs, host, &arguments)) / (above - below)
}

impl Tape {
    /// The slopes of all expressions in a direction. Fixed values do not
    /// change.
    pub(crate) fn slopes(
        &self,
        inputs: &Inputs,
        direction: &Direction,
        hosts: &[HostFunction],
    ) -> Vec<f64> {
        assert_eq!(inputs.symbols.len(), self.symbols, "number of symbols");
        assert_eq!(direction.symbols.len(), self.symbols, "number of symbols");
        assert_eq!(inputs.parameters.len(), self.parameters, "number of parameters");
        assert_eq!(direction.parameters.len(), self.parameters, "number of parameters");
        assert_eq!(inputs.fixed.len(), self.fixed, "number of fixed values");
        let pair = |(value, slope): (&f64, &f64)| Dual { value: *value, slope: *slope };
        let mut work = vec![Dual { value: inputs.time, slope: direction.time }];
        work.extend(inputs.symbols.iter().zip(direction.symbols).map(pair));
        work.extend(inputs.parameters.iter().zip(direction.parameters).map(pair));
        work.extend(inputs.fixed.iter().chain(&self.constants).map(|value| Dual::from_f64(*value)));
        for instruction in &self.instructions {
            let get = |register: u32| work[register as usize];
            let look = |table: u32, list: &[u32; MAX_AXES]| {
                let table = &self.tables[table as usize];
                (table, list.map(get), table.axes().len())
            };
            let result = match instruction {
                Instruction::Unary(op, a) => get(*a).unary(*op),
                Instruction::Binary(op, a, b) => get(*a).binary(*op, get(*b)),
                Instruction::Select(c, a, b) => get(if get(*c).value == 0.0 { *b } else { *a }),
                Instruction::Lookup(table, partial, list) => {
                    let (table, point, count) = look(*table, list);
                    table.evaluate_with(*partial, &point[..count])
                }
                Instruction::Inside(table, list) => {
                    let (table, point, count) = look(*table, list);
                    let point = point.map(|coordinate| coordinate.value);
                    Dual::from_f64(f64::from(table.contains(&point[..count])))
                }
                Instruction::Draw(draw, list) => {
                    let operands: Vec<f64> = list.iter().map(|a| get(*a).value).collect();
                    Dual::from_f64(draw.evaluate(&operands))
                }
                Instruction::Call(host, list) => {
                    let arguments: Vec<Dual> = list.iter().map(|a| get(*a)).collect();
                    let values: Vec<f64> = arguments.iter().map(|a| a.value).collect();
                    let value = call(inputs, *host, &values);
                    Dual { value, slope: call_slope(inputs, hosts, *host, &arguments) }
                }
                // It is a derivative already; its own slope is neglected.
                Instruction::CallDifference(host, index, list) => {
                    let values = list.iter().map(|a| get(*a).value).collect();
                    Dual::from_f64(difference(inputs, *host, *index, values))
                }
            };
            work.push(result);
        }
        self.outputs.iter().map(|register| work[*register as usize].slope).collect()
    }
}
