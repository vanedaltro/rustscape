//! The state-space form: only independent states remain.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use rustscape_compile::System;
use rustscape_ir::{Diagnostic, ExprId, Graph, Severity, Shape, VariableId};
use rustscape_solve::{Complex, Moment, Simulator};

use crate::eigen::Rows;
use crate::gradient::{Atom, gradients};
use crate::linear::Linear;
use crate::matrix::Matrix;
use crate::names::{Channel, channel};
use crate::precise::{Double, Real};
use crate::random::Draws;
use crate::sparse::Factored;
use crate::{Outcome, error};

/// The most states for which dense matrices are made.
pub const MOST_STATES: usize = 4000;

/// A contribution that sums to nothing within this part of its terms is zero.
pub(crate) const NOTHING: f64 = 1e-13;

/// What the equations are solved for, or what they are driven by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Term {
    /// A state, or after those an input or a derivative of one.
    Drive(usize),
    Unknown(usize),
}

/// Linear equations for the unknowns of a system with its states and inputs
/// given.
#[derive(Debug, Clone)]
pub(crate) struct Reduced {
    states: Vec<Channel>,
    inputs: usize,
    /// How many derivatives of inputs appear.
    orders: usize,
    unknowns: usize,
    /// Factors of the unknowns.
    matrix: Vec<(usize, usize, f64)>,
    /// Factors of the drives.
    drives: Vec<(usize, usize, f64)>,
    /// The time derivative of each state.
    rates: Vec<Vec<(Term, f64)>>,
    outputs: Vec<Vec<(Term, f64)>>,
}

/// How small changes of outputs follow small changes of inputs, with only
/// independent states:
///
/// ```text
/// dx/dt = A x + B u
///     y = C x + D u
/// ```
///
/// All quantities are differences from the point, in SI units.
#[derive(Debug, Clone, PartialEq)]
pub struct StateSpace {
    /// The states `x`.
    pub states: Vec<Channel>,
    /// The inputs `u`.
    pub inputs: Vec<Channel>,
    /// The outputs `y`.
    pub outputs: Vec<Channel>,
    /// How states change with states.
    pub a: Matrix,
    /// How states change with inputs.
    pub b: Matrix,
    /// How outputs depend on states.
    pub c: Matrix,
    /// How outputs depend directly on inputs.
    pub d: Matrix,
    /// What to know about the states.
    pub notes: Vec<Diagnostic>,
}

/// The same with more digits.
pub(crate) struct Precise {
    pub a: Rows<Double>,
    /// One matrix for each derivative of the inputs.
    pub b: Vec<Rows<Double>>,
    pub c: Rows<Double>,
    pub d: Vec<Rows<Double>>,
}

/// Which symbols the system knows as what.
struct Roles {
    terms: HashMap<usize, Term>,
    parameters: HashMap<usize, Term>,
    orders: usize,
}

impl Roles {
    fn new(system: &System, drives: &[Atom]) -> Self {
        let mut terms = HashMap::new();
        for (k, state) in system.states().iter().enumerate() {
            terms.insert(state.symbol.index(), Term::Drive(k));
        }
        for (k, id) in system.unknowns().iter().enumerate() {
            terms.insert(id.index(), Term::Unknown(k));
        }
        let states = system.states().len();
        let mut parameters = HashMap::new();
        let mut orders = 1;
        for (k, drive) in drives.iter().enumerate() {
            match *drive {
                Atom::Parameter(position) => {
                    parameters.insert(position, Term::Drive(states + k));
                }
                Atom::Symbol(symbol) => {
                    let mut next = Some(system.symbol_at(symbol));
                    let mut order = 0;
                    while let Some(id) = next {
                        terms.insert(id.index(), Term::Drive(states + order * drives.len() + k));
                        order += 1;
                        orders = orders.max(order);
                        next = system.derivative(id);
                    }
                }
            }
        }
        Self { terms, parameters, orders }
    }

    fn of(&self, atom: Atom) -> Option<Term> {
        match atom {
            Atom::Symbol(symbol) => self.terms.get(&symbol).copied(),
            Atom::Parameter(position) => self.parameters.get(&position).copied(),
        }
    }

    fn all(&self, slopes: &[(Atom, f64)]) -> Vec<(Term, f64)> {
        slopes.iter().filter_map(|(atom, slope)| Some((self.of(*atom)?, *slope))).collect()
    }
}

