//! Tells stored from dissipated energy by reversing time.
//!
//! Imagine that a component goes through the same states in the opposite
//! order. What it stored it then gives back, so this part of the power changes
//! its sign. What it dissipates it dissipates again. Hence, if `P` is the power
//! into a component and `Q` the one with time reversed, it stores `(P - Q) / 2`
//! and dissipates `(P + Q) / 2`.
//!
//! In the reversed motion, quantities that are integrated keep their values and
//! their derivatives change sign. If one integrated quantity is the rate of
//! another, as speed is the rate of position, the reverse holds for it. All
//! others follow from the equations of the component. Conditions stay as they
//! are, so that a component does not change its mode.
//!
//! This does not always work. The equations may contradict the reversed motion,
//! for example if heat flows between two stores inside a component, or they may
//! leave open how a flow divides. Both are detected, and the split is then
//! unknown.
//!
//! A loss can also be mistaken for storage: a drag that grows with the square of
//! the speed and is written without regard to direction gives back in the
//! reversed motion what it took. But storage has another property. Moving
//! through the same positions at half the speed stores energy at half the rate,
//! while such a loss becomes much smaller. This is checked with constant speeds,
//! because the energy of motion may depend on speed in any way. It also rejects
//! an inertia that depends on position, which must be declared.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use rustscape_compile::{CompiledModel, SymbolKind};
use rustscape_ir::{DEFAULT_SIZE_LIMIT, ExprId, Graph, Op, Shape, VariableId};
use rustscape_solve::Sample;
use rustscape_solve::tape::{Inputs, Tape};

use super::offset::{self, Turn, Waves};
use super::ports::{Crossing, Flow};

/// Iterations before the reversed motion counts as impossible.
const LIMIT: usize = 20;

/// Relative error up to which an equation counts as satisfied.
const EXACT: f64 = 1e-6;

/// Pivots smaller than this, relative to the largest, count as zero.
const SINGULAR: f64 = 1e-10;

/// Computes the power into a component with time reversed.
pub(super) struct Reversal {
    /// The symbols of the model that the component uses.
    symbols: Vec<usize>,
    /// Typical sizes of the symbols.
    sizes: Vec<f64>,
    /// Whether each symbol changes its sign.
    negated: Vec<bool>,
    /// Derivatives of integrated quantities that change their sign.
    accelerations: Vec<usize>,
    /// Quantities that are integrated, by position in the model.
    integrated: Vec<usize>,
    /// Symbols that follow from the equations.
    free: Vec<usize>,
    /// Number of equations.
    rows: usize,
    conditions: Tape,
    residuals: Tape,
    /// Derivatives of the equations by the symbols, with their places.
    slopes: Tape,
    places: Vec<(usize, usize)>,
    /// Flows with positions among the symbols of the component.
    flows: Vec<Flow>,
    crossings: Vec<Crossing>,
    /// The rates of amplitudes.
    turns: Vec<Turn>,
}

/// What is known about the way a component handles energy.
pub(super) enum Split {
    /// Without memory it stores nothing.
    Memoryless,
    Reversible(Box<Reversal>),
    Unknown,
}

/// The symbols of the model that occur in some expressions.
pub(super) fn symbols_in(graph: &Graph, roots: &[ExprId]) -> BTreeSet<usize> {
    let all = graph.reachable(roots).into_iter();
    all.filter_map(|id| match graph.op(id) {
        Op::Variable(id) => Some(id.index()),
        _ => None,
    })
    .collect()
}

fn atom(graph: &mut Graph, symbol: usize) -> ExprId {
    let index = u32::try_from(symbol).expect("fewer than 2^32 symbols");
    graph.variable(VariableId::from_index(index), Shape::SCALAR)
}

/// The undifferentiated symbol behind each derivative in the model.
pub(super) fn rates(model: &CompiledModel) -> BTreeMap<usize, usize> {
    let info = |k: usize| model.symbol_info(model.symbol_at(k));
    let plain: BTreeMap<(VariableId, u32), usize> = (0..model.symbol_count())
        .filter(|k| info(*k).order == 0)
        .map(|k| ((info(k).variable, info(k).element), k))
        .collect();
    (0..model.symbol_count())
        .filter(|k| info(*k).order == 1)
        .filter_map(|k| Some((k, *plain.get(&(info(k).variable, info(k).element))?)))
        .collect()
}

