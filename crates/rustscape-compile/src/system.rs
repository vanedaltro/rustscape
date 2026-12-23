//! A system in one mode, ready to be solved.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use rustscape_ir::{Diagnostic, ExprId, Graph, Origin, Priority, Severity};

use crate::alias;
use crate::diagnose::{Problem, incidence};
use crate::reduce::{Index, Selection, generic_point};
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
}

/// Everything about a mode that does not depend on the choice of states.
#[derive(Debug)]
struct Analysis {
    base: Arc<Base>,
    settings: Settings,
    graph: Graph,
    symbols: Symbols,
    index: Index,
    eliminated: Vec<(SymbolId, ExprId)>,
    notes: Vec<Diagnostic>,
    /// Systems for the choices of states used so far.
    systems: Mutex<BTreeMap<Selection, Arc<System>>>,
}

/// The equations of a model in one mode, ordered for solving.
///
/// At each moment, given time and the states, solve [`System::blocks`] in
/// order and then compute [`System::eliminated`]. This gives every quantity of
/// the model, including the derivatives of the states.
#[derive(Clone)]
pub struct System {
    analysis: Arc<Analysis>,
    selection: Selection,
    graph: Graph,
    states: Vec<State>,
    equations: Vec<ExprId>,
    blocks: Vec<Block>,
    constraints: Vec<ExprId>,
}

/// Two systems are equal if they contain the same equations, states and
/// blocks.
impl PartialEq for System {
    fn eq(&self, other: &Self) -> bool {
        self.selection == other.selection
            && self.graph == other.graph
            && self.states == other.states
            && self.equations == other.equations
            && self.blocks == other.blocks
            && self.constraints == other.constraints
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
            .field("blocks", &self.blocks.len())
            .finish_non_exhaustive()
    }
}

