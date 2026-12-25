//! Paramsets: named sets of values for the parameters of a module.

use rustscape_ir::Diagnostic;

use super::instance::{Given, Target};
use super::module::VariableId;
use super::net::heads;
use super::session::Session;
use super::structure::{Item, declared, items};
use super::system::{SystemParameter, SystemValues};
use super::unit::{Region, Unit};
use crate::report::{Outcome, Reported};
use crate::syntax::{Kind, Leaf, Node};

/// Paramsets that can refer to each other in a row.
const MAX_CHAIN: usize = 200;

/// The result of choosing paramsets for an instance.
pub(crate) struct Chosen<'s, 't> {
    pub module: Node<'t>,
    pub given: Vec<Given>,
    pub system: SystemValues,
    /// The paramsets, that of the instance first.
    pub stages: Vec<Stage<'s, 't>>,
    /// Which of the values of the instance found their parameter.
    pub used: Vec<bool>,
}

/// One paramset with its values.
pub(crate) struct Stage<'s, 't> {
    pub unit: Unit<'s, 't>,
    pub node: Node<'t>,
    /// Statements that calculate output variables.
    pub statements: Vec<Node<'t>>,
    /// Values for output variables of the module.
    pub outputs: Vec<(Leaf<'t>, Node<'t>)>,
}

/// What an instance asks for.
pub(crate) struct Wish<'t> {
    pub path: String,
    pub given: Vec<Given>,
    /// How many of the values stand at the instance itself. The others come
    /// from `defparam` and may be for something within the module.
    pub explicit: usize,
    pub system: SystemValues,
    pub instantiated: bool,
    /// The instance, unless the paramset is checked alone.
    pub node: Option<Node<'t>>,
    pub place: crate::syntax::Place,
}

/// Why a paramset does not fit.
enum Refusal {
    Parameter(String),
    Range(Vec<Diagnostic>),
    Ports,
}

/// The name after that of a paramset.
fn target_name(paramset: Node<'_>) -> Option<Leaf<'_>> {
    paramset.leaves().filter(|leaf| leaf.is_name()).nth(1)
}

/// The module at the end of a chain of paramsets.
fn base<'t>(session: &Session<'t>, paramset: Node<'t>) -> Outcome<Node<'t>> {
    let mut seen = vec![paramset.place()];
    let mut present = paramset;
    loop {
        let name = target_name(present).ok_or(Reported)?;
        match session.target(name)? {
            Target::Module(module) => return Ok(module),
            Target::Paramset(sets) => present = sets[0],
        }
        if seen.contains(&present.place()) {
            let message = "the paramset refers to itself";
            return Err(session.error(name.place(), "recursive-module", message));
        }
        seen.push(present.place());
        if seen.len() > MAX_CHAIN {
            let message = format!("more than {MAX_CHAIN} paramsets refer to each other");
            return Err(session.error(name.place(), "too-deep", message));
        }
    }
}

/// Reads the declarations of a paramset for given values.
fn declarations<'s, 't>(
    session: &'s Session<'t>,
    node: Node<'t>,
    wish: &Wish<'t>,
    strict: bool,
) -> Unit<'s, 't> {
    let mut unit = Unit::empty(session);
    unit.path.clone_from(&wish.path);
    unit.given.clone_from(&wish.given);
    unit.used = vec![false; wish.given.len()];
    unit.system = wish.system;
    unit.instantiated = strict;
    unit.refused = Some(Vec::new());
    unit.module.name = node.name().map_or("", Leaf::text).into();
    unit.module.place = node.place();
    unit.later = declared(node);
    let aliases = unit.aliases(node);
    for Item { node, attributes } in items(node) {
        match node.kind() {
            Kind::Parameter => unit.parameters(node, &attributes),
            Kind::VariableDeclaration => unit.variables(node, &attributes),
            Kind::GenvarDeclaration | Kind::EventDeclaration => {
                let message = "a paramset can only declare parameters and variables";
                session.error(node.place(), "misplaced", message);
            }
            _ => {}
        }
    }
    unit.finish_aliases(&aliases);
    unit.later.clear();
    unit
}

/// Whether the connections of an instance fit the ports of a module, and how
/// many ports stay open.
fn open_ports<'t>(instance: Option<Node<'t>>, module: Node<'t>) -> Option<usize> {
    let heads = heads(module);
    let Some(instance) = instance else { return Some(0) };
    let mut count = 0;
    let mut used = 0;
    for connection in instance.all(Kind::Connection) {
        count += 1;
        used += usize::from(connection.expressions().next().is_some());
        if let Some(name) = connection.name()
            && !heads.iter().any(|head| head.name == Some(name.text()))
        {
            return None;
        }
    }
    (count <= heads.len()).then(|| heads.len().saturating_sub(used))
}

