//! Converters between analog and digital nets.
//!
//! Where a port connects an analog net with a digital one, the rules in
//! `connectrules` name a module that stands between them. Each bit has a
//! converter of its own. Several ports of a net share one unless the rule
//! says `split`.

use std::collections::BTreeMap;
use std::sync::Arc;

use rustscape_digital::{Declared, NetKind, Resolution, ScopeKind};

use super::connect::{Behind, Link, Side};
use super::cross::discipline_name;
use super::discipline::is_interconnection;
use super::hierarchy::port_list;
use super::select::Thing;
use super::{Direction, Elaborator, Inner, Joint, Net, Port, Shape, Type};
use crate::mixed::{Converter, End, Flow};
use crate::model::DisciplineId;
use crate::report::{Outcome, Reported};
use crate::syntax::{Kind, Leaf, Node};

/// A line of `connectrules` that names a module.
#[derive(Clone)]
pub(super) struct Rule<'t> {
    item: Node<'t>,
    name: Leaf<'t>,
    module: Node<'t>,
    values: Option<Node<'t>>,
    split: bool,
    /// The positions of the analog and the digital port, and their names.
    analog: (usize, &'t str),
    digital: (usize, &'t str),
    analog_discipline: DisciplineId,
    digital_discipline: Arc<str>,
    /// Whether the digital port has a real number.
    real: bool,
    flow: Flow,
}

/// What the declarations of a port in a converter say.
#[derive(Default, Clone, Copy)]
struct Facts<'t> {
    direction: Option<Direction>,
    discipline: Option<Leaf<'t>>,
    real: bool,
}

/// The two bits that a port connects.
#[derive(Clone, Copy)]
struct Pair {
    outer: u32,
    inner: u32,
    analog_outside: bool,
}

/// Where a converter is needed: the scope outside, the instance and its port,
/// and the complete name of the lower net if it has none of its own.
pub(super) struct Meeting {
    pub outer: usize,
    pub instance: String,
    pub port: String,
    pub lower: Option<String>,
}

/// Converters that several ports can share: the bit outside with the number
/// of the rule, and what the ports are connected with.
pub(super) type Shared = BTreeMap<(u32, usize), Made>;

/// A converter that was made.
#[derive(Clone)]
pub(super) struct Made {
    /// Its end for the ports below, if they are digital.
    digital: Option<u32>,
    analog: End,
    /// Its place in the list of all converters.
    number: usize,
}

fn facts<'t>(module: Node<'t>, port: &str) -> Facts<'t> {
    let mut result = Facts::default();
    let mut waiting: Vec<Node<'t>> = module.nodes().collect();
    while let Some(node) = waiting.pop() {
        match node.kind() {
            Kind::Ports | Kind::Generate => waiting.extend(node.nodes()),
            Kind::PortDeclaration | Kind::NetDeclaration | Kind::VariableDeclaration => {
                let named = |own: Node<'t>| own.name().is_some_and(|name| name.text() == port);
                if !node.all(Kind::Declarator).any(named) {
                    continue;
                }
                if node.kind() == Kind::PortDeclaration {
                    result.direction = Some(super::declare::direction(node));
                }
                let discipline = node.child(Kind::TypeName).and_then(Node::name);
                result.discipline = result.discipline.or(discipline);
                result.real |= node.has("wreal") || node.has("real");
            }
            _ => {}
        }
    }
    result
}