/// Which integrated quantities are negated: those that are the rate of one
/// that keeps its value. `rows` holds the symbols of each equation.
fn parities(
    rows: &[BTreeSet<usize>],
    rates: &BTreeMap<usize, usize>,
    integrated: &BTreeSet<usize>,
) -> BTreeMap<usize, bool> {
    // An equation between just two quantities makes them behave alike.
    let mut links: BTreeMap<usize, Vec<(usize, bool)>> = BTreeMap::new();
    let mut speeds: BTreeSet<usize> = BTreeSet::new();
    for row in rows.iter().filter(|row| row.len() == 2) {
        let ends: Vec<(usize, bool)> =
            row.iter().map(|k| rates.get(k).map_or((*k, false), |base| (*base, true))).collect();
        let opposite = ends[0].1 != ends[1].1;
        if opposite {
            speeds.extend(ends.iter().filter(|(_, rate)| !rate).map(|(symbol, _)| *symbol));
        }
        links.entry(ends[0].0).or_default().push((ends[1].0, opposite));
        links.entry(ends[1].0).or_default().push((ends[0].0, opposite));
    }
    // Those that are the rate of another one come last, so that a position keeps
    // its value and the speed is negated, whatever is declared first.
    let alike = |start: usize| {
        let (mut group, mut pending) = (BTreeSet::from([start]), vec![start]);
        while let Some(symbol) = pending.pop() {
            for (other, opposite) in links.get(&symbol).into_iter().flatten() {
                if !opposite && group.insert(*other) {
                    pending.push(*other);
                }
            }
        }
        group
    };
    let (last, first): (Vec<usize>, Vec<usize>) =
        integrated.iter().partition(|symbol| !speeds.is_disjoint(&alike(**symbol)));
    let mut negated: BTreeMap<usize, bool> = BTreeMap::new();
    for start in first.iter().chain(&last) {
        if negated.contains_key(start) {
            continue;
        }
        negated.insert(*start, false);
        let mut pending = VecDeque::from([*start]);
        while let Some(symbol) = pending.pop_front() {
            for (other, opposite) in links.get(&symbol).into_iter().flatten() {
                if !negated.contains_key(other) {
                    negated.insert(*other, negated[&symbol] != *opposite);
                    pending.push_back(*other);
                }
            }
        }
    }
    negated.retain(|symbol, _| integrated.contains(symbol));
    negated
}

impl Split {
    /// Examines the equations of a component with some ports.
    pub fn new(
        model: &CompiledModel,
        rates: &BTreeMap<usize, usize>,
        equations: &[ExprId],
        ports: (&[Flow], &[Crossing]),
    ) -> Self {
        let source = model.graph();
        let own = symbols_in(source, equations);
        let delays = &model.runtime().delays;
        if delays.iter().any(|delay| own.contains(&delay.output.index())) {
            return Self::Unknown;
        }
        let integrated: BTreeSet<usize> =
            own.iter().filter_map(|symbol| rates.get(symbol).copied()).collect();
        if integrated.is_empty() {
            return Self::Memoryless;
        }
        Reversal::new(model, rates, equations, ports, &integrated)
            .map_or(Self::Unknown, |reversal| Self::Reversible(Box::new(reversal)))
    }
}

