//! Splits a plan into parts that are solved one after the other.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;

use rustscape_compile::CompiledModel;
use rustscape_ir::{BinaryOp, Diagnostic, UnaryOp};

use crate::cache::entry_bytes;
use crate::cut::{Cut, Group, Obstacle, cut, inner, places, whole};
use crate::order::{Elimination, Samples, choose};
use crate::plan::{MatrixEntry, Role, StepPlan};
use crate::prepare::{Initial, Outcome, modes, prepare};
use crate::program::{Operand, Operation, Program, index};
use crate::reads::{Key, Reads};
use crate::sample::{Matrix, View, lengths, survey, undetermined, visit};
use crate::settings::Settings;
use crate::stepper::Stepper;

/// A split must save at least this share of the operations.
const WORTH: f64 = 0.05;

/// Factors for more modes than this are not kept, whatever the budget is.
const MOST_MODES: u32 = 4096;

/// The most memory in bytes that can be asked for.
const MOST_MEMORY: usize = 1 << 30;

/// How to split.
#[derive(Debug, Clone, PartialEq)]
pub struct SplitSettings {
    /// Most memory in bytes for factors of matrices that are kept. All of it is
    /// allocated before the first step. At most 1 GiB.
    pub memory: usize,
    /// Couplings are cut only if at most this share of an error of a continued
    /// value comes back to it within a step.
    pub feedback: f64,
    /// A step gets a [flag](crate::Flags::PARTS_DIFFER) if a continued value was
    /// wrong by more than this, relative to its value plus its typical size.
    pub deviation: f64,
}

impl Default for SplitSettings {
    fn default() -> Self {
        Self { memory: 64 * 1024, feedback: 0.1, deviation: 0.05 }
    }
}

impl SplitSettings {
    fn check(&self) -> Outcome<()> {
        let mut errors = Vec::new();
        let mut wrong = |text: String| errors.push(Diagnostic::error("invalid-setting", text));
        if !(self.feedback > 0.0 && self.feedback <= 0.5) {
            wrong(format!(
                "the feedback of couplings must be above 0 and at most 0.5, not {}",
                self.feedback
            ));
        }
        if !(self.deviation.is_finite() && self.deviation > 0.0) {
            wrong(format!("the allowed deviation must be positive, not {}", self.deviation));
        }
        if self.memory > MOST_MEMORY {
            wrong(format!(
                "the memory for factors must be at most {MOST_MEMORY} bytes, not {}",
                self.memory
            ));
        }
        if errors.is_empty() { Ok(()) } else { Err(errors) }
    }
}

/// A [`StepPlan`] in parts. [`Stepper::split`] runs it.
///
/// Where the plan says to search for a solution or to check it, this happens for
/// each part in order; the [crate documentation](crate#in-parts) has the
/// details. Printing it gives a report.
#[derive(Debug, Clone, PartialEq)]
pub struct SplitPlan {
    /// The whole plan. Everything but the solution of the equations follows it.
    pub plan: Arc<StepPlan>,
    /// How it was split.
    pub settings: SplitSettings,
    /// The parts in the order in which they are solved.
    pub parts: Vec<Part>,
    /// The held values that no equation needs, but definitions do. They are computed
    /// after all parts, with the results of `conditions`.
    pub held: Vec<u32>,
    /// Computes them.
    pub conditions: Program,
    /// What parts use of each other.
    pub couplings: Vec<Coupling>,
    /// The symbols whose values are continued from the step before, because a
    /// part needs them before another one has found them.
    pub continued: Vec<u32>,
    /// The lengths that multiply new rates in the formulas, for which factors are
    /// kept separately.
    pub lengths: Vec<f64>,
    /// Why there is only one part, if there is.
    pub reason: Option<Diagnostic>,
    /// The work of a step.
    pub effort: Effort,
}

