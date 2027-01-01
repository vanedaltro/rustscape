//! A system in one mode, ready to be solved.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use rustscape_ir::{Diagnostic, Equation, ExprId, Graph, Origin, Priority};

use crate::alias;
use crate::diagnose::{Problem, incidence};
use crate::fold::simplify;
use crate::hidden;
use crate::reduce::{Index, Selection, Typical, generic_point};
use crate::scalar::{Base, Point, Scalar, Symbol, SymbolId, SymbolKind, Symbols};
use crate::share::{Open, flows};
use crate::statistics::{Entry, Statistics};
use crate::structure::Incidence;
use crate::tear::{Block, Loop, positions};

/// Another choice of states must be this much better to be worth a restart.
const CLEARLY_BETTER: f64 = 0.3;

/// A quantity that is integrated.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct State {
    /// The integrated quantity.
    pub symbol: SymbolId,
    /// Its time derivative, which is another state or computed by a block.
    pub derivative: SymbolId,
}

/// Limits and choices that apply to every mode.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Settings {
    pub tearing: bool,
    pub share_flows: bool,
    pub pivot_tolerance: f64,
    /// Whether the model has more than one mode.
    pub switches: bool,
}

/// Everything about a mode that does not depend on the choice of states.
#[derive(Debug)]
struct Analysis {
    base: Arc<Base>,
    settings: Settings,
    graph: Graph,
    symbols: Symbols,
    index: Index,
    /// Whether the best choice of states depends on nothing but parameters.
    fixed_choice: bool,
    eliminated: Vec<(SymbolId, ExprId)>,
    notes: Vec<Diagnostic>,
    /// Systems for the choices of states used so far.
    systems: Mutex<BTreeMap<Selection, Known>>,
}

/// A system that was built before. Its analysis knows it only weakly, because
/// the system owns the analysis.
#[derive(Debug)]
struct Known {
    content: Arc<Content>,
    /// The same object as long as anything uses it.
    system: Weak<System>,
}

/// The equations of a model in one mode, ordered for solving.
///
/// At each moment, given time and the states, solve [`System::blocks`] in
/// order and then compute [`System::eliminated`]. This gives every quantity of
/// the model, including the derivatives of the states.
#[derive(Clone)]
pub struct System {
    analysis: Arc<Analysis>,
    content: Arc<Content>,
}

/// What depends on the choice of states.
#[derive(Debug)]
struct Content {
    selection: Selection,
    graph: Graph,
    states: Vec<State>,
    unknowns: Vec<SymbolId>,
    equations: Vec<ExprId>,
    /// The model equation behind each equation.
    sources: Vec<Option<usize>>,
    blocks: Vec<Block>,
    constraints: Vec<ExprId>,
    /// The parameters for which this choice of states was found to be good, if it
    /// depends on nothing else.
    settled: Mutex<Option<Vec<f64>>>,
}

/// Two systems are equal if they contain the same equations, states and
/// blocks.
impl PartialEq for System {
    fn eq(&self, other: &Self) -> bool {
        let (own, foreign) = (&self.content, &other.content);
        own.selection == foreign.selection
            && own.graph == foreign.graph
            && own.states == foreign.states
            && own.equations == foreign.equations
            && own.blocks == foreign.blocks
            && own.constraints == foreign.constraints
            && self.eliminated() == other.eliminated()
            && self.analysis.symbols == other.analysis.symbols
            && self.analysis.notes == other.analysis.notes
    }
}

impl fmt::Debug for System {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("System")
            .field("model", &self.analysis.base.model.name)
            .field("states", &self.state_names())
            .field("blocks", &self.content.blocks.len())
            .finish_non_exhaustive()
    }
}

/// Typical size of a base symbol.
fn nominal(base: &Base, symbols: &Symbols, id: SymbolId) -> f64 {
    base.model.variables[symbols.get(id).variable.index()].nominal.unwrap_or(1.0)
}