/// The definitions of symbols: themselves, or what replaces them.
fn definitions(system: &System, symbols: &[usize]) -> (Graph, Vec<ExprId>) {
    let mut graph = system.graph().clone();
    let replaced: BTreeMap<usize, ExprId> =
        system.eliminated().iter().map(|(id, definition)| (id.index(), *definition)).collect();
    let mut define = |symbol: &usize| {
        replaced.get(symbol).copied().unwrap_or_else(|| {
            let id = VariableId::from_index(u32::try_from(*symbol).unwrap_or(u32::MAX));
            graph.variable(id, Shape::SCALAR)
        })
    };
    let roots = symbols.iter().map(&mut define).collect();
    (graph, roots)
}

impl Reduced {
    pub fn new(
        run: &Simulator,
        moment: &Moment,
        drives: &[Atom],
        observed: &[usize],
    ) -> Outcome<Self> {
        let model = run.model().model();
        if let Some(delay) = run.model().runtime().delays.first() {
            let name = run.model().name(delay.of);
            return Err(vec![
                error(format!("`{name}` is a delayed signal, which needs infinitely many states"))
                    .at(&delay.origin, "delayed here")
                    .help("the descriptor form and the frequency response include the delay"),
            ]);
        }
        let runtime = run.model().runtime();
        if let Some(sampler) = runtime.samplers.first() {
            let name = run.model().name(sampler.output);
            return Err(vec![
                error(format!("`{name}` is sampled, which has no finite number of states"))
                    .at(&sampler.origin, "sampled here")
                    .help("the descriptor form and the frequency response include it"),
            ]);
        }
        let ramp = runtime.ramps.iter().find(|ramp| ramp.proportional);
        if let Some(ramp) = ramp {
            let name = run.model().name(ramp.output);
            return Err(vec![
                error(format!("`{name}` follows its input at once only for small signals"))
                    .at(&ramp.origin, "this transition")
                    .help("the descriptor form and the frequency response include it"),
            ]);
        }
        let system = moment.system();
        let roles = Roles::new(system, drives);
        let wanted = |atom: Atom| roles.of(atom).is_some();
        let found = gradients(moment, system.graph(), system.equations(), &model.hosts, wanted)?;
        let (mut matrix, mut given) = (Vec::new(), Vec::new());
        for (row, slopes) in found.slopes.iter().enumerate() {
            for (term, slope) in roles.all(slopes) {
                match term {
                    Term::Unknown(column) => matrix.push((row, column, slope)),
                    Term::Drive(column) => given.push((row, column, slope)),
                }
            }
        }
        let count = system.states().len();
        let mut symbols: Vec<usize> =
            system.states().iter().map(|s| s.derivative.index()).collect();
        symbols.extend(observed);
        let (graph, roots) = definitions(system, &symbols);
        let found = gradients(moment, &graph, &roots, &model.hosts, wanted)?;
        let mut rates: Vec<Vec<(Term, f64)>> = found.slopes.iter().map(|s| roles.all(s)).collect();
        let outputs = rates.split_off(count);
        Ok(Self {
            states: system.states().iter().map(|s| channel(system, model, s.symbol)).collect(),
            inputs: drives.len(),
            orders: roles.orders,
            unknowns: system.unknowns().len(),
            matrix,
            drives: given,
            rates,
            outputs,
        })
    }