/// Some of the equations with as many unknowns.
///
/// Its programs give their results in the order of its own lists. They read the
/// same symbols and held values as those of the whole plan.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    /// The components whose equations it has; an empty name is the top component.
    pub components: Vec<String>,
    /// How it is solved.
    pub kind: Kind,
    /// Whether conditions depend on its unknowns.
    pub searches: bool,
    /// Positions of its equations in [`StepPlan::equations`].
    pub equations: Vec<u32>,
    /// Positions of its unknowns in [`StepPlan::unknowns`].
    pub unknowns: Vec<u32>,
    /// Positions of its integrals in [`StepPlan::integrals`].
    pub integrals: Vec<u32>,
    /// The held values that it computes, with the results of `conditions`.
    pub held: Vec<u32>,
    /// Computes them. Parts after it use the same values.
    pub conditions: Program,
    /// The errors of its equations.
    pub residuals: Program,
    /// The same, followed by the slopes.
    pub linearised: Program,
    /// How to fill its matrix. Rows, columns and slopes are positions in this
    /// part.
    pub entries: Vec<MatrixEntry>,
    /// How to solve its linear equations.
    pub elimination: Elimination,
    /// On what the matrix depends besides adjustable parameters: held values and
    /// symbols that events set. Empty for matrices that change in every step.
    pub keys: Vec<Operand>,
    /// The number of different matrices for one length of a step, if all keys are
    /// true or false.
    pub modes: Option<u32>,
    /// For how many matrices factors are kept.
    pub slots: u32,
}

/// How the equations of a part are solved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// They are linear, and the matrix never changes unless a parameter does.
    Constant,
    /// They are linear, with one matrix for each mode.
    Switched,
    /// They are linear, but the matrix changes with time or with other parts.
    Varying,
    /// Newton's method iterates.
    Nonlinear,
}

/// A variable of one part that another one uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Coupling {
    /// Position of the variable in [`StepPlan::symbols`].
    pub symbol: u32,
    /// The part that determines it.
    pub from: u32,
    /// The part that uses it.
    pub to: u32,
    /// Whether the value is continued from the step before, because `to` is
    /// solved first. Only this adds an error.
    pub continued: bool,
    /// The largest share of an error of the continued value that comes back to it
    /// within one step, alone or together with one other variable.
    pub feedback: f64,
}

/// Operations in a step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Effort {
    /// Of the whole plan.
    pub whole: u64,
    /// Of the parts, if factors are found in memory.
    pub usual: u64,
    /// Of the parts, if all factors have to be computed. No step takes more.
    pub most: u64,
}

impl SplitPlan {
    /// The memory for factors in bytes. It is never more than
    /// [`SplitSettings::memory`].
    #[must_use]
    pub fn memory(&self) -> usize {
        self.parts.iter().map(|part| part.slots as usize * part.slot_bytes()).sum()
    }
}

impl Part {
    /// How often its equations are solved to find its conditions, and with how many
    /// iterations each time, of which `iterations` are wanted.
    ///
    /// Linear equations need one iteration, and only one solution if no condition
    /// depends on it. Nonlinear ones always get as many as without a split, so
    /// that they converge as well.
    #[must_use]
    pub fn solutions(&self, settings: &Settings, iterations: u32) -> (u32, u32) {
        match self.kind {
            Kind::Nonlinear => (settings.mode_iterations, iterations),
            _ if self.searches => (settings.mode_iterations, 1),
            _ => (1, 1),
        }
    }

    /// The memory for one matrix.
    pub(crate) fn slot_bytes(&self) -> usize {
        entry_bytes(&self.elimination, self.keys.len())
    }

    /// Whether factors for all modes are kept from the start on.
    #[must_use]
    pub fn is_complete(&self, lengths: usize) -> bool {
        self.modes.is_some_and(|modes| self.slots as usize == modes as usize * lengths)
    }
}

/// Prepares steps with a fixed cost and splits the equations into parts, where
/// this saves work.
///
/// Parts are cut only where one uses an integrated variable of the other, and
/// only if both influence each other weakly within a step. Linear parts are
/// solved once in each step, with factors that are kept for each mode as far as
/// the memory allows. If a split is not suitable, there is one part, and
/// [`SplitPlan::reason`] says why.
///
/// The influence and the stability are examined at the start, in the first 1000
/// steps of a run, and around these values. A model that goes far away from them
/// later should be checked with [`compare`](crate::compare()).
///
/// # Errors
///
/// Fails if a setting makes no sense, or for the reasons of [`prepare`].
pub fn prepare_split(
    model: &Arc<CompiledModel>,
    settings: &Settings,
    initial: &Initial,
    split: &SplitSettings,
) -> Outcome<SplitPlan> {
    split.check()?;
    let plan = Arc::new(prepare(model, settings, initial)?);
    let reads = Reads::new(&plan);
    let views = survey(&plan, model, &modes(&plan, model.runtime()), &visit(&plan));
    let builder = Builder { plan: &plan, reads: &reads, views: &views, settings: split };
    let size = plan.unknowns.len();
    let found = cut(&plan, &reads, &views, split.feedback);
    let mut single = builder.build(&whole(&reads, size));
    single.reason = Some(why(&plan, &found));
    if found.groups.len() < 2 {
        return Ok(single);
    }
    let parts = builder.build(&found);
    #[allow(clippy::cast_precision_loss)]
    let share = parts.effort.usual as f64 / single.effort.usual.max(1) as f64;
    if share > 1.0 - WORTH {
        single.reason = Some(Diagnostic::note(
            "not-split",
            format!(
                "`{}` stays in one part: {} parts would need {:.0} % of its operations",
                plan.model,
                parts.parts.len(),
                100.0 * share
            ),
        ));
        return Ok(single);
    }
    Ok(parts)
}

