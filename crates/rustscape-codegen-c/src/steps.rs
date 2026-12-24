//! The functions that make a step from the programs of a plan. They follow the
//! description of a step in the documentation of `rustscape-realtime`.

use std::fmt::Write;

use rustscape_realtime::{Method, StepPlan};

use crate::layout::{positions, reals, uses};
use crate::options::Number;
use crate::programs::Context;

/// Small functions; only those that the code uses are written.
pub(crate) const HELPERS: [(&str, &str); 12] = [
    (
        "is_nan",
        "static int is_nan(real a)
{
    return a != a;
}
",
    ),
    (
        "is_finite",
        "/* The difference is not a number if `a` is infinite or not a number. */
static int is_finite(real a)
{
    return a - a == @ZERO;
}
",
    ),
    (
        "is_usable",
        "static int is_usable(real pivot)
{
    return pivot != @ZERO && is_finite(pivot);
}
",
    ),
    (
        "divide",
        "/* Zero if `b` is of no use. Then an unknown that is not determined does not
   change. */
static real divide(real a, real b)
{
    return is_usable(b) ? a / b : @ZERO;
}
",
    ),
    (
        "smaller",
        "static real smaller(real a, real b)
{
    return a <= b ? a : b;
}
",
    ),
    (
        "larger",
        "static real larger(real a, real b)
{
    return a >= b ? a : b;
}
",
    ),
    (
        "sign_of",
        "static real sign_of(real a)
{
    return a > @ZERO ? @ONE : (a < @ZERO ? -@ONE : (a == @ZERO ? @ZERO : a));
}
",
    ),
    (
        "both",
        "static int both(int a, int b)
{
    return a & b;
}
",
    ),
    (
        "either",
        "static int either(int a, int b)
{
    return a | b;
}
",
    ),
    (
        "modulo",
        "/* The remainder with the sign of `b`. A multiple of a fraction such as 0.1,
   which is itself rounded, has none. */
static real modulo(real a, real b)
{
    const real quotient = a / b;
    const real whole = @ROUND(quotient);
    const int multiple = b != @TRUNC(b) && whole != @ZERO
        && @FABS(quotient - whole) <= @EPSILON * @FABS(quotient);
    const real rest = multiple ? @ZERO : @FMOD(a, b);

    if (b == @ZERO) {
        return a;
    }
    return rest != @ZERO && (rest < @ZERO) != (b < @ZERO) ? rest + b : rest;
}
",
    ),
    (
        "worse",
        "/* The larger of a number and a change relative to a size. What is not a number
   is worse than any number. */
static real worse(real largest, real change, real size)
{
    const real share = @FABS(change) / size;

    return share > largest || is_nan(share) ? share : largest;
}
",
    ),
    (
        "lost",
        "/* What rounding took away from a + b, exactly. */
static real lost(real a, real b, real sum)
{
    const real part = sum - a;
    const real rest = (a - (sum - part)) + (b - part);

    return is_finite(rest) ? rest : @ZERO;
}
",
    ),
];

/// A loop over all integrals or unknowns, or a line for each of them.
struct Each<'a> {
    context: &'a Context<'a>,
}

impl Each<'_> {
    /// `line` makes the statement for an entry from its position.
    fn write(
        &self,
        count: usize,
        of: &str,
        looped: &str,
        line: impl Fn(usize) -> String,
    ) -> String {
        if count == 0 {
            return String::new();
        }
        if self.context.straight {
            return (0..count).map(|k| format!("    {}\n", line(k))).collect::<Vec<_>>().concat();
        }
        format!("    for (k = 0; k < {of}; k++) {{\n        {looped}\n    }}\n")
    }
}

/// The lists that the loops go through.
pub(crate) fn tables(to: &mut String, context: &Context) {
    let plan = context.plan;
    if context.straight {
        return;
    }
    if !plan.integrals.is_empty() {
        to.push_str("/* The values that follow from rates, in this order. */\n");
        let list = |get: fn(&rustscape_realtime::IntegralEntry) -> u32| {
            plan.integrals.iter().map(get).collect::<Vec<u32>>()
        };
        positions(to, "integral_values", &list(|integral| integral.value));
        positions(to, "integral_rates", &list(|integral| integral.rate));
        to.push('\n');
    }
    if !plan.unknowns.is_empty() {
        to.push_str(
            "/* The unknowns, the values that show how much their changes matter, which are\n   \
             integrals of the unknowns if `unknown_rates` is one, and typical sizes. */\n",
        );
        let list = |get: fn(&rustscape_realtime::UnknownEntry) -> u32| {
            plan.unknowns.iter().map(get).collect::<Vec<u32>>()
        };
        positions(to, "unknown_symbols", &list(|unknown| unknown.symbol));
        positions(to, "unknown_places", &list(|u| u.integrated.unwrap_or(u.symbol)));
        positions(to, "unknown_rates", &list(|u| u32::from(u.integrated.is_some())));
        let scales = plan.unknowns.iter().map(|unknown| unknown.scale);
        reals(to, context.number, "unknown_scales", scales);
        reals(to, context.number, "unknown_sizes", (0..plan.unknowns.len()).map(|k| size(plan, k)));
        to.push('\n');
    }
}

