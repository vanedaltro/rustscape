//! What is known about a device before it is built: which nodes are one, which
//! unknowns each equation needs, which charges are independent, and what helps
//! the solver.

use std::collections::{BTreeSet, HashMap};

use crate::charge::{Charge, sort};
use crate::description::{Item, Slope};
use crate::native::callback::{Limited, Message};
use crate::native::instance::{Instance, Part, Problems, Settings};
use crate::native::library::Model;
use crate::native::{RESULTS, STATIC, VALUES, WITH_LIMITS};

/// At how many points a device is tried.
const POINTS: usize = 12;
/// More unknowns than this are not compared.
const MOST: usize = 200;

/// What a function of the host calculates for a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Function {
    /// What flows into a node, or its charge.
    Residual(Part, usize),
    /// The derivative of this by an unknown.
    Slope(Part, usize, usize),
    /// The power density of noise at 1 Hz.
    NoisePower(usize),
    /// By which power of the frequency it falls.
    NoiseExponent(usize),
    /// The longest step.
    StepBound,
    /// The time of a delay.
    DelayTime(usize),
    /// A result that the user wants to see.
    Shown(usize),
}

/// Nodes with one potential, or a flow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    /// All nodes of the model in it.
    pub nodes: Vec<usize>,
    /// Which of them are connected terminals.
    pub terminals: Vec<usize>,
}

/// A difference of two unknowns, or one to the reference, that should not move
/// far in one iteration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limit {
    pub plus: usize,
    pub minus: Option<usize>,
    /// Whether the model uses the opposite.
    pub negative: bool,
    pub how: Limited,
}

/// A delay with its longest time, if it can change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DelayPlan {
    pub input: usize,
    pub output: usize,
    pub longest: Option<f64>,
}

/// A device with certain parameters.
#[derive(Debug)]
pub struct Plan {
    /// A name that no other device with other parameters has.
    pub key: String,
    pub model: Model,
    pub settings: Settings,
    pub groups: Vec<Group>,
    /// The terminals that the model connects to the reference.
    pub grounded: Vec<usize>,
    /// For each node, its group; none is the reference.
    pub of_node: Vec<Option<usize>>,
    /// For the resistive and the reactive part, the unknowns that the balance
    /// of each group depends on.
    pub needs: [Vec<BTreeSet<usize>>; 2],
    /// The derivatives that belong to a group and an unknown.
    pub slopes: HashMap<(usize, usize), Vec<usize>>,
    pub charges: Vec<Charge>,
    /// For each group, what its charge has beyond the sum of others that
    /// `charges` names. It is the same at all points that were tried.
    pub offsets: Vec<f64>,
    pub limits: Vec<Limit>,
    pub delays: Vec<DelayPlan>,
    /// The results that the user wants to see.
    pub shown: Vec<usize>,
    /// All functions with their names.
    pub functions: Vec<(String, Function)>,
}

/// What is wrong with a device.
#[derive(Debug)]
pub enum Failure {
    /// The setup of the model has refused it.
    Setup(Problems),
    /// It has something that cannot be used here.
    Unsupported(String),
}

/// What was found about a device besides its plan.
#[derive(Debug, Default)]
pub struct Notes {
    pub messages: Vec<Message>,
    /// Parameters that the model does not regard as given.
    pub unnoticed: Vec<usize>,
    /// Limits that cannot be followed.
    pub unlimited: Vec<String>,
}

/// Values of a device at one point.
struct Sample {
    charges: Vec<f64>,
    flows: Vec<f64>,
    reactive: Vec<f64>,
    resistive: Vec<f64>,
    delays: Vec<(f64, Option<f64>)>,
}

impl Sample {
    fn is_finite(&self) -> bool {
        let lists = [&self.charges, &self.flows, &self.reactive, &self.resistive];
        lists.into_iter().flatten().all(|value| value.is_finite())
    }
}

fn root(first: &[usize], mut at: usize) -> usize {
    while first[at] != at {
        at = first[at];
    }
    at
}

/// Which nodes are one: the smallest number of each group, and that of the
/// reference for those that belong to it.
fn joined(count: usize, pairs: impl Iterator<Item = (usize, Option<usize>)>) -> Vec<usize> {
    // The reference has the smallest number.
    let mut first: Vec<usize> = (0..=count).collect();
    for (a, b) in pairs {
        let a = root(&first, a + 1);
        let b = root(&first, b.map_or(0, |b| b + 1));
        first[a.max(b)] = a.min(b);
    }
    (0..=count).map(|at| root(&first, at)).collect()
}

/// Numbers without a pattern, the same every time.
struct Numbers(u64);

impl Numbers {
    /// From -1 to 1.
    fn next(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        let part = u32::try_from(self.0 >> 32).unwrap_or(0);
        f64::from(part) / f64::from(u32::MAX) * 2.0 - 1.0
    }
}

