//! Finds conditions that are about to change at the current moment.

use std::collections::{BTreeMap, HashMap, HashSet};

use rustscape_compile::{CompiledModel, SymbolKind};
use rustscape_ir::{
    BinaryOp, DEFAULT_SIZE_LIMIT, Diagnostic, ExprId, Graph, HostFunction, Model, Op, Origin,
    UnaryOp,
};
use rustscape_solve::{Moment, Simulator};

use crate::gradient::{Atom, atoms, gradients};
use crate::point::describe;
use crate::{Outcome, warning};

/// A quantity this close to its threshold is on it, relative to the size of the
/// variables it depends on.
const CLOSE: f64 = 1e-6;

/// Something that changes suddenly, with what must not be zero.
struct Edge {
    id: ExprId,
    distance: ExprId,
    /// The equation it is in, if it matters only where the equation changes
    /// with it.
    equation: Option<ExprId>,
    /// The equation it is in if it is a condition that promises to change only
    /// how the equation goes on, not its value.
    quiet: Option<ExprId>,
    owner: String,
    origin: Origin,
}

/// An expression whose conditions matter.
struct Root {
    id: ExprId,
    is_equation: bool,
    owner: String,
    origin: Origin,
}

/// Everything that decides how the model behaves now.
fn roots(run: &Simulator, moment: &Moment) -> Vec<Root> {
    let compiled = run.model();
    let (model, runtime) = (compiled.model(), compiled.runtime());
    let mut roots = Vec::new();
    for (id, source) in compiled.residuals().into_iter().zip(compiled.sources(moment.mode())) {
        let (owner, _, origin) = describe(run, source, &[]);
        roots.push(Root { id, is_equation: true, owner, origin });
    }
    let mut add = |id: ExprId, owner: String, origin: &Origin| {
        roots.push(Root { id, is_equation: false, owner, origin: origin.clone() });
    };
    for event in &runtime.events {
        for id in event.trigger.operands() {
            add(*id, "event".to_owned(), &event.origin);
        }
    }
    for (plan, chart) in runtime.charts.iter().zip(&model.charts) {
        let active = moment.values()[plan.active.index()];
        let name = &model.variables[chart.active.index()].name;
        for (transition, own) in plan.transitions.iter().zip(&chart.transitions) {
            if f64::from(u32::try_from(transition.from.index()).unwrap_or(u32::MAX)) == active {
                add(transition.condition, name.clone(), &own.origin);
            }
        }
    }
    for integral in &runtime.integrals {
        if let Some(reset) = integral.reset {
            add(reset, compiled.name(integral.output), &integral.origin);
        }
    }
    roots
}

/// What is zero where an operation changes suddenly, and whether that is a jump
/// between branches.
fn distance(graph: &mut Graph, id: ExprId) -> Option<(ExprId, bool)> {
    use BinaryOp::{Divide, Equal, Greater, GreaterEqual, Less, LessEqual, NotEqual, Subtract};
    let whole = |graph: &mut Graph, a: ExprId| {
        // The distance to the nearest whole number, up to its sign.
        let half = graph.constant(0.5);
        let up = graph.binary(BinaryOp::Add, a, half);
        let nearest = graph.unary(UnaryOp::Floor, up);
        graph.binary(Subtract, a, nearest)
    };
    match *graph.op(id) {
        Op::Binary(Less | LessEqual | Greater | GreaterEqual | Equal | NotEqual, a, b) => {
            Some((graph.binary(Subtract, a, b), true))
        }
        Op::Binary(BinaryOp::Minimum | BinaryOp::Maximum, a, b) => {
            Some((graph.binary(Subtract, a, b), false))
        }
        Op::Binary(BinaryOp::Modulo, a, b) => {
            let quotient = graph.binary(Divide, a, b);
            Some((whole(graph, quotient), false))
        }
        Op::Unary(UnaryOp::Abs | UnaryOp::Sign, a) => Some((a, false)),
        Op::Unary(UnaryOp::Floor | UnaryOp::Ceil, a) => Some((whole(graph, a), false)),
        _ => None,
    }
}

/// Collects what can change suddenly in the branches that are active.
fn edges(graph: &mut Graph, roots: &[Root], values: &HashMap<ExprId, f64>) -> Vec<Edge> {
    let mut found = Vec::new();
    for root in roots {
        // Several equations can share an expression, and a kink that does not
        // matter in one of them may matter in another.
        let mut seen = HashSet::new();
        let mut pending = vec![(root.id, false)];
        while let Some((id, quiet)) = pending.pop() {
            if !seen.insert(id) {
                continue;
            }
            if let Op::Select(condition, yes, no) = *graph.op(id) {
                let chosen = values.get(&condition).is_some_and(|value| *value != 0.0);
                pending.extend([(if chosen { yes } else { no }, false), (condition, false)]);
                continue;
            }
            let inside = quiet || matches!(graph.op(id), Op::Unary(UnaryOp::Quiet, _));
            pending.extend(graph.op(id).operands().iter().map(|part| (*part, inside)));
            let Some((distance, is_jump)) = distance(graph, id) else { continue };
            if !is_jump && !root.is_equation {
                continue;
            }
            found.push(Edge {
                id,
                distance,
                equation: (!is_jump).then_some(root.id),
                quiet: (is_jump && quiet && root.is_equation).then_some(root.id),
                owner: root.owner.clone(),
                origin: root.origin.clone(),
            });
        }
    }
    found
}

