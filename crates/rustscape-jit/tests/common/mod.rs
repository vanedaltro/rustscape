//! Models and helpers shared by the tests and the benchmark.
#![allow(dead_code, clippy::unwrap_used, clippy::missing_panics_doc)]

pub mod networks;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustscape_compile::{CompiledModel, Options, compile};
use rustscape_ir::{Diagnostic, ExprId, Graph, Shape, VariableId};
use rustscape_lang::model::Project;
use rustscape_realtime::{Operand, Operation, Program, StepPlan, Stepper};
use rustscape_solve::tape::Tape;

/// The files of the examples of the library, sorted.
pub fn examples() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustscape-lang/library/examples");
    let list = |path: &Path| std::fs::read_dir(path).unwrap().map(|entry| entry.unwrap().path());
    let folders = list(&root).filter(|path| path.is_dir());
    let mut files: Vec<PathBuf> = folders.flat_map(|path| list(&path)).collect();
    files.retain(|path| path.extension().is_some_and(|end| end == "scape"));
    files.sort();
    files
}

/// The duration that an example gives, as in `% Run: 5 ms`.
pub fn duration(text: &str) -> f64 {
    let line = text.lines().find_map(|line| line.trim().strip_prefix("% Run:")).unwrap();
    let (number, unit) = line.trim().split_once(' ').unwrap();
    let factor = match unit {
        "s" => 1.0,
        "ms" => 1e-3,
        "us" => 1e-6,
        "min" => 60.0,
        "h" => 3600.0,
        other => panic!("unknown unit {other}"),
    };
    number.parse::<f64>().unwrap() * factor
}

/// The first component in a text.
pub fn model(text: &str) -> Arc<CompiledModel> {
    model_with(text, &[])
}

/// The same with other files, given by name and text.
pub fn model_with(text: &str, others: &[(String, String)]) -> Arc<CompiledModel> {
    let line = text.lines().find(|line| line.trim().starts_with("component ")).unwrap();
    let name = line.split_whitespace().nth(1).unwrap();
    let project = Project::new().source(format!("{name}.scape"), text);
    let add = |project: Project, (name, text): &(String, String)| project.source(name, text);
    let project = others.iter().fold(project, add);
    let model = project.model(name, &[]).unwrap_or_else(|e| panic!("{}", self::text(&e)));
    let compiled = compile(&model, &Options::default());
    Arc::new(compiled.unwrap_or_else(|e| panic!("{}", self::text(&e))))
}

pub fn text(errors: &[Diagnostic]) -> String {
    errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

/// Counts of the symbols, latches, parameters and held values of a plan.
fn counts(plan: &StepPlan) -> [usize; 4] {
    [plan.symbols.len(), plan.latches.len(), plan.parameters.len(), plan.held.len()]
}

/// Bytecode for a program of a plan. Its symbols are all given values of the
/// plan, one after the other; see [`values`].
pub fn tape(plan: &StepPlan, program: &Program) -> Tape {
    let mut graph = Graph::default();
    let tables: Vec<_> = plan.tables.iter().map(|table| graph.add_table(table)).collect();
    let [symbols, latches, parameters, held] = counts(plan);
    let mut work: Vec<ExprId> = Vec::new();
    let place = |graph: &mut Graph, work: &[ExprId], operand: &Operand| {
        let index = match *operand {
            Operand::Time => return graph.time(),
            Operand::Constant(value) => return graph.constant(value),
            Operand::Work(k) => return work[k as usize],
            Operand::Symbol(k) => k as usize,
            Operand::Latch(k) => symbols + k as usize,
            Operand::Parameter(k) => symbols + latches + k as usize,
            Operand::Held(k) => symbols + latches + parameters + k as usize,
        };
        graph.variable(VariableId::from_index(u32::try_from(index).unwrap()), Shape::SCALAR)
    };
    for operation in &program.operations {
        let mut get = |operand: &Operand| place(&mut graph, &work, operand);
        let id = match operation {
            Operation::Unary(op, a) => {
                let a = get(a);
                graph.unary(*op, a)
            }
            Operation::Binary(op, a, b) => {
                let (a, b) = (get(a), get(b));
                graph.binary(*op, a, b)
            }
            Operation::Select(c, a, b) => {
                let (c, a, b) = (get(c), get(a), get(b));
                graph.select(c, a, b)
            }
            Operation::Lookup { table, partial, point } => {
                let point = point.iter().map(get).collect();
                graph.lookup(tables[*table as usize], *partial, point)
            }
            Operation::Inside { table, point } => {
                let point = point.iter().map(get).collect();
                graph.inside(tables[*table as usize], point)
            }
        };
        work.push(id);
    }
    let roots: Vec<ExprId> =
        program.results.iter().map(|operand| place(&mut graph, &work, operand)).collect();
    Tape::new(&graph, &roots, symbols + latches + parameters + held, 0, &[])
}

/// The given values for [`tape`] at the present moment of a run.
pub fn values(run: &Stepper) -> Vec<f64> {
    let plan = run.plan();
    [run.values(), &plan.latches, run.parameters(), &plan.held].concat()
}