/// A short number for a text (FNV-1a).
fn fingerprint(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl Plan {
    /// Sets up a device once and tries it.
    pub fn new(
        model: &Model,
        settings: Settings,
        shown: Vec<usize>,
    ) -> (Result<Self, Failure>, Notes) {
        let mut notes = Notes::default();
        let (made, messages) = Instance::new(model, &settings);
        notes.messages = messages;
        let mut device = match made {
            Ok((device, unnoticed)) => {
                notes.unnoticed = unnoticed;
                device
            }
            Err(problems) => return (Err(Failure::Setup(problems)), notes),
        };
        let mut plan = Self::joined(model, settings, shown, &device);
        device.connect(&plan.of_node);
        let result = plan.explore(&device, &mut notes);
        (result.map(|()| plan).map_err(Failure::Unsupported), notes)
    }

    /// The device before it was tried.
    fn joined(model: &Model, settings: Settings, shown: Vec<usize>, device: &Instance) -> Self {
        let known = &model.description;
        let count = known.nodes.len();
        let collapsed = device.collapsed();
        let pairs = known.collapsible.iter().zip(collapsed).filter(|(_, is_one)| *is_one);
        let first = joined(count, pairs.map(|(pair, _)| *pair));
        let mut groups: Vec<Group> = Vec::new();
        let mut group_of = HashMap::new();
        let mut of_node = Vec::with_capacity(count);
        let mut grounded = Vec::new();
        for node in 0..count {
            let is_terminal = node < settings.terminals;
            if first[node + 1] == 0 {
                of_node.push(None);
                grounded.extend(is_terminal.then_some(node));
                continue;
            }
            let index = *group_of.entry(first[node + 1]).or_insert_with(|| {
                groups.push(Group { nodes: Vec::new(), terminals: Vec::new() });
                groups.len() - 1
            });
            groups[index].nodes.push(node);
            groups[index].terminals.extend(is_terminal.then_some(node));
            of_node.push(Some(index));
        }
        let mut needs = [(); 2].map(|()| vec![BTreeSet::new(); groups.len()]);
        let mut slopes: HashMap<_, Vec<usize>> = HashMap::new();
        for (k, Slope { row, column, resistive, reactive }) in known.slopes.iter().enumerate() {
            let (Some(row), Some(column)) = (of_node[*row], of_node[*column]) else { continue };
            slopes.entry((row, column)).or_default().push(k);
            for (needs, has) in needs.iter_mut().zip([resistive, reactive]) {
                if *has {
                    needs[row].insert(column);
                }
            }
        }
        let text = format!("{}|{settings:?}|{shown:?}", known.name);
        let simple = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
        let name: String = known.name.chars().map(simple).collect();
        Self {
            key: format!("{name}#{:016x}", fingerprint(&text)),
            model: model.clone(),
            charges: vec![Charge::None; groups.len()],
            offsets: vec![0.0; groups.len()],
            settings,
            groups,
            grounded,
            of_node,
            needs,
            slopes,
            limits: Vec::new(),
            delays: Vec::new(),
            shown,
            functions: Vec::new(),
        }
    }

    /// The balances of the groups by the numbers of their unknowns, from a list
    /// with all derivatives.
    pub fn slope(&self, values: &[f64], row: usize, column: usize) -> f64 {
        let own = self.slopes.get(&(row, column));
        own.map_or(0.0, |own| own.iter().map(|k| values[*k]).sum())
    }

    fn sample(&self, device: &Instance, numbers: &mut Numbers, scale: f64) -> Sample {
        let is_flow = |group: &Group| self.model.description.nodes[group.nodes[0]].is_flow;
        let values: Vec<f64> = self
            .groups
            .iter()
            .map(|group| numbers.next() * scale * if is_flow(group) { 1e-3 } else { 1.0 })
            .collect();
        let _ = device.evaluate(VALUES | STATIC, numbers.next().abs(), &values);
        Sample {
            flows: device.residuals(Part::Resistive),
            charges: device.residuals(Part::Reactive),
            resistive: device.slopes(Part::Resistive),
            reactive: device.slopes(Part::Reactive),
            delays: device.delays(),
        }
    }

    fn explore(&mut self, device: &Instance, notes: &mut Notes) -> Result<(), String> {
        let mut numbers = Numbers(0x9e37_79b9_7f4a_7c15);
        let samples = [0.3, 1.0, 3.0].iter().cycle().take(POINTS);
        let samples: Vec<Sample> =
            samples.map(|scale| self.sample(device, &mut numbers, *scale)).collect();
        if !device.is_intact() {
            return Err("it wrote to memory that is not its own".to_owned());
        }
        self.explore_delays(&samples)?;
        let samples: Vec<Sample> = samples.into_iter().filter(Sample::is_finite).collect();
        self.explore_slopes(&samples);
        self.explore_charges(&samples);
        self.explore_limits(device, notes);
        self.name_functions();
        Ok(())
    }

    /// Derivatives count even if the library says that they are zero, but they
    /// are not.
    fn explore_slopes(&mut self, samples: &[Sample]) {
        for (k, slope) in self.model.description.slopes.iter().enumerate() {
            let ends = (self.of_node[slope.row], self.of_node[slope.column]);
            let (Some(row), Some(column)) = ends else { continue };
            for sample in samples {
                for (needs, values) in
                    self.needs.iter_mut().zip([&sample.resistive, &sample.reactive])
                {
                    if values[k] != 0.0 {
                        needs[row].insert(column);
                    }
                }
            }
        }
    }

    fn explore_charges(&mut self, samples: &[Sample]) {
        let count = self.groups.len();
        if samples.len() < 2 || count > MOST {
            for row in 0..count {
                if !self.needs[1][row].is_empty() {
                    self.charges[row] = Charge::Own;
                }
            }
            return;
        }
        let rows: Vec<Option<Vec<f64>>> = (0..count)
            .map(|row| {
                let has_slopes = !self.needs[1][row].is_empty();
                has_slopes.then(|| {
                    let of = |sample: &Sample| -> Vec<f64> {
                        (0..count).map(|column| self.slope(&sample.reactive, row, column)).collect()
                    };
                    samples.iter().flat_map(of).collect()
                })
            })
            .collect();
        let nodes = &self.model.description.nodes;
        let kinds: Vec<&str> =
            self.groups.iter().map(|group| nodes[group.nodes[0]].residual_unit.as_str()).collect();
        self.charges = sort(&rows, &kinds);
        for row in 0..count {
            // It can also depend on the time alone. The smallest charge has the
            // least rounding.
            let rests: Vec<(f64, f64)> =
                samples.iter().map(|sample| self.beyond(row, &sample.charges)).collect();
            let least = rests.iter().copied().min_by(|a, b| a.1.total_cmp(&b.1));
            self.offsets[row] = least.map_or(0.0, |(rest, _)| rest);
            if !rests.iter().all(|rest| self.is_offset(row, *rest)) {
                self.charges[row] = Charge::Own;
            }
        }
    }

    /// What the charge of a group has beyond the sum of others, and the size of
    /// the numbers that this comes from.
    fn beyond(&self, row: usize, charges: &[f64]) -> (f64, f64) {
        let parts: &[(usize, f64)] = match &self.charges[row] {
            Charge::Own => return (0.0, 0.0),
            Charge::None => &[],
            Charge::Sum(parts) => parts,
        };
        let terms = parts.iter().map(|(other, factor)| factor * charges[*other]);
        terms.fold((charges[row], charges[row].abs()), |(rest, size), term| {
            (rest - term, size + term.abs())
        })
    }

    fn is_offset(&self, row: usize, (rest, size): (f64, f64)) -> bool {
        let offset = self.offsets[row];
        (rest - offset).abs() <= 1e-6 * (size + offset.abs()) || !size.is_finite()
    }

    /// Whether the charge of a group is still what `charges` says, except for
    /// the same constant as at the points that were tried.
    pub fn keeps_offset(&self, row: usize, charges: &[f64]) -> bool {
        self.is_offset(row, self.beyond(row, charges))
    }

    fn explore_delays(&mut self, samples: &[Sample]) -> Result<(), String> {
        let description = &self.model.description;
        for (k, delay) in description.delays.iter().enumerate() {
            let [input, output] = [delay.input, delay.output].map(|node| self.of_node[node]);
            let (Some(input), Some(output)) = (input, output) else {
                return Err("a delay belongs to a node that is the reference".to_owned());
            };
            if !self.groups[output].terminals.is_empty()
                || self.needs.iter().any(|needs| !needs[output].is_empty())
            {
                return Err("something else flows into the output of a delay".to_owned());
            }
            let longest: Vec<Option<f64>> =
                samples.iter().map(|sample| sample.delays[k].1).collect();
            if longest.iter().any(|other| *other != longest[0]) {
                return Err("the longest time of a delay changes".to_owned());
            }
            self.delays.push(DelayPlan { input, output, longest: longest[0] });
        }
        Ok(())
    }

    /// Asks the model which voltages it would limit. All unknowns get values
    /// whose differences are all different.
    fn explore_limits(&mut self, device: &Instance, notes: &mut Notes) {
        if self.model.description.states == 0 {
            return;
        }
        let unknown = &self.model.library.unknown_limiters;
        if !unknown.is_empty() {
            notes.unlimited.extend(unknown.iter().cloned());
            return;
        }
        let mut numbers = Numbers(0x2545_f491_4f6c_dd1d);
        let values: Vec<f64> = self.groups.iter().map(|_| numbers.next() * 0.1).collect();
        let (_, heard) = device.evaluate(VALUES | STATIC | WITH_LIMITS, 0.0, &values);
        for how in heard.limited {
            let new = match how {
                Limited::Junction(new, thermal, critical) => {
                    if !(thermal > 0.0 && thermal.is_finite() && critical.is_finite()) {
                        continue;
                    }
                    new
                }
                Limited::Gate(new, threshold) if threshold.is_finite() => new,
                _ => continue,
            };
            let Some((plus, minus, negative)) = difference(&values, new) else {
                notes.unlimited.push("a voltage that is no difference of two".to_owned());
                continue;
            };
            let limit = Limit { plus, minus, negative, how };
            if !self.limits.contains(&limit) {
                self.limits.push(limit);
            }
        }
    }

    fn name_functions(&mut self) {
        let mut list = Vec::new();
        for (part, letter) in [(Part::Resistive, 'i'), (Part::Reactive, 'q')] {
            for row in 0..self.groups.len() {
                // A flow can begin at some time or in some analysis only, so that
                // none at the points that were tried says nothing.
                if part == Part::Reactive && self.charges[row] != Charge::Own {
                    continue;
                }
                // The derivatives come first, because the function names them.
                for column in &self.needs[part as usize][row] {
                    let name = format!("{letter}{row}by{column}");
                    list.push((name, Function::Slope(part, row, *column)));
                }
                list.push((format!("{letter}{row}"), Function::Residual(part, row)));
            }
        }
        for k in 0..self.model.description.noise.len() {
            list.push((format!("noise{k}"), Function::NoisePower(k)));
            list.push((format!("exponent{k}"), Function::NoiseExponent(k)));
        }
        if self.model.description.has_step_bound {
            list.push(("step".to_owned(), Function::StepBound));
        }
        for k in 0..self.delays.len() {
            list.push((format!("delay{k}"), Function::DelayTime(k)));
        }
        for k in 0..self.shown.len() {
            list.push((format!("result{k}"), Function::Shown(k)));
        }
        self.functions = list;
    }

    /// The unknowns that a function gets.
    pub fn arguments(&self, function: Function) -> Vec<usize> {
        match function {
            Function::Residual(part, row) | Function::Slope(part, row, _) => {
                self.needs[part as usize][row].iter().copied().collect()
            }
            _ => (0..self.groups.len()).collect(),
        }
    }

    /// A device of its own for a run.
    pub fn device(&self) -> Result<Instance, Problems> {
        let (made, _) = Instance::new(&self.model, &self.settings);
        let (mut device, _) = made?;
        device.connect(&self.of_node);
        Ok(device)
    }

    /// What every evaluation must calculate.
    pub fn flags(&self) -> u32 {
        VALUES | if self.shown.is_empty() { 0 } else { RESULTS }
    }

    /// The results that the user wants to see, after an evaluation.
    pub fn results(&self, device: &Instance) -> Vec<f64> {
        let before = self.model.description.parameters.len();
        let read = |k: &usize| match device.read(before + k)?.first()? {
            Item::Number(value) => Some(*value),
            Item::Whole(value) => Some(f64::from(*value)),
            Item::Text(_) => None,
        };
        self.shown.iter().map(|k| read(k).unwrap_or(f64::NAN)).collect()
    }
}

/// The two unknowns whose difference is a value, and whether it is the
/// opposite.
fn difference(values: &[f64], wanted: f64) -> Option<(usize, Option<usize>, bool)> {
    let is = |value: f64| (value - wanted).abs() < 1e-13;
    for (plus, value) in values.iter().enumerate() {
        if is(*value) || is(-value) {
            return Some((plus, None, !is(*value)));
        }
        for (minus, other) in values.iter().enumerate() {
            if plus != minus && is(value - other) {
                return Some((plus, Some(minus), false));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joins_nodes_with_each_other_and_the_reference() {
        let pairs = [(3, Some(1)), (4, None), (1, Some(2)), (5, Some(4))];
        // Counted from one; the reference is zero.
        assert_eq!(joined(6, pairs.into_iter()), [0, 1, 2, 2, 2, 0, 0]);
    }

    #[test]
    fn finds_differences() {
        let values = [0.03, -0.07, 0.01];
        assert_eq!(difference(&values, 0.03 + 0.07), Some((0, Some(1), false)));
        assert_eq!(difference(&values, -0.08), Some((1, Some(2), false)));
        assert_eq!(difference(&values, 0.07), Some((1, None, true)));
        assert_eq!(difference(&values, 0.5), None);
    }
}