/// Equations that decide the flows left open by redundant equations, and a
/// note about them. `None` if something other than flows is open, an error if
/// deciding is not `allowed`.
fn share_open_flows(
    base: &Base,
    graph: &mut Graph,
    symbols: &Symbols,
    flows: &BTreeSet<SymbolId>,
    reduced: &alias::Reduced,
    bases: &[SymbolId],
    allowed: bool,
) -> Option<Result<(Vec<Scalar>, Diagnostic), Diagnostic>> {
    let structure = incidence(graph, symbols, &reduced.equations, bases);
    let pairs = structure.matching();
    let transposed = structure.transpose();
    let (mut rows, mut columns) = (BTreeSet::new(), BTreeSet::new());
    for column in (0..bases.len()).filter(|c| pairs.columns[*c].is_none()) {
        let (more_columns, more_rows) = transposed.alternating(&pairs.rows, column);
        rows.extend(more_rows);
        columns.extend(more_columns);
    }
    let open = Open {
        model: &base.model,
        equations: &reduced.equations,
        eliminated: &reduced.eliminated,
        rows: rows.into_iter().collect(),
        unknowns: columns.into_iter().map(|c| bases[c]).collect(),
    };
    let (added, shared) = open.share(graph, symbols, flows)?;
    let message = open.describe(symbols, &shared, allowed);
    Some(if allowed { Ok((added, message)) } else { Err(message) })
}

/// Derivatives that results or events depend on although the remaining
/// equations may not contain them.
fn demanded(
    base: &Base,
    graph: &Graph,
    symbols: &Symbols,
    equations: &[Scalar],
    original: &Graph,
    reduced: &alias::Reduced,
) -> Vec<SymbolId> {
    let mut used: BTreeSet<SymbolId> = base
        .runtime
        .expressions()
        .into_iter()
        .flat_map(|root| symbols.unknowns(&base.graph, root))
        .collect();
    used.extend(equations.iter().flat_map(|e| symbols.unknowns(original, e.residual)));
    let definitions = reduced
        .eliminated
        .iter()
        .filter(|(id, _)| symbols.get(*id).order == 0 || used.contains(id))
        .flat_map(|(_, definition)| symbols.unknowns(graph, *definition));
    let removed: BTreeSet<SymbolId> = reduced.eliminated.iter().map(|(id, _)| *id).collect();
    let runtime = base.runtime.expressions();
    let own = runtime.into_iter().flat_map(|root| symbols.unknowns(&base.graph, root));
    let wanted: BTreeSet<SymbolId> = definitions
        .chain(own)
        .filter(|id| symbols.get(*id).order > 0 && !removed.contains(id))
        .collect();
    wanted.into_iter().collect()
}

/// How much each symbol is wanted as a remaining unknown.
fn ranks(base: &Base) -> Vec<u8> {
    let integrals: BTreeSet<SymbolId> =
        base.runtime.integrals.iter().map(|integral| integral.output).collect();
    let rank = |id: SymbolId| {
        // A reset must be able to set the integral itself.
        if integrals.contains(&id) {
            return alias::ALWAYS;
        }
        let variable = &base.model.variables[base.symbols.get(id).variable.index()];
        let initial = match variable.initial.map(|initial| initial.priority) {
            Some(Priority::High) => 4,
            Some(Priority::Low) => 2,
            Some(Priority::None) | None => 0,
        };
        initial + u8::from(base.symbols.next(id).is_some())
    };
    (0..base.symbols.list.len()).map(|i| rank(SymbolId::new(i))).collect()
}

/// Positions of the equations that share a source with those in a list.
fn positions_of(equations: &[Scalar], list: &[Scalar]) -> Vec<usize> {
    equations
        .iter()
        .enumerate()
        .filter(|(_, e)| list.iter().any(|other| other.source == e.source))
        .map(|(row, _)| row)
        .collect()
}

