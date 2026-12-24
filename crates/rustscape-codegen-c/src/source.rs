//! Puts the source file together.

use std::fmt::Write;

use rustscape_realtime::{JUMP, Operation, Program, SPREAD, StepPlan};

use crate::header::{FLAGS, flag, has_rates};
use crate::layout::{fill, positions, reals, uses, without_comments};
use crate::limits::Limits;
use crate::linear;
use crate::programs::{self, Context};
use crate::steps::{self, HELPERS};
use crate::tables::{Grid, INSIDE, LOOKUP};

/// The programs of a plan.
pub(crate) fn all_programs(plan: &StepPlan) -> Vec<&Program> {
    let mut list =
        vec![&plan.conditions, &plan.residuals, &plan.linearised, &plan.definitions, &plan.watch];
    if let Some(events) = &plan.events {
        list.push(&events.react);
        if let Some(overload) = &events.overload {
            list.extend([&overload.during, &overload.decide, &overload.follow]);
        }
    }
    list
}

pub(crate) fn write(context: &Context, grids: &[Grid]) -> String {
    let plan = context.plan;
    let mut code = String::new();
    if !plan.held.is_empty() {
        programs::conditions(&mut code, context);
    }
    programs::residuals(&mut code, context);
    programs::linearise(&mut code, context);
    programs::definitions(&mut code, context);
    if let Some(events) = &plan.events {
        programs::react(&mut code, context, events);
        if let Some(overload) = &events.overload {
            programs::overload(&mut code, context, overload);
        }
    }
    if !plan.watch.results.is_empty() {
        programs::watch(&mut code, context);
    }
    linear::write(&mut code, &plan.elimination, context.straight);
    steps::tables(&mut code, context);
    steps::solution(&mut code, context);
    let refresh = if plan.held.is_empty() { steps::NO_CONDITIONS } else { steps::REFRESH };
    code.push_str(refresh);
    steps::events(&mut code, context);
    functions(&mut code, context);

    let mut start = tables(context, grids);
    start.push_str(&helpers(&code));
    let text = preamble(context) + &start + &code;
    let mut text = fill(&text, &words(context, grids));
    // Exactly one line ends the file.
    text.truncate(text.trim_end().len());
    text.push('\n');
    text
}

/// Tables and the functions that read them.
fn tables(context: &Context, grids: &[Grid]) -> String {
    let mut text = String::new();
    if grids.is_empty() {
        return text;
    }
    let operations = || all_programs(context.plan).into_iter().flat_map(|p| &p.operations);
    let looked_up = operations().any(|o| matches!(o, Operation::Lookup { .. }));
    let ranges = operations().any(|o| matches!(o, Operation::Inside { .. }));
    let (about, functions) = LOOKUP.split_once("/* Finds").unwrap_or((LOOKUP, ""));
    text.push_str(about);
    for (k, grid) in grids.iter().enumerate() {
        grid.write(&mut text, context.number, k);
    }
    if looked_up {
        text.push_str("/* Finds");
        text.push_str(functions);
    }
    if ranges {
        text.push_str(INSIDE);
    }
    text
}

/// The small functions that some code uses, directly or through others.
fn helpers(code: &str) -> String {
    let code = &without_comments(code);
    let mut text = String::new();
    // Each uses only those before it.
    for (name, helper) in HELPERS.iter().rev() {
        // With the parenthesis, because variables can have the same names.
        let call = format!("{name}(");
        if uses(code, &call) || uses(&text, &call) {
            text = format!("{helper}\n{text}");
        }
    }
    text
}

