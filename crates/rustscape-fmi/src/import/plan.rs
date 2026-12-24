//! Decides how the variables of a unit appear in a component.

use std::collections::HashMap;

use rustscape_ir::Diagnostic;

use super::UnitOptions;
use super::document::{Change, Description, Interface, Role, Type, Unknown, Variable};
use super::quantity::Conversion;
use super::{Kind, native::Slot};

/// Numbers in all ports, parameters and states together.
const MOST_PORTS: usize = 20_000;

/// States and inputs that all outputs and derivatives together depend on.
const MOST_LINKS: usize = 500_000;

/// One number of a variable under its name in the component.
#[derive(Debug, Clone)]
pub struct Port {
    /// Its name in the component.
    pub name: String,
    /// Its name in the unit, with indices.
    pub original: String,
    pub unit: Conversion,
    /// Its value at the start in its own unit.
    pub start: f64,
    /// A power of two near its typical size in SI units.
    pub scale: f64,
    pub change: Change,
    pub description: String,
}

/// An output or derivative with the positions of what it depends on.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Result {
    /// The states that it depends on.
    pub states: Vec<usize>,
    /// The inputs that it depends on, by position among those that change
    /// continuously.
    pub inputs: Vec<usize>,
}

/// An output of the component.
#[derive(Debug, Clone)]
pub struct Output {
    pub port: Port,
    pub source: Source,
}

/// Where the value of an output comes from.
#[derive(Debug, Clone)]
pub enum Source {
    /// It is a state.
    State(usize),
    /// It is computed from the present values, and has this position among
    /// those.
    Continuous(usize, Result),
    /// It changes only at events or communication points, and has this position
    /// among those.
    Held(usize),
}

/// Everything that a run and the text of the component need to know.
#[derive(Debug, Clone)]
pub struct Plan {
    pub kind: Kind,
    pub interface: Interface,
    /// Inputs that can change at any time, then the others.
    pub inputs: Vec<Port>,
    pub input_slots: Vec<Slot>,
    /// How many inputs can change at any time.
    pub continuous_inputs: usize,
    pub continuous_input_slots: usize,
    /// Parameters, then the values at the start of other variables.
    pub parameters: Vec<Port>,
    pub parameter_slots: Vec<Slot>,
    pub outputs: Vec<Output>,
    pub continuous_slots: Vec<Slot>,
    pub held_slots: Vec<Slot>,
    /// The states. Their names are set if no output has them.
    pub states: Vec<Port>,
    /// Whether results show each state under its own name.
    pub visible: Vec<bool>,
    pub derivatives: Vec<Result>,
    pub indicators: usize,
    /// The time between communication points in seconds, for Co-Simulation.
    pub step: f64,
    /// A power of two near the time in which something happens.
    pub time_scale: f64,
    pub notes: Vec<Diagnostic>,
}

/// Names of the component that are in use, with the next number to try for
/// those that several variables want.
#[derive(Default)]
struct Names(HashMap<String, usize>);

/// Names with a meaning in the language, which no variable gets.
const RESERVED: &[&str] = &[
    "if",
    "elseif",
    "else",
    "end",
    "for",
    "function",
    "let",
    "in",
    "break",
    "case",
    "catch",
    "continue",
    "global",
    "otherwise",
    "parfor",
    "persistent",
    "return",
    "spmd",
    "switch",
    "try",
    "while",
    "time",
    "der",
    "value",
    "priority",
    "component",
    "inputs",
    "outputs",
    "parameters",
    "variables",
    "events",
    "equations",
    "modecharts",
    "pi",
    "inf",
    "true",
    "false",
    "when",
];

/// Turns the name of a variable into one that the language allows.
fn identifier(name: &str) -> String {
    let mut text = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            text.push(c);
        } else if !text.is_empty() && !text.ends_with('_') {
            text.push('_');
        }
    }
    // An underscore at the end is the trace of a bracket.
    if !name.ends_with('_') {
        text.truncate(text.trim_end_matches('_').len());
    }
    text.truncate(60);
    if !text.starts_with(|c: char| c.is_ascii_alphabetic()) {
        text.insert_str(0, "v_");
    }
    if RESERVED.contains(&text.as_str()) {
        text.push('_');
    }
    text
}

/// A name for a component from the name of a file.
pub fn component_name(name: &str) -> String {
    identifier(name)
}