/// Equations without those that only name a multiple of another unknown.
pub(crate) struct Simplified {
    pub reduced: alias::Reduced,
    /// The remaining unknowns, not differentiated.
    pub bases: Vec<SymbolId>,
    pub notes: Vec<Diagnostic>,
}

/// Removes simple equations and checks that the others can determine the
/// remaining unknowns. `problem` describes the equations as they were. For
/// `integrate` and `switches` see [`alias::eliminate`].
pub(crate) fn simplify_equations(
    base: &Base,
    graph: &mut Graph,
    symbols: &mut Symbols,
    problem: &Problem,
    share_flows: bool,
    integrate: bool,
    switches: bool,
) -> Result<Simplified, Vec<Diagnostic>> {
    let (model, equations) = (&base.model, problem.equations);
    let flows = flows(model, graph, symbols, equations);
    let keep = ranks(base);
    let mut reduced = alias::eliminate(
        graph,
        symbols,
        equations,
        &model.hosts,
        |id| keep[id.index()],
        integrate,
        switches,
    );
    let explain = |list: &[Scalar], contradiction: bool| {
        let messages = problem.structure();
        if messages.is_empty() {
            vec![problem.dependent(&positions_of(equations, list), contradiction)]
        } else {
            messages
        }
    };
    if !reduced.conflicts.is_empty() {
        return Err(explain(&reduced.conflicts, true));
    }

    let removed: BTreeSet<SymbolId> =
        reduced.eliminated.iter().map(|(id, _)| symbols.base(*id)).collect();
    let bases: Vec<SymbolId> = (0..symbols.list.len())
        .map(SymbolId::new)
        .filter(|id| {
            let Symbol { kind, order, .. } = symbols.get(*id);
            kind == SymbolKind::Unknown && order == 0 && !removed.contains(id)
        })
        .collect();
    let mut notes = Vec::new();
    let structure = incidence(graph, symbols, &reduced.equations, &bases);
    let pairs = structure.matching();
    let missing = bases.len() - pairs.size();
    if pairs.size() < reduced.equations.len() || missing != reduced.redundant.len() {
        let mut errors = explain(&reduced.redundant, false);
        // Nothing repeats others in this form, but a factor of zero took an
        // unknown out of an equation, so that this only speaks about the rest.
        if reduced.redundant.is_empty() && problem.structure().is_empty() {
            let open = (0..bases.len()).filter(|column| pairs.columns[*column].is_none());
            let transposed = structure.transpose();
            let open: BTreeSet<usize> =
                open.flat_map(|column| transposed.alternating(&pairs.rows, column).0).collect();
            let open: Vec<SymbolId> = open.into_iter().map(|column| bases[column]).collect();
            let surplus = (0..reduced.equations.len()).filter(|row| pairs.rows[*row].is_none());
            let rows: BTreeSet<usize> =
                surplus.flat_map(|row| structure.alternating(&pairs.columns, row).0).collect();
            let rows: Vec<Scalar> = rows.into_iter().map(|row| reduced.equations[row]).collect();
            errors = vec![problem.undetermined(&positions_of(equations, &rows), &open)];
        }
        return Err(errors);
    }
    if missing > 0 {
        let shared = share_open_flows(base, graph, symbols, &flows, &reduced, &bases, share_flows);
        let (added, note) = match shared {
            Some(Ok(result)) => result,
            Some(Err(error)) => return Err(vec![error]),
            None => return Err(explain(&reduced.redundant, false)),
        };
        notes.push(note);
        reduced.equations.extend(added);
    }
    if !integrate {
        let mut exposed = reduced.equations.clone();
        if hidden::expose(graph, symbols, &mut exposed)
            && incidence(graph, symbols, &exposed, &bases).matching().size() == bases.len()
        {
            reduced.equations = exposed;
        }
    }
    Ok(Simplified { reduced, bases, notes })
}

