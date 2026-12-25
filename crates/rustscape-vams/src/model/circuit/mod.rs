//! Parts of circuit simulators in programs: primitives, and the models and
//! subcircuits of netlists, as Annex E of the manual describes them.
//!
//! A name that no module, paramset or primitive of the program has can be one
//! of these; upper and lower case are the same then. Each that a program uses
//! stands as a module in a text of its own before the program. The modules for
//! primitives have the whole behaviour. Those for netlists have no body: the
//! part is made by a [`Guest`] when the model is built.

mod primitives;

use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::sync::Arc;

use rustscape_ir::{Constant, Diagnostic, Guest, Interface, Origin};

use super::instance::{Given, Target};
use super::nature::natures_of;
use super::session::Session;
use super::structure::{Item, items};
use super::value::Value;
use super::{Program, Project};
use crate::report::{Outcome, locate};
use crate::source::FileId;
use crate::syntax::{Element, Kind, Leaf, Node, Place, SyntaxTree};
pub(crate) use primitives::PRIMITIVES;
use primitives::{ELECTRICAL, Primitive, WAVE_COLUMNS, WAVE_COUNT, WAVE_SIZE};

/// The name of the text with the modules for these parts.
const PARTS: &str = "<circuit parts>";

/// Devices that have no meaning without the values of a model card, which only
/// a [`Guest`] knows.
const DEVICES: [&str; 5] = ["diode", "bjt", "mosfet", "jfet", "mesfet"];

/// Primitives that name another element, for which the language has no way.
const REFERRING: [&str; 2] = ["ccvs", "cccs"];

/// What a program uses of circuit simulators.
#[derive(Debug, Default)]
pub(crate) struct Parts {
    /// The text with modules for them.
    pub hidden: Option<FileId>,
    /// The parts of netlists, by their names in small letters.
    pub circuits: HashMap<String, Interface>,
    /// The names of all others that there are.
    pub others: Vec<String>,
}

impl Parts {
    /// Whether there is a module for a name that the program does not define.
    pub fn provides(&self, name: &str) -> bool {
        self.hidden.is_some()
            && (Primitive::find(name).is_some()
                || self.circuits.contains_key(&name.to_ascii_lowercase()))
    }

    /// Whether a node of the tree is a module for one of these parts.
    pub fn has(&self, tree: &SyntaxTree, node: Node<'_>) -> bool {
        self.hidden.is_some_and(|file| {
            let first = tree.tokens().get(node.place().first as usize);
            first.is_some_and(|token| token.span.file == file)
        })
    }
}

/// What is wrong with the use of a primitive.
#[derive(Debug, Clone)]
pub(crate) struct Mistake {
    place: Place,
    message: String,
}

/// The module for each place where the program names a primitive.
pub(crate) type Uses = HashMap<u32, Result<String, Mistake>>;

/// A primitive with the disciplines of its ports.
type Variant<'t> = (&'static Primitive, Vec<&'t str>);

/// Finds the disciplines of the ports of all primitives that a program names.
struct Finder<'t> {
    tree: &'t SyntaxTree,
    /// What the program defines itself.
    own: HashSet<&'t str>,
    modules: HashMap<&'t str, Node<'t>>,
    /// The disciplines with a potential and a flow that change continuously.
    disciplines: HashSet<&'t str>,
    known: HashMap<Place, HashMap<&'t str, &'t str>>,
    found: Vec<(Leaf<'t>, Result<Variant<'t>, Mistake>)>,
}

/// Items of a module that can hold instances.
fn holds(kind: Kind) -> bool {
    matches!(kind, Kind::Block | Kind::If | Kind::For | Kind::Case | Kind::CaseItem)
}

