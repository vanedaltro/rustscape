//! A small solver for compiled systems, independent of the engine's own, and
//! parts to build circuits from.
#![allow(dead_code, clippy::unwrap_used, clippy::many_single_char_names)]

#[path = "../../../rustscape-ir/tests/common/mod.rs"]
pub mod parts;

use std::sync::Arc;

use parts::Outcome;
use rustscape_compile::{CompiledModel, Options, Point, Selection, SymbolId, System, compile};
use rustscape_ir::{ComponentBuilder, ComponentId, Environment, Graph, HostId, Library, Model, Op};

pub fn add(
    library: &mut Library,
    name: &str,
    build: impl FnOnce(&mut ComponentBuilder) -> Outcome,
) -> ComponentId {
    let mut c = ComponentBuilder::new(library, name);
    build(&mut c).unwrap();
    let component = c.finish().unwrap();
    library.add(component)
}

/// A component without connections.
pub fn single(build: impl FnOnce(&mut ComponentBuilder) -> Outcome) -> Model {
    let mut library = Library::new();
    let id = add(&mut library, "Test", build);
    library.flatten(id).unwrap()
}

/// Solves a system step by step with a fixed step size.
pub struct Simulation {
    pub compiled: CompiledModel,
    pub system: Arc<System>,
    pub values: Vec<f64>,
    pub time: f64,
    pub parameters: Vec<f64>,
    pub reselections: usize,
}

impl Simulation {
    pub fn new(model: &Model, options: &Options, start: &[(&str, f64)]) -> Self {
        let compiled = compile(model, options).unwrap();
        let parameters: Vec<f64> = compiled.adjustable().iter().map(|(_, v)| *v).collect();
        let mode = compiled.mode(|graph, id| {
            let point = Point { time: 0.0, symbols: &[], parameters: &parameters, host: None };
            graph.evaluate(id, &point) != 0.0
        });
        let system = compiled.system(&mode).unwrap();
        // Zero is often singular, so guesses start elsewhere.
        let values = vec![0.1; system.symbol_count()];
        let (time, reselections) = (0.0, 0);
        let mut sim = Self { compiled, system, values, time, parameters, reselections };
        for state in sim.system.states().to_vec() {
            sim.values[state.symbol.index()] = 0.0;
        }
        for (name, value) in start {
            let id = sim.id(name);
            sim.values[id.index()] = *value;
        }
        sim.reselect();
        sim.solve();
        sim
    }

    pub fn id(&self, name: &str) -> SymbolId {
        if let Some(inner) = name.strip_prefix("der(").and_then(|n| n.strip_suffix(')')) {
            return self.system.derivative(self.id(inner)).unwrap();
        }
        self.compiled.symbol(name, 0).unwrap_or_else(|| panic!("no variable {name}"))
    }

    pub fn get(&self, name: &str) -> f64 {
        self.values[self.id(name).index()]
    }

    pub fn state_names(&self) -> Vec<String> {
        self.system.states().iter().map(|s| self.system.name(s.symbol)).collect()
    }

    fn eval(&self, ids: &[rustscape_ir::ExprId]) -> Vec<f64> {
        let point = Point {
            time: self.time,
            symbols: &self.values,
            parameters: &self.parameters,
            host: None,
        };
        self.system.graph().evaluate_all(ids, &point)
    }

    pub fn reselect(&mut self) {
        let point = Point {
            time: self.time,
            symbols: &self.values,
            parameters: &self.parameters,
            host: None,
        };
        if let Some(system) = self.system.reselect(&point).unwrap() {
            self.system = system;
            self.reselections += 1;
        }
    }

    /// Changes to the mode that the conditions ask for now.
    pub fn update_mode(&mut self) {
        let mode = self.compiled.mode(|graph, id| {
            let point = Point {
                time: self.time,
                symbols: &self.values,
                parameters: &self.parameters,
                host: None,
            };
            graph.evaluate(id, &point) != 0.0
        });
        let system = self.compiled.system(&mode).unwrap();
        self.values.resize(system.symbol_count(), 0.1);
        self.system = system;
    }