/// A model whose expressions are those of the compiled one, to write them as
/// text.
fn printable(compiled: &CompiledModel) -> Model {
    let model = compiled.model();
    let mut result = model.clone();
    result.graph = compiled.graph().clone();
    let symbols = (0..compiled.symbol_count()).map(|k| compiled.symbol_at(k));
    result.variables = symbols
        .map(|id| {
            let own = &model.variables[compiled.symbol_info(id).variable.index()];
            rustscape_ir::Variable { name: compiled.name(id), ..own.clone() }
        })
        .collect();
    let adjustable = compiled.adjustable().iter().filter_map(|(name, _)| model.parameter(name));
    result.parameters = adjustable.map(|id| model.parameters[id.index()].clone()).collect();
    result
}

/// Whether an equation has the same slopes on both sides of a condition, so that
/// a linear model holds on both.
fn is_smooth(
    moment: &Moment,
    graph: &mut Graph,
    (equation, condition): (ExprId, ExprId),
    hosts: &[HostFunction],
) -> Outcome<bool> {
    let now = moment.evaluate(graph, &[condition])[0];
    let other = graph.constant(if now == 0.0 { 1.0 } else { 0.0 });
    let turned = graph.rewrite(&[equation], |_, _, id| (id == condition).then_some(other))[0];
    let found =
        gradients(moment, graph, &[equation, turned], hosts, |a| matches!(a, Atom::Symbol(_)))?;
    let [own, other] = [0, 1].map(|k| found.slopes[k].iter().copied().collect::<BTreeMap<_, _>>());
    let largest = own.values().fold(0.0_f64, |most, slope| most.max(slope.abs()));
    let same = |atom: &Atom| {
        let (a, b) = (own.get(atom), other.get(atom));
        let (a, b) = (a.map_or(0.0, |a| *a), b.map_or(0.0, |b| *b));
        (a - b).abs() <= CLOSE * largest
    };
    Ok(own.keys().chain(other.keys()).all(same))
}

/// Warns about each condition that lies on its threshold now.
pub(crate) fn boundaries(run: &Simulator, moment: &Moment) -> Outcome<Vec<Diagnostic>> {
    let compiled = run.model();
    let mut graph = compiled.graph().clone();
    let roots = roots(run, moment);
    let ids: Vec<ExprId> = roots.iter().map(|root| root.id).collect();
    let conditions: Vec<ExprId> = graph
        .reachable(&ids)
        .into_iter()
        .filter_map(|id| match graph.op(id) {
            Op::Select(condition, ..) => Some(*condition),
            _ => None,
        })
        .collect();
    let truth = moment.evaluate(&graph, &conditions);
    let truth: HashMap<ExprId, f64> = conditions.into_iter().zip(truth).collect();
    let mut edges = edges(&mut graph, &roots, &truth);
    // Conditions on time and on discrete variables are not a property of the
    // point.
    edges.retain(|edge| {
        atoms(&graph, &[edge.distance]).iter().any(|(atom, _)| match atom {
            Atom::Symbol(k) => {
                compiled.symbol_info(compiled.symbol_at(*k)).kind != SymbolKind::Discrete
            }
            Atom::Parameter(_) => false,
        })
    });
    if edges.is_empty() {
        return Ok(Vec::new());
    }

    let hosts = &compiled.model().hosts;
    let distances: Vec<ExprId> = edges.iter().map(|edge| edge.distance).collect();
    let found = gradients(moment, &graph, &distances, hosts, |a| matches!(a, Atom::Symbol(_)))?;
    let mut warnings = Vec::new();
    let mut text = None;
    let mut known = HashSet::new();
    for ((edge, value), slopes) in edges.iter().zip(&found.values).zip(&found.slopes) {
        let size: f64 = slopes
            .iter()
            .map(|(atom, slope)| match atom {
                Atom::Symbol(k) => {
                    let typical = compiled.scaling(compiled.symbol_at(*k)).0;
                    slope.abs() * (moment.values()[*k].abs() + typical)
                }
                Atom::Parameter(_) => 0.0,
            })
            .sum();
        if value.abs() > CLOSE * size || value.is_nan() {
            continue;
        }
        if let Some(equation) = edge.equation {
            let slope = graph.differentiate(equation, edge.id, hosts, DEFAULT_SIZE_LIMIT);
            let slope = slope.map_err(|error| vec![error])?.expression;
            let matters = slope.map(|slope| moment.evaluate(&graph, &[slope])[0]);
            if matters.is_none_or(|slope| slope == 0.0) {
                continue;
            }
        }
        if let Some(equation) = edge.quiet
            && is_smooth(moment, &mut graph, (equation, edge.id), hosts)?
        {
            continue;
        }
        let model = text.get_or_insert_with(|| printable(compiled));
        let name = model.expression_text(edge.id).unwrap_or_else(|| "a long condition".to_owned());
        if !known.insert(name.clone()) {
            continue;
        }
        warnings.push(
            warning(format!("the point lies on a switching threshold: `{name}`"))
                .at(&edge.origin, format!("`{}` switches here", edge.owner))
                .help("the result describes only the side that is active now"),
        );
    }
    Ok(warnings)
}