/// The typical size of what an unknown changes.
fn size(plan: &StepPlan, unknown: usize) -> f64 {
    let unknown = plan.unknowns[unknown];
    plan.symbols[unknown.integrated.unwrap_or(unknown.symbol) as usize].nominal
}

/// Finds the largest change that an iteration would still make.
fn largest_change(context: &Context) -> String {
    let (plan, style) = (context.plan, context.style());
    let looped =
        "largest = worse(largest, m->dx[k] * unknown_scales[k] * (unknown_rates[k] ? g : @ONE),
            @FABS(m->x[unknown_places[k]]) + unknown_sizes[k]);";
    Each { context }.write(plan.unknowns.len(), "UNKNOWNS", looped, |k| {
        let unknown = plan.unknowns[k];
        let scale = style.literal(unknown.scale);
        let length = if unknown.integrated.is_some() { " * g" } else { "" };
        let place = style.symbol(unknown.integrated.unwrap_or(unknown.symbol));
        let size = style.literal(size(plan, k));
        format!(
            "largest = worse(largest, m->dx[{k}] * {scale}{length},\n        @FABS({place}) + {size});"
        )
    })
}

/// The functions `begin`, `follow`, `solve` and `check`.
pub(crate) fn solution(to: &mut String, context: &Context) {
    let (plan, style) = (context.plan, context.style());
    let each = Each { context };
    let (integrals, unknowns) = (plan.integrals.len(), plan.unknowns.len());
    let symbol = |k: u32| style.symbol(k);
    let begin = each.write(
        integrals,
        "INTEGRALS",
        "m->old[k] = m->x[integral_values[k]];\n        m->old_rate[k] = m->x[integral_rates[k]];",
        |k| {
            let integral = plan.integrals[k];
            format!(
                "m->old[{k}] = {};\n    m->old_rate[{k}] = {};",
                symbol(integral.value),
                symbol(integral.rate)
            )
        },
    );
    // In single precision, the old value is added last, together with what
    // rounding took away in the steps before.
    let formula = |k: &str, rate: &str| match context.number {
        Number::Double => format!("m->offset[{k}] + g * {rate}"),
        Number::Single => format!("m->old[{k}] + (m->offset[{k}] + g * {rate})"),
    };
    let looped = format!("m->x[integral_values[k]] = {};", formula("k", "m->x[integral_rates[k]]"));
    let follow = each.write(integrals, "INTEGRALS", &looped, |k| {
        let integral = plan.integrals[k];
        let formula = formula(&k.to_string(), &symbol(integral.rate));
        format!("{} = {formula};", symbol(integral.value))
    });
    let change = each.write(
        unknowns,
        "UNKNOWNS",
        "m->x[unknown_symbols[k]] -= finite ? m->dx[k] * unknown_scales[k] : @ZERO;",
        |k| {
            let unknown = plan.unknowns[k];
            let scale = style.literal(unknown.scale);
            format!("{} -= finite ? m->dx[{k}] * {scale} : @ZERO;", symbol(unknown.symbol))
        },
    );
    let largest = largest_change(context);
    let counter = |text: &str| {
        if context.straight || text.is_empty() { "" } else { "    int k;\n\n" }
    };
    let unused = |text: &str, names: &str| {
        if text.is_empty() { format!("    {names}\n") } else { String::new() }
    };
    let offset = match context.number {
        Number::Double => "m->old[k] + g * weight * m->old_rate[k]",
        Number::Single => "m->low[k] + g * weight * m->old_rate[k]",
    };
    let _ = write!(
        to,
        "/* Remembers values and rates from which a solution starts. */
static void begin(model *m)
{{
{}{}{begin}}}

/* Computes values from their rates with the formula of the step. */
static void follow(model *m, real g)
{{
{}{}{follow}}}

{SOLVE_ABOUT}
static void solve(model *m, real g, real weight, int iterations)
{{
    int iteration, k;
    int finite;

{}    follow(m, g);
    for (iteration = 0; iteration < iterations; iteration++) {{
        linearise(m, g);
        factor(m);
        substitute(m);
        finite = 1;
        for (k = 0; k < UNKNOWNS; k++) {{
            finite &= is_finite(m->dx[k]);
        }}
{}        follow(m, g);
    }}
}}

{CHECK}{}{largest}    found.correction = found.finite ? largest : (real)INFINITY;
    return found;
}}

