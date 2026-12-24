//! Sizes and units of signals that run in a loop.
//!
//! An input without a value takes the size and unit of its source. If the
//! source is an output that also leaves them open, that component is looked at
//! first. In a loop there is no first component, so here the loops are found
//! and what is known is passed around them: the output of `y == a - b` has the
//! unit of `a` even while nothing is known about `b`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use rustscape_units::Unit;

use super::connect::SignalName;
use super::elaborate::{Declaration, Elaborator, Placed};
use super::parts::Arrangement;
use super::report::Outcome;
use super::scope::Scope;
use super::session::{Given, Kind};
use crate::syntax::ast::{self, Argument, BinaryOperator, ExprKind, MemberClass, UnaryOperator};

/// A component with inputs that leave their size and unit open.
#[derive(Debug, Clone)]
pub(super) struct Block<'p> {
    name: &'p str,
    index: Vec<usize>,
    layer: usize,
    declaration: Declaration<'p>,
    file: usize,
    arguments: &'p [Argument],
    /// The open inputs that are connected, with what supplies them.
    inputs: Vec<(String, Placed<'p, ast::Expr>)>,
}

impl Block<'_> {
    fn input(&self, name: &str) -> SignalName {
        (self.name.to_owned(), self.index.clone(), name.to_owned())
    }
}

/// The signals of which an expression in a connection consists.
fn leaves<'p>(expr: &'p ast::Expr, found: &mut Vec<&'p ast::Expr>) {
    match &expr.kind {
        ExprKind::Matrix(rows) => rows.iter().flatten().for_each(|item| leaves(item, found)),
        ExprKind::Paren(inner) => leaves(inner, found),
        ExprKind::Call(callee, _) if matches!(callee.kind, ExprKind::Field(..)) => {
            leaves(callee, found);
        }
        _ => found.push(expr),
    }
}

/// Groups of nodes that can all be reached from each other. A group comes after
/// those that it depends on.
fn groups(edges: &[Vec<usize>]) -> Vec<Vec<usize>> {
    const NEW: usize = usize::MAX;
    let (mut order, mut low) = (vec![NEW; edges.len()], vec![0; edges.len()]);
    let (mut open, mut inside) = (Vec::new(), vec![false; edges.len()]);
    let (mut count, mut found) = (0, Vec::new());
    for root in 0..edges.len() {
        let mut path = if order[root] == NEW { vec![(root, 0)] } else { Vec::new() };
        while let Some((node, next)) = path.last_mut() {
            let node = *node;
            if *next == 0 {
                (order[node], low[node]) = (count, count);
                count += 1;
                open.push(node);
                inside[node] = true;
            }
            if let Some(target) = edges[node].get(*next) {
                *next += 1;
                if order[*target] == NEW {
                    path.push((*target, 0));
                } else if inside[*target] {
                    low[node] = low[node].min(order[*target]);
                }
                continue;
            }
            path.pop();
            if let Some((parent, _)) = path.last() {
                low[*parent] = low[*parent].min(low[node]);
            }
            if low[node] == order[node] {
                let start = open.iter().position(|other| *other == node).unwrap_or(0);
                let group = open.split_off(start);
                for node in &group {
                    inside[*node] = false;
                }
                found.push(group);
            }
        }
    }
    found
}