impl Names {
    /// A free name like the wanted one.
    fn choose(&mut self, wanted: &str) -> String {
        let wanted = identifier(wanted);
        let mut number = self.0.get(&wanted).copied().unwrap_or(1);
        let mut name = wanted.clone();
        while self.0.contains_key(&name) {
            number += 1;
            name = format!("{wanted}_{number}");
        }
        self.0.insert(wanted, number);
        self.0.entry(name.clone()).or_insert(1);
        name
    }
}

/// The power of two nearest to a size, so that scaling is exact.
fn power(size: f64) -> f64 {
    if size.is_finite() && size > 0.0 {
        size.log2().round().clamp(-500.0, 500.0).exp2()
    } else {
        1.0
    }
}

/// The name of an element, such as `A[2,1]`.
fn element(name: &str, dims: &[usize], mut position: usize) -> String {
    if dims.is_empty() {
        return name.to_owned();
    }
    let mut indices = Vec::new();
    for size in dims.iter().rev() {
        indices.push((position % size.max(&1) + 1).to_string());
        position /= size.max(&1);
    }
    indices.reverse();
    format!("{name}[{}]", indices.join(","))
}

fn slot(variable: &Variable) -> Slot {
    Slot {
        reference: variable.reference,
        kind: variable.kind,
        count: variable.count(),
        name: variable.name.clone(),
    }
}

/// The elements of a variable as ports.
fn ports(variable: &Variable, suffix: &str, names: &mut Names) -> Vec<Port> {
    let nominal = variable.nominal.map_or(1.0, |own| (own * variable.unit.factor).abs());
    (0..variable.count())
        .map(|k| {
            let original = element(&variable.name, &variable.dims, k);
            Port {
                name: names.choose(&format!("{original}{suffix}")),
                original,
                unit: variable.unit.clone(),
                start: variable.start_of(k).unwrap_or(0.0),
                scale: power(nominal),
                change: variable.change,
                description: variable.description.clone(),
            }
        })
        .collect()
}

fn unsupported(text: impl Into<String>) -> Diagnostic {
    Diagnostic::error("unsupported-fmu", text)
}

/// Where the elements of variables begin in a list of states or inputs.
type Places = HashMap<usize, std::ops::Range<usize>>;

struct Planner<'a> {
    about: &'a Description,
    names: Names,
    /// States and continuous inputs by the positions of their variables.
    states: Places,
    inputs: Places,
    /// How many states and inputs the results so far depend on.
    links: usize,
    notes: Vec<Diagnostic>,
}

impl Planner<'_> {
    /// Counts what the elements of a variable depend on. Every result names
    /// this in the text of the component, so it is limited, before a list is
    /// made for each element.
    fn link(&mut self, result: &Result, count: usize) -> std::result::Result<(), Diagnostic> {
        let own = (result.states.len() + result.inputs.len()).saturating_mul(count);
        self.links = self.links.saturating_add(own);
        if self.links <= MOST_LINKS {
            return Ok(());
        }
        let text = format!(
            "the outputs and derivatives of the unit depend on more than {MOST_LINKS} states and \
             inputs in all, which is too much for Model Exchange"
        );
        Err(unsupported(text).help("use Co-Simulation if the unit has it"))
    }

    /// What an output or derivative depends on.
    fn result(&self, unknown: &Unknown) -> Result {
        let all = |places: &Places| {
            let mut list: Vec<usize> = match &unknown.depends {
                None => places.values().cloned().flatten().collect(),
                Some(known) => {
                    known.iter().filter_map(|k| places.get(k).cloned()).flatten().collect()
                }
            };
            list.sort_unstable();
            list.dedup();
            list
        };
        Result { states: all(&self.states), inputs: all(&self.inputs) }
    }

    /// Reports variables whose type has no place in equations.
    fn skip(&mut self, what: &str, list: &[&Variable]) {
        if let Some(first) = list.first() {
            let names: Vec<String> =
                list.iter().take(5).map(|own| format!("`{}`", own.name)).collect();
            let more = if list.len() > 5 { " and more" } else { "" };
            let text = format!(
                "{what} with text, binary data or clocks are not available: {}{more}",
                names.join(", ")
            );
            self.notes.push(
                Diagnostic::warning("unused-port", text)
                    .at(&first.origin, "the unit keeps the value that it has at the start"),
            );
        }
    }
}

