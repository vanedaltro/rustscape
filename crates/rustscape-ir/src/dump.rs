//! A readable, stable text form of a model.

use std::collections::{BTreeMap, HashMap};
use std::fmt::{self, Write as _};

use crate::analog::NoiseKind;
use crate::chart::ModeChart;
use crate::diagnostic::Origin;
use crate::graph::{BinaryOp, ExprId, Op, Shape, TableId, UnaryOp, VariableId};
use crate::message::{Message, Part};
use crate::model::{
    Action, Direction, EnergyKind, Equation, Event, Model, Operator, Priority, Stop, Trigger,
    Variable, VariableKind,
};
use crate::table::{Ending, Extrapolation, Interpolation, Layout, Partial, Samples, Style, Table};

/// Nesting after which a part is written on its own line.
const MAX_DEPTH: usize = 40;

impl Model {
    /// Writes the model as text, in SI units.
    ///
    /// Parts that are used more than once are written once and named `$1`,
    /// `$2` and so on. File positions are left out, so the text changes only
    /// when the model does.
    #[must_use]
    pub fn dump(&self) -> String {
        let mut printer = Printer { model: self, names: HashMap::new(), tables: Vec::new() };
        printer.number_tables();
        printer.name_shared();
        let mut out = String::new();
        // Writing to a string cannot fail.
        let _ = printer.write(&mut out);
        out
    }

    /// Writes one equation as text, or `None` if it is too long to be useful
    /// in a message.
    #[must_use]
    pub fn equation_text(&self, equation: &Equation) -> Option<String> {
        if self.graph.reachable(&[equation.residual]).len() > 40 {
            return None;
        }
        let printer = Printer { model: self, names: HashMap::new(), tables: Vec::new() };
        let (left, right) = self.sides(equation);
        let right = right.map_or_else(|| "0".to_owned(), |right| printer.text(right));
        Some(format!("{} = {right}", printer.text(left)))
    }

    /// Writes an expression as text, or `None` if it is too long to be useful
    /// in a message.
    #[must_use]
    pub fn expression_text(&self, id: ExprId) -> Option<String> {
        let short = self.graph.reachable(&[id]).len() <= 40;
        let printer = Printer { model: self, names: HashMap::new(), tables: Vec::new() };
        short.then(|| printer.text(id))
    }

    /// Every expression the model uses directly, in a fixed order.
    fn roots(&self) -> Vec<ExprId> {
        let mut roots: Vec<ExprId> = self.parameters.iter().filter_map(|p| p.value).collect();
        roots.extend(self.variables.iter().filter_map(|v| v.initial).map(|i| i.value));
        for equation in self.equations.iter().chain(&self.initial_equations) {
            let (left, right) = self.sides(equation);
            roots.push(left);
            roots.extend(right);
        }
        roots.extend(self.charts.iter().flat_map(|chart| {
            chart.expressions().into_iter().flat_map(|id| match self.graph.op(id) {
                Op::Binary(BinaryOp::Subtract, left, right) => vec![*left, *right],
                _ => vec![id],
            })
        }));
        for event in &self.events {
            roots.extend(event.trigger.operands());
            roots.extend(event.updates.iter().map(|(_, value)| *value));
            roots.extend(event.messages.iter().flat_map(Message::operands));
        }
        roots.extend(self.assertions.iter().map(|assertion| assertion.condition));
        roots.extend(self.energies.iter().map(|term| term.value));
        roots.extend(self.energies.iter().flat_map(|term| term.waves.iter().copied()));
        roots.extend(self.operators.iter().flat_map(|o| o.operator.operands()));
        roots.extend(self.analog.expressions());
        roots
    }
}

struct Printer<'a> {
    model: &'a Model,
    names: HashMap<ExprId, usize>,
    /// The tables in order of first use, which gives them their numbers.
    tables: Vec<TableId>,
}

fn number(value: f64) -> String {
    let size = value.abs();
    if value == 0.0 || (1e-4..1e7).contains(&size) || !value.is_finite() {
        value.to_string()
    } else {
        format!("{value:e}")
    }
}

