//! Which nets are analog and which are digital.
//!
//! A net that has no discipline gets one from the ports to which it is
//! connected. The language knows two ways. In the basic one, disciplines of
//! both sorts go up through the hierarchy, and then down to what is left. In
//! the detailed one, only analog disciplines do so, and all other nets are
//! digital. The second one finds more nets that are analog, so converters
//! stand closer to the digital parts.

use std::collections::{BTreeMap, BTreeSet};

use rustscape_digital::{Declared, NetKind, Resolution, ScopeKind};

use super::select::{Thing, plain};
use super::{Elaborator, Inner, Joint, Symbol, Work, elements};
use crate::model::DisciplineId;
use crate::report::Outcome;
use crate::syntax::{Kind, Leaf, Node, Place};

/// What is known about a net.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Sort {
    Analog(DisciplineId),
    /// Nothing for the usual digital discipline.
    Digital(Option<DisciplineId>),
}

/// A net outside of an instance and what is behind a port.
struct Edge {
    outer: usize,
    inner: Thing,
    place: Place,
}

/// An uppermost thing with a discipline: the order of [`DisciplineId`]s has
/// no meaning, but the result must not depend on chance.
type Sorts = BTreeMap<usize, Sort>;

impl<'t> Elaborator<'_, 't> {
    /// Decides for each net whether it is analog.
    pub(super) fn resolve_disciplines(&mut self, work: &[Work<'t>]) {
        self.foreign_disciplines();
        let mut sorts = self.declared_sorts();
        for net in self.used_nets(work) {
            sorts.entry(net).or_insert(Sort::Digital(None));
        }
        let detailed = self.mixed.as_ref().is_some_and(|mixed| mixed.choice.detailed);
        let mut edges = Vec::new();
        for work in work {
            if let Work::Instance(joint) = work {
                self.edges(joint, &mut edges);
            }
        }
        let mut below: BTreeMap<usize, Vec<&Edge>> = BTreeMap::new();
        for edge in &edges {
            below.entry(edge.outer).or_default().push(edge);
        }
        let level = |own: &Self, net: usize| own.scopes[own.nets[net].scope].level;
        let mut order: Vec<usize> = below.keys().copied().collect();
        order.sort_by_key(|net| std::cmp::Reverse(level(self, *net)));
        for net in order {
            if sorts.contains_key(&net) {
                continue;
            }
            if let Some(sort) = self.sort_below(&below[&net], &sorts, detailed) {
                sorts.insert(net, sort);
            }
        }
        // What is left takes what is above it.
        edges.sort_by_key(|edge| level(self, edge.outer));
        for edge in &edges {
            let Thing::Net(inner) = edge.inner else { continue };
            let above = sorts.get(&edge.outer).copied();
            let above = above.filter(|sort| !detailed || matches!(sort, Sort::Analog(_)));
            if let (Some(above), false) = (above, sorts.contains_key(&inner)) {
                sorts.insert(inner, above);
            }
        }
        self.settle(&sorts);
        self.spread_numbers(&edges);
    }

    /// Makes nets without a type of their own carry real numbers if a port
    /// connects them with one that does.
    fn spread_numbers(&mut self, edges: &[Edge]) {
        let mut changed = true;
        while std::mem::take(&mut changed) {
            for edge in edges {
                let Thing::Net(inner) = edge.inner else { continue };
                let real = |net: usize| self.nets[net].shape.is_real();
                let net = match (real(edge.outer), real(inner)) {
                    (true, false) => inner,
                    (false, true) => edge.outer,
                    _ => continue,
                };
                let own = &self.nets[net];
                let analog = self.mixed.as_ref().is_some_and(|own| own.continuous.contains(&net));
                let first = own.first as usize;
                if analog || own.shape.width != 1 || self.kinds[first] != NetKind::Wire {
                    continue;
                }
                let count = elements(&own.dimensions).unwrap_or(1);
                let last = own.first + u32::try_from(count).unwrap_or(0);
                self.reals.extend((own.first..last).map(|bit| (bit, Resolution::default())));
                self.nets[net].shape.declared = Declared::RealNet;
                changed = true;
            }
        }
    }

    /// Keeps the result.
    fn settle(&mut self, sorts: &Sorts) {
        let mut modules = BTreeSet::new();
        for (net, sort) in sorts {
            if matches!(sort, Sort::Analog(_)) {
                modules.insert(self.scopes[self.nets[*net].scope].module);
            }
        }
        let Some(mixed) = &mut self.mixed else { return };
        mixed.analog.extend(modules);
        for (net, sort) in sorts {
            let discipline = match sort {
                Sort::Analog(discipline) => {
                    mixed.continuous.insert(*net);
                    Some(*discipline)
                }
                Sort::Digital(discipline) => *discipline,
            };
            if let Some(discipline) = discipline {
                mixed.disciplines.insert(Thing::Net(*net), discipline);
            }
        }
    }

    /// The nets that were declared after others were decided.
    pub(super) fn settle_declared(&mut self) {
        let sorts = self.declared_sorts();
        self.settle(&sorts);
    }

    fn declared_sorts(&self) -> Sorts {
        let mut result = Sorts::new();
        let Some(mixed) = &self.mixed else { return result };
        for (thing, discipline) in &mixed.disciplines {
            if let Thing::Net(net) = thing {
                let analog = self.is_continuous(*discipline);
                let sort = if analog {
                    Sort::Analog(*discipline)
                } else {
                    Sort::Digital(Some(*discipline))
                };
                result.insert(*net, sort);
            }
        }
        for (index, net) in self.nets.iter().enumerate() {
            if net.shape.is_real() {
                result.entry(index).or_insert(Sort::Digital(None));
            }
        }
        result
    }

    /// Disciplines that other modules give to nets.
    fn foreign_disciplines(&mut self) {
        let foreign = self.mixed.as_mut().map(|mixed| std::mem::take(&mut mixed.foreign));
        for (scope, node, discipline) in foreign.unwrap_or_default() {
            let Ok(found) = self.find(scope, node) else { continue };
            let Symbol::Net(net) = found.symbol else {
                let message = "only a net can be given a discipline";
                self.error(node.place(), "type-mismatch", message);
                continue;
            };
            let known = self
                .mixed
                .as_mut()
                .and_then(|mixed| mixed.disciplines.insert(Thing::Net(net), discipline));
            if known.is_some_and(|known| known != discipline) {
                let message = "the net has another discipline already";
                self.error(node.place(), "incompatible-disciplines", message);
            }
        }
    }

    /// The nets that digital code or something digital outside of procedures
    /// reads or drives.
    fn used_nets(&mut self, work: &[Work<'t>]) -> BTreeSet<usize> {
        let mut found = BTreeSet::new();
        for work in work {
            let (scope, nodes) = match work {
                Work::Assign(scope, node) | Work::Process(scope, node) => (*scope, vec![*node]),
                Work::NetValue(scope, net, _, declarator) => {
                    found.insert(*net);
                    (*scope, declarator.expressions().collect())
                }
                Work::Gate(scope, _, node) | Work::Primitive(scope, _, node, _) => {
                    (*scope, vec![*node])
                }
                Work::Instance(joint) => {
                    let values = joint.node.all(Kind::Connection);
                    let values = values.filter_map(|one| one.expressions().next());
                    let values = values.filter(|value| !is_interconnection(*value));
                    (joint.outer, values.collect())
                }
                Work::First(..) => continue,
            };
            for node in nodes {
                self.used_in(scope, node, &mut found);
            }
        }
        for scope in 0..self.scopes.len() {
            if matches!(self.scopes[scope].kind, ScopeKind::Task | ScopeKind::Function) {
                self.used_in(scope, self.scopes[scope].node, &mut found);
            }
        }
        found
    }

    fn used_in(&mut self, scope: usize, node: Node<'t>, found: &mut BTreeSet<usize>) {
        let mut waiting = vec![(scope, node)];
        while let Some((scope, node)) = waiting.pop() {
            if self.is_access(scope, node) {
                continue;
            }
            if node.kind() == Kind::Call {
                // The arguments of `cross` and the like are analog.
                let name = node.leaves().next().map_or("", Leaf::raw);
                if matches!(name, "cross" | "above" | "timer" | "absdelta") {
                    continue;
                }
            }
            if node.kind() == Kind::Name
                && let Some(own) = self.quietly(|own| own.find(scope, node))
                && let Symbol::Net(net) = own.symbol
            {
                found.insert(net);
            }
            let inner = super::hierarchy::block_name(node)
                .and_then(|name| self.scopes[scope].children.get(name.text()));
            let scope = inner.copied().unwrap_or(scope);
            waiting.extend(node.nodes().map(|node| (scope, node)));
        }
    }

    /// What an instance connects.
    fn edges(&mut self, joint: &Joint<'t>, edges: &mut Vec<Edge>) {
        // Mistakes in the connections are reported later.
        let Some(list) = self.quietly(|own| own.connections(joint)) else { return };
        for (port, outer) in list {
            let Some(outer) = outer.filter(|outer| is_interconnection(*outer)) else { continue };
            let outside = self.nets_in(joint.outer, outer);
            let inside: Vec<Thing> = match port.inner {
                Inner::None => Vec::new(),
                Inner::Name(name) => match self.scopes[joint.inner].names.get(name) {
                    Some((Symbol::Net(net), _)) => vec![Thing::Net(*net)],
                    Some((Symbol::Variable(variable), _)) => vec![Thing::Variable(*variable)],
                    _ => Vec::new(),
                },
                Inner::Expression(node) => {
                    self.nets_in(joint.inner, node).into_iter().map(Thing::Net).collect()
                }
            };
            for net in &outside {
                let place = outer.place();
                edges.extend(inside.iter().map(|inner| Edge { outer: *net, inner: *inner, place }));
            }
        }
    }

    fn nets_in(&mut self, scope: usize, node: Node<'t>) -> Vec<usize> {
        let mut result = Vec::new();
        let mut waiting = vec![plain(node)];
        while let Some(node) = waiting.pop() {
            if node.kind() == Kind::Concat {
                waiting.extend(node.expressions().map(plain));
            } else if node.kind() == Kind::Name
                && let Some(found) = self.quietly(|own| own.find(scope, node))
                && let Symbol::Net(net) = found.symbol
            {
                result.push(net);
            }
        }
        result
    }

    /// The sort of a net from the ports below it.
    fn sort_below(&self, edges: &[&Edge], sorts: &Sorts, detailed: bool) -> Option<Sort> {
        let mut digital: BTreeSet<Option<DisciplineId>> = BTreeSet::new();
        for edge in edges {
            let sort = match edge.inner {
                Thing::Net(net) => sorts.get(&net).copied(),
                Thing::Variable(_) => {
                    let mixed = self.mixed.as_ref();
                    let own = mixed.and_then(|mixed| mixed.disciplines.get(&edge.inner));
                    Some(Sort::Digital(own.copied()))
                }
            };
            match sort {
                Some(Sort::Analog(own)) => return Some(Sort::Analog(own)),
                Some(Sort::Digital(own)) => {
                    digital.insert(own);
                }
                None => {}
            }
        }
        if detailed || digital.is_empty() {
            return None;
        }
        let place = edges.first().map(|edge| edge.place);
        let resolved = self.resolved(digital, place);
        Some(Sort::Digital(resolved.unwrap_or(None)))
    }

    /// The discipline that stands for several digital ones, by a rule with
    /// `resolveto`.
    fn resolved(
        &self,
        mut found: BTreeSet<Option<DisciplineId>>,
        place: Option<Place>,
    ) -> Outcome<Option<DisciplineId>> {
        let natures = self.session.natures();
        let rules = self.mixed.as_ref().and_then(|mixed| mixed.choice.rules);
        let rules = rules.into_iter().flat_map(|rules| rules.all(Kind::ConnectItem));
        let name = |own: &Option<DisciplineId>| super::cross::discipline_name(natures, *own);
        let resolving: Vec<(BTreeSet<&str>, Option<&str>)> = rules
            .filter(|rule| rule.has("resolveto"))
            .map(|rule| {
                let mut names: Vec<&str> =
                    rule.leaves().filter(|leaf| leaf.is_name()).map(Leaf::text).collect();
                let to = if rule.has("exclude") { None } else { names.pop() };
                (names.into_iter().collect(), to)
            })
            .collect();
        for (names, to) in &resolving {
            if to.is_none() && found.len() > 1 {
                found.retain(|own| !names.contains(&*name(own)));
            }
        }
        if found.len() > 1 {
            // Nets without a discipline take the one that others have.
            found.remove(&None);
        }
        if found.len() <= 1 {
            return Ok(found.into_iter().next().flatten());
        }
        let own: BTreeSet<String> = found.iter().map(|own| name(own).to_string()).collect();
        let fits = |names: &BTreeSet<&str>| own.iter().all(|own| names.contains(own.as_str()));
        if let Some((_, Some(to))) =
            resolving.iter().find(|(names, to)| to.is_some() && fits(names))
        {
            return Ok(natures.discipline(to));
        }
        let list: Vec<String> = own.iter().map(|own| format!("`{own}`")).collect();
        let message = format!(
            "the net connects ports of the disciplines {}, and none of them wins",
            list.join(" and ")
        );
        let help = "declare the net with one of them, or add a rule with `resolveto` to the \
            `connectrules`";
        Err(self.error_help(
            place.unwrap_or(crate::syntax::Place { first: 0, last: 0 }),
            "no-discipline",
            message,
            help,
        ))
    }
}

/// Whether an expression only connects nets.
pub(super) fn is_interconnection(node: Node<'_>) -> bool {
    let node = plain(node);
    match node.kind() {
        Kind::Name => true,
        Kind::Concat => node.expressions().all(is_interconnection),
        _ => false,
    }
}