/// Chooses the paramset for an instance, and those behind it.
pub(crate) fn choose<'s, 't>(
    session: &'s Session<'t>,
    candidates: &[Node<'t>],
    wish: Wish<'t>,
) -> Outcome<Chosen<'s, 't>> {
    let mut wish = wish;
    let mut candidates = candidates.to_vec();
    let mut stages: Vec<Stage<'s, 't>> = Vec::new();
    let mut first = None;
    loop {
        let (node, unit) = select(session, &candidates, &wish)?;
        if stages.iter().any(|stage| stage.node.place() == node.place()) {
            let message = "the paramset refers to itself";
            return Err(session.error(node.place(), "recursive-module", message));
        }
        first.get_or_insert_with(|| unit.used.clone());
        let mut stage = Stage { unit, node, statements: Vec::new(), outputs: Vec::new() };
        let target = session.target(target_name(node).ok_or(Reported)?)?;
        let module = base(session, node)?;
        let given = assignments(session, &mut stage, &target, module)?;
        wish.system = stage.unit.system;
        wish.explicit = given.len();
        wish.given = given;
        stages.push(stage);
        match target {
            Target::Paramset(sets) => candidates = sets,
            Target::Module(module) => {
                return Ok(Chosen {
                    module,
                    given: wish.given,
                    system: wish.system,
                    stages,
                    used: first.unwrap_or_default(),
                });
            }
        }
    }
}

/// The values that a paramset gives to the parameters of its module.
fn assignments<'t>(
    session: &Session<'t>,
    stage: &mut Stage<'_, 't>,
    target: &Target<'t>,
    module: Node<'t>,
) -> Outcome<Vec<Given>> {
    let known = |name: &str| {
        let nodes = match target {
            // Upper and lower case are the same there.
            Target::Module(node) if session.is_circuit(*node) => return true,
            Target::Module(node) => std::slice::from_ref(node),
            Target::Paramset(nodes) => nodes,
        };
        SystemParameter::find(name).is_some()
            || nodes.iter().any(|node| {
                let head = node.child(Kind::ModuleParameters);
                head.into_iter().chain([*node]).any(|node| {
                    items(node).iter().any(|item| match item.node.kind() {
                        Kind::Parameter => {
                            let mut names = item.node.all(Kind::Declarator).filter_map(Node::name);
                            names.any(|other| other.text() == name)
                        }
                        Kind::AliasParameter => {
                            item.node.name().is_some_and(|other| other.text() == name)
                        }
                        _ => false,
                    })
                })
            })
    };
    let variables = declared(module);
    let mut given = Vec::new();
    let mut result = Ok(());
    for Item { node, .. } in items(stage.node) {
        match node.kind() {
            Kind::ParamsetAssignment => {
                let name = node.leaves().nth(1);
                let (Some(name), Some(value)) = (name, node.expressions().next()) else { continue };
                if !known(name.text()) && variables.contains_key(name.text()) {
                    stage.outputs.push((name, value));
                    continue;
                }
                let context = stage.unit.region(Region::Paramset);
                let value =
                    stage.unit.with(context, |unit| unit.given_expression(name.text(), value));
                match value {
                    Ok(value) => given.push(Given { place: node.place(), ..value }),
                    Err(Reported) => result = Err(Reported),
                }
            }
            Kind::Parameter
            | Kind::VariableDeclaration
            | Kind::AliasParameter
            | Kind::GenvarDeclaration
            | Kind::EventDeclaration
            | Kind::Error => {}
            _ => stage.statements.push(node),
        }
    }
    result?;
    session.adapted(target, &mut given)?;
    Ok(given)
}