/// Why there is one part.
fn why(plan: &StepPlan, cut: &Cut) -> Diagnostic {
    let symbol = |column: usize| {
        let unknown = &plan.unknowns[column];
        &plan.symbols[unknown.integrated.unwrap_or(unknown.symbol) as usize]
    };
    let model = &plan.model;
    let note = |text: String| {
        Diagnostic::note("not-split", format!("`{model}` stays in one part: {text}"))
    };
    let at = |column: usize, text: String| note(text).at(&symbol(column).origin, "this variable");
    match cut.obstacles.first() {
        _ if plan.unknowns.is_empty() => note("there are no equations to solve".to_owned()),
        Some(Obstacle::Feedback(column, share)) => at(
            *column,
            format!(
                "`{}` is coupled too strongly, because {:.0} % of an error would come back \
                 within a step",
                symbol(*column).name,
                (100.0 * share).min(100.0)
            ),
        )
        .help("shorter steps make couplings weaker"),
        Some(Obstacle::Rigid(column)) => at(
            *column,
            format!("`{}` moves other variables at once when it jumps", symbol(*column).name),
        ),
        Some(Obstacle::Fast(column)) => at(
            *column,
            format!("`{}` changes too fast to be continued for a step", symbol(*column).name),
        )
        .help("shorter steps can help"),
        Some(Obstacle::Open(column)) => {
            at(*column, format!("nothing would determine `{}` in each mode", symbol(*column).name))
        }
        Some(Obstacle::Many(count)) => {
            note(format!("{count} values would have to be continued, which are too many"))
        }
        None if cut.atoms > 1 => note(
            "all its equations are solved in the same way, so that a split would save nothing"
                .to_owned(),
        ),
        None => {
            let owners: BTreeSet<&str> = plan.equations.iter().map(|e| &*e.owner).collect();
            let owners: Vec<String> =
                owners.iter().map(|owner| format!("`{}`", name(owner, model))).collect();
            note(format!(
                "each of the equations of {} needs the others at the same moment",
                some(&owners)
            ))
        }
    }
}

/// The name of a component, or that of the model for the top one.
fn name<'a>(owner: &'a str, model: &'a str) -> &'a str {
    if owner.is_empty() { model } else { owner }
}

/// As in `1 mode` and `2 modes`.
fn number(count: usize, what: &str) -> String {
    format!("{count} {what}{}", if count == 1 { "" } else { "s" })
}

/// The first of many names.
fn some(names: &[String]) -> String {
    const SHOWN: usize = 6;
    let text = names[..names.len().min(SHOWN)].join(", ");
    if names.len() > SHOWN { format!("{text} and {} more", names.len() - SHOWN) } else { text }
}

/// Makes parts from groups of equations.
struct Builder<'a> {
    plan: &'a Arc<StepPlan>,
    reads: &'a Reads<'a>,
    views: &'a [View],
    settings: &'a SplitSettings,
}