fn preamble(context: &Context) -> String {
    let (plan, prefix) = (context.plan, &context.names.prefix);
    let settings = &plan.settings;
    let elimination = &plan.elimination;
    let mut text = format!(
        "/* {}: steps of a constant length and cost. See {prefix}.h.\n\n   \
         Made by rustscape {}; changes will be lost when it is made again. */\n\n\
         #include \"{prefix}.h\"\n\n#include <math.h>\n\n\
         #if defined(__FAST_MATH__) || (defined(__FINITE_MATH_ONLY__) && __FINITE_MATH_ONLY__)\n\
         #error \"this code needs exact rules for numbers; compile it without -ffast-math\"\n\
         #endif\n\
         #ifdef __clang__\n#pragma STDC FP_CONTRACT OFF\n#endif\n\n\
         typedef {prefix}_real real;\ntypedef {prefix}_model model;\n",
        crate::code::comment(&plan.model),
        env!("CARGO_PKG_VERSION"),
    );
    if plan.events.is_some() {
        let _ = writeln!(text, "typedef {prefix}_copy copy;");
    }
    text.push_str("\nenum {\n");
    let mut counts = vec![
        ("SYMBOLS", plan.symbols.len()),
        ("UNKNOWNS", plan.unknowns.len()),
        ("EQUATIONS", plan.equations.len()),
        ("INTEGRALS", plan.integrals.len()),
        ("HELD", plan.held.len()),
        ("CELLS", elimination.cells),
        ("ENTRIES", plan.entries.len()),
    ];
    if !elimination.kernel.rows.is_empty() {
        counts.push(("KERNEL", elimination.kernel.rows.len()));
        counts.push(("KERNEL_START", elimination.kernel.start as usize));
    }
    for (name, count) in [
        ("NEWTON_ITERATIONS", settings.newton_iterations),
        ("MODE_ITERATIONS", settings.mode_iterations),
        ("EVENT_ITERATIONS", settings.event_iterations),
        ("IMPULSE_ITERATIONS", settings.impulse_iterations),
    ] {
        counts.push((name, count as usize));
    }
    let lines: Vec<String> =
        counts.iter().map(|(name, count)| format!("    {name} = {count}")).collect();
    text.push_str(&lines.join(",\n"));
    text.push_str("\n};\n\n");
    text
}

/// Words that stand for numbers and functions of the chosen type.
fn words(context: &Context, grids: &[Grid]) -> Vec<(&'static str, String)> {
    let (number, settings) = (context.number, &context.plan.settings);
    let limits = Limits::new(number, settings);
    let numbers = [
        ("ZERO", 0.0),
        ("ONE", 1.0),
        ("TWO", 2.0),
        ("THREE", 3.0),
        ("FOUR", 4.0),
        ("SIX", 6.0),
        ("START", context.plan.start),
        ("STEP", settings.step),
        ("HALF_STEP", 0.5 * settings.step),
        ("SHORT_STEP", JUMP * settings.step),
        ("SHARE", JUMP / SPREAD),
        ("TOLERANCE", limits.tolerance),
        ("SINGULAR_SQUARE", limits.singular * limits.singular),
        ("SLACK", limits.slack),
        ("EPSILON", number.epsilon()),
    ];
    let mut words: Vec<(&str, String)> =
        numbers.into_iter().map(|(name, value)| (name, number.literal(value))).collect();
    for (word, name) in [
        ("FABS", "fabs"),
        ("SQRT", "sqrt"),
        ("ROUND", "round"),
        ("TRUNC", "trunc"),
        ("FMOD", "fmod"),
    ] {
        words.push((word, format!("{name}{}", number.suffix())));
    }
    let corners = grids.iter().map(Grid::corners).max().unwrap_or(1);
    words.push(("CORNERS", corners.to_string()));
    let prefix = &context.names.prefix;
    words.extend(FLAGS.iter().map(|(name, ..)| (*name, flag(prefix, name))));
    words
}