impl<'t> Elaborator<'_, 't> {
    // --- Rules

    /// Reads the rules once.
    fn rules(&mut self) -> Vec<Rule<'t>> {
        let known = self.mixed.as_ref().and_then(|mixed| mixed.rules.clone());
        if let Some(rules) = known {
            return rules;
        }
        let block = self.mixed.as_ref().and_then(|mixed| mixed.choice.rules);
        let items = block.into_iter().flat_map(|block| block.all(Kind::ConnectItem));
        let items: Vec<_> = items.filter(|item| !item.has("resolveto")).collect();
        let rules: Vec<Rule<'t>> =
            items.into_iter().filter_map(|item| self.rule(item).ok()).collect();
        if let Some(mixed) = &mut self.mixed {
            mixed.rules = Some(rules.clone());
        }
        rules
    }

    fn rule(&self, item: Node<'t>) -> Outcome<Rule<'t>> {
        let name = item.leaves().find(|leaf| leaf.is_name()).ok_or(Reported)?;
        let module = self.session.library.by_name.get(name.text()).copied();
        let Some(module) = module.filter(|module| module.has("connectmodule")) else {
            let message = format!("there is no `connectmodule {}`", name.text());
            return Err(self.error(name.place(), "unknown-module", message));
        };
        let ports = module.child(Kind::Ports).map_or_default(port_list);
        let names: Vec<&'t str> = ports
            .iter()
            .filter_map(|port| match port.inner {
                Inner::Name(name) => Some(name),
                _ => None,
            })
            .collect();
        let [first, second] = names[..] else {
            let message = format!("the converter `{}` needs two ports", name.text());
            return Err(self.error(module.place(), "wrong-arguments", message));
        };
        let mut both = [facts(module, first), facts(module, second)];
        self.replaced(item, name, &mut both)?;
        let natures = self.session.natures();
        let discipline = |own: &Facts<'t>| own.discipline.map(|own| natures.discipline(own.text()));
        let mut known = [None, None];
        for (slot, own) in known.iter_mut().zip(&both) {
            *slot = match (discipline(own), own.discipline) {
                (Some(Some(discipline)), _) => Some(discipline),
                (Some(None), Some(name)) => {
                    let message = format!("there is no discipline `{}`", name.text());
                    return Err(self.error(name.place(), "unknown-discipline", message));
                }
                _ => None,
            };
        }
        let analog = |own: Option<DisciplineId>| own.is_some_and(|own| self.is_continuous(own));
        let position = match (analog(known[0]), analog(known[1])) {
            (true, false) => 0,
            (false, true) => 1,
            _ => {
                let message = format!(
                    "the converter `{}` needs one port with an analog discipline and one with a \
                     digital one",
                    name.text()
                );
                return Err(self.error(name.place(), "invalid-discipline", message));
            }
        };
        let other = 1 - position;
        let flow = match (both[position].direction, both[other].direction) {
            (Some(Direction::Input), Some(Direction::Output)) => Flow::ToDigital,
            (Some(Direction::Output), Some(Direction::Input)) => Flow::ToAnalog,
            (Some(Direction::Both), Some(Direction::Both)) => Flow::Both,
            _ => {
                let message = format!(
                    "the converter `{}` needs an input and an output, or two ports with `inout`",
                    name.text()
                );
                return Err(self.error(name.place(), "no-direction", message));
            }
        };
        Ok(Rule {
            item,
            name,
            module,
            values: item.child(Kind::ParameterValues),
            split: item.has("split"),
            analog: (position, names[position]),
            digital: (other, names[other]),
            analog_discipline: known[position].ok_or(Reported)?,
            digital_discipline: discipline_name(natures, known[other]),
            real: both[other].real,
            flow,
        })
    }

    /// Takes the directions and disciplines that a rule gives itself.
    fn replaced(&self, item: Node<'t>, name: Leaf<'t>, both: &mut [Facts<'t>; 2]) -> Outcome {
        let mut found = 0;
        let mut direction = None;
        for leaf in item.leaves().skip_while(|leaf| leaf.place() != name.place()).skip(1) {
            match leaf.raw() {
                "input" => direction = Some(Direction::Input),
                "output" => direction = Some(Direction::Output),
                "inout" => direction = Some(Direction::Both),
                _ if leaf.is_name() => {
                    // A comma can also stand before the first one.
                    let slot = both.get_mut(found).ok_or_else(|| {
                        let message = "a rule for a converter has two disciplines";
                        self.error(leaf.place(), "wrong-arguments", message)
                    })?;
                    slot.discipline = Some(leaf);
                    slot.direction = direction.take().or(slot.direction);
                    found += 1;
                }
                _ => {}
            }
        }
        if found == 1 {
            let message = "a rule for a converter has two disciplines or none";
            return Err(self.error(item.place(), "wrong-arguments", message));
        }
        Ok(())
    }

    // --- Nets

    /// The net to which a bit belongs.
    pub(super) fn net_at(&self, bit: u32) -> usize {
        self.nets.partition_point(|net| net.first <= bit).saturating_sub(1)
    }

    fn is_analog_bit(&self, bit: u32) -> bool {
        let net = self.net_at(bit);
        self.mixed.as_ref().is_some_and(|mixed| mixed.continuous.contains(&net))
    }

    /// The position of a bit from the first index on, and the index as it is
    /// written.
    fn bit_name(&self, bit: u32) -> (usize, String) {
        let own = &self.nets[self.net_at(bit)];
        let offset = (bit - own.first) % own.shape.width.max(1);
        let element = own.shape.width.saturating_sub(offset + 1);
        let index = own.shape.range.map_or(String::new(), |(first, last)| {
            let step = i64::from(offset);
            format!("[{}]", if first >= last { last + step } else { last - step })
        });
        (element as usize, index)
    }

    fn end_of(&self, bit: u32) -> End {
        let own = &self.nets[self.net_at(bit)];
        let module = self.scopes[self.scopes[own.scope].module].path.clone();
        let net = format!("{}{}", self.prefix(own.scope), own.name);
        End { module, net, element: self.bit_name(bit).0 }
    }

    /// The complete name of a bit, for messages.
    fn shown_bit(&self, bit: u32) -> String {
        let number = self.net_at(bit);
        let own = &self.nets[number];
        let outside = self.mixed.as_ref().and_then(|mixed| mixed.outside.get(&number));
        if let Some((name, first)) = outside {
            return match first {
                Some(first) => format!("bit {} of {name}", first + bit - own.first),
                None => name.clone(),
            };
        }
        format!("{}.{}{}", self.scopes[own.scope].path, own.name, self.bit_name(bit).1)
    }

    /// A net that the program does not write.
    fn hidden_net(&mut self, scope: usize, name: &'t str, width: u32, real: bool) -> Vec<u32> {
        let first = super::emit::position(self.joined.len());
        let bits: Vec<u32> = (first..first + width).collect();
        self.joined.extend(&bits);
        self.kinds.resize(self.joined.len(), NetKind::Wire);
        let declared = if real { Declared::RealNet } else { Declared::Net(NetKind::Wire) };
        if real {
            self.reals.extend(bits.iter().map(|bit| (*bit, Resolution::default())));
        }
        let range = (width > 1).then(|| (i64::from(width) - 1, 0));
        self.nets.push(Net {
            name,
            scope,
            shape: Shape { declared, signed: false, range, width },
            dimensions: Vec::new(),
            delay: None,
            first,
            direction: None,
            aliases: None,
        });
        let number = self.nets.len() - 1;
        if let Some(mixed) = &mut self.mixed {
            mixed.hidden_nets.insert(number);
        }
        bits
    }

    /// Notes what a net without a name of its own stands for.
    fn name_outside(&mut self, scope: usize, node: Node<'t>, bit: u32, first: Option<u32>) {
        let text = node.text().split_whitespace().collect::<Vec<_>>().join(" ");
        let path = &self.scopes[scope].path;
        let is_name = is_interconnection(node) && !text.starts_with('{');
        let name = if is_name { format!("{path}.{text}") } else { format!("{text} in {path}") };
        let net = self.net_at(bit);
        if let Some(mixed) = &mut self.mixed {
            mixed.outside.insert(net, (name, first));
        }
    }

    // --- Ports

    /// Connects a port if one of both sides is analog. Returns whether it
    /// was.
    pub(super) fn cross_port(
        &mut self,
        joint: &Joint<'t>,
        port: &Port<'t>,
        behind: &Behind<'t>,
        outer: Option<Node<'t>>,
        links: &mut Vec<Link<'t>>,
    ) -> Outcome<bool> {
        if self.mixed.is_none() {
            return Ok(false);
        }
        let (inside, inner, width, direction) = behind;
        let some = |own: &Self, bits: &[u32]| bits.iter().any(|bit| own.is_analog_bit(*bit));
        let analog = inner.as_ref().is_some_and(|bits| some(self, bits));
        let Some(outer) = outer else { return Ok(analog) };
        let nets =
            if is_interconnection(outer) { self.net_bits(joint.outer, outer)? } else { None };
        let outside = nets.as_ref().is_some_and(|bits| some(self, bits));
        if !analog && !outside {
            return Ok(false);
        }
        let own_width = match &nets {
            Some(nets) => super::emit::position(nets.len()),
            None => match self.kind(joint.outer, outer)? {
                Type::Real => 1,
                Type::Bits { width, .. } => width,
            },
        };
        let width = inner.as_ref().map_or(*width, |bits| super::emit::position(bits.len()));
        let slice = joint.element.and_then(|(position, count)| {
            (own_width != width && u64::from(own_width) == u64::from(width) * u64::from(count))
                .then_some((own_width, position * width))
        });
        let name = port.name.unwrap_or("port");
        let nets = match nets {
            Some(nets) => match slice {
                Some((_, first)) => nets[first as usize..(first + width) as usize].to_vec(),
                None => nets,
            },
            None if *direction == Direction::Input => {
                let real = self.kind(joint.outer, outer)? == Type::Real;
                let to = self.hidden_net(joint.inner, name, if real { 1 } else { width }, real);
                let first = slice.map_or(0, |(_, first)| first);
                let first = (own_width > 1).then_some(first);
                self.name_outside(joint.outer, outer, to[0], first);
                let from = Side::Expression(joint.outer, outer);
                links.push(Link { from, to: to.clone(), slice });
                to
            }
            None => {
                let message = format!("the port `{name}` is no input, so a net must be connected");
                return Err(self.error(outer.place(), "invalid-target", message));
            }
        };
        let inner = if let Some(inner) = inner {
            inner.clone()
        } else {
            let real = matches!(inside, Side::Thing(_, Thing::Variable(own))
                if self.variables[*own].shape.is_real());
            let to = self.hidden_net(joint.inner, name, if real { 1 } else { width }, real);
            self.copy_discipline(*inside, &to);
            links.push(Link { from: *inside, to: to.clone(), slice: None });
            to
        };
        if nets.len() != inner.len() {
            let message = format!(
                "the port `{name}` has {} nets, but {} are connected",
                inner.len(),
                nets.len()
            );
            return Err(self.error(outer.place(), "wrong-size", message));
        }
        let all = |own: &Self, bits: &[u32]| bits.iter().all(|bit| own.is_analog_bit(*bit));
        if all(self, &nets) && all(self, &inner) {
            // The analog side connects them.
            return Ok(true);
        }
        self.connect_pairs(joint, port, outer, (&nets, &inner), *direction, links)?;
        Ok(true)
    }

    /// Gives a hidden net the discipline of the variable behind it.
    fn copy_discipline(&mut self, from: Side<'t>, to: &[u32]) {
        let Some(bit) = to.first() else { return };
        let net = self.net_at(*bit);
        if let (Side::Thing(_, thing), Some(mixed)) = (from, &mut self.mixed)
            && let Some(own) = mixed.disciplines.get(&thing).copied()
        {
            mixed.disciplines.insert(Thing::Net(net), own);
        }
    }

    fn connect_pairs(
        &mut self,
        joint: &Joint<'t>,
        port: &Port<'t>,
        node: Node<'t>,
        (nets, inner): (&[u32], &[u32]),
        direction: Direction,
        links: &mut Vec<Link<'t>>,
    ) -> Outcome {
        let index = self.scopes[joint.inner].ports.iter().position(|own| own.place == port.place);
        let path = self.scopes[joint.inner].path.clone();
        if let (Some(mixed), Some(index)) = (&mut self.mixed, index) {
            mixed.converted.insert((path, index));
        }
        let meeting = Meeting {
            outer: joint.outer,
            instance: self.scopes[joint.inner].name.clone(),
            port: port.name.unwrap_or("port").to_owned(),
            lower: None,
        };
        for (outer, inner) in nets.iter().zip(inner) {
            match (self.is_analog_bit(*outer), self.is_analog_bit(*inner)) {
                (false, false) => self.join(*outer, *inner),
                (true, true) => {
                    let ends = (self.end_of(*outer), self.end_of(*inner));
                    if let Some(mixed) = &mut self.mixed {
                        mixed.joins.push(ends);
                    }
                }
                (analog_outside, _) => {
                    let pair = Pair { outer: *outer, inner: *inner, analog_outside };
                    self.convert(&meeting, node, pair, direction, links)?;
                }
            }
        }
        Ok(())
    }

    /// Puts converters between analog nets and a terminal of a gate, which gets
    /// bits of its own.
    pub(super) fn cross_terminal(
        &mut self,
        meeting: &Meeting,
        node: Node<'t>,
        nets: &[u32],
        direction: Direction,
        links: &mut Vec<Link<'t>>,
    ) -> Outcome {
        if !nets.iter().any(|bit| self.is_analog_bit(*bit)) {
            return Ok(());
        }
        let width = super::emit::position(nets.len());
        let inner = self.hidden_net(meeting.outer, "gate", width, false);
        for (outer, inner) in nets.iter().zip(&inner) {
            if self.is_analog_bit(*outer) {
                let pair = Pair { outer: *outer, inner: *inner, analog_outside: true };
                self.convert(meeting, node, pair, direction, links)?;
            } else {
                self.join(*outer, *inner);
            }
        }
        if let Some(mixed) = &mut self.mixed {
            mixed.terminals.insert((meeting.outer, node.place()), inner);
        }
        Ok(())
    }

    /// Puts a converter between two bits, or uses one that is there.
    fn convert(
        &mut self,
        meeting: &Meeting,
        node: Node<'t>,
        pair: Pair,
        direction: Direction,
        links: &mut Vec<Link<'t>>,
    ) -> Outcome {
        let flow = match (direction, pair.analog_outside) {
            (Direction::Both, _) => Flow::Both,
            (Direction::Input, true) | (Direction::Output, false) => Flow::ToDigital,
            (Direction::Input, false) | (Direction::Output, true) => Flow::ToAnalog,
        };
        let (analog, digital) =
            if pair.analog_outside { (pair.outer, pair.inner) } else { (pair.inner, pair.outer) };
        if !self.can_join(&[digital]) {
            let what = "a net with a delay at a converter";
            return Err(self.refuse_mixed(node.place(), what, "7.7"));
        }
        let (number, rule) = self.fitting(node, analog, digital, flow)?;
        let hidden = self
            .mixed
            .as_ref()
            .is_some_and(|mixed| mixed.hidden_nets.contains(&self.net_at(pair.outer)));
        let split = rule.split || hidden;
        let key = (pair.outer, number);
        let shared = self.mixed.as_ref().and_then(|mixed| mixed.shared.get(&key).cloned());
        if let Some(made) = shared.filter(|_| !split) {
            let lower = meeting.lower.clone().unwrap_or_else(|| self.shown_bit(pair.inner));
            if let Some(bit) = made.digital {
                self.join(bit, pair.inner);
            } else {
                let end = self.end_of(pair.inner);
                if let Some(mixed) = &mut self.mixed {
                    mixed.joins.push((made.analog.clone(), end));
                }
            }
            if let Some(mixed) = &mut self.mixed {
                mixed.converters[made.number].below.push(lower);
            }
            return Ok(());
        }
        let (_, index) = self.bit_name(pair.outer);
        let name = self.nets[self.net_at(pair.outer)].name;
        let name = if split {
            format!("{name}__{}__{}{index}", meeting.instance, meeting.port)
        } else {
            let below = if pair.analog_outside {
                Arc::clone(&rule.digital_discipline)
            } else {
                discipline_name(self.session.natures(), Some(rule.analog_discipline))
            };
            format!("{name}__{}__{below}{index}", rule.name.text())
        };
        let made = self.new_converter(meeting.outer, name, &rule, (analog, digital), links)?;
        let above = self.shown_bit(pair.outer);
        let below = meeting.lower.clone().unwrap_or_else(|| self.shown_bit(pair.inner));
        if let Some(mixed) = &mut self.mixed {
            let own = &mut mixed.converters[made.number];
            own.above = above;
            own.below = vec![below];
            if !split {
                let digital = pair.analog_outside.then_some(digital);
                mixed.shared.insert(key, Made { digital, ..made });
            }
        }
        Ok(())
    }

    /// The rule for two nets.
    fn fitting(
        &mut self,
        node: Node<'t>,
        analog: u32,
        digital: u32,
        flow: Flow,
    ) -> Outcome<(usize, Rule<'t>)> {
        let rules = self.rules();
        let natures = self.session.natures();
        let discipline = |own: &Self, bit: u32| {
            let thing = Thing::Net(own.net_at(bit));
            own.mixed.as_ref().and_then(|mixed| mixed.disciplines.get(&thing).copied())
        };
        let analog_own = discipline(self, analog);
        let digital_own = discipline(self, digital).map_or_else(
            || {
                let settings = self.session.settings(node.place());
                settings.discipline.unwrap_or_else(|| "logic".into())
            },
            |own| discipline_name(natures, Some(own)),
        );
        let real = self.reals.contains_key(&digital);
        let fits = |rule: &Rule<'t>| {
            Some(rule.analog_discipline) == analog_own
                && rule.digital_discipline == digital_own
                && rule.real == real
                && rule.flow == flow
        };
        let found: Vec<usize> = (0..rules.len()).filter(|index| fits(&rules[*index])).collect();
        match found[..] {
            [one] => Ok((one, rules[one].clone())),
            [first, second, ..] => {
                let message = format!(
                    "two rules fit the nets `{}` and `{}`",
                    self.shown_bit(analog),
                    self.shown_bit(digital)
                );
                let error = rustscape_ir::Diagnostic::error("ambiguous-rule", message);
                let error = self.session.at(error, rules[first].item.place(), "the first one");
                let error = self.session.at(error, rules[second].item.place(), "the second one");
                Err(self.session.push(error))
            }
            [] => {
                let kind = if real { "with real numbers " } else { "" };
                let (from, to) = match flow {
                    Flow::ToAnalog => ("digital", "analog"),
                    Flow::ToDigital => ("analog", "digital"),
                    Flow::Both => ("analog or digital", "other"),
                };
                let message = format!(
                    "no rule connects the net `{}` of the discipline `{}` with the net `{}` {kind}\
                     of the discipline `{digital_own}`",
                    self.shown_bit(analog),
                    discipline_name(natures, analog_own),
                    self.shown_bit(digital),
                );
                let help = if self.mixed.as_ref().is_some_and(|own| own.choice.rules.is_none()) {
                    "the program has no `connectrules`; `` `include \"connect.vams\" `` brings \
                     some for `electrical` and `logic`"
                        .to_owned()
                } else {
                    format!(
                        "add a `connect` for a converter from the {from} side to the {to} side to \
                         the `connectrules`"
                    )
                };
                Err(self.error_help(node.place(), "no-connect-rule", message, help))
            }
        }
    }

    fn new_converter(
        &mut self,
        outer: usize,
        name: String,
        rule: &Rule<'t>,
        (analog, digital): (u32, u32),
        links: &mut Vec<Link<'t>>,
    ) -> Outcome<Made> {
        let scope = self.scope(outer, name, ScopeKind::Module, rule.module)?;
        if let Some(values) = rule.values {
            let foreign = rule.module.all(Kind::Parameter).any(|node| {
                node.all(Kind::Declarator).any(|one| super::cross::is_foreign(node, one))
            });
            if foreign {
                let what = "values from a rule for a converter with parameters that are texts or \
                    arrays";
                return Err(self.refuse_mixed(values.place(), what, "7.6"));
            }
            self.pass_parameters(outer, scope, values, rule.module)?;
        }
        if let Some(mixed) = &mut self.mixed {
            mixed.converting = true;
        }
        self.module(scope, rule.module);
        if let Some(mixed) = &mut self.mixed {
            mixed.converting = false;
            mixed.analog.insert(scope);
        }
        self.settle_declared();
        if !self.scopes[scope]
            .children
            .values()
            .all(|child| self.scopes[*child].kind != ScopeKind::Module)
        {
            let what = "an instance within a `connectmodule`";
            return Err(self.refuse_mixed(rule.module.place(), what, "7.5"));
        }
        let port = self.scopes[scope].ports[rule.digital.0].clone();
        let behind = self.inside(scope, &port)?.ok_or(Reported)?;
        self.attach(rule.flow, &behind, digital, links)?;
        let path = self.scopes[scope].path.clone();
        let end = End { module: path.clone(), net: rule.analog.1.to_owned(), element: 0 };
        let ends = (end.clone(), self.end_of(analog));
        let natures = self.session.natures();
        let converter = Converter {
            path,
            module: rule.module,
            rule: rule.item,
            above: String::new(),
            below: Vec::new(),
            flow: rule.flow,
            analog: discipline_name(natures, Some(rule.analog_discipline)),
            digital: Arc::clone(&rule.digital_discipline),
        };
        let mixed = self.mixed.as_mut().ok_or(Reported)?;
        mixed.joins.push(ends);
        mixed.converters.push(converter);
        Ok(Made { digital: None, analog: end, number: mixed.converters.len() - 1 })
    }

    /// Connects the digital port of a converter with a bit.
    fn attach(
        &mut self,
        flow: Flow,
        behind: &Behind<'t>,
        digital: u32,
        links: &mut Vec<Link<'t>>,
    ) -> Outcome {
        let (side, bits, ..) = behind;
        let bit = match bits.as_deref() {
            Some([bit]) => *bit,
            None if flow == Flow::ToDigital => {
                links.push(Link { from: *side, to: vec![digital], slice: None });
                return Ok(());
            }
            _ => return Err(Reported),
        };
        if flow != Flow::Both {
            self.join(digital, bit);
            return Ok(());
        }
        // What drives the net goes to the converter, and only what comes from
        // there goes to all that read the net.
        let own = self.net_at(digital);
        let (scope, name) = (self.nets[own].scope, self.nets[own].name);
        let seen = self.hidden_net(scope, name, 1, false)[0];
        if let Some(mixed) = &mut self.mixed {
            mixed.received.push((digital, seen));
            mixed.reads.insert(bit, digital);
            mixed.drives.insert(bit, seen);
        }
        Ok(())
    }
}