impl Printer<'_> {
    /// Whether an expression is short enough to repeat.
    fn is_simple(&self, id: ExprId) -> bool {
        let op = self.model.graph.op(id);
        op.is_atom()
            || match op {
                Op::Constant(_) => true,
                Op::Element(a, _) | Op::Unary(UnaryOp::Negate, a) => {
                    self.model.graph.op(*a).is_atom()
                }
                _ => false,
            }
    }

    fn number_tables(&mut self) {
        for id in self.model.graph.reachable(&self.model.roots()) {
            if let Op::Lookup(table, ..) | Op::Inside(table, _) = self.model.graph.op(id)
                && !self.tables.contains(table)
            {
                self.tables.push(*table);
            }
        }
    }

    fn write_table(out: &mut String, table: &Table) -> fmt::Result {
        let method = match table.layout() {
            Layout::Gridded(Interpolation::Linear) => "linear",
            Layout::Gridded(Interpolation::Smooth) => "smooth",
            Layout::Scattered => "scattered",
            Layout::Isolines(_) => "isolines",
        };
        let outside = match table.extrapolation() {
            Extrapolation::Linear => "linear",
            Extrapolation::Nearest => "nearest",
            Extrapolation::Error => "error",
        };
        if let Layout::Isolines(rules) = table.layout() {
            let rules = rules[..table.axes().len()].iter().map(|line| {
                let ending = |ending| match ending {
                    Ending::Constant => "constant",
                    Ending::Linear => "linear",
                    Ending::Error => "error",
                };
                let style = match line.style {
                    Style::Closest => "closest",
                    Style::Linear => "linear",
                    Style::Quadratic => "quadratic",
                    Style::Cubic => "cubic",
                };
                format!("{style} ({} below, {} above)", ending(line.below), ending(line.above))
            });
            writeln!(out, " isolines, {}", rules.collect::<Vec<_>>().join(", "))?;
        } else {
            writeln!(out, " {method}, outside {outside}")?;
        }
        let long = table.values().data.len() > 64;
        let list = |samples: &Samples| {
            let numbers: Vec<String> = samples.data.iter().map(|x| number(*x)).collect();
            let numbers =
                if long { format!("{} numbers", numbers.len()) } else { numbers.join(", ") };
            format!("[{}] {numbers}", samples.unit.dimension())
        };
        for axis in table.axes() {
            writeln!(out, "    from {}", list(axis))?;
        }
        writeln!(out, "    to {}", list(table.values()))?;
        if long {
            writeln!(out, "    fingerprint {:016x}", table.fingerprint())?;
        }
        Ok(())
    }

    fn table_name(&self, id: TableId, partial: Partial) -> String {
        let position = self.tables.iter().position(|table| *table == id);
        let mut name = position.map_or_else(|| "table".to_owned(), |p| format!("table{}", p + 1));
        for (axis, order) in partial.0.iter().enumerate() {
            for _ in 0..*order {
                let _ = write!(name, "'{}", axis + 1);
            }
        }
        name
    }

    fn name_shared(&mut self) {
        let graph = &self.model.graph;
        let roots = self.model.roots();
        let reachable = graph.reachable(&roots);
        let mut uses: HashMap<ExprId, usize> = HashMap::new();
        for id in reachable.iter().flat_map(|id| graph.op(*id).operands()).chain(roots) {
            *uses.entry(id).or_default() += 1;
        }
        let mut depths: HashMap<ExprId, usize> = HashMap::new();
        for id in reachable {
            let operands = graph.op(id).operands();
            let depth = 1 + operands.iter().map(|a| depths[a]).max().unwrap_or(0);
            let shared = uses[&id] > 1 && !self.is_simple(id);
            if shared || depth > MAX_DEPTH {
                self.names.insert(id, self.names.len() + 1);
            }
            depths.insert(id, if shared || depth > MAX_DEPTH { 1 } else { depth });
        }
    }

    fn write(&self, out: &mut String) -> fmt::Result {
        let model = self.model;
        writeln!(out, "model {}", model.name)?;
        if !model.parameters.is_empty() {
            writeln!(out, "\nparameters")?;
        }
        for parameter in &model.parameters {
            write!(out, "  {} [{}]", parameter.name, parameter.unit.dimension())?;
            match parameter.value {
                Some(value) => writeln!(out, " = {}", self.text(value))?,
                None => writeln!(out)?,
            }
        }
        if !model.variables.is_empty() {
            writeln!(out, "\nvariables")?;
        }
        for variable in &model.variables {
            self.write_variable(out, variable)?;
        }
        if !self.tables.is_empty() {
            writeln!(out, "\ntables")?;
        }
        for (index, id) in self.tables.iter().enumerate() {
            write!(out, "  table{}", index + 1)?;
            Self::write_table(out, model.graph.table(*id))?;
        }
        if !self.names.is_empty() {
            writeln!(out, "\nshared")?;
            let ordered: BTreeMap<usize, ExprId> =
                self.names.iter().map(|(id, name)| (*name, *id)).collect();
            for (name, id) in ordered {
                writeln!(out, "  ${name} = {}", self.definition(id))?;
            }
        }
        for (title, equations) in
            [("equations", &model.equations), ("initial equations", &model.initial_equations)]
        {
            if !equations.is_empty() {
                writeln!(out, "\n{title}")?;
            }
            for equation in equations {
                let (left, right) = model.sides(equation);
                let right = right.map_or_else(|| "0".to_owned(), |right| self.text(right));
                let owner = if equation.owner.is_empty() { &model.name } else { &equation.owner };
                write!(out, "  {owner}: {} = {right}", self.text(left))?;
                match &equation.origin {
                    origin @ Origin::Generated { .. } => writeln!(out, "  # {origin}")?,
                    Origin::Source { .. } => writeln!(out)?,
                }
            }
        }
        for chart in &model.charts {
            self.write_chart(out, chart)?;
        }
        if !model.operators.is_empty() {
            writeln!(out, "\noperators")?;
        }
        for instance in &model.operators {
            let output = &model.variables[instance.output.index()].name;
            writeln!(out, "  {output} = {}", self.operator(&instance.operator))?;
        }
        if !model.events.is_empty() {
            writeln!(out, "\nevents")?;
        }
        for event in &model.events {
            writeln!(out, "  {}", self.event(event))?;
            self.write_updates(out, &event.updates)?;
            for message in &event.messages {
                writeln!(out, "    {}", self.message(message))?;
            }
        }
        self.write_analog(out)?;
        if !model.assertions.is_empty() {
            writeln!(out, "\nassertions")?;
        }
        for assertion in &model.assertions {
            let owner = if assertion.owner.is_empty() { &model.name } else { &assertion.owner };
            let action = match assertion.action {
                Action::Error => "error",
                Action::Warn => "warning",
                Action::Ignore => "ignored",
            };
            let start = if assertion.only_at_start { " at start" } else { "" };
            let condition = self.text(assertion.condition);
            writeln!(out, "  {owner}: {condition} else {action}{start} {:?}", assertion.message)?;
        }
        if !model.energies.is_empty() {
            writeln!(out, "\nenergy")?;
        }
        for term in &model.energies {
            let owner = if term.owner.is_empty() { &model.name } else { &term.owner };
            let kind = match term.kind {
                EnergyKind::Stored => "stores",
                EnergyKind::Lost => "loses",
            };
            writeln!(out, "  {owner} {kind} {}", self.text(term.value))?;
        }
        Ok(())
    }

    fn write_analog(&self, out: &mut String) -> fmt::Result {
        let analog = &self.model.analog;
        if analog.is_empty() {
            return Ok(());
        }
        let name = |id: VariableId| &self.model.variables[id.index()].name;
        let list =
            |ids: &[ExprId]| ids.iter().map(|id| self.text(*id)).collect::<Vec<_>>().join(", ");
        writeln!(out, "\nanalog")?;
        for id in &analog.anchored {
            writeln!(out, "  {} always starts from its initial value", name(*id))?;
        }
        for (id, value) in &analog.restarts {
            writeln!(out, "  {} restarts from {}", name(*id), self.text(*value))?;
        }
        for id in &analog.proportional {
            writeln!(out, "  {} turns back in part of its time", name(*id))?;
        }
        for sampler in &analog.samplers {
            let (n, d) = (list(&sampler.numerator), list(&sampler.denominator));
            let operands = list(&[sampler.input, sampler.period]);
            writeln!(out, "  {} = sampled({operands}, [{n}], [{d}])", name(sampler.output))?;
        }
        for id in &analog.phases {
            writeln!(out, "  {} holds the phase", name(*id))?;
        }
        for bound in &analog.step_bounds {
            writeln!(out, "  step at most {}", self.text(bound.longest))?;
        }
        for noise in &analog.noises {
            let kind = match &noise.kind {
                NoiseKind::White(power) => format!("white({})", self.text(*power)),
                NoiseKind::Flicker(power, e) => format!("flicker({})", list(&[*power, *e])),
                NoiseKind::Table(points) => format!("table({points:?})"),
                NoiseKind::LogTable(points) => format!("log_table({points:?})"),
            };
            writeln!(out, "  {} = noise {:?} {kind}", name(noise.variable), noise.label)?;
        }
        for stimulus in &analog.stimuli {
            let operands = list(&[stimulus.magnitude, stimulus.phase]);
            let analysis = &stimulus.analysis;
            writeln!(out, "  {} = stimulus {analysis:?} ({operands})", name(stimulus.variable))?;
        }
        for limit in &analog.limits {
            writeln!(out, "  limit {}", list(&[limit.argument, limit.limited]))?;
        }
        Ok(())
    }

    fn write_updates(&self, out: &mut String, updates: &[(VariableId, ExprId)]) -> fmt::Result {
        for (variable, value) in updates {
            let name = &self.model.variables[variable.index()].name;
            writeln!(out, "    {name} := {}", self.text(*value))?;
        }
        Ok(())
    }

    fn write_chart(&self, out: &mut String, chart: &ModeChart) -> fmt::Result {
        writeln!(out, "\nchart {}", self.model.variables[chart.active.index()].name)?;
        for mode in &chart.modes {
            writeln!(out, "  mode {}", mode.name)?;
            self.write_updates(out, &mode.entry)?;
            for equation in &mode.equations {
                let (left, right) = self.model.sides(equation);
                let right = right.map_or_else(|| "0".to_owned(), |right| self.text(right));
                writeln!(out, "    {} = {right}", self.text(left))?;
            }
        }
        for (mode, condition) in &chart.initial {
            let mode = &chart.modes[mode.index()].name;
            writeln!(out, "  start in {mode} if {}", self.text(*condition))?;
        }
        for transition in &chart.transitions {
            let path = chart.transition_text(transition);
            writeln!(out, "  {path} if {}", self.text(transition.condition))?;
        }
        Ok(())
    }

    /// The first line of an event.
    fn event(&self, event: &Event) -> String {
        let trigger = match &event.trigger {
            Trigger::Start if event.initial => "initially".to_owned(),
            Trigger::Start => "at start".to_owned(),
            trigger => format!("when {}", self.trigger(trigger)),
        };
        let stop = match event.stop {
            None => "",
            Some(Stop::Finish) => " finish",
            Some(Stop::Pause) => " pause",
        };
        let before = match (event.otherwise, event.then) {
            (true, _) => "else ",
            (_, true) => "then ",
            _ => "",
        };
        format!("{before}{trigger}{stop}")
    }

    fn message(&self, message: &Message) -> String {
        let part = |part: &Part| match part {
            Part::Text(text) => format!("{text:?}"),
            Part::Path { whole, inside } => format!("path({whole:?}, {inside:?})"),
            Part::Number(value, _) => self.text(*value),
            Part::Choice(value, texts) => format!("choose({}, {texts:?})", self.text(*value)),
        };
        let parts: Vec<String> = message.parts.iter().map(part).collect();
        let stop = message.stop.map_or("", |stop| match stop {
            Stop::Finish => " finish",
            Stop::Pause => " pause",
        });
        let level = format!("{:?}", message.level).to_lowercase();
        format!("{level}({}) if {}{stop}", parts.join(", "), self.text(message.when))
    }

    fn trigger(&self, trigger: &Trigger) -> String {
        let list = |items: &[Trigger]| {
            items.iter().map(|item| self.trigger(item)).collect::<Vec<_>>().join(", ")
        };
        match trigger {
            Trigger::Start => "start".to_owned(),
            Trigger::End => "end".to_owned(),
            Trigger::Point => "each point".to_owned(),
            Trigger::Timer(first, period) => {
                let period = period.map_or_else(String::new, |p| format!(", {}", self.text(p)));
                format!("timer({}{period})", self.text(*first))
            }
            Trigger::Crosses(crossing) => {
                let list = [crossing.above, crossing.below, crossing.rising, crossing.falling];
                format!("crosses({})", list.map(|id| self.text(id)).join(", "))
            }
            Trigger::BecomesTrue(condition) => self.text(*condition),
            Trigger::Any(items) => format!("any({})", list(items)),
            Trigger::All(items) => format!("all({})", list(items)),
            Trigger::While(trigger, condition) => {
                format!("{} while {}", self.trigger(trigger), self.text(*condition))
            }
            Trigger::Unless(yes, no) => {
                format!("{} unless({})", self.trigger(yes), self.trigger(no))
            }
        }
    }

    fn write_variable(&self, out: &mut String, variable: &Variable) -> fmt::Result {
        write!(out, "  {} [{}]", variable.name, variable.unit.dimension())?;
        if variable.shape != Shape::SCALAR {
            write!(out, " {}", variable.shape)?;
        }
        match variable.kind {
            VariableKind::Continuous => {}
            VariableKind::Discrete => write!(out, " discrete")?,
            VariableKind::Input => write!(out, " input")?,
        }
        if let Some(nominal) = variable.nominal {
            write!(out, " nominal {}", number(nominal))?;
        }
        if let Some((lower, upper)) = variable.bounds {
            write!(out, " from {} to {}", number(lower), number(upper))?;
        }
        if let Some(initial) = variable.initial {
            let priority = match initial.priority {
                Priority::High => "high",
                Priority::Low => "low",
                Priority::None => "none",
            };
            write!(out, " initial {} ({priority})", self.text(initial.value))?;
        }
        writeln!(out)
    }

    fn operator(&self, operator: &Operator<ExprId>) -> String {
        let list = |items: &[ExprId]| {
            let items: Vec<String> = items.iter().map(|id| self.text(*id)).collect();
            items.join(", ")
        };
        let optional = |name: &str, id: &Option<ExprId>| {
            id.map_or_else(String::new, |id| format!(", {name} = {}", self.text(id)))
        };
        match operator {
            Operator::Integral { input, initial, reset } => {
                format!("integral({}{})", list(&[*input, *initial]), optional("reset", reset))
            }
            Operator::Delay { input, delay, maximum, history } => {
                let (maximum, history) =
                    (optional("maximum", maximum), optional("history", history));
                format!("delay({}{maximum}{history})", list(&[*input, *delay]))
            }
            Operator::MovingIntegral { input, window } => {
                format!("integral({}, window = {})", self.text(*input), self.text(*window))
            }
            Operator::Transition { input, delay, rise, fall } => {
                format!("transition({})", list(&[*input, *delay, *rise, *fall]))
            }
            Operator::Slew { input, rise, fall } => {
                format!("slew({})", list(&[*input, *rise, *fall]))
            }
            Operator::LastCrossing { input, direction } => {
                let direction = match direction {
                    Direction::Rising => "rising",
                    Direction::Falling => "falling",
                    Direction::Either => "either",
                };
                format!("last_crossing({}, {direction})", self.text(*input))
            }
            Operator::Laplace { input, numerator, denominator } => {
                let (n, d) = (list(numerator), list(denominator));
                format!("laplace({}, [{n}], [{d}])", self.text(*input))
            }
        }
    }

    fn text(&self, id: ExprId) -> String {
        self.print(id).0
    }

    fn definition(&self, id: ExprId) -> String {
        self.print_op(id).0
    }

    /// The text and how tightly it binds; see [`Printer::print_op`].
    fn print(&self, id: ExprId) -> (String, u8) {
        self.names.get(&id).map_or_else(|| self.print_op(id), |name| (format!("${name}"), 9))
    }

    /// Text that needs parentheses unless it binds at least this tightly.
    fn within(&self, id: ExprId, level: u8) -> String {
        let (text, binds) = self.print(id);
        if binds < level { format!("({text})") } else { text }
    }

    /// Levels: 1 or, 2 and, 3 comparison, 4 sum, 5 product, 6 sign, 7 power,
    /// 9 everything that needs no parentheses.
    fn print_op(&self, id: ExprId) -> (String, u8) {
        let call = |name: &str, items: &[ExprId]| {
            let items: Vec<String> = items.iter().map(|id| self.text(*id)).collect();
            (format!("{name}({})", items.join(", ")), 9)
        };
        match self.model.graph.op(id) {
            Op::Constant(bits) => {
                let value = f64::from_bits(*bits);
                (number(value), if value.is_sign_negative() { 6 } else { 9 })
            }
            Op::Time => ("time".to_owned(), 9),
            Op::Variable(id) => (self.model.variables[id.index()].name.clone(), 9),
            Op::Parameter(id) => (self.model.parameters[id.index()].name.clone(), 9),
            Op::Across(at, i) => (format!("across({}, {i})", at.node.index()), 9),
            Op::DomainParameter(at, i) => (format!("shared({}, {i})", at.node.index()), 9),
            Op::DomainData(at, i) => (format!("data({}, {i})", at.node.index()), 9),
            Op::Member(child, _) => (format!("member({})", child.index()), 9),
            Op::Derivative(a) => call("der", &[*a]),
            Op::Previous(a) => call("previous", &[*a]),
            Op::Unary(UnaryOp::Negate, a) => (format!("-{}", self.within(*a, 6)), 6),
            Op::Unary(op, a) => call(&format!("{op:?}").to_lowercase(), &[*a]),
            Op::Binary(op, a, b) => {
                let (symbol, level) = match op {
                    BinaryOp::Or => ("or", 1),
                    BinaryOp::And => ("and", 2),
                    BinaryOp::Less => ("<", 3),
                    BinaryOp::LessEqual => ("<=", 3),
                    BinaryOp::Greater => (">", 3),
                    BinaryOp::GreaterEqual => (">=", 3),
                    BinaryOp::Equal => ("==", 3),
                    BinaryOp::NotEqual => ("!=", 3),
                    BinaryOp::Add => ("+", 4),
                    BinaryOp::Subtract => ("-", 4),
                    BinaryOp::Multiply => ("*", 5),
                    BinaryOp::Divide => ("/", 5),
                    BinaryOp::Power => ("^", 7),
                    BinaryOp::Atan2 => return call("atan2", &[*a, *b]),
                    BinaryOp::Minimum => return call("min", &[*a, *b]),
                    BinaryOp::Maximum => return call("max", &[*a, *b]),
                    BinaryOp::Modulo => return call("mod", &[*a, *b]),
                };
                // Only sums and products read naturally from left to right.
                let left_level = if matches!(level, 4 | 5) { level } else { level + 1 };
                let (left, right) = (self.within(*a, left_level), self.within(*b, level + 1));
                (format!("{left} {symbol} {right}"), level)
            }
            Op::Select(c, a, b) => call("if", &[*c, *a, *b]),
            Op::Array(shape, items) => {
                let rows: Vec<String> = items
                    .chunks(shape.columns as usize)
                    .map(|row| row.iter().map(|id| self.text(*id)).collect::<Vec<_>>().join(", "))
                    .collect();
                (format!("[{}]", rows.join("; ")), 9)
            }
            Op::Element(a, index) => {
                let columns = self.model.graph.shape(*a).columns;
                let mut text = self.within(*a, 9);
                let _ = write!(text, "[{}, {}]", index / columns, index % columns);
                (text, 9)
            }
            Op::MatrixProduct(a, b) => call("matmul", &[*a, *b]),
            Op::Transpose(a) => call("transpose", &[*a]),
            Op::Call(host, items) => call(&self.model.hosts[host.index()].name, items),
            Op::Lookup(table, partial, items) => call(&self.table_name(*table, *partial), items),
            Op::NetworkLookup(_, _, data, point) => {
                call("network_table", &[data.as_slice(), point].concat())
            }
            Op::Inside(table, items) => {
                call(&format!("inside_{}", self.table_name(*table, Partial::VALUE)), items)
            }
            Op::Draw(draw, items) => {
                let name = format!("{:?}", draw.law).to_lowercase();
                let what = if draw.seed { "seed_after" } else { "random" };
                call(&format!("{what}_{name}"), items)
            }
            Op::CallDifference(host, index, items) => {
                call(&format!("{}'{}", self.model.hosts[host.index()].name, index + 1), items)
            }
        }
    }
}