/// The public functions.
fn functions(to: &mut String, context: &Context) {
    let (plan, prefix) = (context.plan, &context.names.prefix);
    let mut lists = String::new();
    let mut body = String::new();
    let firsts: Vec<f64> = plan.symbols.iter().map(|symbol| symbol.first).collect();
    let parameters: Vec<f64> = plan.parameters.iter().map(|(_, value)| *value).collect();
    for (name, list, count, values) in [
        ("first_values", "x", "SYMBOLS", &firsts),
        ("first_parameters", "p", "", &parameters),
        ("first_latches", "latch", "", &plan.latches),
        ("first_held", "held", "HELD", &plan.held),
    ] {
        if values.is_empty() {
            continue;
        }
        reals(&mut lists, context.number, name, values.iter().copied());
        let count = if count.is_empty() { values.len().to_string() } else { count.to_owned() };
        let _ = writeln!(
            body,
            "    for (k = 0; k < {count}; k++) {{\n        m->{list}[k] = {name}[k];\n    }}"
        );
    }
    if context.number == crate::Number::Single && !plan.integrals.is_empty() {
        body.push_str(
            "    for (k = 0; k < INTEGRALS; k++) {\n        m->carry[k] = @ZERO;\n    }\n",
        );
    }
    let counter = if body.is_empty() { "" } else { "    int k;\n\n" };
    let _ = write!(
        to,
        "/* The start. */\n{lists}
void {prefix}_init(model *m)
{{
{counter}{body}    m->steps = 0u;
    m->time = @START;
    m->residual = @ZERO;
    m->correction = @ZERO;
    m->flags = 0u;
    m->worst = 0;
    m->violated = -1;
    m->singular = 0;
    m->broken = 1;
}}

"
    );
    setters(to, context);
    steps::step(to, context);
    let _ = write!(
        to,
        "void {prefix}_restart(model *m)
{{
    m->broken = 1;
}}

real {prefix}_time(const model *m)
{{
    return m->time;
}}

real {prefix}_value(const model *m, int which)
{{
    return which >= 0 && which < SYMBOLS ? m->x[which] : (real)NAN;
}}

unsigned int {prefix}_flags(const model *m)
{{
    return m->flags;
}}

real {prefix}_residual(const model *m)
{{
    return m->residual;
}}

int {prefix}_worst(const model *m)
{{
    return m->worst;
}}

real {prefix}_correction(const model *m)
{{
    return m->correction;
}}

int {prefix}_violated(const model *m)
{{
    return m->violated;
}}
"
    );
}

fn setters(to: &mut String, context: &Context) {
    let (plan, prefix) = (context.plan, &context.names.prefix);
    let count = plan.inputs.len();
    if count > 0 {
        to.push_str("/* Where inputs go. */\n");
        let symbols: Vec<u32> = plan.inputs.iter().map(|input| input.symbol).collect();
        positions(to, "input_symbols", &symbols);
        to.push('\n');
        let rates = has_rates(plan);
        let (head, more, after) = if rates {
            ("_with_rate", ", real rate", " || !is_finite(rate)")
        } else {
            ("", "", "")
        };
        let mut lines = String::new();
        for (k, input) in plan.inputs.iter().enumerate() {
            if let Some(symbol) = input.rate {
                let place = context.style().symbol(symbol);
                let _ = writeln!(lines, "    {place} = input == {k} ? rate : {place};");
            }
        }
        let _ = write!(
            to,
            "int {prefix}_set_input{head}(model *m, int input, real value{more})
{{
    if (input < 0 || input >= {count} || !is_finite(value){after}) {{
        return 0;
    }}
    m->x[input_symbols[input]] = value;
{lines}    return 1;
}}

"
        );
        if rates {
            let _ = write!(
                to,
                "int {prefix}_set_input(model *m, int input, real value)
{{
    return {prefix}_set_input_with_rate(m, input, value, @ZERO);
}}

"
            );
        }
    }
    let count = plan.parameters.len();
    if count > 0 {
        let _ = write!(
            to,
            "int {prefix}_set_parameter(model *m, int parameter, real value)
{{
    if (parameter < 0 || parameter >= {count} || !is_finite(value)) {{
        return 0;
    }}
    m->p[parameter] = value;
    m->broken = 1;
    return 1;
}}

"
        );
    }
}