impl Builder<'_> {
    fn build(&self, cut: &Cut) -> SplitPlan {
        let size = self.plan.unknowns.len();
        let (_, places) = places(&cut.groups, size);
        // The first part that needs a condition computes it.
        let mut open: BTreeSet<u32> = (0..index(self.plan.held.len())).collect();
        let mut parts = Vec::new();
        for group in cut.groups.iter().filter(|group| !group.rows.is_empty()) {
            let held = group.rows.iter().flat_map(|row| &self.reads.rows[*row].held);
            let held: BTreeSet<u32> = held.copied().filter(|held| open.remove(held)).collect();
            parts.push(self.part(group, held.into_iter().collect()));
        }
        let couplings = self.couplings(cut, &places);
        let continued: BTreeSet<u32> =
            couplings.iter().filter(|c| c.continued).map(|c| c.symbol).collect();
        let mut split = SplitPlan {
            plan: Arc::clone(self.plan),
            settings: self.settings.clone(),
            parts,
            conditions: self.plan.conditions.only(&positions(&open)),
            held: open.into_iter().collect(),
            couplings,
            continued: continued.into_iter().collect(),
            lengths: lengths(self.plan),
            reason: None,
            effort: Effort::default(),
        };
        let most = operations(&split);
        share_memory(&mut split);
        let usual = operations(&split);
        let mut whole = Stepper::new(Arc::clone(self.plan));
        whole.step();
        split.effort = Effort { whole: whole.work().operations, usual, most };
        split
    }

    fn part(&self, group: &Group, held: Vec<u32>) -> Part {
        let plan = self.plan;
        let inner = inner(plan, self.reads, group);
        let rows = &group.rows;
        let mut results = rows.clone();
        results.extend(inner.iter().map(|(slope, _)| plan.equations.len() + slope));
        let entries: Vec<MatrixEntry> = inner.into_iter().map(|(_, entry)| entry).collect();
        let (entries, elimination) = self.arrange(group, entries);
        let traits = &group.traits;
        let kind = match traits {
            _ if traits.nonlinear => Kind::Nonlinear,
            _ if traits.varies => Kind::Varying,
            _ if traits.keys.is_empty() => Kind::Constant,
            _ => Kind::Switched,
        };
        let keeps = matches!(kind, Kind::Constant | Kind::Switched);
        let keys = traits.keys.iter().filter(|_| keeps).map(|key| match key {
            Key::Held(k) => Operand::Held(*k),
            Key::Symbol(k) => Operand::Symbol(*k),
        });
        let keys: Vec<Operand> = keys.collect();
        let binary = |key: &Operand| match key {
            Operand::Held(k) => is_truth(&plan.conditions, *k as usize),
            _ => false,
        };
        let modes = (keeps && keys.iter().all(binary))
            .then(|| 1_u32.checked_shl(index(keys.len())).filter(|modes| *modes <= MOST_MODES))
            .flatten();
        let of = |list: &[usize]| list.iter().map(|k| index(*k)).collect::<Vec<u32>>();
        let own = |symbol: u32| {
            let column = self.reads.unknown[symbol as usize];
            column.is_some_and(|column| group.columns.binary_search(&column).is_ok())
        };
        let integrals = plan.integrals.iter().enumerate().filter(|(_, i)| own(i.value));
        let components: BTreeSet<&String> =
            rows.iter().map(|row| &plan.equations[*row].owner).collect();
        Part {
            components: components.into_iter().cloned().collect(),
            kind,
            searches: traits.searches,
            equations: of(rows),
            unknowns: of(&group.columns),
            integrals: integrals.map(|(k, _)| index(k)).collect(),
            conditions: plan.conditions.only(&positions(&held)),
            held,
            residuals: plan.residuals.only(rows),
            linearised: plan.linearised.only(&results),
            entries,
            elimination,
            keys,
            modes,
            slots: 0,
        }
    }

    /// Finds an order of elimination for a group.
    fn arrange(
        &self,
        group: &Group,
        mut entries: Vec<MatrixEntry>,
    ) -> (Vec<MatrixEntry>, Elimination) {
        let mut samples = Samples::new();
        for view in self.views {
            let mut matrix = Matrix::new();
            for ((column, row), value) in &view.matrix {
                if let Ok(row) = group.rows.binary_search(&(*row as usize))
                    && let Ok(column) = group.columns.binary_search(&(*column as usize))
                {
                    matrix.insert((index(column), index(row)), *value);
                }
            }
            if undetermined(group.rows.len(), &matrix).is_some() {
                continue;
            }
            for ((column, row), value) in matrix {
                samples.entry((row as usize, column as usize)).or_default().push(value);
            }
        }
        // Without any example, everything belongs to the kernel.
        for entry in &entries {
            samples.entry((entry.row as usize, entry.column as usize)).or_default();
        }
        let chosen = choose(group.rows.len(), &samples);
        for (slope, entry) in (0..).zip(&mut entries) {
            entry.cell = chosen.cells[&(entry.row as usize, entry.column as usize)];
            entry.slope = slope;
        }
        (entries, chosen.elimination)
    }

    fn couplings(&self, cut: &Cut, places: &[usize]) -> Vec<Coupling> {
        let mut list = Vec::new();
        for (to, group) in cut.groups.iter().enumerate() {
            let symbols: BTreeSet<u32> =
                group.rows.iter().flat_map(|row| &self.reads.rows[*row].symbols).copied().collect();
            for symbol in symbols {
                let Some(column) = self.reads.unknown[symbol as usize] else { continue };
                let from = places[column];
                if from != to {
                    let continued = from > to;
                    let feedback = cut.delayed.get(&column).filter(|_| continued).copied();
                    let (from, to) = (index(from), index(to));
                    let feedback = feedback.unwrap_or(0.0);
                    list.push(Coupling { symbol, from, to, continued, feedback });
                }
            }
        }
        list
    }
}

