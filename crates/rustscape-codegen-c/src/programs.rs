//! The programs of a plan as C functions, with comments that say which part of
//! the model each piece comes from.

use std::fmt::Write;

use rustscape_ir::Origin;
use rustscape_realtime::{EventPlan, MatrixEntry, Operand, OverloadPlan, Program, StepPlan};

use crate::code::{Emitter, Formula, Names, Style, comment};
use crate::layout::{positions, reals, without_comments};
use crate::options::Number;

/// What all writers need.
pub(crate) struct Context<'a> {
    pub plan: &'a StepPlan,
    pub names: Names,
    pub number: Number,
    /// Whether there is a line for each entry of the matrix.
    pub straight: bool,
    /// A directory that is left out of file names.
    pub root: Option<&'a str>,
}

impl Context<'_> {
    pub fn style(&self) -> Style<'_> {
        Style { number: self.number, names: &self.names }
    }

    /// File and line, or what the compiler made something from.
    pub fn origin(&self, origin: &Origin) -> String {
        let Origin::Source { file, line, .. } = origin else { return comment(&origin.to_string()) };
        let file = file.replace('\\', "/");
        let root = self.root.map(|root| root.replace('\\', "/"));
        let inside = root.and_then(|root| {
            let rest = file.strip_prefix(root.trim_end_matches('/'))?;
            rest.strip_prefix('/').map(str::to_owned)
        });
        comment(&format!("{}:{line}", inside.unwrap_or(file)))
    }

    /// The component an equation belongs to.
    pub fn owner(&self, row: usize) -> &str {
        let owner = &self.plan.equations[row].owner;
        if owner.is_empty() { &self.plan.model } else { owner }
    }

    /// The component, the equation and where it was written.
    pub fn equation(&self, row: usize) -> String {
        let equation = &self.plan.equations[row];
        let mut text = comment(self.owner(row));
        if let Some(own) = &equation.text {
            let _ = write!(text, ": {}", comment(own));
        }
        if let Some(origin) = &equation.origin {
            let _ = write!(text, "\n       {}", self.origin(origin));
        }
        text
    }

    /// The name of a symbol and where it was declared.
    pub fn symbol(&self, position: usize) -> String {
        let symbol = &self.plan.symbols[position];
        format!("{}, {}", comment(&symbol.name), self.origin(&symbol.origin))
    }

    fn check(&self, position: usize) -> String {
        let check = &self.plan.checks[position];
        format!("{}, {}", comment(&check.message), self.origin(&check.origin))
    }
}

/// Adds a function with its comment. A model without any use for the argument
/// `m` causes no warning.
fn function(to: &mut String, about: &str, head: &str, body: &str) {
    let unused = if without_comments(body).contains("m->") { "" } else { "    (void)m;\n" };
    let _ = writeln!(to, "/* {about} */\nstatic {head}\n{{\n{unused}{body}}}\n");
}

/// A value times some factors, from left to right as in the engine.
fn product(style: Style, value: &Formula, factor: f64, more: Option<String>) -> String {
    let factor = (factor != 1.0).then(|| style.literal(factor));
    let factors: Vec<String> = factor.into_iter().chain(more).collect();
    if factors.is_empty() {
        return value.text.clone();
    }
    format!("{} * {}", value.operand(), factors.join(" * "))
}

fn right_side(context: &Context, body: &mut String, row: usize, value: &Formula) {
    let scale = context.plan.equations[row].scale;
    let value = product(context.style(), value, scale, None);
    let _ = writeln!(body, "    m->right[{row}] = {value};");
}

pub(crate) fn residuals(to: &mut String, context: &Context) {
    let plan = context.plan;
    let mut emitter = Emitter::new(context.style(), &plan.residuals, 0..plan.equations.len());
    let mut body = String::new();
    for row in 0..plan.equations.len() {
        let _ = writeln!(body, "    /* {} */", context.equation(row));
        let value = emitter.result(&mut body, row);
        right_side(context, &mut body, row, &value);
    }
    let about = "The errors of the equations relative to the typical size of their terms.";
    function(to, about, "void residuals(model *m)", &body);
}