/// Typical size of a base symbol.
fn nominal(base: &Base, symbols: &Symbols, id: SymbolId) -> f64 {
    let size = base.model.variables[symbols.get(id).variable.index()].nominal;
    if size.is_finite() && size > 0.0 { size } else { 1.0 }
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

/// Analyses the equations of one mode.
pub(crate) fn analyse(
    base: &Arc<Base>,
    mut graph: Graph,
    equations: &[Scalar],
    settings: Settings,
) -> Result<Arc<System>, Vec<Diagnostic>> {
    let mut symbols = base.symbols.clone();
    let model = &base.model;
    let flows = flows(model, &graph, &symbols, equations);
    let wanted = |id: SymbolId| {
        let variable = &model.variables[symbols.get(id).variable.index()];
        let initial = match variable.initial.map(|initial| initial.priority) {
            Some(Priority::High) => 4,
            Some(Priority::Low) => 2,
            None => 0,
        };
        initial + u8::from(base.symbols.next(id).is_some())
    };
    let keep: Vec<u8> = (0..symbols.list.len()).map(|i| wanted(SymbolId::new(i))).collect();
    let original = (graph.clone(), symbols.clone());
    let problem = Problem { model, graph: &original.0, symbols: &original.1, equations };
    let mut reduced = alias::eliminate(&mut graph, &mut symbols, equations, |id| keep[id.index()]);

    let positions_of = |list: &[Scalar]| -> Vec<usize> {
        equations
            .iter()
            .enumerate()
            .filter(|(_, e)| list.iter().any(|other| other.source == e.source))
            .map(|(row, _)| row)
            .collect()
    };
    let explain = |list: &[Scalar], contradiction: bool| {
        let messages = problem.structure();
        if messages.is_empty() {
            vec![problem.dependent(&positions_of(list), contradiction)]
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
    let structure = incidence(&graph, &symbols, &reduced.equations, &bases);
    let pairs = structure.matching();
    let missing = bases.len() - pairs.size();
    if pairs.size() < reduced.equations.len() || missing != reduced.redundant.len() {
        return Err(explain(&reduced.redundant, false));
    }
    if missing > 0 {
        let shared = share_open_flows(
            base,
            &mut graph,
            &symbols,
            &flows,
            &reduced,
            &bases,
            settings.share_flows,
        );
        let (added, note) = match shared {
            Some(Ok(result)) => result,
            Some(Err(error)) => return Err(vec![error]),
            None => return Err(explain(&reduced.redundant, false)),
        };
        notes.push(note);
        reduced.equations.extend(added);
    }

    let parameters: Vec<f64> = base.adjustable.iter().map(|(_, value)| *value).collect();
    let table = symbols.clone();
    let size = |id: SymbolId| nominal(base, &table, id);
    let index = Index::reduce(
        &mut graph,
        &mut symbols,
        &model.hosts,
        reduced.equations,
        &bases,
        &size,
        &parameters,
        &mut notes,
    )
    .map_err(|error| vec![error])?;

    let analysis = Arc::new(Analysis {
        base: Arc::clone(base),
        settings,
        graph,
        symbols,
        index,
        eliminated: reduced.eliminated,
        notes: without_repeats(notes),
        systems: Mutex::new(BTreeMap::new()),
    });
    if let Some(system) = first_system(&analysis, &keep, &parameters) {
        return system;
    }
    let rows: Vec<Scalar> =
        analysis.index.equations.iter().filter(|e| e.next.is_some()).map(|e| e.scalar).collect();
    Err(vec![problem.dependent(&positions_of(&rows), false)])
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
fn first_system(
    analysis: &Arc<Analysis>,
    keep: &[u8],
    parameters: &[f64],
) -> Option<Result<Arc<System>, Vec<Diagnostic>>> {
    let size = |id: SymbolId| nominal(&analysis.base, &analysis.symbols, id);
    // Prefer to integrate what the user gave an initial value for.
    let weight = |id: SymbolId| match keep[id.index()] {
        4.. => 0.01 * size(id),
        2.. => 0.1 * size(id),
        _ => size(id),
    };
    let values = generic_point(&analysis.symbols, &size);
    let point = Point { time: 0.1, symbols: &values, parameters, host: None };
    let choice = analysis.index.choose(&analysis.graph, &analysis.symbols, &point, &weight, 1e-12);
    choice.map(|(dummies, _)| analysis.system(Selection::Dummies(dummies)))
}

impl Analysis {
    /// The system for a choice of states, built on first use.
    fn system(self: &Arc<Self>, selection: Selection) -> Result<Arc<System>, Vec<Diagnostic>> {
        let mut systems = self.systems.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(system) = systems.get(&selection) {
            return Ok(Arc::clone(system));
        }
        let system = Arc::new(self.build(selection.clone())?);
        systems.insert(selection, Arc::clone(&system));
        Ok(system)
    }

    fn build(self: &Arc<Self>, selection: Selection) -> Result<System, Vec<Diagnostic>> {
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
            return Err(vec![Diagnostic::new(
                Severity::Error,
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
        Ok(System {
            analysis: Arc::clone(self),
            selection,
            graph,
            states,
            equations: used.iter().map(residual).collect(),
            blocks,
            constraints: constraints.iter().map(residual).collect(),
        })
    }
}

impl System {
    /// The graph that holds all expressions of this system.
    #[must_use]
    pub fn graph(&self) -> &Graph {
        &self.graph
    }

    /// Number of symbols; tables for [`Point::symbols`] have this length.
    #[must_use]
    pub fn symbol_count(&self) -> usize {
        self.analysis.symbols.list.len()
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
        &self.states
    }

    fn state_names(&self) -> Vec<String> {
        self.states.iter().map(|state| self.name(state.symbol)).collect()
    }

    /// All equations as residuals, including differentiated ones.
    #[must_use]
    pub fn equations(&self) -> &[ExprId] {
        &self.equations
    }

    /// Groups of unknowns in the order in which they can be solved.
    #[must_use]
    pub fn blocks(&self) -> &[Block] {
        &self.blocks
    }

    /// Residuals that must be brought back to zero after each step. Empty
    /// unless the states were chosen by [`Selection::Projection`].
    #[must_use]
    pub fn constraints(&self) -> &[ExprId] {
        &self.constraints
    }

    /// Unknowns removed by simplification and how to compute them.
    #[must_use]
    pub fn eliminated(&self) -> &[(SymbolId, ExprId)] {
        &self.analysis.eliminated
    }

    /// How the states were chosen.
    #[must_use]
    pub fn selection(&self) -> &Selection {
        &self.selection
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
        let analysis = &self.analysis;
        let (graph, symbols, index) = (&analysis.graph, &analysis.symbols, &analysis.index);
        let size = |id: SymbolId| nominal(&analysis.base, symbols, id);
        let tolerance = analysis.settings.pivot_tolerance;
        let best = index.choose(graph, symbols, point, &size, tolerance);
        let wanted = match (&self.selection, best) {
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
        let events = model.events.iter().filter_map(|event| match event.trigger {
            rustscape_ir::Trigger::BecomesTrue(_) => Some(event.origin.clone()),
            rustscape_ir::Trigger::Start => None,
        });
        let event = |origin: Origin| Entry { name: format!("event at {origin}"), origin };
        Statistics {
            variables: (0..self.symbol_count()).map(SymbolId::new).filter(own).map(entry).collect(),
            equations: base.equations.iter().filter_map(equation).collect(),
            states: self.states.iter().map(|state| entry(state.symbol)).collect(),
            loops: self
                .blocks
                .iter()
                .filter(|block| block.unknowns.len() > 1)
                .map(|block| block.unknowns.iter().map(|id| entry(*id)).collect())
                .collect(),
            conditions: events.map(event).chain(base.condition_entries()).collect(),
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