",
        counter(&begin),
        unused(&begin, "(void)m;"),
        counter(&follow),
        unused(&follow, "(void)m;\n    (void)g;"),
        if integrals == 0 {
            "    (void)weight;\n".to_owned()
        } else {
            format!(
                "    for (k = 0; k < INTEGRALS; k++) {{\n        m->offset[k] = {offset};\n    }}\n"
            )
        },
        // Without unknowns, no change needs to know whether all are finite.
        if unknowns == 0 { "        (void)finite;\n".to_owned() } else { indented(&change) },
        unused(if uses(&largest, "g") { "g" } else { "" }, "(void)g;"),
    );
}

const SOLVE_ABOUT: &str = "/* Iterates with Newton's method. The formula of the step is
   value = old value + g * weight * old rate + g * rate. */";

const CHECK: &str = "/* What remains of the errors after a solution. */
typedef struct {
    real residual;
    real correction;
    int worst;
    int finite;
} errors;

static errors check(model *m, real g)
{
    errors found = {@ZERO, @ZERO, 0, 1};
    real largest = @ZERO;
    int k;

    residuals(m);
    for (k = 0; k < EQUATIONS; k++) {
        const real size = @FABS(m->right[k]);
        const int more = size > found.residual || (is_nan(size) && !is_nan(found.residual));

        found.finite &= is_finite(size);
        found.residual = more ? size : found.residual;
        found.worst = more ? k : found.worst;
    }
    substitute(m);
";

/// Moves lines one level to the right.
pub(crate) fn indented(text: &str) -> String {
    text.lines().map(|line| format!("    {line}\n")).collect::<Vec<_>>().concat()
}

/// Handles conditions that are held while equations are solved.
pub(crate) const REFRESH: &str = "\
/* Computes the conditions again. Returns whether any of them changed. They are
   kept only if `store` is set. */
static int refresh(model *m, int store)
{
    real now[HELD];
    int changed = 0;
    int k;

    conditions(m, now);
    for (k = 0; k < HELD; k++) {
        const real old = m->held[k];

        changed |= !(old == now[k] || (is_nan(old) && is_nan(now[k])));
        m->held[k] = store ? now[k] : old;
    }
    return changed;
}

";

pub(crate) const NO_CONDITIONS: &str = "\
/* No equation has conditions. */
static int refresh(model *m, int store)
{
    (void)m;
    (void)store;
    return 0;
}

";

/// The functions that handle events.
pub(crate) fn events(to: &mut String, context: &Context) {
    let Some(events) = &context.plan.events else { return };
    let both = |line: &str| {
        let held = !context.plan.held.is_empty();
        let lists = [("SYMBOLS", "x"), ("HELD", "held")].into_iter().take(1 + usize::from(held));
        let list = |(count, name): (&str, &str)| {
            let line = line.replace('#', name);
            format!("    for (k = 0; k < {count}; k++) {{\n        {line}\n    }}\n")
        };
        lists.map(list).collect::<String>()
    };
    let _ = write!(
        to,
        "/* Remembers values and conditions. */
static void save(const model *m, copy *to)
{{
    int k;

{}}}

/* Takes them back if `back` is set. */
static void restore(model *m, const copy *from, int back)
{{
    int k;

{}}}

",
        both("to->#[k] = m->#[k];"),
        both("m->#[k] = back ? from->#[k] : m->#[k];"),
    );
    to.push_str(SEARCH);
    jump(to, context);
    let relieve = match &events.overload {
        None => "0",
        Some(overload) => {
            relieve(to, &overload.latches);
            "relieve(m, active)"
        }
    };
    let carry = if carries(context) { FORGET } else { "" };
    let counters = if carry.is_empty() { "int round;" } else { "int round, k;" };
    let rounds = ROUNDS.replace("RELIEVE", relieve).replace("int round, k;", counters);
    to.push_str(&rounds.replace("        FORGET\n", carry));
}

/// Whether the rounding errors of integrals are kept.
fn carries(context: &Context) -> bool {
    context.number == Number::Single && !context.plan.integrals.is_empty()
}

const FORGET: &str = "        for (k = 0; k < INTEGRALS; k++) {
            m->carry[k] = active ? @ZERO : m->carry[k];
        }