/// The instances in a module with their attributes.
fn instantiations(module: Node<'_>) -> Vec<Item<'_>> {
    let mut result = Vec::new();
    let mut waiting = vec![module];
    while let Some(node) = waiting.pop() {
        for item in items(node) {
            if item.node.kind() == Kind::Instantiation {
                result.push(item);
            } else if holds(item.node.kind()) {
                waiting.push(item.node);
            }
        }
    }
    result
}

/// The name of the net in a connection.
fn net_name(connection: Node<'_>) -> Option<&str> {
    let mut node = connection.expressions().next()?;
    while node.kind() == Kind::Concat {
        node = node.expressions().next()?;
    }
    let simple =
        node.kind() == Kind::Name && node.leaves().filter(|leaf| leaf.is_name()).count() == 1;
    node.name().filter(|_| simple).map(Leaf::text)
}

/// The connections of an instance with the attributes before them.
fn connections(instance: Node<'_>) -> Vec<(Vec<Node<'_>>, Node<'_>)> {
    let mut result = Vec::new();
    let mut attributes = Vec::new();
    for node in instance.nodes() {
        match node.kind() {
            Kind::Attributes => attributes.push(node),
            Kind::Connection => result.push((std::mem::take(&mut attributes), node)),
            _ => attributes.clear(),
        }
    }
    result
}

/// The position of the port of each connection.
fn position<'n>(
    connection: Node<'_>,
    index: usize,
    mut ports: impl Iterator<Item = Option<&'n str>>,
) -> Option<usize> {
    if !connection.has(".") {
        return Some(index);
    }
    let name = connection.name()?.text();
    ports.position(|port| port.is_some_and(|port| port.eq_ignore_ascii_case(name)))
}

impl<'t> Finder<'t> {
    fn new(tree: &'t SyntaxTree, parts: &Parts) -> Self {
        let mut finder = Self {
            tree,
            own: HashSet::new(),
            modules: HashMap::new(),
            disciplines: HashSet::new(),
            known: HashMap::new(),
            found: Vec::new(),
        };
        for node in finder.program(parts) {
            let Some(name) = node.name().map(Leaf::text) else { continue };
            match node.kind() {
                Kind::Module => {
                    finder.modules.entry(name).or_insert(node);
                    finder.own.insert(name);
                }
                Kind::Paramset | Kind::Primitive => {
                    finder.own.insert(name);
                }
                Kind::Discipline if natures_of(node) == [true; 2] => {
                    finder.disciplines.insert(name);
                }
                _ => {}
            }
        }
        finder
    }

