//! Functions of the simulator.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use rustscape_ir::{BinaryOp, Expr, Law, Origin, Table, UnaryOp};

use super::Lowering;
use super::event::Assigned;
use super::frame::Frame;
use super::number::{Num, WHOLE};
use super::statement::Leave;
use crate::model::{Access, Argument, ArrayId, Expression, FunctionId, SystemFunction as F, Type};
use crate::report::Outcome;
use crate::syntax::Place;

/// The Boltzmann constant over the charge of an electron, in volts per kelvin.
/// Both are exact by definition.
const THERMAL: f64 = 1.380_649e-23 / 1.602_176_634e-19;

/// The largest file with data.
const LARGEST_FILE: u64 = 1 << 28;

/// The distribution of a function, and whether it gives whole numbers.
const fn law(function: F) -> Option<(Law, bool)> {
    Some(match function {
        F::Random | F::ARandom => (Law::Integer, true),
        F::DistUniform => (Law::Uniform, true),
        F::DistNormal => (Law::Normal, true),
        F::DistExponential => (Law::Exponential, true),
        F::DistPoisson => (Law::Poisson, true),
        F::DistChiSquare => (Law::ChiSquare, true),
        F::DistT => (Law::Student, true),
        F::DistErlang => (Law::Erlang, true),
        F::RDistUniform => (Law::Uniform, false),
        F::RDistNormal => (Law::Normal, false),
        F::RDistExponential => (Law::Exponential, false),
        F::RDistPoisson => (Law::Poisson, false),
        F::RDistChiSquare => (Law::ChiSquare, false),
        F::RDistT => (Law::Student, false),
        F::RDistErlang => (Law::Erlang, false),
        _ => return None,
    })
}

impl<'a> Lowering<'a> {
    /// The value of a function of the simulator.
    pub(super) fn system_function(
        &mut self,
        frame: &mut Frame<'a>,
        function: F,
        arguments: &'a [Argument],
        expression: &Expression,
    ) -> Outcome<Num> {
        let place = expression.place;
        self.locate(place);
        if let Some((law, whole)) = law(function) {
            return self.draw(frame, (law, whole), arguments, place);
        }
        let temperature = self.conditions_of_use.temperature;
        match function {
            F::Temperature => Ok(Num::Known(temperature)),
            F::Vt => {
                let given = self.optional(frame, arguments, 0)?;
                let temperature = given.unwrap_or(Num::Known(temperature));
                Ok(self.multiply(temperature, Num::Known(THERMAL)))
            }
            F::AbsTime => Ok(Num::Id(self.c.graph_mut().time())),
            F::Simparam | F::SimparamStr => {
                self.simulator_parameter(frame, function, arguments, place)
            }
            F::Simprobe => self.other_parameter(frame, arguments, place),
            F::Limit => self.limit(frame, arguments, place),
            F::Clog2 => {
                let value = self.optional(frame, arguments, 0)?.unwrap_or(Num::Known(0.0));
                Ok(self.count_bits(value))
            }
            F::Rtoi => {
                let value = self.optional(frame, arguments, 0)?.unwrap_or(Num::Known(0.0));
                let size = self.unary(UnaryOp::Abs, value);
                let fits = self.compare(BinaryOp::Less, size, Num::Known(-WHOLE.0));
                let text = "a number does not fit into a whole number of 32 bits";
                self.demand(fits, text, place);
                let result = self.truncate(value);
                Ok(self.limited(result, WHOLE.0, WHOLE.1))
            }
            F::Itor => Ok(self.optional(frame, arguments, 0)?.unwrap_or(Num::Known(0.0))),
            // No arguments are given to the simulator for the program.
            F::TestPlusargs | F::ValuePlusargs => Ok(Num::Known(0.0)),
            F::TableModel => self.table(frame, arguments, place),
            F::AnalogNodeAlias | F::AnalogPortAlias => {
                let message = "nodes cannot be joined while the program runs";
                Err(self.unsupported(place, message, "connect the nets by ports"))
            }
            F::Sscanf => {
                let message = "texts cannot be taken apart";
                Err(self.unsupported(place, message, "use parameters for the values"))
            }
            _ => {
                let help = "models cannot use files; `$table_model` reads tables";
                Err(self.unsupported(place, "files are not supported", help))
            }
        }
    }