";

const SEARCH: &str = "\
/* Solves repeatedly from the same old values, each time with the conditions that
   follow from the solution before. Returns whether they still change. */
static int search(model *m, real g, int iterations)
{
    int k;

    for (k = 0; k < MODE_ITERATIONS; k++) {
        (void)refresh(m, 1);
        solve(m, g, @ZERO, iterations);
    }
    return refresh(m, 0);
}

";

fn jump(to: &mut String, context: &Context) {
    let (plan, style) = (context.plan, context.style());
    let each = Each { context };
    let unknown = |k: usize| plan.unknowns[k].symbol;
    let name = |k: usize| &context.names.symbols[unknown(k) as usize];
    let spread = each.write(
        plan.unknowns.len(),
        "UNKNOWNS",
        "const int at = unknown_symbols[k];\n\n        \
         m->x[at] = m->before.x[at] + (m->x[at] - m->before.x[at]) * @SHARE;",
        |k| {
            let before = format!("m->before.x[{}]", name(k));
            let now = style.symbol(unknown(k));
            format!("{now} = {before} + ({now} - {before}) * @SHARE;")
        },
    );
    let back = each.write(
        plan.unknowns.len(),
        "UNKNOWNS",
        "m->x[unknown_symbols[k]] = m->before.x[unknown_symbols[k]];",
        |k| format!("{} = m->before.x[{}];", style.symbol(unknown(k)), name(k)),
    );
    let count = plan.integrals.len();
    let retreat = if context.straight || count == 0 {
        // From the last to the first, so that all rates are those just found.
        let line = |k: usize| {
            let integral = plan.integrals[k];
            let (value, rate) = (style.symbol(integral.value), style.symbol(integral.rate));
            format!("    {value} = m->old[{k}] - g * {rate};\n")
        };
        (0..count).rev().map(line).collect()
    } else {
        "    for (k = INTEGRALS - 1; k >= 0; k--) {\n        \
         m->x[integral_values[k]] = m->old[k] - g * m->x[integral_rates[k]];\n    }\n"
            .to_owned()
    };
    let low = if carries(context) {
        "    for (k = 0; k < INTEGRALS; k++) {\n        m->low[k] = @ZERO;\n    }\n"
    } else {
        ""
    };
    let overload = plan.events.as_ref().and_then(|events| events.overload.as_ref());
    let during = overload.map_or_else(String::new, |overload| {
        let latches = overload.latches.iter().enumerate();
        let latches: Vec<String> =
            latches.map(|(k, latch)| format!("    m->latch[{latch}] = possible[{k}];\n")).collect();
        let latches = latches.concat();
        format!("    during_jump(m, possible);\n{latches}")
    });
    let counter = if context.straight && low.is_empty() { "" } else { "    int k;\n" };
    let possible = match overload {
        Some(overload) if !overload.latches.is_empty() => {
            format!("    real possible[{}];\n", overload.latches.len())
        }
        _ => String::new(),
    };
    let during = if possible.is_empty() { String::new() } else { during };
    let _ = write!(
        to,
        "/* Finds the values just after an event from those before it.

   Two very short steps follow each other. In the first, finite forces have no
   effect, and what remains is the balance of impulses. The second has no jump any
   more and gives the forces and rates after it. It also tells how far values moved
   in the first by their ordinary rates, which is taken back.

   Returns whether the solution is good. `open` tells whether conditions still
   changed. */
static int jump(model *m, int *open)
{{
    const real g = @SHORT_STEP;
{possible}    int good;
{counter}
    begin(m);
{low}    good = !search(m, g, IMPULSE_ITERATIONS);
    good &= !m->singular;
    good &= check(m, g).correction <= @TOLERANCE;

    /* The forces of the jump, spread over a few steps, show charts how large they
       are. */
    begin(m);
{spread}    define(m);
{during}
    /* Without these huge forces, whose rounding errors would remain. */
{back}    (void)search(m, g, NEWTON_ITERATIONS);
    good &= !m->singular;
    good &= check(m, g).correction <= @TOLERANCE;
{retreat}    define(m);
    *open = refresh(m, 0);
    return good;
}}

"
    );
}