    /// Computes everything from time and the states.
    pub fn solve(&mut self) {
        let system = Arc::clone(&self.system);
        for block in system.blocks() {
            let columns: Vec<usize> = block.iterated.iter().map(|id| id.index()).collect();
            for iteration in 0.. {
                let residuals = self.assign(block);
                if columns.is_empty() {
                    break;
                }
                let start: Vec<f64> = columns.iter().map(|c| self.values[*c]).collect();
                let mut slopes = vec![vec![0.0; columns.len()]; residuals.len()];
                for (k, &column) in columns.iter().enumerate() {
                    let step = 1e-6 * (start[k].abs() + 1e-3);
                    self.values[column] = start[k] + step;
                    let moved = self.assign(block);
                    self.values[column] = start[k];
                    for (row, slope) in slopes.iter_mut().enumerate() {
                        slope[k] = (moved[row] - residuals[row]) / step;
                    }
                }
                let change = smallest(&slopes, &residuals);
                let mut size = 0.0_f64;
                for ((&column, start), change) in columns.iter().zip(start).zip(change) {
                    self.values[column] = start - change;
                    size = size.max(change.abs() / (start.abs() + 1e-6));
                }
                if size < 1e-13 || iteration == 30 {
                    assert!(size < 1e-6, "no convergence at t = {}: {size}", self.time);
                    self.assign(block);
                    break;
                }
            }
        }
        let expressions: Vec<_> = system.eliminated().iter().map(|(_, e)| *e).collect();
        for ((id, _), value) in system.eliminated().iter().zip(self.eval(&expressions)) {
            self.values[id.index()] = value;
        }
    }

    fn assign(&mut self, block: &rustscape_compile::Block) -> Vec<f64> {
        for (id, expression) in &block.assigned {
            self.values[id.index()] = self.eval(&[*expression])[0];
        }
        self.eval(&block.residuals)
    }

    /// Moves the states onto the constraints by the shortest way.
    fn project(&mut self) {
        let constraints = self.system.constraints().to_vec();
        if constraints.is_empty() {
            return;
        }
        let columns: Vec<usize> =
            self.system.states().iter().map(|state| state.symbol.index()).collect();
        for _ in 0..5 {
            let residuals = self.eval(&constraints);
            let mut slopes = vec![vec![0.0; columns.len()]; residuals.len()];
            for (k, &column) in columns.iter().enumerate() {
                let start = self.values[column];
                self.values[column] = start + 1e-7;
                let moved = self.eval(&constraints);
                self.values[column] = start;
                for (row, slope) in slopes.iter_mut().enumerate() {
                    slope[k] = (moved[row] - residuals[row]) / 1e-7;
                }
            }
            for (&column, change) in columns.iter().zip(smallest(&slopes, &residuals)) {
                self.values[column] -= change;
            }
        }
    }

    /// One Runge-Kutta step of order four.
    pub fn step(&mut self, h: f64) {
        let states = self.system.states().to_vec();
        let start: Vec<f64> = states.iter().map(|s| self.values[s.symbol.index()]).collect();
        let begin = self.time;
        let mut total = vec![0.0; states.len()];
        let mut rates = vec![0.0; states.len()];
        for (offset, weight) in [(0.0, 1.0), (0.5, 2.0), (0.5, 2.0), (1.0, 1.0)] {
            self.time = begin + offset * h;
            for ((state, start), rate) in states.iter().zip(&start).zip(&rates) {
                self.values[state.symbol.index()] = start + offset * h * rate;
            }
            self.solve();
            for ((state, rate), total) in states.iter().zip(&mut rates).zip(&mut total) {
                *rate = self.values[state.derivative.index()];
                *total += weight * *rate;
            }
        }
        self.time = begin + h;
        for ((state, start), total) in states.iter().zip(&start).zip(&total) {
            self.values[state.symbol.index()] = start + h * total / 6.0;
        }
        self.project();
        self.solve();
        self.reselect();
    }