    fn simulator_parameter(
        &mut self,
        frame: &mut Frame<'a>,
        function: F,
        arguments: &'a [Argument],
        place: Place,
    ) -> Outcome<Num> {
        let name = self.optional(frame, arguments, 0)?;
        let name = self.known_text(name, "the name of a parameter", place)?;
        if function == F::SimparamStr {
            let text = match &*name {
                "module" => self.module().name.to_string(),
                "instance" | "path" => self.instance_now().path.clone(),
                _ => {
                    let message = format!("the simulator has no text `{name}`");
                    let help = "it has `module`, `instance` and `path`";
                    return Err(self.error_help(place, "unknown-name", message, help));
                }
            };
            return Ok(Num::Known(self.texts.code(&text)));
        }
        if let Some(value) = self.input.simulator.get(&*name) {
            return Ok(Num::Known(*value));
        }
        if let Some(other) = self.optional(frame, arguments, 1)? {
            return Ok(other);
        }
        let message = format!("the simulator has no parameter `{name}`");
        let help = "give a value for this case as the second argument";
        Err(self.error_help(place, "unknown-name", message, help))
    }

    /// `$simprobe`: a parameter of another instance.
    fn other_parameter(
        &mut self,
        frame: &mut Frame<'a>,
        arguments: &'a [Argument],
        place: Place,
    ) -> Outcome<Num> {
        let path = self.optional(frame, arguments, 0)?;
        let path = self.known_text(path, "the name of an instance", place)?;
        let name = self.optional(frame, arguments, 1)?;
        let name = self.known_text(name, "the name of a parameter", place)?;
        let mut around = Some(self.instance_now());
        while let Some(instance) = around {
            let full = format!("{}.{path}", instance.path);
            if let Some(found) = self.design.instance(&full) {
                if let Some(id) = found.module.parameter(&name) {
                    let parameter = &found.module.parameters[id.index()];
                    if let ([value], true) = (&parameter.values[..], parameter.ty != Type::String) {
                        return Ok(self.literal(value));
                    }
                }
                break;
            }
            around = instance.parent.map(|parent| &self.design.instances[parent.index()]);
        }
        if let Some(other) = self.optional(frame, arguments, 2)? {
            return Ok(other);
        }
        let message = format!("there is no parameter `{name}` in an instance `{path}`");
        let help = "only parameters can be read; give a value for this case as the third argument";
        Err(self.error_help(place, "unknown-name", message, help))
    }

    // --- Random numbers

    fn draw(
        &mut self,
        frame: &mut Frame<'a>,
        (law, whole): (Law, bool),
        arguments: &'a [Argument],
        place: Place,
    ) -> Outcome<Num> {
        let count = if law == Law::Integer { 0 } else { law_arguments(law) };
        let mut values = Vec::new();
        for index in 1..=count {
            let value = self.optional(frame, arguments, index)?.unwrap_or(Num::Known(0.0));
            values.push(value);
        }
        // Whole numbers include the last one.
        let single = whole && law == Law::Uniform;
        let mut only = None;
        if single {
            let above = self.add(values[1], Num::Known(1.0));
            let range = self.compare(BinaryOp::Less, values[0], values[1]);
            only = Some((range, values[0]));
            values[1] = self.choose(range, above, Num::Known(0.0));
            let least = self.subtract(values[1], Num::Known(1.0));
            values[0] = self.choose(range, values[0], least);
        }
        let target = match arguments.first() {
            Some(Argument::Target(target)) => Some(target),
            _ => None,
        };
        let (seed, own) = if let Some(target) = target {
            (self.target_value(frame, target, place)?, None)
        } else {
            // Without a variable, the simulator keeps the seed.
            let start = if let Some(Argument::Value(id)) = arguments.first() {
                self.value(frame, *id)?
            } else {
                self.count += 1;
                #[expect(clippy::cast_precision_loss, reason = "there are not that many")]
                let start = self.count as f64;
                Num::Known(start)
            };
            let Some(start) = start.known() else {
                return Err(self.not_known(place, "a seed that is no variable"));
            };
            let own = self.hidden("seed", start, place);
            (Num::Id(self.kept(&own)), Some(own))
        };
        let seed_expr = self.plain(seed);
        let values: Vec<Expr> = values.into_iter().map(|value| self.plain(value)).collect();
        let made = self.c.draw(law, &seed_expr, &values);
        let (value, next) = self.built(place, made)?;
        let [value, next] = [&value, &next].map(|expr| Num::Id(self.kept(expr)));
        let next = self.limited(next, WHOLE.0, WHOLE.1);
        if let Some(own) = own {
            let here = self.here();
            let next = self.choose(here, next, seed);
            match &mut self.own.reaction {
                Some(reaction) => reaction.updates.push((Assigned::Hidden(own), next)),
                None => self.own.updates.push((Assigned::Hidden(own), next)),
            }
        } else if let Some(target) = target {
            self.assign(frame, target, next, place)?;
        }
        if !whole {
            return Ok(value);
        }
        let value = if single { self.unary(UnaryOp::Floor, value) } else { self.round(value) };
        let value = self.limited(value, WHOLE.0, WHOLE.1);
        Ok(match only {
            Some((range, start)) => self.choose(range, value, start),
            None => value,
        })
    }