/// Chooses between paramsets with the same name.
fn select<'s, 't>(
    session: &'s Session<'t>,
    candidates: &[Node<'t>],
    wish: &Wish<'t>,
) -> Outcome<(Node<'t>, Unit<'s, 't>)> {
    let strict = wish.instantiated || candidates.len() > 1;
    let (mut fitting, mut refusals) = compare(session, candidates, wish, strict)?;
    if fitting.is_empty() && strict && !wish.instantiated {
        // The values may be out of range as long as nobody uses them. Any
        // paramset will do then to check the rest.
        (fitting, refusals) = compare(session, candidates, wish, false)?;
        fitting.truncate(1);
    }
    if let [(best, ..), (next, ..), ..] = &fitting[..]
        && best == next
    {
        let message = format!("several paramsets fit the instance `{}` equally well", wish.path);
        let mut error = Diagnostic::error("ambiguous-paramset", message);
        error = session.at(error, wish.place, "this instance");
        let best = *best;
        for (_, node, _) in fitting.iter().filter(|(rank, ..)| *rank == best) {
            error = session.at(error, node.place(), "could be this one");
        }
        return Err(session.push(error));
    }
    if !fitting.is_empty() {
        let (_, node, unit) = fitting.remove(0);
        return Ok((node, unit));
    }
    if refusals.len() == 1 {
        let (node, unit, refusal) = refusals.remove(0);
        return match refusal {
            Refusal::Parameter(_) => {
                session.unknown_parameters(&unit, wish.explicit);
                Err(Reported)
            }
            Refusal::Range(errors) => {
                for error in errors {
                    session.push(error);
                }
                Err(Reported)
            }
            // The connections are checked with the module.
            Refusal::Ports => Ok((node, unit)),
        };
    }
    let message = format!("no paramset with this name fits the instance `{}`", wish.path);
    let mut error =
        session.at(Diagnostic::error("no-paramset", message), wish.place, "this instance");
    for (node, _, refusal) in refusals {
        let reason = match refusal {
            Refusal::Parameter(name) => format!("has no parameter `{name}`"),
            Refusal::Range(errors) => errors.first().map_or(String::new(), |e| e.message.clone()),
            Refusal::Ports => "its module has other ports".into(),
        };
        error = session.at(error, node.place(), &reason);
    }
    Err(session.push(error))
}

/// Paramsets that fit an instance with their order, the best first.
type Fitting<'s, 't> = Vec<(Rank, Node<'t>, Unit<'s, 't>)>;

/// Paramsets that do not fit.
type Refused<'s, 't> = Vec<(Node<'t>, Unit<'s, 't>, Refusal)>;

/// Tries paramsets for an instance. `strict` compares default values with
/// their ranges as well.
fn compare<'s, 't>(
    session: &'s Session<'t>,
    candidates: &[Node<'t>],
    wish: &Wish<'t>,
    strict: bool,
) -> Outcome<(Fitting<'s, 't>, Refused<'s, 't>)> {
    let mut fitting = Vec::new();
    let mut refusals = Vec::new();
    for node in candidates {
        let before = session.error_count();
        let mut unit = declarations(session, *node, wish, strict);
        let module = base(session, *node)?;
        let open = open_ports(wish.node, module);
        let refused = unit.refused.take().unwrap_or_default();
        if session.error_count() > before {
            return Err(Reported);
        }
        let unknown =
            unit.given.iter().zip(&unit.used).take(wish.explicit).find(|(_, used)| !**used);
        let refusal = if let Some((given, _)) = unknown {
            Refusal::Parameter(given.name.clone())
        } else if !refused.is_empty() {
            Refusal::Range(refused)
        } else if let Some(open) = open {
            fitting.push((rank(&unit, open), *node, unit));
            continue;
        } else {
            Refusal::Ports
        };
        refusals.push((*node, unit, refusal));
    }
    fitting.sort_by_key(|(rank, ..)| *rank);
    Ok((fitting, refusals))
}

type Rank = (usize, std::cmp::Reverse<usize>, usize);

/// The order of preference: few parameters without a value, many ranges of
/// `localparam`s, few open ports.
fn rank(unit: &Unit<'_, '_>, open: usize) -> Rank {
    let parameters = &unit.module.parameters;
    let free = parameters.iter().filter(|parameter| !parameter.local && !parameter.given).count();
    let limited = parameters.iter().filter(|p| p.local && !p.ranges.is_empty()).count();
    (free, std::cmp::Reverse(limited), open)
}

/// The variables of the module that a paramset replaces.
pub(crate) fn hidden(unit: &Unit<'_, '_>, module: &Unit<'_, '_>) -> Vec<VariableId> {
    let own = &unit.module.body.variables;
    let all = module.module.body.variables.iter().enumerate();
    all.filter(|(_, variable)| variable.output && own.iter().any(|v| v.name == variable.name))
        .map(|(index, _)| VariableId::new(index))
        .collect()
}