/// Analyses the equations of one mode.
pub(crate) fn analyse(
    base: &Arc<Base>,
    mut graph: Graph,
    equations: &[Scalar],
    settings: Settings,
) -> Result<Arc<System>, Vec<Diagnostic>> {
    let mut symbols = base.symbols.clone();
    let model = &base.model;
    let original = (graph.clone(), symbols.clone());
    let problem = Problem { model, graph: &original.0, symbols: &original.1, equations };
    let Simplified { reduced, bases, mut notes } = simplify_equations(
        base,
        &mut graph,
        &mut symbols,
        &problem,
        settings.share_flows,
        false,
        settings.switches,
    )?;

    let demanded = demanded(base, &graph, &symbols, equations, &original.0, &reduced);
    let parameters: Vec<f64> = base.adjustable.iter().map(|(_, value)| *value).collect();
    let table = symbols.clone();
    let size = |id: SymbolId| nominal(base, &table, id);
    let mut index = Index::reduce(
        &mut graph,
        &mut symbols,
        &model.hosts,
        reduced.equations,
        &bases,
        &demanded,
        &size,
        &parameters,
        &mut notes,
    )
    .map_err(|error| vec![error])?;
    let choice = first_choice(base, &graph, &symbols, &index, &parameters).or_else(|| {
        index.accept_small();
        first_choice(base, &graph, &symbols, &index, &parameters)
    });

    let analysis = Arc::new(Analysis {
        base: Arc::clone(base),
        settings,
        symbols,
        fixed_choice: index.slopes_are_fixed(&graph),
        graph,
        index,
        eliminated: reduced.eliminated,
        notes: without_repeats(notes),
        systems: Mutex::new(BTreeMap::new()),
    });
    if let Some(dummies) = choice {
        return analysis.system(Selection::Dummies(dummies));
    }
    let rows: Vec<Scalar> =
        analysis.index.equations.iter().filter(|e| e.next.is_some()).map(|e| e.scalar).collect();
    Err(vec![problem.dependent(&positions_of(equations, &rows), false)])
}

fn without_repeats(notes: Vec<Diagnostic>) -> Vec<Diagnostic> {
    let mut unique: Vec<Diagnostic> = Vec::new();
    for note in notes {
        if !unique.contains(&note) {
            unique.push(note);
        }
    }
    unique
}

/// Chooses states without knowing any values. `None` if the constraints
/// between states depend on each other everywhere.
fn first_choice(
    base: &Base,
    graph: &Graph,
    symbols: &Symbols,
    index: &Index,
    parameters: &[f64],
) -> Option<BTreeSet<SymbolId>> {
    let keep = ranks(base);
    let size = |id: SymbolId| nominal(base, symbols, id);
    // Prefer to integrate what the user gave an initial value for.
    let weight = |id: SymbolId| match keep[id.index()] {
        4.. => 0.01 * size(id),
        2.. => 0.1 * size(id),
        _ => size(id),
    };
    let values = generic_point(symbols, &size);
    let point = Typical(Point { time: 0.1, symbols: &values, parameters, host: None });
    index.choose(graph, symbols, &point, &weight, 1e-12).map(|(dummies, _)| dummies)
}

impl Analysis {
    /// The system for a choice of states, built on first use.
    fn system(self: &Arc<Self>, selection: Selection) -> Result<Arc<System>, Vec<Diagnostic>> {
        let mut systems = self.systems.lock().unwrap_or_else(PoisonError::into_inner);
        let known = systems.get(&selection);
        if let Some(system) = known.and_then(|known| known.system.upgrade()) {
            return Ok(system);
        }
        let content = match known {
            Some(known) => Arc::clone(&known.content),
            None => Arc::new(self.build(selection.clone())?),
        };
        let system = System { analysis: Arc::clone(self), content: Arc::clone(&content) };
        let system = Arc::new(system);
        systems.insert(selection, Known { content, system: Arc::downgrade(&system) });
        Ok(system)
    }