impl Reversal {
    /// `None` if the equations cannot be differentiated.
    fn new(
        model: &CompiledModel,
        rates: &BTreeMap<usize, usize>,
        equations: &[ExprId],
        (flows, crossings): (&[Flow], &[Crossing]),
        integrated: &BTreeSet<usize>,
    ) -> Option<Self> {
        let source = model.graph();
        let rows: Vec<BTreeSet<usize>> =
            equations.iter().map(|row| symbols_in(source, &[*row])).collect();
        let parities = parities(&rows, rates, integrated);
        let mut symbols: BTreeSet<usize> = rows.into_iter().flatten().collect();
        symbols.extend(flows.iter().flat_map(|flow| [flow.through, flow.across]));
        symbols.extend(flows.iter().filter_map(|flow| flow.cosines).flat_map(|(a, b)| [a, b]));
        symbols.extend(crossings.iter().flat_map(|own| [own.steady, own.wave[0], own.wave[1]]));
        let symbols: Vec<usize> = symbols.into_iter().collect();
        let local = |symbol: usize| symbols.binary_search(&symbol).unwrap_or_default();

        let mut graph = Graph::default();
        let residuals = graph.rewrite_from(source, equations, |graph, op, _| match op {
            Op::Variable(id) => Some(atom(graph, local(id.index()))),
            _ => None,
        });
        let conditions: BTreeSet<ExprId> = graph
            .reachable(&residuals)
            .into_iter()
            .filter_map(|id| match graph.op(id) {
                Op::Select(condition, ..) => Some(*condition),
                _ => None,
            })
            .collect();
        let conditions: Vec<ExprId> = conditions.into_iter().collect();
        let hosts = &model.model().hosts;
        let (mut slopes, mut places) = (Vec::new(), Vec::new());
        for (row, residual) in residuals.iter().enumerate() {
            for symbol in symbols_in(&graph, &[*residual]) {
                let atom = atom(&mut graph, symbol);
                let slope = graph.differentiate(*residual, atom, hosts, DEFAULT_SIZE_LIMIT);
                if let Some(slope) = slope.ok()?.expression {
                    slopes.push(slope);
                    places.push((row, symbol));
                }
            }
        }

        let negated = |symbol: &usize| match rates.get(symbol) {
            // The rate of what is negated keeps its value.
            Some(base) => !parities.get(base).copied().unwrap_or(false),
            None => parities.get(symbol).copied().unwrap_or(false),
        };
        let unknown = |symbol: usize| {
            let info = model.symbol_info(model.symbol_at(symbol));
            info.kind == SymbolKind::Unknown && info.order == 0
        };
        let (count, parameters) = (symbols.len(), model.adjustable().len());
        let tape =
            |roots: &[ExprId], fixed: &[ExprId]| Tape::new(&graph, roots, count, parameters, fixed);
        Some(Self {
            sizes: symbols.iter().map(|k| model.scaling(model.symbol_at(*k)).0).collect(),
            negated: symbols.iter().map(negated).collect(),
            accelerations: (0..count)
                .filter(|k| {
                    rates.get(&symbols[*k]).is_some_and(|base| parities.get(base) == Some(&true))
                })
                .collect(),
            integrated: integrated.iter().copied().collect(),
            free: (0..count)
                .filter(|k| unknown(symbols[*k]) && !integrated.contains(&symbols[*k]))
                .collect(),
            rows: residuals.len(),
            conditions: tape(&conditions, &[]),
            residuals: tape(&residuals, &conditions),
            slopes: tape(&slopes, &conditions),
            places,
            flows: flows
                .iter()
                .map(|flow| Flow {
                    through: local(flow.through),
                    across: local(flow.across),
                    cosines: flow.cosines.map(|(a, b)| (local(a), local(b))),
                    ..*flow
                })
                .collect(),
            crossings: crossings
                .iter()
                .map(|own| Crossing {
                    steady: local(own.steady),
                    wave: own.wave.map(local),
                    ..*own
                })
                .collect(),
            turns: offset::turns(model, rates, &symbols, |base| {
                parities.get(&base).copied().unwrap_or(false)
            }),
            symbols,
        })
    }

    /// Whether an integrated quantity differs between the first sample and the
    /// last.
    pub fn moved(&self, samples: &[Sample]) -> bool {
        let [first, .., last] = samples else { return false };
        self.integrated.iter().any(|symbol| {
            let (a, b) = (first.values[*symbol], last.values[*symbol]);
            let size = self.symbols.binary_search(symbol).map_or(1.0, |local| self.sizes[local]);
            (a - b).abs() > 1e-9 * (a.abs() + size)
        })
    }

    /// How much of the power into the component is stored, or `None` if this
    /// cannot be told, for the mean and for what oscillates. `check` looks for
    /// losses that are mistaken for storage.
    pub fn stored(
        &self,
        sample: &Sample,
        (power, waves): (f64, Waves),
        check: bool,
    ) -> Option<(f64, Waves)> {
        let half_difference = |pace: f64, steady: bool| {
            let [(ahead, one, _), (back, other, _)] =
                [self.power(sample, pace, steady)?, self.power(sample, -pace, steady)?];
            Some((f64::midpoint(ahead, -back), one.max(other)))
        };
        let (reversed, _, back) = self.power(sample, -1.0, false)?;
        if check {
            let (whole, size) = half_difference(1.0, true)?;
            let (half, _) = half_difference(0.5, true)?;
            // Powers below the smallest normal number are too coarse to compare.
            if (half - whole / 2.0).abs() > EXACT * size + f64::MIN_POSITIVE {
                return None;
            }
        }
        let kept = [0, 1].map(|h| [0, 1].map(|k| f64::midpoint(waves[h][k], -back[h][k])));
        Some((f64::midpoint(power, -reversed), kept))
    }