/// The errors of the equations and the entries of the matrix.
pub(crate) fn linearise(to: &mut String, context: &Context) {
    let (plan, rows) = (context.plan, context.plan.equations.len());
    let slopes = plan.linearised.results.len() - rows;
    let read: Vec<usize> = if context.straight {
        plan.entries.iter().map(|entry| rows + entry.slope as usize).collect()
    } else {
        (rows..rows + slopes).collect()
    };
    let mut emitter = Emitter::new(context.style(), &plan.linearised, (0..rows).chain(read));
    let mut entries: Vec<Vec<&MatrixEntry>> = vec![Vec::new(); rows];
    for entry in &plan.entries {
        entries[entry.row as usize].push(entry);
    }
    let mut body = String::new();
    let mut written = vec![false; slopes];
    for (row, own) in entries.iter().enumerate() {
        let _ = writeln!(body, "\n    /* {} */", context.equation(row));
        let value = emitter.result(&mut body, row);
        right_side(context, &mut body, row, &value);
        for entry in own {
            let slope = entry.slope as usize;
            if context.straight {
                let value = emitter.result(&mut body, rows + slope);
                let power = (entry.integrations > 0).then(|| power(entry.integrations));
                let value = product(context.style(), &value, entry.factor, power);
                let _ = writeln!(body, "    m->cells[{}] += {value};", entry.cell);
            } else if !std::mem::replace(&mut written[slope], true) {
                let value = emitter.result(&mut body, rows + slope).text;
                let _ = writeln!(body, "    m->slopes[{slope}] = {value};");
            }
        }
    }
    let most = plan.entries.iter().map(|entry| entry.integrations).max().unwrap_or(0);
    let mut start = String::new();
    if most == 0 {
        start.push_str("    (void)g;\n");
    }
    for k in 2..=most {
        let _ = writeln!(start, "    const real {} = {} * g;", power(k), power(k - 1));
    }
    if !plan.entries.is_empty() {
        start.push_str(CLEAR);
        if !context.straight {
            entry_tables(to, context);
            let powers: Vec<String> = (1..=most).map(power).collect();
            let powers = ["@ONE".to_owned()].into_iter().chain(powers).collect::<Vec<_>>();
            let _ = write!(
                body,
                "\n    {{\n        const real powers[{}] = {{{}}};\n{ENTRIES}    }}\n",
                powers.len(),
                powers.join(", ")
            );
        }
    }
    let about = "The same errors, and the matrix of their slopes. In the formula of a step,\n   \
                 g multiplies the new rates.";
    function(to, about, "void linearise(model *m, real g)", &(start + &body));
}

/// The name of a power of the length `g`.
fn power(exponent: u32) -> String {
    if exponent == 1 { "g".to_owned() } else { format!("g{exponent}") }
}

const CLEAR: &str = "    int k;

    for (k = 0; k < CELLS; k++) {
        m->cells[k] = @ZERO;
    }
";

const ENTRIES: &str = "        for (k = 0; k < ENTRIES; k++) {
            m->cells[entry_cells[k]] +=
                m->slopes[entry_slopes[k]] * entry_factors[k] * powers[entry_powers[k]];
        }
";

fn entry_tables(to: &mut String, context: &Context) {
    let entries = &context.plan.entries;
    let list = |get: fn(&MatrixEntry) -> u32| entries.iter().map(get).collect::<Vec<u32>>();
    to.push_str("/* Which slope belongs where in the matrix, and its factors. */\n");
    positions(to, "entry_cells", &list(|entry| entry.cell));
    positions(to, "entry_slopes", &list(|entry| entry.slope));
    positions(to, "entry_powers", &list(|entry| entry.integrations));
    reals(to, context.number, "entry_factors", entries.iter().map(|entry| entry.factor));
    to.push('\n');
}

/// Writes results to a list `now`, with a comment for each.
fn listed(
    context: &Context,
    program: &Program,
    body: &mut String,
    about: impl Fn(usize) -> String,
) {
    let count = program.results.len();
    let mut emitter = Emitter::new(context.style(), program, 0..count);
    for k in 0..count {
        let _ = writeln!(body, "    /* {} */", about(k));
        let value = emitter.result(body, k);
        let _ = writeln!(body, "    now[{k}] = {};", value.text);
    }
}

pub(crate) fn conditions(to: &mut String, context: &Context) {
    let plan = context.plan;
    let mut users = vec![Vec::new(); plan.held.len()];
    // Rows that read a condition directly or through other operations.
    for row in 0..plan.equations.len() {
        for held in reads(&plan.residuals, row) {
            users[held].push(row);
        }
    }
    let about = |k: usize| {
        let owners = users[k].iter().map(|row| {
            let origin = plan.equations[*row].origin.as_ref();
            let origin = origin.map_or_else(String::new, |o| format!(", {}", context.origin(o)));
            format!("{}{origin}", comment(context.owner(*row)))
        });
        let mut owners: Vec<String> = owners.collect();
        owners.dedup();
        format!("for {}", owners.join("\n       and "))
    };
    let mut body = String::new();
    listed(context, &plan.conditions, &mut body, about);
    function(
        to,
        "What keeps its value while equations are solved: conditions, signs and whole\n   numbers.",
        "void conditions(const model *m, real *now)",
        &body,
    );
}

/// The held values that a result depends on.
fn reads(program: &Program, result: usize) -> Vec<usize> {
    let mut seen = std::collections::BTreeSet::new();
    let mut found = std::collections::BTreeSet::new();
    let mut pending = vec![program.results[result]];
    while let Some(operand) = pending.pop() {
        match operand {
            Operand::Held(k) => {
                found.insert(k as usize);
            }
            Operand::Work(k) if seen.insert(k) => {
                pending.extend(crate::code::inputs(&program.operations[k as usize]));
            }
            _ => {}
        }
    }
    found.into_iter().collect()
}

/// Statements that give values to their places after all of them are known.
#[derive(Default)]
struct Assignments {
    text: String,
    count: usize,
}