    fn build(&self, selection: Selection) -> Result<Content, Vec<Diagnostic>> {
        let symbols = &self.symbols;
        let mut states = Vec::new();
        let mut unknowns = Vec::new();
        for &top in &self.index.highest {
            let mut symbol = symbols.base(top);
            while symbol != top {
                let Some(derivative) = symbols.next(symbol) else { break };
                let integrated = match &selection {
                    Selection::Dummies(dummies) => !dummies.contains(&derivative),
                    Selection::Projection => true,
                };
                if integrated {
                    states.push(State { symbol, derivative });
                } else {
                    unknowns.push(symbol);
                }
                symbol = derivative;
            }
            unknowns.push(top);
        }
        let all = &self.index.equations;
        let (used, constraints): (Vec<usize>, Vec<usize>) = match selection {
            Selection::Dummies(_) => ((0..all.len()).collect(), Vec::new()),
            Selection::Projection => (0..all.len()).partition(|e| all[*e].next.is_none()),
        };
        let position = positions(&unknowns);
        let rows = used
            .iter()
            .map(|e| all[*e].unknowns.iter().filter_map(|u| position.get(u).copied()).collect())
            .collect();
        let structure = Incidence { rows, columns: unknowns.len() };
        let pairs = structure.matching();
        if pairs.size() < used.len() || used.len() != unknowns.len() {
            return Err(vec![Diagnostic::error(
                "unsolvable",
                "no set of states determines all other quantities of this model",
            )]);
        }
        let mut graph = self.graph.clone();
        let mut blocks = Vec::new();
        for rows in structure.blocks(&pairs) {
            let mut columns: Vec<usize> = rows.iter().filter_map(|row| pairs.rows[*row]).collect();
            columns.sort_unstable();
            let local: HashMap<usize, usize> =
                columns.iter().enumerate().map(|(i, c)| (*c, i)).collect();
            let block = Loop {
                hosts: &self.base.model.hosts,
                equations: &rows,
                residuals: rows.iter().map(|row| all[used[*row]].scalar.residual).collect(),
                unknowns: columns.iter().map(|c| unknowns[*c]).collect(),
                incidence: rows
                    .iter()
                    .map(|row| {
                        structure.rows[*row].iter().filter_map(|c| local.get(c).copied()).collect()
                    })
                    .collect(),
            };
            blocks.push(block.into_block(&mut graph, self.settings.tearing));
        }
        let residual = |e: &usize| all[*e].scalar.residual;
        Ok(Content {
            selection,
            graph,
            states,
            unknowns,
            sources: used.iter().map(|e| all[*e].scalar.source).collect(),
            equations: used.iter().map(residual).collect(),
            blocks,
            constraints: constraints.iter().map(residual).collect(),
            settled: Mutex::new(None),
        })
    }
}

impl System {
    /// The graph that holds all expressions of this system.
    #[must_use]
    pub fn graph(&self) -> &Graph {
        &self.content.graph
    }

    /// Number of symbols; tables for [`Point::symbols`] have this length.
    #[must_use]
    pub fn symbol_count(&self) -> usize {
        self.analysis.symbols.list.len()
    }

    /// The symbol at a position in [`Point::symbols`].
    ///
    /// # Panics
    ///
    /// Panics if there is no such symbol.
    #[must_use]
    pub fn symbol_at(&self, position: usize) -> SymbolId {
        assert!(position < self.symbol_count(), "no symbol at this position");
        SymbolId::new(position)
    }

    /// What a symbol stands for.
    #[must_use]
    pub fn symbol(&self, id: SymbolId) -> Symbol {
        self.analysis.symbols.get(id)
    }

    /// The name of a symbol, such as `r.i` or `der(x)`.
    #[must_use]
    pub fn name(&self, id: SymbolId) -> String {
        self.analysis.symbols.name(&self.analysis.base.model, id)
    }