/// Which interface to use.
fn interface(
    about: &Description,
    wanted: Option<Kind>,
) -> std::result::Result<(Kind, Interface), Diagnostic> {
    let own = |kind| match kind {
        Kind::ModelExchange => about.exchange.clone(),
        Kind::CoSimulation => about.simulation.clone(),
    };
    let choice = match wanted {
        Some(kind) => vec![kind],
        None => vec![Kind::ModelExchange, Kind::CoSimulation],
    };
    for kind in choice {
        if let Some(interface) = own(kind) {
            return Ok((kind, interface));
        }
    }
    Err(match wanted {
        Some(kind) if about.exchange.is_some() || about.simulation.is_some() => {
            unsupported(format!("the unit is not made for {kind}"))
                .help("leave out the kind to use the one that it has")
        }
        _ if about.scheduled => unsupported(
            "the unit can only be run by a schedule (Scheduled Execution), which is not supported",
        ),
        _ => unsupported("the unit offers neither Model Exchange nor Co-Simulation"),
    })
}

/// The shortest time between communication points in seconds. A run with
/// shorter ones would not end in any reasonable time.
const SHORTEST_STEP: f64 = 1e-12;

/// The time between communication points.
fn step(
    about: &Description,
    interface: &Interface,
    wanted: Option<f64>,
) -> std::result::Result<f64, Diagnostic> {
    if let Some(step) = wanted {
        if step > 0.0 && step < SHORTEST_STEP {
            let text = "the time between communication points must be at least 1e-12 s";
            return Err(Diagnostic::error("invalid-setting", text));
        }
        if step.is_finite() && step > 0.0 {
            let odd = |own: &f64| ((step / own).round() * own - step).abs() > 1e-9 * step;
            if let Some(own) = interface.internal_step.filter(odd) {
                let text = format!(
                    "the time between communication points must be a multiple of {own} s, the step \
                     of the solver in the unit"
                );
                return Err(Diagnostic::error("invalid-setting", text));
            }
            return Ok(step);
        }
        let text = "the time between communication points must be positive";
        return Err(Diagnostic::error("invalid-setting", text));
    }
    let own = &about.experiment;
    let length = own.stop.map(|stop| stop - own.start.unwrap_or(0.0)).filter(|own| *own > 0.0);
    let proposed = own.step.filter(|step| *step >= SHORTEST_STEP);
    let usual =
        proposed.or(length.map(|length| (length / 1000.0).max(SHORTEST_STEP))).unwrap_or(1e-3);
    Ok(match interface.internal_step {
        // Only multiples of the step inside can be asked for.
        Some(step) => step * (usual / step).round().max(1.0),
        None => usual,
    })
}

/// Inputs or parameters with the slots of their variables.
#[derive(Default)]
struct Group {
    ports: Vec<Port>,
    slots: Vec<Slot>,
}

impl Group {
    fn add(&mut self, ports: Vec<Port>, variable: &Variable) {
        self.ports.extend(ports);
        self.slots.push(slot(variable));
    }
}

/// Outputs with the slots of those that need a question to the unit.
#[derive(Default)]
struct Outputs {
    all: Vec<Output>,
    smooth: (Vec<Slot>, usize),
    held: (Vec<Slot>, usize),
}

fn is_smooth(variable: &Variable) -> bool {
    variable.change == Change::Continuous && variable.kind.is_real()
}