    /// The power into the component and the size of its parts, if it went
    /// through the same states at another pace: -1 is the opposite direction.
    /// `None` if that is impossible or ambiguous. If `steady`, speeds are
    /// constant.
    fn power(&self, sample: &Sample, pace: f64, steady: bool) -> Option<(f64, f64, Waves)> {
        let mut values: Vec<f64> = self.symbols.iter().map(|k| sample.values[*k]).collect();
        let run = |tape: &Tape, values: &[f64], fixed: &[f64]| {
            let inputs = Inputs {
                time: sample.time,
                symbols: values,
                parameters: sample.parameters,
                fixed,
                host: sample.host,
            };
            let (mut work, mut results) = (Vec::new(), Vec::new());
            tape.run(&inputs, &mut work, &mut results);
            results
        };
        let held = run(&self.conditions, &values, &[]);
        for (value, negated) in values.iter_mut().zip(&self.negated) {
            if *negated {
                *value *= pace;
            }
        }
        for turn in &self.turns {
            turn.change(&mut values, pace);
        }
        if steady {
            self.accelerations.iter().for_each(|symbol| values[*symbol] = 0.0);
        }
        let mut before = f64::INFINITY;
        for _ in 0..LIMIT {
            let errors = run(&self.residuals, &values, &held);
            let slopes = run(&self.slopes, &values, &held);
            let mut system = self.system(&values, &errors, &slopes)?;
            system.eliminate();
            let change = system.solution();
            let size = change.iter().fold(0.0_f64, |size, x| size.max(x.abs()));
            for (symbol, change) in self.free.iter().zip(&change) {
                values[*symbol] -= change * self.scale(*symbol, &values);
            }
            // Converged, or only rounding errors are left.
            if size <= 1e-13 || (size <= 1e-9 && size >= 0.5 * before) {
                let errors = run(&self.residuals, &values, &held);
                let solved = self.is_solved(&values, &errors, &slopes);
                return (solved && self.is_unique(&system, &values)).then(|| self.sum(&values));
            }
            before = size;
        }
        None
    }

    fn scale(&self, symbol: usize, values: &[f64]) -> f64 {
        // Must not depend on the iteration in a way that hides convergence.
        self.sizes[symbol].max(values[symbol].abs())
    }

    fn sum(&self, values: &[f64]) -> (f64, f64, Waves) {
        let powers = self.flows.iter().map(|flow| flow.power(values));
        let (sum, size) =
            powers.fold((0.0, 0.0), |(sum, size), power| (sum + power, size + power.abs()));
        (sum, size, offset::waves(&self.flows, &self.crossings, values))
    }

    /// The linearised equations with scaled rows and columns. `None` if
    /// something is not finite.
    fn system(&self, values: &[f64], errors: &[f64], slopes: &[f64]) -> Option<Linear> {
        let width = self.free.len();
        let mut rows = vec![vec![0.0; width + 1]; self.rows];
        for ((row, symbol), slope) in self.places.iter().zip(slopes) {
            if let Ok(column) = self.free.binary_search(symbol) {
                rows[*row][column] = slope * self.scale(*symbol, values);
            }
        }
        for (row, error) in rows.iter_mut().zip(errors) {
            let largest = row.iter().fold(0.0_f64, |most, x| most.max(x.abs()));
            row[width] = *error;
            if largest > 0.0 {
                for x in row {
                    *x /= largest;
                }
            }
        }
        let finite = rows.iter().flatten().all(|x| x.is_finite());
        finite.then_some(Linear { rows, width, pivots: Vec::new() })
    }

    /// Whether every equation holds, compared with the size of its terms.
    fn is_solved(&self, values: &[f64], errors: &[f64], slopes: &[f64]) -> bool {
        let mut sizes = vec![0.0; self.rows];
        for ((row, symbol), slope) in self.places.iter().zip(slopes) {
            sizes[*row] += slope.abs() * (values[*symbol].abs() + 1e-3 * self.sizes[*symbol]);
        }
        errors.iter().zip(sizes).all(|(error, size)| error.abs() <= EXACT * size)
    }