    /// The time derivative of a symbol, if the system uses it.
    #[must_use]
    pub fn derivative(&self, id: SymbolId) -> Option<SymbolId> {
        self.analysis.symbols.next(id)
    }

    /// The quantities to integrate.
    #[must_use]
    pub fn states(&self) -> &[State] {
        &self.content.states
    }

    /// The quantities to solve for once the states are known; as many as there
    /// are equations.
    #[must_use]
    pub fn unknowns(&self) -> &[SymbolId] {
        &self.content.unknowns
    }

    /// The model equation behind one of [`System::equations`], or `None` if
    /// the compiler added it.
    #[must_use]
    pub fn source(&self, equation: usize) -> Option<&Equation> {
        self.content.sources[equation].map(|source| &self.analysis.base.model.equations[source])
    }

    /// The model equations that were differentiated, and how many times. A
    /// constraint on positions needs two times. The equation is `None` if the
    /// compiler added it.
    pub fn differentiated(&self) -> impl Iterator<Item = (Option<&Equation>, u32)> {
        let all = self.analysis.index.equations.iter().filter(|equation| equation.order > 0);
        let model = &self.analysis.base.model;
        all.map(|e| (e.scalar.source.map(|source| &model.equations[source]), e.order))
    }

    /// Whether states may have to be chosen again while the model runs.
    #[must_use]
    pub fn has_choice(&self) -> bool {
        self.analysis.index.has_constraints()
    }

    pub(crate) fn constraint_slopes_vary(&self) -> bool {
        self.analysis.index.slopes_vary(&self.analysis.graph)
    }

    /// Copies expressions from the graph of the compiled model to a copy of
    /// the graph of this system, in terms of its states and unknowns.
    #[must_use]
    pub fn express(&self, roots: &[ExprId]) -> (Graph, Vec<ExprId>) {
        let mut graph = self.content.graph.clone();
        let roots = self.express_in(&mut graph, roots);
        (graph, roots)
    }

    /// Like [`System::express`], but adds to a copy that was made before, whose
    /// expressions keep their numbers.
    pub fn express_in(&self, graph: &mut Graph, roots: &[ExprId]) -> Vec<ExprId> {
        let eliminated: HashMap<SymbolId, ExprId> = self.eliminated().iter().copied().collect();
        graph.rewrite_from(&self.analysis.base.graph, roots, |graph, op, _| {
            SymbolId::of(op)
                .and_then(|id| eliminated.get(&id).copied())
                .or_else(|| simplify(graph, op))
        })
    }

    fn state_names(&self) -> Vec<String> {
        self.content.states.iter().map(|state| self.name(state.symbol)).collect()
    }

    /// All equations as residuals, including differentiated ones.
    #[must_use]
    pub fn equations(&self) -> &[ExprId] {
        &self.content.equations
    }