impl<'a> Planner<'a> {
    fn of(&self, role: Role) -> impl Iterator<Item = (usize, &'a Variable)> + use<'a> {
        self.about.variables.iter().enumerate().filter(move |(_, own)| own.role == role)
    }

    /// Fails for units that are too large or need clocks.
    fn check(&self) -> std::result::Result<(), Diagnostic> {
        let mut inputs = self.of(Role::Input).map(|(_, own)| own);
        if let Some(clock) = inputs.find(|own| own.kind == Type::Clock) {
            let text = "units whose clocks must be driven from outside are not supported";
            return Err(unsupported(text).at(&clock.origin, "is an input clock"));
        }
        let variables = self.about.variables.iter().filter(|own| {
            !matches!(own.role, Role::Local | Role::Independent) && own.kind.is_number()
        });
        let states = self.about.derivatives.iter().map(|own| &self.about.variables[own.variable]);
        let total = variables.chain(states).map(Variable::count).fold(0, usize::saturating_add);
        if total > MOST_PORTS {
            let text =
                format!("the unit has {total} ports and states, but at most {MOST_PORTS} work");
            return Err(unsupported(text));
        }
        Ok(())
    }

    /// The inputs, and how many ports and slots change continuously. Those come
    /// first.
    fn inputs(&mut self) -> (Group, (usize, usize)) {
        let mut inputs = Group::default();
        let mut continuous = (0, 0);
        for smooth in [true, false] {
            for (k, own) in self.of(Role::Input).filter(|(_, own)| own.kind.is_number()) {
                if is_smooth(own) != smooth {
                    continue;
                }
                let first = inputs.ports.len();
                inputs.add(ports(own, "", &mut self.names), own);
                if smooth {
                    self.inputs.insert(k, first..inputs.ports.len());
                }
            }
            if smooth {
                continuous = (inputs.ports.len(), inputs.slots.len());
            }
        }
        let odd: Vec<&Variable> =
            self.of(Role::Input).map(|(_, own)| own).filter(|own| !own.kind.is_number()).collect();
        self.skip("inputs", &odd);
        (inputs, continuous)
    }

    /// Notes the places of the states and returns the positions of their
    /// variables.
    fn place_states(&mut self) -> Vec<usize> {
        let mut variables = Vec::new();
        let mut count = 0;
        for own in &self.about.derivatives {
            let state = self.about.variables[own.variable].derivative_of.unwrap_or_default();
            let size = self.about.variables[state].count();
            self.states.insert(state, count..count + size);
            variables.push(state);
            count += size;
        }
        variables
    }

    /// The outputs, and other variables that somebody wants to see.
    fn wanted(&self, more: &[String]) -> std::result::Result<Vec<usize>, Diagnostic> {
        let all = &self.about.variables;
        let mut wanted: Vec<usize> = self.of(Role::Output).map(|(k, _)| k).collect();
        for name in more {
            let found = all.iter().position(|own| own.name == *name);
            let Some(k) = found.filter(|k| all[*k].kind.is_number()) else {
                let text = format!("the unit has no variable `{name}` that is a number");
                return Err(Diagnostic::error("unknown-name", text));
            };
            if matches!(all[k].role, Role::Input | Role::Independent) {
                let text = format!("`{name}` of the unit cannot be an output");
                return Err(Diagnostic::error("invalid-setting", text));
            }
            if !wanted.contains(&k) {
                wanted.push(k);
            }
        }
        Ok(wanted)
    }

    fn outputs(
        &mut self,
        wanted: Vec<usize>,
        exchange: bool,
    ) -> std::result::Result<Outputs, Diagnostic> {
        let mut outputs = Outputs::default();
        let mut known: HashMap<usize, &Unknown> = HashMap::new();
        for unknown in &self.about.outputs {
            known.entry(unknown.variable).or_insert(unknown);
        }
        let mut odd = Vec::new();
        for k in wanted {
            let own = &self.about.variables[k];
            if !own.kind.is_number() {
                odd.push(own);
                continue;
            }
            let list = ports(own, "", &mut self.names);
            if let Some(states) = self.states.get(&k).cloned() {
                let list = list.into_iter().zip(states);
                let list = list.map(|(port, k)| Output { port, source: Source::State(k) });
                outputs.all.extend(list);
                continue;
            }
            let result = (exchange && is_smooth(own)).then(|| {
                let everything = Unknown { variable: k, depends: None };
                // Some units have outputs with an empty list that do depend on
                // states. Believing them would give wrong values.
                let known = known
                    .get(&k)
                    .filter(|own| own.depends.as_ref().is_some_and(|list| !list.is_empty()));
                self.result(known.copied().unwrap_or(&everything))
            });
            if let Some(result) = &result {
                self.link(result, own.count())?;
            }
            let (slots, count) =
                if result.is_some() { &mut outputs.smooth } else { &mut outputs.held };
            slots.push(slot(own));
            for port in list {
                let source = match &result {
                    Some(result) => Source::Continuous(*count, result.clone()),
                    None => Source::Held(*count),
                };
                outputs.all.push(Output { port, source });
                *count += 1;
            }
        }
        self.skip("outputs", &odd);
        Ok(outputs)
    }

    /// Parameters, then the values at the start of other variables.
    fn parameters(&mut self) -> std::result::Result<Group, Diagnostic> {
        let mut parameters = Group::default();
        for (_, own) in self.of(Role::Parameter) {
            if own.kind.is_number() && own.change != Change::Constant {
                parameters.add(ports(own, "", &mut self.names), own);
            }
        }
        for own in &self.about.variables {
            let role = matches!(own.role, Role::Output | Role::Local | Role::CalculatedParameter);
            if role && own.settable && own.kind.is_number() && own.start.is_some() {
                // It counts only at the start.
                let mut list = ports(own, "_start", &mut self.names);
                for port in &mut list {
                    port.change = Change::Fixed;
                }
                parameters.add(list, own);
            }
        }
        let count = parameters.ports.len();
        if count > MOST_PORTS {
            let text = format!("the unit has {count} parameters, but at most {MOST_PORTS} work");
            return Err(unsupported(text));
        }
        Ok(parameters)
    }

    /// The states, and whether each has a name of its own because it is no
    /// output.
    fn states(&mut self, variables: &[usize], wanted: &[usize]) -> (Vec<Port>, Vec<bool>) {
        let (mut states, mut visible) = (Vec::new(), Vec::new());
        for k in variables {
            let is_output = wanted.contains(k);
            let mut apart = Names::default();
            let names = if is_output { &mut apart } else { &mut self.names };
            states.extend(ports(&self.about.variables[*k], "", names));
            visible.resize(states.len(), !is_output);
        }
        (states, visible)
    }
}

/// Decides how a unit becomes a component.
pub fn plan(about: &Description, options: &UnitOptions) -> std::result::Result<Plan, Diagnostic> {
    let (kind, interface) = interface(about, options.kind)?;
    let step = step(about, &interface, options.step)?;
    let exchange = kind == Kind::ModelExchange;
    let mut planner = Planner {
        about,
        names: Names::default(),
        states: Places::new(),
        inputs: Places::new(),
        links: 0,
        notes: about.notes.clone(),
    };
    if interface.needs_other_tool {
        let tool = if about.tool.is_empty() { "the tool that made it" } else { &about.tool };
        let text = format!("the unit runs only on computers with {tool}");
        planner.notes.push(Diagnostic::warning("needs-other-tool", text));
    }
    planner.check()?;
    let (inputs, continuous) = planner.inputs();
    // Before the outputs, because an output can be a state.
    let variables = if exchange { planner.place_states() } else { Vec::new() };
    let wanted = planner.wanted(&options.outputs)?;
    let outputs = planner.outputs(wanted.clone(), exchange)?;
    let parameters = planner.parameters()?;
    let (states, visible) = planner.states(&variables, &wanted);
    let mut derivatives = Vec::new();
    for own in about.derivatives.iter().filter(|_| exchange) {
        let result = planner.result(own);
        let count = about.variables[own.variable].count();
        planner.link(&result, count)?;
        derivatives.extend(vec![result; count]);
    }
    Ok(Plan {
        kind,
        interface,
        inputs: inputs.ports,
        input_slots: inputs.slots,
        continuous_inputs: continuous.0,
        continuous_input_slots: continuous.1,
        parameters: parameters.ports,
        parameter_slots: parameters.slots,
        outputs: outputs.all,
        continuous_slots: outputs.smooth.0,
        held_slots: outputs.held.0,
        states,
        visible,
        derivatives,
        indicators: if exchange { about.indicators } else { 0 },
        step,
        time_scale: power(step),
        notes: planner.notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_names_get_numbers() {
        let mut names = Names::default();
        let found = ["a", "a_2", "a[]", "a()", "a_2", "b"].map(|name| names.choose(name));
        assert_eq!(found, ["a", "a_2", "a_3", "a_4", "a_2_2", "b"]);
        // Names are cut, so many long ones can be equal. Trying all numbers for
        // each would take minutes.
        let start = std::time::Instant::now();
        let long = "x".repeat(60);
        let all: std::collections::HashSet<String> =
            (0..40_000).map(|k| names.choose(&format!("{long}{k}"))).collect();
        assert_eq!(all.len(), 40_000);
        assert!(start.elapsed().as_secs() < 20);
    }
}