    pub fn run(&mut self, until: f64, h: f64) {
        while self.time < until - 0.5 * h {
            self.step(h);
        }
    }

    pub fn is_projecting(&self) -> bool {
        *self.system.selection() == Selection::Projection
    }

    /// Largest error in the equations of the model as it was written.
    pub fn original_error(&self) -> f64 {
        let model = self.compiled.model();
        let mut graph = model.graph.clone();
        let written = Written { simulation: self, model };
        let mut largest = 0.0_f64;
        for equation in &model.equations {
            for residual in graph.elements(equation.residual) {
                let error = graph.evaluate(residual, &written).abs();
                assert!(error.is_finite(), "{} has no value", equation.owner);
                largest = largest.max(error);
            }
        }
        largest
    }
}

/// The values under the names of the original model.
struct Written<'a> {
    simulation: &'a Simulation,
    model: &'a Model,
}

impl Environment<f64> for Written<'_> {
    fn atom(&self, graph: &Graph, atom: &Op, element: u32) -> f64 {
        let find = |op: &Op| match op {
            Op::Variable(id) => {
                let name = &self.model.variables[id.index()].name;
                self.simulation.compiled.symbol(name, element).unwrap()
            }
            other => panic!("unexpected {other:?}"),
        };
        match atom {
            Op::Time => self.simulation.time,
            Op::Parameter(id) => {
                let parameter = &self.model.parameters[id.index()];
                let adjustable = self.simulation.compiled.adjustable();
                match adjustable.iter().position(|(name, _)| *name == parameter.name) {
                    Some(index) => self.simulation.parameters[index],
                    None => graph.evaluate(parameter.value.unwrap(), self),
                }
            }
            Op::Derivative(of) => {
                let id = find(graph.op(*of));
                self.simulation.values[self.simulation.system.derivative(id).unwrap().index()]
            }
            op => self.simulation.values[find(op).index()],
        }
    }

    fn call(&self, _host: HostId, _arguments: &[f64]) -> f64 {
        f64::NAN
    }
}

/// The smallest `x` with `a x = b`: `a^T (a a^T)^-1 b`, slightly damped so that
/// singular systems have an answer too. Square systems are solved directly.
fn smallest(a: &[Vec<f64>], b: &[f64]) -> Vec<f64> {
    if a.len() == a[0].len()
        && let Some(x) = gauss(a.to_vec(), b.to_vec())
    {
        return x;
    }
    let dot = |x: &[f64], y: &[f64]| x.iter().zip(y).map(|(x, y)| x * y).sum::<f64>();
    let mut normal: Vec<Vec<f64>> =
        a.iter().map(|r| a.iter().map(|s| dot(r, s)).collect()).collect();
    for (i, row) in normal.iter_mut().enumerate() {
        row[i] += 1e-18;
    }
    let y = gauss(normal, b.to_vec()).unwrap_or_else(|| vec![0.0; b.len()]);
    (0..a[0].len()).map(|k| a.iter().zip(&y).map(|(row, y)| row[k] * y).sum()).collect()
}

fn gauss(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for row in 0..n {
        let size = a[row].iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        if size == 0.0 {
            return None;
        }
        a[row].iter_mut().for_each(|v| *v /= size);
        b[row] /= size;
    }
    for k in 0..n {
        let pivot = (k..n).max_by(|x, y| a[*x][k].abs().total_cmp(&a[*y][k].abs()))?;
        if a[pivot][k].abs() < 1e-14 {
            return None;
        }
        a.swap(k, pivot);
        b.swap(k, pivot);
        for row in k + 1..n {
            let factor = a[row][k] / a[k][k];
            let upper = a[k].clone();
            a[row].iter_mut().zip(&upper).for_each(|(v, u)| *v -= factor * u);
            b[row] -= factor * b[k];
        }
    }
    for k in (0..n).rev() {
        let sum: f64 = (k + 1..n).map(|j| a[k][j] * b[j]).sum();
        b[k] = (b[k] - sum) / a[k][k];
    }
    Some(b)
}