    // --- Limits for the search

    /// `$limit`. The value is that of the probe: a solution is accepted only
    /// where nothing had to be limited.
    fn limit(
        &mut self,
        frame: &mut Frame<'a>,
        arguments: &'a [Argument],
        place: Place,
    ) -> Outcome<Num> {
        let Some(Argument::Access(access)) = arguments.first() else {
            return Ok(Num::Known(0.0));
        };
        let access: Access = *access;
        let value = self.probe(access, place)?;
        if let Some(Argument::Function(function)) = arguments.get(1) {
            self.own_limit(frame, *function, value, &arguments[2..], place)?;
            return Ok(value);
        }
        let Some(name) = self.optional(frame, arguments, 1)? else { return Ok(value) };
        let name = self.known_text(Some(name), "the name of a limiter", place)?;
        let mut rest = Vec::new();
        for index in 2..arguments.len() {
            rest.extend(self.optional(frame, arguments, index)?);
        }
        if value.known().is_some() {
            return Ok(value);
        }
        let wrong = |lowering: &mut Self, count: &str| {
            let message = format!("the limiter `{name}` needs {count}");
            Err(lowering.error(place, "argument-count", message))
        };
        let volts = |lowering: &mut Self, value| lowering.with_unit(value, "V");
        let made = match &*name {
            "pnjlim" => {
                let [thermal, critical] = rest[..] else {
                    return wrong(self, "the thermal and the critical voltage");
                };
                let [value, thermal, critical] =
                    [value, thermal, critical].map(|value| volts(self, value));
                self.c.limit_junction(&value, &thermal, &critical)
            }
            "fetlim" => {
                let [threshold] = rest[..] else { return wrong(self, "the threshold voltage") };
                let [value, threshold] = [value, threshold].map(|value| volts(self, value));
                self.c.limit_gate(&value, &threshold)
            }
            _ => {
                let message =
                    format!("the simulator has no limiter `{name}`, so nothing is limited");
                let help = "it has `pnjlim` and `fetlim`; the solution is the same";
                self.warning(place, "unknown-limiter", &message, help);
                Ok(())
            }
        };
        self.built(place, made)?;
        Ok(value)
    }

    /// A function of the module as a limiter. It gets the proposed value, the
    /// one before, and the other arguments.
    fn own_limit(
        &mut self,
        frame: &mut Frame<'a>,
        id: FunctionId,
        value: Num,
        rest: &'a [Argument],
        place: Place,
    ) -> Outcome {
        let function = &frame.functions[id.index()];
        let proposed = self.hidden("proposed", 0.0, place);
        let before = self.hidden("before", 0.0, place);
        let mut values: Vec<Num> = [&proposed, &before].map(|v| Num::Id(self.kept(v))).into();
        for index in 0..rest.len() {
            values.extend(self.optional(frame, rest, index)?);
        }
        if values.len() != function.arguments.len() {
            let message = format!(
                "the limiter `{}` has {} arguments, but gets {}",
                function.name,
                function.arguments.len(),
                values.len()
            );
            let help = "the simulator gives the proposed value and the one before; the others \
                follow the function in `$limit`";
            return Err(self.error_help(place, "argument-count", message, help));
        }
        let mut own = self.function_frame(frame, id);
        for (argument, value) in function.arguments.iter().zip(values) {
            let slot = argument.variable.index();
            let value = self.convert(value, Type::Real, function.body.variables[slot].ty, place);
            own.env[slot] = Rc::new(vec![value]);
        }
        let flow = self.run(&mut own, &function.body.statements)?;
        self.join(&mut own, flow, Leave::Return);
        let limited = own.env[function.result.index()][0];
        if value.known().is_some() {
            return Ok(());
        }
        let (value, limited) = (self.plain(value), self.plain(limited));
        let made = self.c.limit_with(&value, (&proposed, &before), &limited);
        self.built(place, made)
    }