fn positions<'a>(list: impl IntoIterator<Item = &'a u32>) -> Vec<usize> {
    list.into_iter().map(|k| *k as usize).collect()
}

/// Whether a result can only be true or false.
fn is_truth(program: &Program, result: usize) -> bool {
    let Operand::Work(k) = program.results[result] else { return false };
    match &program.operations[k as usize] {
        Operation::Unary(op, _) => *op == UnaryOp::Not,
        Operation::Binary(op, ..) => matches!(
            op,
            BinaryOp::Less
                | BinaryOp::LessEqual
                | BinaryOp::Greater
                | BinaryOp::GreaterEqual
                | BinaryOp::Equal
                | BinaryOp::NotEqual
                | BinaryOp::And
                | BinaryOp::Or
        ),
        Operation::Inside { .. } => true,
        _ => false,
    }
}

/// The operations of a step after a few others.
fn operations(split: &SplitPlan) -> u64 {
    let mut run = Stepper::split(Arc::new(split.clone()));
    let mut before = 0;
    for _ in 0..3 {
        before = run.work().operations;
        run.step();
    }
    run.work().operations - before
}

/// Distributes the memory among the parts with matrices that return. Each gets
/// room for the matrices of one mode before any gets room for more, first those
/// that save the most for it.
fn share_memory(split: &mut SplitPlan) {
    let lengths = split.lengths.len();
    let mut left = split.settings.memory;
    let mut order: Vec<usize> = (0..split.parts.len())
        .filter(|k| matches!(split.parts[*k].kind, Kind::Constant | Kind::Switched))
        .collect();
    let saved = |part: &Part| {
        let slopes = part.linearised.operations.len() - part.residuals.operations.len();
        part.elimination.factor.len() + part.elimination.kernel.rows.len().pow(3) + slopes
    };
    order.sort_by_key(|k| {
        let part = &split.parts[*k];
        std::cmp::Reverse(saved(part) * 1000 / part.slot_bytes().max(1))
    });
    for all in [false, true] {
        for k in &order {
            let part = &mut split.parts[*k];
            let wanted = if all { part.modes.unwrap_or(MOST_MODES) as usize } else { 1 };
            let bytes = part.slot_bytes();
            let more = (wanted * lengths).saturating_sub(part.slots as usize).min(left / bytes);
            part.slots += index(more);
            left -= more * bytes;
        }
    }
}

impl fmt::Display for SplitPlan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let plan = &self.plan;
        if let Some(reason) = &self.reason {
            writeln!(f, "{}", reason.message)?;
        }
        for (k, part) in self.parts.iter().enumerate() {
            let kind = match part.kind {
                Kind::Constant => "linear with a constant matrix",
                Kind::Switched => "linear in each mode",
                Kind::Varying => "linear with a matrix that changes",
                Kind::Nonlinear => "nonlinear",
            };
            let names: Vec<String> = part
                .components
                .iter()
                .map(|owner| format!("`{}`", name(owner, &plan.model)))
                .collect();
            let count = number(part.unknowns.len(), "unknown");
            writeln!(f, "part {}: {count}, {kind}, of {}", k + 1, some(&names))?;
            if part.slots > 0 {
                let lengths = self.lengths.len();
                let kept = part.slots as usize / lengths.max(1);
                let modes = part
                    .modes
                    .map_or("many modes".to_owned(), |modes| number(modes as usize, "mode"));
                let bytes = part.slots as usize * part.slot_bytes();
                let lengths = number(lengths, "step length");
                writeln!(f, "  factors for {kept} of {modes} at {lengths}, {bytes} bytes")?;
            }
        }
        for coupling in &self.couplings {
            let symbol = &plan.symbols[coupling.symbol as usize];
            // Rates add nothing to what is said about their variables.
            if symbol.role == Role::Rate {
                continue;
            }
            let (from, to) = (coupling.from + 1, coupling.to + 1);
            write!(f, "part {to} uses `{}` of part {from}", symbol.name)?;
            if coupling.continued {
                let share = 100.0 * coupling.feedback;
                write!(f, ", continued from the step before; {share:.2} % of an error return")?;
            }
            writeln!(f)?;
        }
        let Effort { whole, usual, most } = self.effort;
        writeln!(f, "operations in a step: {usual}, at most {most}; {whole} without a split")
    }
}