impl Assignments {
    /// Remembers a value for a place. What can change before it is assigned
    /// gets a name first.
    fn add(&mut self, body: &mut String, place: &str, value: &Formula) {
        if value.text == place {
            return;
        }
        let mut value = value.text.clone();
        if value.contains("m->") {
            let _ = writeln!(body, "    const real new{} = {value};", self.count);
            value = format!("new{}", self.count);
            self.count += 1;
        }
        let _ = writeln!(self.text, "    {place} = {value};");
    }
}

pub(crate) fn definitions(to: &mut String, context: &Context) {
    let (plan, style) = (context.plan, context.style());
    let mut emitter = Emitter::new(style, &plan.definitions, 0..plan.defined.len());
    let (mut body, mut all) = (String::new(), Assignments::default());
    for (k, symbol) in plan.defined.iter().enumerate() {
        let _ = writeln!(body, "    /* {} */", context.symbol(*symbol as usize));
        let value = emitter.result(&mut body, k);
        all.add(&mut body, &style.symbol(*symbol), &value);
    }
    let body = format!("{body}\n{}", all.text);
    let about = "Variables that follow directly from others.";
    function(to, about, "void define(model *m)", &body);
}

/// Says what a target of an event is.
fn target(context: &Context, target: Operand) -> String {
    match target {
        Operand::Symbol(k) => context.symbol(k as usize),
        Operand::Latch(k) => format!("number {k} that events remember"),
        _ => "a value".to_owned(),
    }
}

pub(crate) fn react(to: &mut String, context: &Context, events: &EventPlan) {
    let style = context.style();
    let mut emitter = Emitter::new(style, &events.react, 0..events.react.results.len());
    let mut body = "    /* whether anything is due */\n".to_owned();
    let due = emitter.result(&mut body, 0);
    let _ = writeln!(body, "    const real due = {};", due.text);
    let mut all = Assignments::default();
    for (k, place) in events.targets.iter().enumerate() {
        let _ = writeln!(body, "    /* {} */", target(context, *place));
        let value = emitter.result(&mut body, k + 1);
        all.add(&mut body, &style.place(*place), &value);
    }
    let mut last = String::new();
    for (k, check) in events.violations.iter().enumerate() {
        let _ = writeln!(body, "    /* {} */", context.check(*check as usize));
        let value = emitter.result(&mut body, 1 + events.targets.len() + k);
        let _ = writeln!(body, "    const real wrong{k} = {};", value.text);
        let _ = writeln!(
            last,
            "    if (wrong{k} != @ZERO && *violated < 0) {{\n        *violated = {check};\n    }}"
        );
    }
    let assign = crate::steps::indented(&all.text);
    let _ = writeln!(body, "\n    if (assign) {{\n{assign}    }}\n{last}    return due != @ZERO;");
    if last.is_empty() {
        body.insert_str(0, "    (void)violated;\n");
    }
    let about = "Whether an event is due with the present values. If `assign` is set, carries\n   \
                 out what it does.";
    function(to, about, "int react(model *m, int assign, int *violated)", &body);
}

pub(crate) fn overload(to: &mut String, context: &Context, plan: &OverloadPlan) {
    let transition = |k: usize| format!("transition {k}");
    let mut body = String::new();
    listed(context, &plan.during, &mut body, |k| transition(plan.latches[k] as usize));
    let about = "Which transitions are possible with the forces of a jump.";
    function(to, about, "void during_jump(const model *m, real *now)", &body);

    let mut body = String::new();
    listed(context, &plan.decide, &mut body, |k| match k {
        0 => "whether any must be taken".to_owned(),
        _ => transition(plan.latches[k - 1] as usize),
    });
    let about = "Which of them must be taken, with the values after the jump.";
    function(to, about, "void after_jump(const model *m, real *now)", &body);

    let style = context.style();
    let mut emitter = Emitter::new(style, &plan.follow, 0..plan.targets.len());
    let (mut body, mut all) = (String::new(), Assignments::default());
    for (k, place) in plan.targets.iter().enumerate() {
        let _ = writeln!(body, "    /* {} */", target(context, *place));
        let value = emitter.result(&mut body, k);
        all.add(&mut body, &style.place(*place), &value);
    }
    let body = format!("{body}\n{}", all.text);
    function(to, "Takes these transitions.", "void take_transitions(model *m)", &body);
}

pub(crate) fn watch(to: &mut String, context: &Context) {
    let program = &context.plan.watch;
    let mut emitter = Emitter::new(context.style(), program, 0..program.results.len());
    let mut body = "    int violated = -1;\n".to_owned();
    for k in 0..program.results.len() {
        let _ = writeln!(body, "    /* {k}: {} */", context.check(k));
        let holds = emitter.result(&mut body, k);
        let _ = writeln!(body, "    const real holds{k} = {};", holds.text);
    }
    body.push('\n');
    for k in 0..program.results.len() {
        let _ =
            writeln!(body, "    violated = holds{k} == @ZERO && violated < 0 ? {k} : violated;");
    }
    body.push_str("    return violated;\n");
    let about = "The first condition of the model that does not hold, or -1.";
    function(to, about, "int watch(const model *m)", &body);
}