    /// Groups of unknowns in the order in which they can be solved.
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.content.blocks
    }

    /// Residuals that must be brought back to zero after each step. Empty
    /// unless the states were chosen by [`Selection::Projection`].
    #[must_use]
    pub fn constraints(&self) -> &[ExprId] {
        &self.content.constraints
    }

    /// Unknowns removed by simplification and how to compute them.
    #[must_use]
    pub fn eliminated(&self) -> &[(SymbolId, ExprId)] {
        &self.analysis.eliminated
    }

    /// How the states were chosen.
    #[must_use]
    pub fn selection(&self) -> &Selection {
        &self.content.selection
    }

    /// Things the user should know, such as flows that were shared.
    #[must_use]
    pub fn notes(&self) -> &[Diagnostic] {
        &self.analysis.notes
    }

    /// Checks the choice of states at a point. Returns another system if a
    /// clearly better choice exists; its symbols are the same.
    ///
    /// # Errors
    ///
    /// Fails if the new choice does not determine all quantities.
    pub fn reselect(&self, point: &Point) -> Result<Option<Arc<Self>>, Vec<Diagnostic>> {
        if !self.analysis.fixed_choice {
            return self.choose_again(point);
        }
        // In a large network, this takes longer than a step.
        let same = |known: &Vec<f64>| {
            let bits = known.iter().zip(point.parameters).all(|(a, b)| a.to_bits() == b.to_bits());
            bits && known.len() == point.parameters.len()
        };
        let settled = &self.content.settled;
        if settled.lock().unwrap_or_else(PoisonError::into_inner).as_ref().is_some_and(same) {
            return Ok(None);
        }
        let better = self.choose_again(point)?;
        if better.is_none() {
            *settled.lock().unwrap_or_else(PoisonError::into_inner) =
                Some(point.parameters.to_vec());
        }
        Ok(better)
    }

    fn choose_again(&self, point: &Point) -> Result<Option<Arc<Self>>, Vec<Diagnostic>> {
        let analysis = &self.analysis;
        let (graph, symbols, index) = (&analysis.graph, &analysis.symbols, &analysis.index);
        let size = |id: SymbolId| nominal(&analysis.base, symbols, id);
        let tolerance = analysis.settings.pivot_tolerance;
        let best = index.choose(graph, symbols, point, &size, tolerance);
        let wanted = match (&self.content.selection, best) {
            (Selection::Projection, None) => return Ok(None),
            (_, None) => Selection::Projection,
            // Leave the singular region properly before trusting pivots again.
            (Selection::Projection, Some((_, quality))) if quality < 2.0 * tolerance => {
                return Ok(None);
            }
            (Selection::Projection, Some((dummies, _))) => Selection::Dummies(dummies),
            (Selection::Dummies(current), Some((dummies, quality))) => {
                let now = index.quality(graph, symbols, point, &size, current);
                if *current == dummies || now >= CLEARLY_BETTER * quality {
                    return Ok(None);
                }
                Selection::Dummies(dummies)
            }
        };
        analysis.system(wanted).map(Some)
    }

    /// Describes the size of the system and where each part comes from.
    #[must_use]
    pub fn statistics(&self) -> Statistics {
        let base = &self.analysis.base;
        let model = &base.model;
        let entry = |id: SymbolId| Entry {
            name: self.name(id),
            origin: model.variables[self.symbol(id).variable.index()].origin.clone(),
        };
        let own = |id: &SymbolId| {
            let Symbol { kind, order, .. } = self.symbol(*id);
            kind == SymbolKind::Unknown && order == 0
        };
        let equation = |scalar: &Scalar| {
            let source = &model.equations[scalar.source?];
            let owner = if source.owner.is_empty() { &model.name } else { &source.owner };
            Some(Entry { name: owner.clone(), origin: source.origin.clone() })
        };
        let events = model.events.iter().filter(|event| !event.trigger.operands().is_empty());
        let events = events.map(|event| event.origin.clone());
        let transitions = model.charts.iter().flat_map(|chart| {
            let name = &model.variables[chart.active.index()].name;
            chart.transitions.iter().map(move |transition| Entry {
                name: format!("{} in {name}", chart.transition_text(transition)),
                origin: transition.origin.clone(),
            })
        });
        let event = |origin: Origin| Entry { name: format!("event at {origin}"), origin };
        Statistics {
            variables: (0..self.symbol_count()).map(SymbolId::new).filter(own).map(entry).collect(),
            equations: base.equations.iter().filter_map(equation).collect(),
            states: self.content.states.iter().map(|state| entry(state.symbol)).collect(),
            loops: self
                .content
                .blocks
                .iter()
                .filter(|block| block.unknowns.len() > 1)
                .map(|block| block.unknowns.iter().map(|id| entry(*id)).collect())
                .collect(),
            conditions: events
                .map(event)
                .chain(transitions)
                .chain(base.condition_entries())
                .collect(),
            eliminated: self
                .eliminated()
                .iter()
                .map(|(id, _)| *id)
                .filter(own)
                .map(entry)
                .collect(),
        }
    }
}