    /// Eliminates the unknowns.
    pub fn solve(&self) -> Outcome<Precise> {
        let states = self.states.len();
        if states > MOST_STATES {
            let text = format!("{states} states are too many for dense matrices");
            return Err(vec![error(text).help("the descriptor form and frequency response work")]);
        }
        let singular = || {
            let text = "the equations are singular at this point, so they have no state-space form";
            vec![error(text).help("linearise a point nearby")]
        };
        let places = self.matrix.iter().map(|(row, column, _)| (*row, *column));
        let mut factored = Factored::<f64>::new(self.unknowns, places).map_err(|_| singular())?;
        factored.load(self.matrix.iter().map(|entry| entry.2)).map_err(|_| singular())?;
        let mut moved: Vec<Moved> = (0..2).filter_map(|run| Moved::new(self, run)).collect();

        let width = states + self.orders * self.inputs;
        let mut right: Vec<Vec<(usize, f64)>> = vec![Vec::new(); width];
        for &(row, column, value) in &self.drives {
            right[column].push((row, value));
        }
        let zero = Double::default();
        let rows = |count: usize| vec![vec![zero; width]; count];
        let (mut rates, mut outputs) = (rows(states), rows(self.outputs.len()));
        for (column, right) in right.iter().enumerate() {
            let mut solution = solve_precisely(&mut factored, self.unknowns, right);
            for moved in &mut moved {
                moved.remove_rounding(&mut solution, right);
            }
            if solution.iter().any(|value| !value.to_f64().is_finite()) {
                return Err(singular());
            }
            let total = |terms: &[(Term, f64)]| {
                let mut sum = (zero, 0.0);
                for &(term, slope) in terms {
                    let part = match term {
                        Term::Drive(own) if own == column => Double::from(slope),
                        Term::Drive(_) => continue,
                        Term::Unknown(k) => solution[k] * Double::from(slope),
                    };
                    sum = (sum.0 + part, sum.1 + part.to_f64().abs());
                }
                // What cancels up to rounding of the entries is zero.
                if sum.0.to_f64().abs() <= NOTHING * sum.1 { zero } else { sum.0 }
            };
            for (row, terms) in rates.iter_mut().zip(&self.rates) {
                row[column] = total(terms);
            }
            for (row, terms) in outputs.iter_mut().zip(&self.outputs) {
                row[column] = total(terms);
            }
        }
        let part = |rows: &Rows<Double>, from: usize, count: usize| -> Rows<Double> {
            rows.iter().map(|row| row[from..from + count].to_vec()).collect()
        };
        let orders = |rows: &Rows<Double>| {
            (0..self.orders).map(|k| part(rows, states + k * self.inputs, self.inputs)).collect()
        };
        let (b, d) = (orders(&rates), orders(&outputs));
        Ok(Precise { a: part(&rates, 0, states), b, c: part(&outputs, 0, states), d })
    }

    /// Compares the response of both forms where one of them could miss
    /// something: where equations had to be differentiated, and with them the
    /// inputs.
    pub fn check(&self, linear: &Linear) -> Outcome<()> {
        if self.inputs == 0 || self.outputs.is_empty() {
            return Ok(());
        }
        for size in [1e-2, 1.0, 1e3, 1e6, 1e9] {
            let s = Complex::new(size, 0.7 * size);
            let (Ok(whole), Some(own)) = (linear.transfer(s), self.transfer(s)) else { continue };
            for (output, name) in linear.outputs.iter().enumerate() {
                for (input, drive) in linear.inputs.iter().enumerate() {
                    let at = output * self.inputs + input;
                    let largest = whole[at].abs().max(own[at].abs());
                    let difference = (whole[at] - own[at]).abs();
                    // Paths that cancel leave only rounding.
                    if difference <= 1e-5 * largest || difference <= linear.rounding(s, at) {
                        continue;
                    }
                    let text = format!(
                        "`{}` follows the time derivative of `{}`, which the reduced equations \
                         leave out",
                        name.name, drive.name
                    );
                    return Err(vec![error(text).help(
                        "compile with a supplied derivative of this input; the descriptor form \
                         is right",
                    )]);
                }
            }
        }
        Ok(())
    }

    /// The response of the reduced equations at a complex frequency.
    fn transfer(&self, s: Complex) -> Option<Vec<Complex>> {
        let states = self.states.len();
        // Unknowns first, then states.
        let column = |term: Term| match term {
            Term::Unknown(k) => Some(k),
            Term::Drive(k) => (k < states).then_some(self.unknowns + k),
        };
        let mut entries: Vec<(usize, usize, Complex)> = Vec::new();
        let mut right = vec![vec![Complex::default(); self.unknowns + states]; self.inputs];
        let power = |k: usize| {
            let order = (k - states) / self.inputs;
            (0..order).fold(Complex::from(1.0), |product, _| product * s)
        };
        let mut add = |row: usize, term: Term, value: f64| match (column(term), term) {
            (Some(column), _) => entries.push((row, column, Complex::from(value))),
            (None, Term::Drive(k)) => {
                right[(k - states) % self.inputs][row] -= power(k) * value;
            }
            (None, Term::Unknown(_)) => {}
        };
        for &(row, column, value) in &self.matrix {
            add(row, Term::Unknown(column), value);
        }
        for &(row, column, value) in &self.drives {
            add(row, Term::Drive(column), value);
        }
        for (k, terms) in self.rates.iter().enumerate() {
            for (term, value) in terms {
                add(self.unknowns + k, *term, *value);
            }
        }
        for k in 0..states {
            entries.push((self.unknowns + k, self.unknowns + k, -s));
        }
        let places = entries.iter().map(|(row, column, _)| (*row, *column));
        let mut factored = Factored::new(self.unknowns + states, places).ok()?;
        factored.load(entries.iter().map(|entry| entry.2)).ok()?;
        let mut result = vec![Complex::default(); self.outputs.len() * self.inputs];
        for (input, right) in right.iter().enumerate() {
            let solution = factored.solve(right);
            for (output, terms) in self.outputs.iter().enumerate() {
                for &(term, value) in terms {
                    result[output * self.inputs + input] += match (column(term), term) {
                        (Some(column), _) => solution[column] * value,
                        (None, Term::Drive(k)) if (k - states) % self.inputs == input => {
                            power(k) * value
                        }
                        _ => Complex::default(),
                    };
                }
            }
        }
        Some(result)
    }
}

