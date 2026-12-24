//! Writes the component for a unit in Scape.
//!
//! The component contains no equations of the unit. It calls functions of this
//! library, whose names contain `#`. All get the number of the instance first.
//! Between two events nothing in the unit jumps; such a time is an epoch, and
//! the private variable `epoch#` holds its number:
//!
//! - `open#` begins the run and gives the first epoch,
//! - `due#` tells whether the epoch is over, from everything that can end it,
//! - `event#` handles what happens then and gives the next epoch,
//! - `begin#1` is the first state at the beginning of an epoch,
//! - `slope#1` is its derivative,
//! - `smooth#1` and `held#1` are outputs that change continuously or only at
//!   events.
//!
//! The mode `reset` lasts for no time. The arguments are values in SI units
//! divided by a typical size, so that small changes, from which the solver finds
//! derivatives, fit their size.

use std::fmt::Write;

use rustscape_ir::Diagnostic;
use rustscape_lang::model::ExternalFunction;

use super::plan::{Plan, Port, Result as Dependence, Source};

/// What a function of the component does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Function {
    Open,
    Due,
    Event,
    Begin(usize),
    Slope(usize),
    Smooth(usize),
    Held(usize),
    /// The derivative of something that changes only at events.
    Constant,
}

/// The variable for the epoch.
pub const EPOCH: &str = "epoch#";

/// What the parameter for the number of the instance ends with, after the name
/// of the component.
pub const INSTANCE: &str = "_instance#";

/// The text of a component and the functions that it calls.
#[derive(Debug, Clone)]
pub struct Text {
    pub source: String,
    pub functions: Vec<ExternalFunction>,
    /// What each of them does.
    pub meanings: Vec<Function>,
}

/// The name of the variable for a state.
pub fn state_name(plan: &Plan, k: usize) -> String {
    if plan.visible[k] { plan.states[k].name.clone() } else { format!("x{}#", k + 1) }
}

struct Writer<'a> {
    plan: &'a Plan,
    unit: &'a str,
    text: String,
    functions: Vec<ExternalFunction>,
    meanings: Vec<Function>,
}

/// A value with a unit.
fn quantity(value: f64, unit: &str) -> String {
    if unit == "1" { format!("{value:?}") } else { format!("{{{value:?}, '{unit}'}}") }
}

/// A variable as an argument of a function.
fn argument(name: &str, port: &Port) -> String {
    let value = match &*port.unit.si {
        "1" => name.to_owned(),
        si => format!("value({name}, '{si}')"),
    };
    if port.scale == 1.0 { value } else { format!("{value}/{:?}", port.scale) }
}

/// The result of a function as a quantity.
fn result(call: &str, unit: &str) -> String {
    if unit == "1" { call.to_owned() } else { format!("{call}*{{1, '{unit}'}}") }
}

