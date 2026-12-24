//! Nets that ports connect, and the signals that hold them.

use rustscape_digital::{
    Declared, Delay, Item, NetKind, Part, Scope as Place, ScopeKind, Signal, SignalKind,
};

use super::routine::storage;
use super::select::{Bits, Thing, plain};
use super::{Elaborator, Named, Symbol, elements};
use crate::report::Outcome;
use crate::syntax::{Kind, Node};

/// The kind of a net that a port connects to one inside of an instance.
fn joined_kind(outer: NetKind, inner: NetKind) -> NetKind {
    let supply = |kind| matches!(kind, NetKind::Supply0 | NetKind::Supply1);
    match (outer, inner) {
        (NetKind::Wire, inner) => inner,
        (outer, inner) if supply(inner) && !supply(outer) => inner,
        (outer, _) => outer,
    }
}

impl<'t> Elaborator<'_, 't> {
    /// The bit that stands for a bit and all that are joined with it.
    fn root(&mut self, bit: u32) -> u32 {
        let mut present = bit;
        while self.joined[present as usize] != present {
            let next = self.joined[self.joined[present as usize] as usize];
            self.joined[present as usize] = next;
            present = next;
        }
        present
    }

    /// Makes one of two bits, of which the first is outside of the instance.
    pub(super) fn join(&mut self, outer: u32, inner: u32) {
        let (outer, inner) = (self.root(outer), self.root(inner));
        if outer == inner {
            return;
        }
        let kind = joined_kind(self.kinds[outer as usize], self.kinds[inner as usize]);
        let (first, other) = (outer.min(inner), outer.max(inner));
        self.joined[other as usize] = first;
        self.kinds[first as usize] = kind;
    }

    /// The bits of nets that an expression with constant indices stands for,
    /// the lowest one first; nothing if it is something else.
    pub(super) fn net_bits(&mut self, scope: usize, node: Node<'t>) -> Outcome<Option<Vec<u32>>> {
        let node = plain(node);
        if node.kind() == Kind::Concat {
            let mut result = Vec::new();
            for part in node.expressions().rev() {
                match self.net_bits(scope, part)? {
                    Some(bits) => result.extend(bits),
                    None => return Ok(None),
                }
            }
            return Ok(Some(result));
        }
        if node.kind() != Kind::Name {
            return Ok(None);
        }
        let found = self.find(scope, node)?;
        let Symbol::Net(net) = found.symbol else { return Ok(None) };
        let own = self.select(scope, node)?;
        let Some(element) = self.fixed_element(scope, &own)? else { return Ok(None) };
        let width = own.shape.width;
        let first = self.nets[net].first + element * width;
        Ok(match own.bits {
            Bits::All => Some((first..first + width).collect()),
            Bits::Fixed(offset, count) => match u32::try_from(offset) {
                Ok(offset) if offset + count <= width => {
                    Some((first + offset..first + offset + count).collect())
                }
                _ => None,
            },
            _ => None,
        })
    }

    /// Whether all bits belong to nets without a delay of their own.
    pub(super) fn can_join(&self, bits: &[u32]) -> bool {
        bits.iter().all(|bit| {
            let after = self.nets.partition_point(|net| net.first <= *bit);
            after.checked_sub(1).is_some_and(|net| self.nets[net].delay.is_none())
        })
    }

    /// Bits as parts of signals, the highest ones first.
    pub(super) fn bit_parts(&self, bits: impl DoubleEndedIterator<Item = u32>) -> Vec<Part> {
        let mut result: Vec<Part> = Vec::new();
        for bit in bits.rev() {
            let root = self.joined[bit as usize];
            let Some((first, signal)) = self.net_signals.range(..=root).next_back() else {
                continue;
            };
            let (signal, offset) = (*signal, root - first);
            match result.last_mut() {
                Some(last) if last.signal == signal && last.offset == offset + 1 => {
                    last.offset = offset;
                    last.width += 1;
                }
                _ => result.push(Part { signal, offset, width: 1 }),
            }
        }
        result
    }

    pub(super) fn parts_of(&self, first: u32, width: u32) -> Vec<Part> {
        self.bit_parts(first..first + width)
    }

    // --- Signals

    /// Gives all nets and variables their signals. After this, no nets can be
    /// joined.
    pub(super) fn number_signals(&mut self) {
        for bit in 0..super::emit::position(self.joined.len()) {
            let root = self.root(bit);
            self.joined[bit as usize] = root;
        }
        for net in 0..self.nets.len() {
            let own = &self.nets[net];
            let (first, width, scope) = (own.first, own.shape.width, own.scope);
            let count = elements(&own.dimensions).unwrap_or(1);
            let delay_node = own.delay;
            let name = format!("{}.{}", self.scopes[scope].path, own.name);
            let charge = matches!(own.shape.declared, Declared::Net(NetKind::Charge(_)));
            let (mut delay, mut lasting) = (Delay::default(), None);
            if let Some(node) = delay_node {
                if charge && node.expressions().count() == 3 {
                    if let Ok(values) = self.delays(scope, node, 3) {
                        delay = Delay {
                            rise: values[0],
                            fall: values[1],
                            off: values[0].min(values[1]),
                        };
                        lasting = Some(values[2]);
                    }
                } else {
                    delay = self.driver_delay(scope, Some(node), 3).unwrap_or_default();
                }
            }
            let mut start = first;
            for element in 0..count {
                let bits = start..start + width;
                if bits.clone().any(|bit| self.joined[bit as usize] == bit) {
                    let kind = SignalKind::Net {
                        width,
                        kinds: self.kinds_of(bits),
                        delay,
                        decay: lasting,
                    };
                    let name = if count > 1 || !self.nets[net].dimensions.is_empty() {
                        format!("{name}[{}]", self.element_name(net, element))
                    } else {
                        name.clone()
                    };
                    let signal = self.signal(name, kind);
                    self.net_signals.insert(start, signal);
                }
                start += width;
            }
        }
        for variable in 0..self.variables.len() {
            if self.has_signal(variable) {
                let own = &self.variables[variable];
                let name = format!("{}.{}", self.scopes[own.scope].path, own.name);
                let kind = storage(own.shape, &own.dimensions);
                self.variables[variable].signal = self.signal(name, kind);
            }
        }
    }

    fn signal(&mut self, name: String, kind: SignalKind) -> u32 {
        let signals = &mut self.out.program.signals;
        signals.push(Signal { name, kind });
        super::emit::position(signals.len() - 1)
    }

    /// Bits of the same kind next to each other.
    fn kinds_of(&self, bits: std::ops::Range<u32>) -> Vec<(u32, u32, NetKind)> {
        let first = bits.start;
        let mut result: Vec<(u32, u32, NetKind)> = Vec::new();
        for bit in bits {
            let own = self.joined[bit as usize] == bit;
            let kind = if own { self.kinds[bit as usize] } else { NetKind::Wire };
            match result.last_mut() {
                Some((_, count, last)) if *last == kind => *count += 1,
                _ => result.push((bit - first, 1, kind)),
            }
        }
        result
    }

    /// The indices of an element of an array of nets, as they are written.
    fn element_name(&self, net: usize, element: u64) -> String {
        let mut rest = element;
        let mut names = Vec::new();
        for limits in self.nets[net].dimensions.iter().rev() {
            let size = limits.0.abs_diff(limits.1) + 1;
            let step = i64::try_from(rest % size).unwrap_or(0);
            rest /= size;
            let up = limits.0 <= limits.1;
            names.push((if up { limits.0 + step } else { limits.0 - step }).to_string());
        }
        names.reverse();
        names.join("][")
    }

    /// Lists all scopes, nets and variables with their names.
    pub(super) fn list_items(&mut self) {
        self.out.program.scopes = self
            .scopes
            .iter()
            .map(|scope| Place {
                name: scope.name.clone(),
                parent: scope.parent.map(super::emit::position),
                kind: scope.kind,
                definition: if scope.kind == ScopeKind::Module {
                    scope.definition.to_owned()
                } else {
                    String::new()
                },
            })
            .collect();
        let mut items = Vec::new();
        for named in &self.named {
            match *named {
                Named::Net(net) => self.net_items(net, &mut items),
                Named::Variable(variable) if self.has_signal(variable) => {
                    let own = &self.variables[variable];
                    let width = own.shape.width;
                    items.push(Item {
                        name: own.name.to_owned(),
                        scope: super::emit::position(own.scope),
                        declared: own.shape.declared,
                        range: own.shape.range,
                        elements: own.dimensions.first().copied(),
                        signed: own.shape.signed,
                        parts: vec![Part { signal: own.signal, offset: 0, width }],
                    });
                }
                Named::Variable(_) => {}
            }
        }
        items.sort_by_key(|item| item.scope);
        self.out.program.items = items;
    }

    fn net_items(&self, net: usize, items: &mut Vec<Item>) {
        let own = &self.nets[net];
        let width = own.shape.width;
        for element in 0..elements(&own.dimensions).unwrap_or(1) {
            let first = own.first + u32::try_from(element).unwrap_or(0) * width;
            let name = if own.dimensions.is_empty() {
                own.name.to_owned()
            } else {
                format!("{}[{}]", own.name, self.element_name(net, element))
            };
            items.push(Item {
                name,
                scope: super::emit::position(own.scope),
                declared: own.shape.declared,
                range: own.shape.range,
                elements: None,
                signed: own.shape.signed,
                parts: self.parts_of(first, width),
            });
        }
    }

    /// The direction of the port to which a name inside of an instance
    /// belongs.
    pub(super) fn direction_of(&self, thing: Thing) -> Option<super::Direction> {
        match thing {
            Thing::Net(net) => self.nets[net].direction,
            Thing::Variable(variable) => self.variables[variable].direction,
        }
    }
}