    /// What the program has besides the modules made here.
    fn program(&self, parts: &Parts) -> Vec<Node<'t>> {
        self.tree.root().nodes().filter(|node| !parts.has(self.tree, *node)).collect()
    }

    /// The disciplines that a module declares for its nets.
    fn declared(&mut self, module: Node<'t>) -> &HashMap<&'t str, &'t str> {
        self.known.entry(module.place()).or_insert_with(|| {
            let mut result = HashMap::new();
            let mut waiting: Vec<Node<'t>> = vec![module];
            while let Some(node) = waiting.pop() {
                match node.kind() {
                    Kind::NetDeclaration | Kind::PortDeclaration => {
                        let discipline = node.child(Kind::TypeName).and_then(Node::name);
                        let Some(discipline) = discipline.map(Leaf::text) else { continue };
                        if self.disciplines.contains(discipline) {
                            let names = node.all(Kind::Declarator).filter_map(Node::name);
                            result.extend(names.map(|name| (name.text(), discipline)));
                        }
                    }
                    Kind::Module | Kind::Ports | Kind::Generate => waiting.extend(node.nodes()),
                    kind if holds(kind) => waiting.extend(node.nodes()),
                    _ => {}
                }
            }
            result
        })
    }

    /// The discipline that the other instances at a net give it.
    fn of_others(&mut self, all: &[Item<'t>], net: &str) -> Option<&'t str> {
        for item in all {
            let module = item.node.name().and_then(|name| self.modules.get(name.text())).copied();
            let Some(module) = module else { continue };
            let heads = super::net::heads(module);
            for instance in item.node.all(Kind::Instance) {
                for (index, connection) in instance.all(Kind::Connection).enumerate() {
                    if net_name(connection) != Some(net) {
                        continue;
                    }
                    let port = position(connection, index, heads.iter().map(|head| head.name));
                    let port = port.and_then(|port| heads.get(port)?.name);
                    if let Some(discipline) = port.and_then(|port| self.declared(module).get(port))
                    {
                        return Some(discipline);
                    }
                }
            }
        }
        None
    }

    /// The value of the attribute that chooses a discipline.
    fn attribute(&self, attributes: &[Node<'t>]) -> Result<Option<&'t str>, Mistake> {
        let mut all = attributes.iter().flat_map(|list| list.all(Kind::Attribute));
        let named = |node: &Node<'t>| node.name().is_some_and(|n| n.text() == "port_discipline");
        let Some(own) = all.rfind(named) else { return Ok(None) };
        let mistake = |message: String| Mistake { place: own.place(), message };
        let value = own.expressions().next();
        let leaf = value.and_then(|value| value.children().next()).and_then(|leaf| match leaf {
            Element::Leaf(leaf) => leaf.raw().strip_prefix('"')?.strip_suffix('"'),
            Element::Node(_) => None,
        });
        let Some(name) = leaf else {
            return Err(mistake(
                "`port_discipline` needs a text with the name of a discipline".into(),
            ));
        };
        if self.disciplines.contains(name) {
            return Ok(Some(name));
        }
        Err(mistake(format!(
            "`{}` is no continuous discipline with a potential and a flow",
            crate::report::shorten(name)
        )))
    }

    fn instance(
        &mut self,
        primitive: &'static Primitive,
        (module, all): (Node<'t>, &[Item<'t>]),
        outer: Option<&'t str>,
        instance: Node<'t>,
    ) -> Result<Vec<&'t str>, Mistake> {
        let mut result = vec![outer; primitive.ports.len()];
        for (index, (attributes, connection)) in connections(instance).into_iter().enumerate() {
            let own = self.attribute(&attributes)?;
            let port = position(connection, index, primitive.ports.iter().map(|port| Some(*port)));
            let Some(slot) = port.and_then(|port| result.get_mut(port)) else { continue };
            *slot = own.or(*slot);
            if slot.is_none()
                && let Some(net) = net_name(connection)
            {
                let declared = self.declared(module).get(net).copied();
                *slot = declared.or_else(|| self.of_others(all, net));
            }
        }
        Ok(result.into_iter().map(|own| own.unwrap_or(ELECTRICAL)).collect())
    }

    fn variant(
        &mut self,
        primitive: &'static Primitive,
        around: (Node<'t>, &[Item<'t>]),
        item: &Item<'t>,
    ) -> Result<Variant<'t>, Mistake> {
        let outer = self.attribute(&item.attributes)?;
        let mut chosen: Option<Vec<&'t str>> = None;
        for instance in item.node.all(Kind::Instance) {
            let own = self.instance(primitive, around, outer, instance)?;
            if chosen.as_ref().is_some_and(|chosen| *chosen != own) {
                let message = format!(
                    "the instances of `{}` in one statement have different disciplines; write a \
                     statement for each",
                    primitive.name
                );
                return Err(Mistake { place: instance.place(), message });
            }
            chosen = Some(own);
        }
        let own = chosen.unwrap_or_else(|| vec![ELECTRICAL; primitive.ports.len()]);
        if let Some(missing) = own.iter().find(|own| !self.disciplines.contains(*own)) {
            let place = item.node.name().map_or(item.node.place(), Leaf::place);
            let message = format!(
                "the primitive `{}` needs the discipline `{missing}`; include `disciplines.vams`",
                primitive.name
            );
            return Err(Mistake { place, message });
        }
        Ok((primitive, own))
    }

    fn primitive(&self, name: Leaf<'t>) -> Option<&'static Primitive> {
        Primitive::find(name.text()).filter(|_| !self.own.contains(name.text()))
    }

    fn run(mut self, parts: &Parts) -> Vec<(Leaf<'t>, Result<Variant<'t>, Mistake>)> {
        for node in self.program(parts) {
            if node.kind() == Kind::Paramset {
                let target = node.leaves().filter(|leaf| leaf.is_name()).nth(1);
                let Some((name, own)) = target.and_then(|t| Some((t, self.primitive(t)?))) else {
                    continue;
                };
                if self.disciplines.contains(ELECTRICAL) {
                    self.found.push((name, Ok((own, vec![ELECTRICAL; own.ports.len()]))));
                }
            }
            if node.kind() != Kind::Module {
                continue;
            }
            let all = instantiations(node);
            for item in &all {
                let Some(name) = item.node.name() else { continue };
                if let Some(own) = self.primitive(name) {
                    let variant = self.variant(own, (node, &all), item);
                    self.found.push((name, variant));
                }
            }
        }
        self.found
    }
}

