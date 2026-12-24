//! The header file: names, the memory of an instance and the functions.

use std::fmt::Write;

use rustscape_ir::Severity;
use rustscape_realtime::{Method, StepPlan};

use crate::code::comment;
use crate::options::Number;
use crate::programs::Context;

/// The flags of a step, as in [`rustscape_realtime::Flags`].
pub(crate) const FLAGS: [(&str, u32, &str); 7] = [
    ("NOT_CONVERGED", 1, "one more iteration would have changed a value"),
    ("CONDITIONS_OPEN", 2, "conditions of the equations still changed"),
    ("EVENTS_OPEN", 4, "more events are due; they follow after the next step"),
    ("JUMP_NOT_CONVERGED", 8, "the values after a jump are not exact"),
    ("SINGULAR", 16, "the equations leave something open; it keeps its value"),
    ("NOT_FINITE", 32, "a value is infinite or not a number"),
    ("VIOLATED", 64, "a condition of the model does not hold"),
];

/// The public name of a flag.
pub(crate) fn flag(prefix: &str, name: &str) -> String {
    format!("{}_{name}", prefix.to_uppercase())
}

/// How to build the code so that it does what it says.
const ADVICE: &str =
    "   Compile it as C99 or later, without options such as -ffast-math. With GCC in
   another mode than -std=c99, add -ffp-contract=off. It needs only the standard
   mathematics library, and no other memory than that of its instances and the
   stack. Functions for different instances may run at the same time.
";

pub(crate) fn write(context: &Context) -> String {
    let plan = context.plan;
    let prefix = &context.names.prefix;
    let settings = &plan.settings;
    let guard = format!("{}_H", prefix.to_uppercase());
    let method = match settings.method {
        Method::BackwardEuler => "backward Euler",
        Method::Trapezoidal => "trapezoidal rule",
    };
    let mut text = format!(
        "/* {}: steps of a constant length and cost.

   Made by rustscape {}; changes will be lost when it is made again.

   Length of a step: {:?} s, {method}.
   Iterations: {} of Newton's method, {} over conditions, {} events in a step,
   {} for impulses.
   All values are in SI units.

{ADVICE}*/

#ifndef {guard}
#define {guard}

#ifdef __cplusplus
extern \"C\" {{
#endif

/* The type of all numbers. */
typedef {} {prefix}_real;

",
        comment(&plan.model),
        env!("CARGO_PKG_VERSION"),
        settings.step,
        settings.newton_iterations,
        settings.mode_iterations,
        settings.event_iterations,
        settings.impulse_iterations,
        context.number.name(),
    );
    names(&mut text, context);
    text.push_str("/* What was wrong in a step; several can be added up. */\n");
    for (name, value, about) in FLAGS {
        let _ = writeln!(text, "#define {} {value}u /* {about} */", flag(prefix, name));
    }
    text.push('\n');
    if !plan.checks.is_empty() {
        text.push_str("/* The conditions of the model, by number:\n");
        for (k, check) in plan.checks.iter().enumerate() {
            let kind = if check.severity == Severity::Error { "error" } else { "warning" };
            let place = context.origin(&check.origin);
            let _ = writeln!(text, "   {k}: {}, {kind}, {place}", comment(&check.message));
        }
        text.push_str("*/\n\n");
    }
    instance(&mut text, context);
    functions(&mut text, plan, prefix);
    let _ = write!(text, "\n#ifdef __cplusplus\n}}\n#endif\n\n#endif\n");
    text
}

/// An enumeration of positions.
fn enumeration(to: &mut String, about: &str, names: &[String], comments: &[String]) {
    if names.is_empty() {
        return;
    }
    let _ = writeln!(to, "/* {about} */\nenum {{");
    for (k, (name, comment)) in names.iter().zip(comments).enumerate() {
        let comma = if k + 1 < names.len() { "," } else { "" };
        let _ = writeln!(to, "    {name} = {k}{comma} /* {comment} */");
    }
    to.push_str("};\n\n");
}

fn names(to: &mut String, context: &Context) {
    let (plan, names) = (context.plan, &context.names);
    let comments: Vec<String> = (0..plan.symbols.len()).map(|k| context.symbol(k)).collect();
    let about = format!("Values to read with {}_value.", names.prefix);
    enumeration(to, &about, &names.symbols, &comments);
    let comments: Vec<String> = plan.inputs.iter().map(|input| comment(&input.name)).collect();
    enumeration(to, "Inputs.", &names.inputs, &comments);
    let comments = plan.parameters.iter();
    let comments: Vec<String> = comments
        .map(|(name, value)| format!("{}, {value:?} at the start", comment(name)))
        .collect();
    enumeration(to, "Parameters that can change between steps.", &names.parameters, &comments);
}

/// Whether the rate of an input matters.
pub(crate) fn has_rates(plan: &StepPlan) -> bool {
    plan.inputs.iter().any(|input| input.rate.is_some())
}