/// The equations with slightly different entries. How much their solution
/// differs tells which unknowns are nothing but rounding, as the voltage across
/// a balanced bridge.
struct Moved {
    factored: Factored<f64>,
    draws: Draws,
}

/// How much entries are moved, relative to their size.
const MOVE: f64 = 1e-9;

/// About how much rounding changes the entries, with some margin.
const ROUNDING: f64 = 1e-14;

fn move_a_little(draws: &mut Draws, value: f64) -> f64 {
    value * (1.0 + MOVE * (2.0 * draws.number() - 1.0))
}

impl Moved {
    fn new(reduced: &Reduced, run: u64) -> Option<Self> {
        let mut draws = Draws::new(0, run);
        let places = reduced.matrix.iter().map(|(row, column, _)| (*row, *column));
        let mut factored = Factored::new(reduced.unknowns, places).ok()?;
        let values = reduced.matrix.iter().map(|entry| move_a_little(&mut draws, entry.2));
        factored.load(values).ok()?;
        Some(Self { factored, draws })
    }

    /// Clears what is not larger than its rounding in the solution of
    /// `matrix * x = -right`.
    fn remove_rounding(&mut self, solution: &mut [Double], right: &[(usize, f64)]) {
        let mut other = vec![0.0; solution.len()];
        for (row, value) in right {
            other[*row] -= move_a_little(&mut self.draws, *value);
        }
        self.factored.solve_once(&mut other);
        for (value, other) in solution.iter_mut().zip(other) {
            let own = value.to_f64();
            if own.abs() <= ROUNDING / MOVE * (own - other).abs() {
                *value = Double::default();
            }
        }
    }
}

/// Solves `matrix * x = -right` and improves the solution with residuals that
/// have more digits.
fn solve_precisely(
    factored: &mut Factored<f64>,
    size: usize,
    right: &[(usize, f64)],
) -> Vec<Double> {
    let mut solution = vec![Double::default(); size];
    let mut error = vec![Double::default(); size];
    for (row, value) in right {
        error[*row] = error[*row] - Double::from(*value);
    }
    for _ in 0..4 {
        let mut step: Vec<f64> = error.iter().map(|value| value.to_f64()).collect();
        factored.solve_once(&mut step);
        for (value, step) in solution.iter_mut().zip(&step) {
            *value = *value + Double::from(*step);
        }
        for (row, column, value) in factored.entries() {
            error[row] = error[row] - Double::from(value) * Double::from(step[column]);
        }
        if step.iter().all(|step| *step == 0.0) {
            break;
        }
    }
    solution
}

fn multiply(a: &Rows<Double>, b: &Rows<Double>) -> Rows<Double> {
    let columns = b.first().map_or(0, Vec::len);
    let product = |row: &Vec<Double>, column: usize| {
        let mut size = 0.0;
        let mut sum = Double::default();
        for (value, other) in row.iter().zip(b) {
            let part = *value * other[column];
            sum = sum + part;
            size += part.to_f64().abs();
        }
        if sum.to_f64().abs() <= NOTHING * size { Double::default() } else { sum }
    };
    a.iter().map(|row| (0..columns).map(|column| product(row, column)).collect()).collect()
}