/// The module for each use of a primitive.
pub(crate) fn uses(tree: &SyntaxTree, parts: &Parts) -> Uses {
    let found = Finder::new(tree, parts).run(parts);
    let named = |(name, own): (Leaf<'_>, Result<Variant<'_>, Mistake>)| {
        (name.place().first, own.map(|(primitive, own)| primitive.variant(&own)))
    };
    found.into_iter().map(named).collect()
}

/// Modules without behaviour for the parts of netlists. Directives give each
/// line the place in the netlist that it is about.
fn stand_in(name: &str, own: &Interface) -> String {
    let mut text = String::new();
    let place = |text: &mut String, origin: &Origin| {
        if let Origin::Source { file, line, .. } = origin
            && !file.contains(['"', '\\', '\n'])
        {
            let _ = write!(text, "\n`line {line} \"{file}\" 0\n");
        }
    };
    place(&mut text, &own.origin);
    let ports: Vec<String> = own.ports.iter().map(|port| format!("\\{} ", port.name)).collect();
    let ports = ports.join(", ");
    let _ = write!(text, "module \\{name} ({ports}); ");
    if !ports.is_empty() {
        let _ = write!(text, "inout {ports}; {ELECTRICAL} {ports};");
    }
    for parameter in &own.parameters {
        let value = match parameter.values.first() {
            Some(Constant::Number(value)) if value.is_finite() => *value,
            _ => 0.0,
        };
        place(&mut text, &parameter.origin);
        let _ = write!(text, "parameter real \\{} = {value:e};", parameter.name);
    }
    // An analog block lets the analog side of a program with both parts take
    // care of it.
    text += "\nanalog begin end\nendmodule\n";
    text
}

impl Project {
    /// Adds what netlists define. Programs can use each of the parts that
    /// `parts` offers like a module. If several have the same name, the first
    /// counts.
    ///
    /// The nets at them have the discipline `electrical`. The parts take their
    /// domain by the name `foundation.electrical.electrical` from the host.
    #[must_use]
    pub fn circuits(mut self, parts: Arc<dyn Guest>) -> Self {
        self.input.circuits.push(parts);
        self
    }

    /// Reads the program again with what it uses of circuits, if it does.
    pub(super) fn completed(&self, mut program: Program) -> Program {
        if program.reports.has_errors() || program.is_digital() {
            return program;
        }
        let mut offered: HashMap<String, Interface> = HashMap::new();
        let mut unused: Vec<Interface> = Vec::new();
        for guest in &self.input.circuits {
            match guest.interfaces() {
                Ok(list) => {
                    for own in list {
                        match offered.entry(own.name.to_ascii_lowercase()) {
                            Entry::Occupied(_) => unused.push(own),
                            Entry::Vacant(entry) => drop(entry.insert(own)),
                        }
                    }
                }
                Err(messages) => program.reports.extend(messages),
            }
        }
        program.warn_of_hidden(&offered);
        // The places in netlists count from the first of these modules on, so
        // those of the primitives stand before them.
        let (mut text, mut circuits) = (String::new(), String::new());
        let mut parts = Parts::default();
        let mut written = BTreeSet::new();
        let missing: Vec<String> =
            program.missing(None).into_iter().map(|name| name.to_ascii_lowercase()).collect();
        for name in missing {
            program.warn_of_rivals(&name, offered.get(&name), &unused);
            if Primitive::find(&name).is_some() {
                continue;
            }
            if let Some(own) = offered.remove(&name) {
                circuits += &stand_in(&name, &own);
                parts.circuits.insert(name, own);
            }
        }
        for (_, own) in Finder::new(&program.tree, &parts).run(&parts) {
            if let Ok((primitive, own)) = own
                && written.insert(primitive.variant(&own))
            {
                text += &primitive.module(&own);
            }
        }
        text += &circuits;
        parts.others = offered.into_values().map(|own| own.name).collect();
        parts.others.sort();
        if text.is_empty() {
            program.parts = Arc::new(parts);
            return program;
        }
        let mut input = self.input.clone();
        input.parts = Some((PARTS.to_owned(), text));
        let earlier = program.reports.into_list();
        let mut program = Program::read(input, parts);
        // The parser says the same again.
        let known: Vec<Diagnostic> = program.reports.clone().into_list();
        program.reports.extend(earlier.into_iter().filter(|own| !known.contains(own)));
        program
    }
}