impl<'p> Elaborator<'_, 'p> {
    /// The size and unit that an open input of a part takes on.
    pub fn input_kind(&mut self, signal: &SignalName) -> Option<Kind> {
        match self.loops.get(signal) {
            Some(found) => Some(found.clone()),
            None => self.incoming(signal),
        }
    }

    /// Finds the parts of this component that have open inputs.
    fn blocks(&mut self) -> Rc<Vec<Block<'p>>> {
        if let Some(blocks) = &self.blocks {
            return Rc::clone(blocks);
        }
        let mut blocks = Vec::new();
        for id in 0..self.entries.len() {
            if self.entries[id].class == MemberClass::Components {
                let (name, layer) = (self.entries[id].name, self.entries[id].layer);
                let found = self.quietly(|this| {
                    this.within(layer, None, |this| this.blocks_named(id, name, layer))
                });
                blocks.extend(found.into_iter().flatten());
            }
        }
        let blocks = Rc::new(blocks);
        self.blocks = Some(Rc::clone(&blocks));
        blocks
    }

    fn blocks_named(&mut self, id: usize, name: &'p str, layer: usize) -> Outcome<Vec<Block<'p>>> {
        let mut declarations = self.entries[id].declarations.clone();
        // Most components have no open inputs, so the elements of arrays are
        // looked at only if the first one has.
        let first = declarations[0].clone();
        let direct = first.index.is_some()
            || !matches!(
                first.member.value.as_ref().map(|value| &value.kind),
                Some(ExprKind::Call(callee, _)) if matches!(&callee.kind, ExprKind::Name(name) if name == "repmat")
            );
        if direct && !self.has_open_inputs(&first)? {
            return Ok(Vec::new());
        }
        let Arrangement { order, .. } = self.arrangement(id, &mut declarations)?;
        let mut blocks = Vec::new();
        for (index, position) in order {
            let declaration = declarations[position].clone();
            let scope = declaration.scope.clone();
            let (file, _, arguments, _) =
                self.within(layer, scope, |this| this.named(&declaration, "a component"))?;
            let mut inputs = Vec::new();
            for (input, member) in self.session.outline(file).iter() {
                if member.open && member.class == MemberClass::Inputs {
                    let signal = (name.to_owned(), index.clone(), (*input).to_owned());
                    if let Some(source) = self.source_of(&signal) {
                        inputs.push(((*input).to_owned(), source));
                    }
                }
            }
            blocks.push(Block { name, index, layer, declaration, file, arguments, inputs });
        }
        Ok(blocks)
    }

    fn has_open_inputs(&mut self, declaration: &Declaration<'p>) -> Outcome<bool> {
        let (layer, scope) = (self.layer, declaration.scope.clone());
        let (file, ..) =
            self.within(layer, scope, |this| this.named(declaration, "a component"))?;
        let outline = self.session.outline(file);
        Ok(outline.values().any(|member| member.open && member.class == MemberClass::Inputs))
    }

    /// Finds the sizes and units of open inputs that lie in loops.
    pub fn find_loops(&mut self) {
        if !self.connections.iter().any(|placed| placed.item.ports.len() > 1) {
            return;
        }
        let blocks = self.blocks();
        if blocks.is_empty() {
            return;
        }
        let places: HashMap<(&str, &[usize]), usize> =
            blocks.iter().enumerate().map(|(k, b)| ((b.name, b.index.as_slice()), k)).collect();
        let mut edges: Vec<Vec<usize>> = vec![Vec::new(); blocks.len()];
        for (from, block) in blocks.iter().enumerate() {
            for (_, source) in &block.inputs {
                for (part, index, member) in self.sources_in(source) {
                    let Some(to) = places.get(&(part.as_str(), index.as_slice())) else { continue };
                    let outline = self.session.outline(blocks[*to].file);
                    if outline.get(member.as_str()).is_some_and(|member| member.open) {
                        edges[from].push(*to);
                    }
                }
            }
        }
        for group in groups(&edges) {
            if group.len() > 1 || edges[group[0]].contains(&group[0]) {
                let group: Vec<&Block<'p>> = group.iter().map(|k| &blocks[*k]).collect();
                self.pass_around(&group);
            }
        }
    }

    /// The signals of which the source of an input consists.
    fn sources_in(&mut self, source: &Placed<'p, ast::Expr>) -> Vec<SignalName> {
        let mut found = Vec::new();
        leaves(source.item, &mut found);
        let (layer, scope) = (source.layer, source.scope.clone());
        self.within(layer, scope, |this| {
            found.into_iter().filter_map(|leaf| this.signal_name(leaf)).collect()
        })
    }

    /// Passes sizes and units around a loop until every input has them.
    fn pass_around(&mut self, group: &[&Block<'p>]) {
        let inside: HashSet<(&str, &[usize])> =
            group.iter().map(|block| (block.name, block.index.as_slice())).collect();
        // Open inputs of the loop that nothing is known about yet.
        let mut waiting: Vec<(usize, &str, Vec<SignalName>, &Placed<'p, ast::Expr>)> = Vec::new();
        for (k, block) in group.iter().enumerate() {
            for (input, source) in &block.inputs {
                let sources = self.sources_in(source);
                if sources.iter().any(|(part, index, _)| inside.contains(&(part, index))) {
                    waiting.push((k, input, sources, source));
                } else if let Some(kind) = self.incoming(&block.input(input)) {
                    self.loops.insert(block.input(input), kind);
                }
            }
        }
        let mut outputs: HashMap<SignalName, Kind> = HashMap::new();
        let mut stale = vec![true; group.len()];
        loop {
            for (k, block) in group.iter().enumerate() {
                if std::mem::replace(&mut stale[k], false) {
                    let loops = &self.loops;
                    let known = |input: &str| loops.get(&block.input(input)).cloned();
                    let given = block.inputs.iter().map(|(name, _)| (name.clone(), known(name)));
                    let given = given.collect();
                    for (output, kind) in self.probe(block, given) {
                        outputs.insert(block.input(&output), kind);
                    }
                }
            }
            let before = waiting.len();
            let mut left = Vec::new();
            for (k, input, sources, source) in std::mem::take(&mut waiting) {
                let kind = match (&source.item.kind, sources.as_slice()) {
                    (ExprKind::Field(..), [only]) => outputs.get(only).cloned(),
                    _ => self.joined(source, &outputs),
                };
                if let Some(kind) = kind {
                    self.loops.insert(group[k].input(input), kind);
                    stale[k] = true;
                } else {
                    left.push((k, input, sources, source));
                }
            }
            waiting = left;
            if waiting.is_empty() {
                return;
            }
            if waiting.len() == before {
                // Nothing in the loop says what it carries. A pure number
                // fits, or the connection that closes the loop is refused.
                let (k, input, ..) = waiting.remove(0);
                self.loops.insert(group[k].input(input), (vec![1, 1], Unit::one()));
                stale[k] = true;
            }
        }
    }

    /// The size and unit of `[a, b; c, d]`, if those of its elements are known.
    fn joined(
        &mut self,
        source: &Placed<'p, ast::Expr>,
        outputs: &HashMap<SignalName, Kind>,
    ) -> Option<Kind> {
        let ExprKind::Matrix(rows) = &source.item.kind else { return None };
        let (mut height, mut width, mut common) = (0, 0, None);
        for row in rows {
            let (mut tall, mut wide) = (0, 0);
            for item in row {
                let (layer, scope) = (source.layer, source.scope.clone());
                let name = self.within(layer, scope.clone(), |this| this.signal_name(item));
                let known = name.and_then(|name| outputs.get(&name).cloned());
                let (dims, unit) = known.or_else(|| self.type_at(item, layer, scope))?;
                let [rows, columns] = dims.as_slice() else { return None };
                (tall, wide) = (*rows, wide + columns);
                common.get_or_insert(unit);
            }
            (height, width) = (height + tall, wide);
        }
        Some((vec![height, width], common?))
    }

    /// What is known about the outputs of a part if some of its open inputs
    /// have the given sizes and units, and nothing is known of the others.
    fn probe(
        &mut self,
        block: &Block<'p>,
        inputs: Vec<(String, Option<Kind>)>,
    ) -> BTreeMap<String, Kind> {
        let scope = block.declaration.scope.clone();
        let outline = self.session.outline(block.file);
        let settings = self
            .quietly(|this| this.within(block.layer, scope, |this| this.settings(block.arguments)));
        let Some(settings) = settings else { return BTreeMap::new() };
        let mut given: Given =
            self.within(block.layer, None, |this| this.given(&settings, &outline));
        for (name, kind) in inputs {
            match kind {
                Some(kind) => drop(given.inputs.insert(name, kind)),
                None => drop(given.unknown.insert(name)),
            }
        }
        self.session.outputs(block.file, &given)
    }

    /// The size and unit of an output of a part, while not everything about
    /// the inputs of this component is known.
    pub fn probed(&mut self, (part, index, member): &SignalName) -> Option<Kind> {
        let blocks = self.blocks();
        let position = blocks.iter().position(|b| b.name == part && b.index == *index)?;
        if self.visited.contains(&position) {
            return None;
        }
        self.visited.push(position);
        let block = &blocks[position];
        let kinds = block.inputs.iter().map(|(name, source)| {
            (name.clone(), self.type_at(source.item, source.layer, source.scope.clone()))
        });
        let kinds = kinds.collect();
        let found = self.probe(block, kinds).remove(member);
        self.visited.pop();
        found
    }

    /// The size and unit of an expression that follow from a part of it, such
    /// as one side of a sum.
    pub fn partial_kind(
        &mut self,
        expr: &'p ast::Expr,
        layer: usize,
        scope: &Scope<'p>,
    ) -> Option<Kind> {
        let mut choices: Vec<&'p ast::Expr> = Vec::new();
        match &expr.kind {
            ExprKind::Paren(inner)
            | ExprKind::Unary(UnaryOperator::Plus | UnaryOperator::Minus, inner) => {
                choices.push(inner);
            }
            ExprKind::Binary(BinaryOperator::Add | BinaryOperator::Subtract, left, right) => {
                choices.extend([&**left, &**right]);
            }
            ExprKind::If(conditional) => {
                let branches = conditional.clauses.iter().map(|clause| &clause.items);
                choices.extend(branches.chain(&conditional.otherwise).flatten());
            }
            ExprKind::Call(callee, arguments) => {
                let ExprKind::Name(name) = &callee.kind else { return None };
                let count = match name.as_str() {
                    "min" | "max" | "mod" => 2,
                    "delay" | "nozc" | "abs" => 1,
                    _ => 0,
                };
                choices.extend(arguments.iter().take(count).map(|argument| &argument.value));
            }
            _ => {}
        }
        choices.into_iter().find_map(|choice| {
            self.type_at(choice, layer, scope.clone())
                .or_else(|| self.partial_kind(choice, layer, scope))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::groups;

    #[test]
    fn groups_come_after_what_they_depend_on() {
        // 0 -> 1 -> 2 -> 1, 2 -> 3, 4 -> 4, 5 -> 0
        let edges = [vec![1], vec![2], vec![1, 3], vec![], vec![4], vec![0]];
        let mut found = groups(&edges);
        for group in &mut found {
            group.sort_unstable();
        }
        assert_eq!(found, [vec![3], vec![1, 2], vec![0], vec![4], vec![5]]);
    }
}