/// The memory of a model. Lists without entries are left out or have one, since
/// C has no empty lists.
fn instance(to: &mut String, context: &Context) {
    let plan = context.plan;
    let prefix = &context.names.prefix;
    let real = format!("{prefix}_real");
    let mut lists = vec![("x", plan.symbols.len().max(1), "values")];
    let latches = plan.latches.len();
    let (held, integrals) = (plan.held.len(), plan.integrals.len());
    let (rows, unknowns) = (plan.equations.len().max(1), plan.unknowns.len().max(1));
    let kernel = plan.elimination.kernel.rows.len();
    let slopes = plan.linearised.results.len() - plan.equations.len();
    lists.extend([
        ("p", plan.parameters.len(), "parameters"),
        ("latch", latches, "what events remember"),
        ("held", held, "conditions"),
        ("old", integrals, "values at the start of a step"),
        ("old_rate", integrals, "rates at the start of a step"),
        ("offset", integrals, "what the formula adds to new rates"),
    ]);
    if context.number == Number::Single {
        lists.push(("carry", integrals, "rounding errors of the values"));
        lists.push(("low", integrals, "the same for the present solution"));
    }
    lists.extend([
        ("right", rows, "errors of the equations"),
        ("dx", unknowns, "changes of the unknowns"),
        ("cells", plan.elimination.cells, "the matrix and its factors"),
        ("slopes", if context.straight { 0 } else { slopes }, "slopes of the equations"),
    ]);
    if plan.events.is_some() {
        let _ = writeln!(to, "/* A copy of all values, for {prefix}.c only. */\ntypedef struct {{");
        let _ = writeln!(to, "    {real} x[{}];", plan.symbols.len().max(1));
        if held > 0 {
            let _ = writeln!(to, "    {real} held[{held}];");
        }
        let _ = writeln!(to, "}} {prefix}_copy;\n");
    }
    let _ = writeln!(
        to,
        "/* The memory of one instance. Only the functions below should use its contents. */\n\
         typedef struct {{\n    unsigned long long steps; /* since the start */\n    {real} time;"
    );
    for (name, count, about) in lists.into_iter().filter(|(_, count, _)| *count > 0) {
        let _ = writeln!(to, "    {real} {name}[{count}]; /* {about} */");
    }
    if kernel > 0 {
        let _ = writeln!(to, "    {real} reflections[{kernel}][2]; /* factors of the matrix */");
    }
    if plan.events.is_some() {
        let _ = writeln!(to, "    {prefix}_copy before; /* before an event */");
        if plan.events.as_ref().is_some_and(|events| events.overload.is_some()) {
            let _ = writeln!(to, "    {prefix}_copy after; /* after it */");
        }
    }
    let _ = writeln!(
        to,
        "    {real} residual;\n    {real} correction;\n    unsigned int flags;\n    int worst;\n    \
         int violated;\n    int singular;\n    int broken; /* whether old rates are of no use */\n\
         }} {prefix}_model;\n"
    );
}

fn functions(to: &mut String, plan: &StepPlan, prefix: &str) {
    let real = format!("{prefix}_real");
    let model = format!("{prefix}_model");
    let _ = write!(
        to,
        "/* Sets everything to the start. Call this first, for each instance. */
void {prefix}_init({model} *m);

"
    );
    if !plan.inputs.is_empty() {
        let _ = write!(
            to,
            "/* Changes an input. The next step ends with this value. Returns one, or zero if
   there is no such input or the value is not finite; then nothing changes. */
int {prefix}_set_input({model} *m, int input, {real} value);

"
        );
    }
    if has_rates(plan) {
        let _ = write!(
            to,
            "/* The same with the time derivative, which the model uses for some inputs.
   Without it, the derivative is zero. */
int {prefix}_set_input_with_rate({model} *m, int input, {real} value, {real} rate);

"
        );
    }
    if !plan.parameters.is_empty() {
        let _ = write!(
            to,
            "/* Changes a parameter for the steps from now on. Returns as for inputs. */
int {prefix}_set_parameter({model} *m, int parameter, {real} value);

"
        );
    }
    let _ = write!(
        to,
        "/* Makes one step. Every step does the same work. Returns the flags of the step;
   zero means that all is well. */
unsigned int {prefix}_step({model} *m);

/* Makes the next step without the rates from before. This is useful with the
   trapezoidal rule after an input jumped. */
void {prefix}_restart({model} *m);

/* Time in seconds. */
{real} {prefix}_time(const {model} *m);

/* A value by its name in the list above, or not a number if there is none. */
{real} {prefix}_value(const {model} *m, int which);

/* How the last step ended: its flags; the largest error of an equation relative to
   the typical size of its terms; the number of this equation, which is that of
   `m->right` in {prefix}.c; how much one more iteration would change a value at
   most, relative to its size; and the number of the first condition that does not
   hold, or -1. */
unsigned int {prefix}_flags(const {model} *m);
{real} {prefix}_residual(const {model} *m);
int {prefix}_worst(const {model} *m);
{real} {prefix}_correction(const {model} *m);
int {prefix}_violated(const {model} *m);
"
    );
}