impl Program {
    /// Warns of modules that hide a part of a netlist.
    fn warn_of_hidden(&mut self, offered: &HashMap<String, Interface>) {
        let mut found = Vec::new();
        for node in self.tree.root().nodes() {
            let Some(name) = node.name() else { continue };
            let device = DEVICES.contains(&name.text());
            let kinds = [Kind::Module, Kind::Paramset, Kind::Primitive];
            if !kinds.contains(&node.kind()) || device {
                continue;
            }
            // Netlists make no difference between upper and lower case.
            let Some(own) = offered.get(&name.text().to_ascii_lowercase()) else { continue };
            let message = format!("`{}` hides the part of a netlist with this name", name.text());
            let warning = Diagnostic::warning("hidden-part", message);
            if let Some(token) = self.tree.tokens().get(name.place().first as usize) {
                let (sources, expansions) = (self.tree.sources(), self.tree.expansions());
                let warning = locate(warning, sources, expansions, *token, "is used instead");
                found.push(warning.at(&own.origin, "is not used"));
            }
        }
        self.reports.extend(found);
    }

    /// Warns if a name that the program uses could mean several parts. `first`
    /// is the part of a netlist that comes first, and `unused` has all others.
    fn warn_of_rivals(&mut self, name: &str, first: Option<&Interface>, unused: &[Interface]) {
        let Some(first) = first else { return };
        let warning = if Primitive::find(name).is_some() {
            let message = format!("the primitive `{name}` hides the part of a netlist");
            Diagnostic::warning("hidden-part", message).at(&first.origin, "is not used")
        } else {
            // A model may replace the device of the same name, which stands in no
            // netlist. A file can also be there twice.
            let mut rivals = unused.iter().filter(|own| own.name.eq_ignore_ascii_case(name));
            let other = rivals.find(|own| own.origin != first.origin);
            let Some(other) = other.filter(|_| !DEVICES.contains(&name)) else { return };
            let message = format!("several netlists define `{name}`, and the first one counts");
            let warning = Diagnostic::warning("hidden-part", message);
            warning.at(&first.origin, "is used").at(&other.origin, "is not used")
        };
        let warning = self.with_line(warning.help("give one of them another name"));
        self.reports.extend([warning]);
    }
}