    /// Whether what the equations leave open makes no difference to the power.
    fn is_unique(&self, system: &Linear, values: &[f64]) -> bool {
        let mut slopes = vec![(0.0, 0.0); self.symbols.len()];
        for flow in &self.flows {
            for (symbol, other) in [(flow.through, flow.across), (flow.across, flow.through)] {
                let slope = flow.sign() * values[other];
                slopes[symbol].0 += slope;
                slopes[symbol].1 += slope.abs();
            }
        }
        system.directions().iter().all(|direction| {
            let (mut change, mut size) = (0.0, 0.0);
            for (symbol, part) in self.free.iter().zip(direction) {
                let part = part * self.scale(*symbol, values);
                change += slopes[*symbol].0 * part;
                size += slopes[*symbol].1 * part.abs();
            }
            f64::abs(change) <= EXACT * size
        })
    }
}

impl Flow {
    /// What the product of both variables counts for.
    pub fn sign(&self) -> f64 {
        let size = if self.alternates { 0.5 } else { 1.0 };
        if self.outward { -size } else { size }
    }

    /// The power that enters the component here.
    pub fn power(&self, values: &[f64]) -> f64 {
        self.sign() * values[self.through] * values[self.across]
    }
}

/// Linear equations, of which there may be too few or too many. Each row ends
/// with its right-hand side.
struct Linear {
    rows: Vec<Vec<f64>>,
    width: usize,
    /// The column that each of the first rows determines.
    pivots: Vec<usize>,
}

/// The largest coefficient of a row and its column; the last of equal ones.
fn largest(row: &[f64]) -> (f64, usize) {
    let sizes = row.iter().enumerate().map(|(column, x)| (x.abs(), column));
    sizes.fold((0.0, 0), |most, own| if own.0 >= most.0 { own } else { most })
}

impl Linear {
    /// Removes each determined unknown from all rows but one, the one with the
    /// largest coefficient of all first.
    ///
    /// Most coefficients of a large component are zero. Rows and columns
    /// without the present unknown therefore cost nothing, and only rows that
    /// changed are searched for their largest coefficient again.
    fn eliminate(&mut self) {
        let width = self.width;
        let mut most: Vec<(f64, usize)> =
            self.rows.iter().map(|row| largest(&row[..width])).collect();
        let mut greatest = 0.0_f64;
        let mut filled: Vec<(usize, f64)> = Vec::new();
        for step in 0..self.rows.len().min(width) {
            let open = most.iter().enumerate().skip(step);
            let Some((row, &(size, column))) = open.max_by(|a, b| a.1.0.total_cmp(&b.1.0)) else {
                return;
            };
            greatest = greatest.max(size);
            if size <= SINGULAR * greatest {
                return;
            }
            self.rows.swap(step, row);
            most.swap(step, row);
            let pivot = self.rows[step][column];
            self.rows[step].iter_mut().for_each(|x| *x /= pivot);
            filled.clear();
            let own = self.rows[step].iter().copied().enumerate();
            filled.extend(own.filter(|(_, x)| *x != 0.0));
            for (other, row) in self.rows.iter_mut().enumerate() {
                let factor = row[column];
                if other != step && factor != 0.0 {
                    for (k, y) in &filled {
                        row[*k] -= factor * y;
                    }
                    row[column] = 0.0;
                    if other > step {
                        most[other] = largest(&row[..width]);
                    }
                }
            }
            self.pivots.push(column);
        }
    }

    /// The solution in which everything left open is zero.
    fn solution(&self) -> Vec<f64> {
        let mut solution = vec![0.0; self.width];
        for (row, column) in self.rows.iter().zip(&self.pivots) {
            solution[*column] = row[self.width];
        }
        solution
    }

    /// Directions in which the unknowns can move without changing the
    /// equations.
    fn directions(&self) -> Vec<Vec<f64>> {
        let open = (0..self.width).filter(|column| !self.pivots.contains(column));
        open.map(|column| {
            let mut direction = vec![0.0; self.width];
            direction[column] = 1.0;
            for (row, pivot) in self.rows.iter().zip(&self.pivots) {
                direction[*pivot] = -row[column];
            }
            direction
        })
        .collect()
    }
}