    // --- Tables

    /// `$table_model`
    fn table(
        &mut self,
        frame: &mut Frame<'a>,
        arguments: &'a [Argument],
        place: Place,
    ) -> Outcome<Num> {
        let is_input = |argument: &&Argument| match argument {
            Argument::Value(id) => frame.body[*id].ty != Type::String,
            _ => false,
        };
        let count = arguments.iter().take_while(is_input).count();
        let mut point = Vec::new();
        for index in 0..count {
            point.extend(self.optional(frame, arguments, index)?);
        }
        let origin = self.origin(place);
        let mut columns = Vec::new();
        let mut control = None;
        for argument in &arguments[count..] {
            let list = match argument {
                Argument::List(list) => self.values(frame, list)?,
                Argument::Array(ArrayId::Variable(id)) => frame.env[id.index()].to_vec(),
                Argument::Array(ArrayId::Parameter(id)) => {
                    let values = &frame.parameters[id.index()].values;
                    values.iter().map(|value| self.literal(value)).collect()
                }
                Argument::Value(id) => {
                    let text = self.value(frame, *id)?;
                    if columns.is_empty() {
                        let name = self.known_text(Some(text), "the name of a file", place)?;
                        let (text, origin) = self.data_file(&name, place)?;
                        let read = Table::read_columns(&text, &origin);
                        columns = self.built(place, read)?;
                    } else {
                        control = Some(self.known_text(Some(text), "a control text", place)?);
                        break;
                    }
                    continue;
                }
                _ => continue,
            };
            let mut known = Vec::with_capacity(list.len());
            for value in list {
                match self.read(value) {
                    Num::Known(value) => known.push(value),
                    _ => return Err(self.not_known(place, "the data of a table")),
                }
            }
            columns.push(known);
        }
        let control = control.unwrap_or_default();
        let units = &self.library.units;
        let table = Table::from_columns(units, &columns, count, &control, &origin);
        let table = self.built(place, table)?;
        let point: Vec<Expr> = point.into_iter().map(|value| self.plain(value)).collect();
        let result = Expr::lookup(&table, point);
        let made = self.c.keep(&result);
        self.built(place, made)?;
        Ok(Num::Id(self.kept(&result)))
    }

    /// The text of a file with data: beside the program, among the texts for
    /// `include`, or in one of its directories.
    pub(super) fn data_file(&mut self, name: &str, place: Place) -> Outcome<(Rc<str>, Origin)> {
        let span = self.tree.span(place);
        let own = PathBuf::from(self.tree.sources().name(span.file));
        let origin = Origin::Source { file: name.into(), line: 1, column: 1 };
        let given = self.input.includes.iter().find(|(other, _)| other == name);
        if let Some((_, text)) = given {
            return Ok((text.as_str().into(), origin));
        }
        let beside = own.is_file().then(|| own.parent().unwrap_or(Path::new("")).join(name));
        let elsewhere = self.input.directories.iter().map(|directory| directory.join(name));
        let Some(path) = beside.into_iter().chain(elsewhere).find(|path| path.is_file()) else {
            let message = format!("cannot find the file `{name}`");
            let help = "the directory of the program and the include directories are searched";
            return Err(self.error_help(place, "unknown-file", message, help));
        };
        let key = path.to_string_lossy().into_owned();
        if let Some(text) = self.files.get(&key) {
            return Ok((Rc::clone(text), origin));
        }
        let size = std::fs::metadata(&path).map_or(0, |data| data.len());
        if size > LARGEST_FILE {
            return Err(self.error(place, "too-large", format!("the file `{name}` is too large")));
        }
        match std::fs::read(&path) {
            Ok(bytes) => {
                let text: Rc<str> = String::from_utf8_lossy(&bytes).into();
                self.files.insert(key, Rc::clone(&text));
                Ok((text, origin))
            }
            Err(error) => {
                let message = format!("cannot read `{name}`: {error}");
                Err(self.error(place, "unreadable-file", message))
            }
        }
    }
}

/// How many arguments follow the seed.
fn law_arguments(law: Law) -> usize {
    law.arguments()
}