impl Writer<'_> {
    fn line(&mut self, depth: usize, text: &str) {
        let _ = writeln!(self.text, "{:1$}{text}", "", 2 * depth);
    }

    /// Declares a function and writes a call of it.
    fn call(&mut self, name: &str, meaning: Function, arguments: &[String]) -> String {
        let known = self.functions.iter().any(|function| function.name == name);
        if !known {
            let count = arguments.len() + 1;
            let host = |name: &str| format!("{}.{name}", self.unit);
            // Nothing that depends on the epoch alone has a derivative. The
            // others get theirs from differences.
            let smooth = matches!(meaning, Function::Slope(_) | Function::Smooth(_));
            let partials = if smooth {
                vec![None; count]
            } else {
                vec![Some(self.functions.len() + 1); count]
            };
            self.functions.push(ExternalFunction {
                name: name.to_owned(),
                host: host(name),
                arguments: count,
                partials,
            });
            self.meanings.push(meaning);
            if !smooth {
                let name = format!("{name}/");
                self.functions.push(ExternalFunction {
                    host: host(&name),
                    name,
                    arguments: count,
                    partials: vec![None; count],
                });
                self.meanings.push(Function::Constant);
            }
        }
        let mut call = format!("{name}({}{INSTANCE}", self.unit);
        for argument in arguments {
            let _ = write!(call, ", {argument}");
        }
        call + ")"
    }

    fn port(&mut self, port: &Port) -> Result<(), Diagnostic> {
        let start = port.unit.to_shown(port.start);
        if !start.is_finite() {
            let text = format!("`{}` has no finite value at the start", port.original);
            return Err(Diagnostic::error("unsupported-fmu", text));
        }
        let about: String = port
            .description
            .chars()
            .map(|c| if c.is_control() { ' ' } else { c })
            .take(200)
            .collect();
        let about =
            if about.trim().is_empty() { String::new() } else { format!(" % {}", about.trim()) };
        self.line(2, &format!("{} = {};{about}", port.name, quantity(start, &port.unit.shown)));
        Ok(())
    }

    fn ports<'p>(
        &mut self,
        kind: &str,
        ports: impl Iterator<Item = &'p Port>,
    ) -> Result<(), Diagnostic> {
        let mut ports = ports.peekable();
        if ports.peek().is_some() {
            self.line(1, kind);
            ports.try_for_each(|port| self.port(port))?;
            self.line(1, "end");
        }
        Ok(())
    }

    fn parameters(&self) -> Vec<String> {
        self.plan.parameters.iter().map(|own| argument(&own.name, own)).collect()
    }

    fn state(&self, k: usize) -> String {
        argument(&state_name(self.plan, k), &self.plan.states[k])
    }

    /// The time, states and inputs that a result depends on.
    fn dependence(&self, of: &Dependence) -> Vec<String> {
        let mut list = vec![EPOCH.to_owned(), self.time()];
        list.extend(of.states.iter().map(|k| self.state(*k)));
        list.extend(
            of.inputs.iter().map(|k| argument(&self.plan.inputs[*k].name, &self.plan.inputs[*k])),
        );
        list
    }

    fn time(&self) -> String {
        let scale = self.plan.time_scale;
        if scale == 1.0 {
            "value(time, 's')".to_owned()
        } else {
            format!("value(time, 's')/{scale:?}")
        }
    }

    /// Everything that can matter at an event.
    fn everything(&self) -> Vec<String> {
        let mut list = vec![EPOCH.to_owned(), self.time()];
        list.extend((0..self.plan.states.len()).map(|k| self.state(k)));
        list.extend(self.plan.inputs.iter().map(|own| argument(&own.name, own)));
        list.extend(self.parameters());
        list
    }

    fn declarations(&mut self) -> Result<(), Diagnostic> {
        let plan = self.plan;
        self.ports("inputs", plan.inputs.iter())?;
        self.ports("outputs", plan.outputs.iter().map(|own| &own.port))?;
        self.ports("parameters", plan.parameters.iter())?;
        self.line(1, "parameters (Access = private)");
        self.line(2, &format!("{}{INSTANCE} = 0;", self.unit));
        self.line(1, "end");
        let parameters = self.parameters();
        let open = self.call("open#", Function::Open, &parameters);
        for visible in [true, false] {
            let own: Vec<usize> =
                (0..plan.states.len()).filter(|k| plan.visible[*k] == visible).collect();
            if own.is_empty() {
                continue;
            }
            self.line(1, if visible { "variables" } else { "variables (Access = private)" });
            for k in own {
                let state = &plan.states[k];
                let call = format!("begin#{}", k + 1);
                let call = self.call(&call, Function::Begin(k), std::slice::from_ref(&open));
                let value = result(&call, &state.unit.si);
                let nominal = quantity(state.scale, &state.unit.si);
                let name = state_name(plan, k);
                self.line(
                    2,
                    &format!("{name} = {{value = {value}, priority = priority.high, nominal = {nominal}}};"),
                );
            }
            self.line(1, "end");
        }
        self.line(1, "variables (Event = true, Access = private)");
        self.line(2, &format!("{EPOCH} = {open};"));
        self.line(1, "end");
        Ok(())
    }

    fn chart(&mut self) {
        let plan = self.plan;
        self.line(1, "modecharts (Access = private)");
        self.line(2, "mode# = modechart");
        self.line(3, "modes");
        let equations = |own: &mut Self, list: Vec<String>| {
            if !list.is_empty() {
                own.line(5, "equations");
                for equation in &list {
                    own.line(6, equation);
                }
                own.line(5, "end");
            }
            own.line(4, "end");
        };
        self.line(4, "mode run");
        let mut list = Vec::new();
        for (k, of) in plan.derivatives.iter().enumerate() {
            let arguments = self.dependence(of);
            let call = self.call(&format!("slope#{}", k + 1), Function::Slope(k), &arguments);
            let unit = match &*plan.states[k].unit.si {
                "1" => "1/s".to_owned(),
                si => format!("{si}/s"),
            };
            list.push(format!("der({}) == {};", state_name(plan, k), result(&call, &unit)));
        }
        equations(self, list);
        self.line(4, "mode reset");
        self.line(5, "entry");
        let everything = self.everything();
        let event = self.call("event#", Function::Event, &everything);
        self.line(6, &format!("{EPOCH} = {event};"));
        self.line(5, "end");
        let mut list = Vec::new();
        for (k, state) in plan.states.iter().enumerate() {
            let call = format!("begin#{}", k + 1);
            let call = self.call(&call, Function::Begin(k), &[EPOCH.to_owned()]);
            list.push(format!("{} == {};", state_name(plan, k), result(&call, &state.unit.si)));
        }
        equations(self, list);
        self.line(3, "end");
        self.line(3, "transitions");
        let due = self.call("due#", Function::Due, &everything);
        self.line(4, &format!("run -> reset -> run : {due} > 0.5;"));
        self.line(3, "end");
        self.line(2, "end");
        self.line(1, "end");
    }

    fn outputs(&mut self) {
        if self.plan.outputs.is_empty() {
            return;
        }
        self.line(1, "equations");
        for output in &self.plan.outputs {
            let value = match &output.source {
                Source::State(k) => state_name(self.plan, *k),
                Source::Continuous(k, of) => {
                    let arguments = self.dependence(of);
                    let name = format!("smooth#{}", k + 1);
                    result(
                        &self.call(&name, Function::Smooth(*k), &arguments),
                        &output.port.unit.si,
                    )
                }
                Source::Held(k) => {
                    let name = format!("held#{}", k + 1);
                    let call = self.call(&name, Function::Held(*k), &[EPOCH.to_owned()]);
                    result(&call, &output.port.unit.si)
                }
            };
            self.line(2, &format!("{} == {value};", output.port.name));
        }
        self.line(1, "end");
    }
}

/// Writes the component `name`.
pub fn write(plan: &Plan, name: &str, about: &str) -> Result<Text, Diagnostic> {
    let mut writer = Writer {
        plan,
        unit: name,
        text: String::new(),
        functions: Vec::new(),
        meanings: Vec::new(),
    };
    writer.line(0, &format!("component {name}"));
    writer.line(0, &format!("% {}", about.replace(|c: char| c.is_control(), " ")));
    writer.declarations()?;
    writer.chart();
    writer.outputs();
    writer.line(0, "end");
    Ok(Text { source: writer.text, functions: writer.functions, meanings: writer.meanings })
}