/// Adds a product to a matrix. What cancels up to rounding becomes zero.
fn add(target: &mut Rows<Double>, other: &Rows<Double>) {
    for (row, other) in target.iter_mut().zip(other) {
        for (value, other) in row.iter_mut().zip(other) {
            let sum = *value + *other;
            let size = value.to_f64().abs() + other.to_f64().abs();
            *value = if sum.to_f64().abs() <= NOTHING * size { Double::default() } else { sum };
        }
    }
}

fn is_zero(rows: &Rows<Double>) -> bool {
    rows.iter().flatten().all(|value| value.is_zero())
}

fn dense(rows: &Rows<Double>, columns: usize) -> Matrix {
    let mut matrix = Matrix::zeros(rows.len(), columns);
    for (row, values) in rows.iter().enumerate() {
        for (column, value) in values.iter().enumerate() {
            matrix[(row, column)] = value.to_f64();
        }
    }
    matrix
}

impl Linear {
    /// The matrices with more digits, without derivatives of inputs, and which
    /// states were shifted to get rid of them.
    pub(crate) fn proper(&self) -> Outcome<(Precise, Vec<Diagnostic>)> {
        let reduced = self.reduced.as_ref().map_err(Clone::clone)?;
        let mut precise = reduced.solve()?;
        let mut shifted = BTreeSet::new();
        for order in (1..precise.b.len()).rev() {
            // With x = z + B u' the derivative of the input leaves the equations.
            let b = std::mem::take(&mut precise.b[order]);
            let changed = b.iter().enumerate().filter(|(_, row)| row.iter().any(|v| !v.is_zero()));
            shifted.extend(changed.map(|(k, _)| k));
            let (ab, cb) = (multiply(&precise.a, &b), multiply(&precise.c, &b));
            add(&mut precise.b[order - 1], &ab);
            add(&mut precise.d[order - 1], &cb);
            if is_zero(&precise.d[order]) {
                continue;
            }
            for (row, output) in precise.d[order].iter().zip(&self.outputs) {
                let input = row.iter().zip(&self.inputs).find(|(value, _)| !value.is_zero());
                if let Some((_, input)) = input {
                    let text = format!(
                        "`{}` follows the time derivative of `{}`, so there is no state-space form",
                        output.name, input.name
                    );
                    let help = "the descriptor form and the frequency response are still right";
                    return Err(vec![error(text).help(help)]);
                }
            }
        }
        let names: Vec<String> =
            shifted.iter().map(|k| format!("`{}`", reduced.states[*k].name)).collect();
        let mut notes = Vec::new();
        if !names.is_empty() {
            notes.push(Diagnostic::new(
                Severity::Note,
                format!(
                    "the states {} are given without the part that follows the inputs at once",
                    names.join(", ")
                ),
            ));
        }
        Ok((precise, notes))
    }

    /// The reduced equations. Unlike the matrices they lead to, they are right
    /// for free motions even if derivatives of inputs are missing.
    pub(crate) fn reduced_states(&self) -> Outcome<&Reduced> {
        self.reduced.as_ref().map_err(Clone::clone)
    }

    /// The names and units of the independent states.
    ///
    /// # Errors
    ///
    /// Fails like [`Linear::state_space`].
    pub fn states(&self) -> Outcome<&[Channel]> {
        self.reduced.as_ref().map(|reduced| &reduced.states[..]).map_err(Clone::clone)
    }

    /// Reduces the model to its independent states.
    ///
    /// Variables that only follow others, such as the speed of a second
    /// inertia on the same shaft, are no states of their own.
    ///
    /// # Errors
    ///
    /// Fails with an explanation if there is no such form: if an output follows
    /// the time derivative of an input, a signal is delayed, or the equations
    /// are singular at this point. It also fails above [`MOST_STATES`] states.
    /// The descriptor form is right in all these cases.
    pub fn state_space(&self) -> Outcome<StateSpace> {
        let (precise, notes) = self.proper()?;
        let states = self.states()?.to_vec();
        let (count, inputs) = (states.len(), self.inputs.len());
        Ok(StateSpace {
            a: dense(&precise.a, count),
            b: dense(&precise.b[0], inputs),
            c: dense(&precise.c, count),
            d: dense(&precise.d[0], inputs),
            states,
            inputs: self.inputs.clone(),
            outputs: self.outputs.clone(),
            notes,
        })
    }
}