impl<'t> Session<'t> {
    /// The module that stands for a part of a circuit simulator.
    pub fn part(&self, name: Leaf<'t>) -> Outcome<Option<Node<'t>>> {
        let uses = self.uses.get_or_init(|| uses(self.tree, self.parts));
        let modules = &self.library.parts;
        match uses.get(&name.place().first) {
            Some(Ok(variant)) => return Ok(modules.get(variant.as_str()).copied()),
            Some(Err(Mistake { place, message })) => {
                return Err(self.error(*place, "no-discipline", message.clone()));
            }
            None => {}
        }
        let lower = name.text().to_ascii_lowercase();
        if self.parts.circuits.contains_key(&lower) {
            return Ok(modules.get(lower.as_str()).copied());
        }
        let known = |list: &[&str]| list.contains(&lower.as_str());
        let (message, help) = if known(&REFERRING) {
            (
                format!("the language cannot use `{}`, which names another element", name.text()),
                "put it into a subcircuit of a netlist and use that",
            )
        } else if lower == "mesfet" {
            ("the primitive `mesfet` is not supported".to_owned(), "write a module for it")
        } else if known(&DEVICES) {
            (
                format!("the primitive `{}` needs the reader of netlists", name.text()),
                "it is there in a project of the facade, the command line and the bindings",
            )
        } else if Primitive::find(&lower).is_some() {
            (
                format!("the primitive `{}` needs the discipline `electrical`", name.text()),
                "include `disciplines.vams`",
            )
        } else {
            return Ok(None);
        };
        Err(self.error_help(name.place(), "not-available", message, help))
    }

    /// Whether a module stands for a part of a circuit simulator.
    pub fn is_part(&self, module: Node<'t>) -> bool {
        self.parts.has(self.tree, module)
    }

    /// Whether a module stands for a part of a netlist, whose names have only
    /// small letters.
    pub fn is_circuit(&self, module: Node<'t>) -> bool {
        self.parts.has(self.tree, module)
            && module.name().is_some_and(|name| self.parts.circuits.contains_key(name.text()))
    }

    /// Adapts what an instance gives to a part of a circuit: small letters for
    /// a netlist, and the number of points of a waveform.
    pub fn adapted(&self, target: &Target<'t>, given: &mut Vec<Given>) -> Outcome {
        let Target::Module(module) = target else { return Ok(()) };
        if self.is_circuit(*module) {
            for own in &mut *given {
                own.name.make_ascii_lowercase();
            }
            return Ok(());
        }
        if !self.parts.has(self.tree, *module) {
            return Ok(());
        }
        let Some(wave) = given.iter().find(|own| own.name == "wave") else { return Ok(()) };
        let times = wave.values.iter().step_by(2).map(|value| value.real().unwrap_or(f64::NAN));
        let times: Vec<f64> = times.collect();
        if wave.sizes.len() != 1 || wave.values.len() < 2 || wave.values.len() % 2 != 0 {
            let message = "`wave` needs pairs of a time and a value, such as `'{0,0, 1m,5}`";
            return Err(self.error(wave.place, "wrong-size", message));
        }
        if times
            .windows(2)
            .any(|pair| pair[0].partial_cmp(&pair[1]) != Some(std::cmp::Ordering::Less))
        {
            let message = "the times of `wave` have to rise";
            return Err(self.error(wave.place, "invalid-value", message));
        }
        let whole = |size: usize| i32::try_from(size).unwrap_or(i32::MAX);
        let point = |pair: &[Value; 2]| pair.each_ref().map(|own| own.real().unwrap_or(f64::NAN));
        let mut points: Vec<[f64; 2]> = wave.values.as_chunks().0.iter().map(point).collect();
        // A table needs two points, and a single one is a constant.
        if let [[time, level]] = points[..] {
            points.push([time + time.abs().max(1.0), level]);
        }
        let number = |name: &str, size: usize| Given {
            name: name.to_owned(),
            values: vec![Value::Integer(whole(size))],
            sizes: Vec::new(),
            ..wave.clone()
        };
        let mut added =
            vec![number(WAVE_SIZE, wave.values.len()), number(WAVE_COUNT, points.len())];
        for (column, name) in WAVE_COLUMNS.into_iter().enumerate() {
            let entry = |(place, point): (usize, &[f64; 2])| {
                Value::Real(point.get(column).copied().unwrap_or(f64::from(whole(place))))
            };
            added.push(Given {
                name: name.to_owned(),
                values: points.iter().enumerate().map(entry).collect(),
                sizes: vec![points.len()],
                ..wave.clone()
            });
        }
        given.extend(added);
        Ok(())
    }
}

/// The names of all primitives, for suggestions.
pub(crate) fn names<'n>() -> impl Iterator<Item = &'n str> {
    PRIMITIVES.iter().map(|own| own.name).chain(DEVICES)
}

/// Whether a parameter is only there for the text of a primitive.
pub(crate) fn is_internal(name: &str) -> bool {
    name == WAVE_SIZE || name == WAVE_COUNT || WAVE_COLUMNS.contains(&name)
}