fn relieve(to: &mut String, latches: &[u32]) {
    let assign = latches.iter().enumerate();
    let assign: Vec<String> = assign
        .map(|(k, latch)| format!("    m->latch[{latch}] = active ? now[{}] : @ZERO;\n", k + 1))
        .collect();
    let assign = assign.concat();
    let _ = write!(
        to,
        "/* Lets charts leave modes that cannot bear the forces of a jump. The jump is then
   taken back, to be computed again in the new mode. Returns whether this happened. */
static int relieve(model *m, int active)
{{
    real now[{}];
    int overloaded;

    after_jump(m, now);
    overloaded = active && now[0] != @ZERO;
{assign}    save(m, &m->after);
    restore(m, &m->before, 1);
    take_transitions(m);
    restore(m, &m->after, !overloaded);
    return overloaded;
}}

",
        latches.len() + 1
    );
}

const ROUNDS: &str = "\
/* Handles what is due at the end of a step. All rounds are always computed, and
   those without an event are taken back, so that each step costs the same. */
static unsigned int handle_events(model *m, int *violated)
{
    unsigned int flags = 0u;
    int again = 0;
    int ignored = 0;
    int round, k;

    for (round = 0; round < EVENT_ITERATIONS; round++) {
        /* Without anything due, this assigns the old values. */
        const int due = react(m, 1, violated);
        const int active = due || again;
        int open = 0;
        int good, overloaded;

        save(m, &m->before);
        m->broken |= active;
        good = jump(m, &open);
        flags |= active && !good ? @JUMP_NOT_CONVERGED : 0u;
        overloaded = RELIEVE;
        restore(m, &m->before, !active);
        FORGET
        again = active && (overloaded || open);
    }
    flags |= react(m, 0, &ignored) || again ? @EVENTS_OPEN : 0u;
    return flags;
}

";

/// The public function that makes a step.
pub(crate) fn step(to: &mut String, context: &Context) {
    let plan = context.plan;
    let trapezoidal = plan.settings.method == Method::Trapezoidal;
    let (start, mode) = if trapezoidal {
        (
            "    int smooth = !m->broken;\n",
            "        /* The rates from before belong to other conditions. */
        smooth &= !refresh(m, 1);
        g = smooth ? @HALF_STEP : @STEP;
        solve(m, g, smooth ? @ONE : @ZERO, NEWTON_ITERATIONS);\n",
        )
    } else {
        ("", "        (void)refresh(m, 1);\n        solve(m, g, @ZERO, NEWTON_ITERATIONS);\n")
    };
    let style = context.style();
    let low = if carries(context) {
        "    for (k = 0; k < INTEGRALS; k++) {\n        m->low[k] = m->carry[k];\n    }\n"
    } else {
        ""
    };
    let keep = if carries(context) {
        let rest = |k: &str, value: &str, rate: &str| {
            format!("m->carry[{k}] = lost(m->old[{k}], m->offset[{k}] + g * {rate}, {value});")
        };
        let looped = rest("k", "m->x[integral_values[k]]", "m->x[integral_rates[k]]");
        Each { context }.write(plan.integrals.len(), "INTEGRALS", &looped, |k| {
            let integral = plan.integrals[k];
            rest(&k.to_string(), &style.symbol(integral.value), &style.symbol(integral.rate))
        })
    } else {
        String::new()
    };
    let events =
        if plan.events.is_some() { "    flags |= handle_events(m, &violated);\n" } else { "" };
    let watch = if plan.watch.results.is_empty() {
        ""
    } else {
        "    first = watch(m);\n    violated = violated < 0 ? first : violated;\n"
    };
    let first = if watch.is_empty() { "" } else { "    int first;\n" };
    let _ = write!(
        to,
        "unsigned int {}_step(model *m)
{{
{start}    unsigned int flags = 0u;
    real g = @STEP;
    errors found;
    int finite = 1;
    int violated = -1;
{first}    int k;

    m->steps++;
    m->time = @START + (real)m->steps * @STEP;
    m->broken = 0;
    begin(m);
{low}    for (k = 0; k < MODE_ITERATIONS; k++) {{
{mode}    }}
    flags |= m->singular ? @SINGULAR : 0u;
    flags |= refresh(m, 0) ? @CONDITIONS_OPEN : 0u;
    found = check(m, g);
    flags |= found.correction <= @TOLERANCE ? 0u : @NOT_CONVERGED;
    define(m);
{keep}{events}{watch}    flags |= violated >= 0 ? @VIOLATED : 0u;
    for (k = 0; k < SYMBOLS; k++) {{
        finite &= is_finite(m->x[k]);
    }}
    flags |= found.finite && finite ? 0u : @NOT_FINITE;
    m->flags = flags;
    m->residual = found.residual;
    m->correction = found.correction;
    m->worst = found.worst;
    m->violated = violated;
    return flags;
}}

",
        context.names.prefix
    );
}
