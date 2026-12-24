//! Elements and parts of vectors and arrays.

use rustscape_digital::{MAX_WIDTH, Op, Part, SignalId, Value, Variable as Place};

use super::{Elaborator, Limits, Shape, Symbol, Type, elements};
use crate::report::Outcome;
use crate::syntax::{Kind, Node};

/// Some bits of a vector.
#[derive(Clone, Copy)]
pub(super) enum Bits<'t> {
    All,
    /// A known place: how far the lowest bit is from the lowest one of the
    /// vector.
    Fixed(i64, u32),
    /// The number of one bit.
    One(Node<'t>),
    /// `[base +: width]`
    Up(Node<'t>, u32),
    /// `[base -: width]`
    Down(Node<'t>, u32),
}

/// A net or variable with its indices.
pub(super) struct Selected<'t> {
    pub thing: Thing,
    pub shape: Shape,
    pub dimensions: Vec<Limits>,
    /// The indices of an element of an array.
    pub elements: Vec<Node<'t>>,
    pub bits: Bits<'t>,
    pub place: crate::syntax::Place,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Thing {
    Net(usize),
    Variable(usize),
}

impl Selected<'_> {
    pub fn kind(&self) -> Type {
        match self.bits {
            Bits::All => self.shape.kind(),
            Bits::One(_) => Type::Bits { width: 1, signed: false },
            Bits::Fixed(_, width) | Bits::Up(_, width) | Bits::Down(_, width) => {
                Type::Bits { width, signed: false }
            }
        }
    }

    /// Whether it is the whole of something that is no array.
    pub fn is_whole(&self) -> bool {
        self.dimensions.is_empty() && matches!(self.bits, Bits::All)
    }
}

/// The scale and the summand that make an offset of an index.
fn offset(limits: Limits) -> (i8, i64) {
    // The last number belongs to the lowest bit.
    if limits.0 >= limits.1 { (1, limits.1.saturating_neg()) } else { (-1, limits.1) }
}

/// The same for elements, of which the first number belongs to the first one.
fn element_offset(limits: Limits) -> (i8, i64) {
    if limits.0 <= limits.1 { (1, limits.0.saturating_neg()) } else { (-1, limits.0) }
}

impl<'t> Elaborator<'_, 't> {
    /// A name that stands for a net or variable, with its indices.
    pub(super) fn select(&mut self, scope: usize, node: Node<'t>) -> Outcome<Selected<'t>> {
        let found = self.find(scope, node)?;
        let (thing, shape, dimensions) = match found.symbol {
            Symbol::Net(net) => {
                let own = &self.nets[net];
                (Thing::Net(net), own.shape, own.dimensions.clone())
            }
            Symbol::Variable(variable) => {
                let own = &self.variables[variable];
                (Thing::Variable(variable), own.shape, own.dimensions.clone())
            }
            Symbol::Analog(_) => {
                let message = format!("`{}` belongs to the analog part", node.text());
                let help = "an analog block gives it its value; digital code can only read it";
                return Err(self.error_help(node.place(), "invalid-target", message, help));
            }
            _ => {
                let message = format!("`{}` is neither a net nor a variable", node.text());
                return Err(self.error(node.place(), "type-mismatch", message));
            }
        };
        self.selected(scope, node, thing, shape, dimensions, &found.indices)
    }

    pub(super) fn selected(
        &mut self,
        scope: usize,
        node: Node<'t>,
        thing: Thing,
        shape: Shape,
        dimensions: Vec<Limits>,
        indices: &[Node<'t>],
    ) -> Outcome<Selected<'t>> {
        let count = dimensions.len();
        if indices.len() < count {
            let message =
                format!("`{}` is an array, which can only be used by its elements", node.text());
            return Err(self.error(node.place(), "index-range", message));
        }
        let mut chosen = Vec::with_capacity(count);
        for index in &indices[..count] {
            let mut parts = index.expressions();
            let (Some(one), None) = (parts.next(), parts.next()) else {
                let message = "an element of an array has one number";
                return Err(self.error(index.place(), "index-range", message));
            };
            chosen.push(one);
        }
        let bits = match &indices[count..] {
            [] => Bits::All,
            [index] => self.part(scope, *index, shape)?,
            [_, second, ..] => {
                let message = "there is no index after that of a bit or part";
                return Err(self.error(second.place(), "index-range", message));
            }
        };
        Ok(Selected { thing, shape, dimensions, elements: chosen, bits, place: node.place() })
    }

    /// The bits that an index selects.
    pub(super) fn part(
        &mut self,
        scope: usize,
        index: Node<'t>,
        shape: Shape,
    ) -> Outcome<Bits<'t>> {
        let Some(range) = shape.range.filter(|_| !shape.is_real()) else {
            let message = "only a vector has bits with a number";
            return Err(self.error(index.place(), "index-range", message));
        };
        let mut parts = index.expressions();
        let Some(first) = parts.next() else { return Err(crate::report::Reported) };
        let (scale, add) = offset(range);
        let at = |number: i64| {
            number.checked_mul(i64::from(scale)).and_then(|number| number.checked_add(add))
        };
        let outside = |own: &Self| {
            let message = format!(
                "the bits [{}] are not all within [{}:{}], so some are unknown",
                index.text().trim_matches(['[', ']']),
                range.0,
                range.1
            );
            own.warning(index.place(), "index-range", &message, "");
        };
        let Some(second) = parts.next() else {
            self.whole_type(scope, first)?;
            // A constant number is looked at now.
            let fixed = self.quietly(|own| own.whole(scope, first)).and_then(at);
            return Ok(match fixed {
                Some(offset) => {
                    if offset < 0 || offset >= i64::from(shape.width) {
                        outside(self);
                    }
                    Bits::Fixed(offset, 1)
                }
                None => Bits::One(first),
            });
        };
        let second_value = self.whole(scope, second)?;
        let width = |own: &Self, width: i64| {
            let fits = u32::try_from(width).ok();
            fits.filter(|width| (1..=MAX_WIDTH).contains(width)).ok_or_else(|| {
                let message = format!("a part has between 1 and {MAX_WIDTH} bits");
                own.error(second.place(), "invalid-value", message)
            })
        };
        if !index.has(":") {
            self.whole_type(scope, first)?;
            let width = width(self, second_value)?;
            return Ok(if index.has("+:") {
                Bits::Up(first, width)
            } else {
                Bits::Down(first, width)
            });
        }
        let first_value = self.whole(scope, first)?;
        let falling = range.0 >= range.1;
        if first_value != second_value && (first_value > second_value) != falling {
            let message = format!(
                "the part has the opposite direction of the declaration [{}:{}]",
                range.0, range.1
            );
            return Err(self.error(index.place(), "index-range", message));
        }
        let distance = first_value.abs_diff(second_value).saturating_add(1);
        let width = width(self, i64::try_from(distance).unwrap_or(i64::MAX))?;
        let Some(offset) = at(second_value) else {
            return Err(self.error(index.place(), "index-range", "the number is too large"));
        };
        if offset < 0 || offset.saturating_add(i64::from(width)) > i64::from(shape.width) {
            outside(self);
        }
        Ok(Bits::Fixed(offset, width))
    }

    /// Makes sure that an index is no real number.
    fn whole_type(&mut self, scope: usize, node: Node<'t>) -> Outcome {
        if self.kind(scope, node)? == Type::Real {
            let message = "an index cannot be a real number";
            return Err(self.error(node.place(), "type-mismatch", message));
        }
        Ok(())
    }

    /// Puts an index on the stack.
    fn index(
        &mut self,
        scope: usize,
        node: Node<'t>,
        (scale, add): (i8, i64),
        count: Option<u32>,
    ) -> Outcome {
        let kind = self.kind(scope, node)?;
        self.whole_type(scope, node)?;
        self.expression(scope, node, kind)?;
        self.op(Op::Index { signed: kind.is_signed(), scale, add, count });
        Ok(())
    }

    /// Puts the position of an element on the stack.
    pub(super) fn element_index(
        &mut self,
        scope: usize,
        nodes: &[Node<'t>],
        dimensions: &[Limits],
    ) -> Outcome {
        for (position, (node, limits)) in nodes.iter().zip(dimensions).enumerate() {
            let size = elements(&[*limits]).and_then(|size| u32::try_from(size).ok());
            let size = size.unwrap_or(u32::MAX);
            self.index(scope, *node, element_offset(*limits), Some(size))?;
            if position > 0 {
                self.op(Op::Dimension(size));
            }
        }
        Ok(())
    }

    /// Puts the lowest bit of a part on the stack and returns the number of
    /// bits, or nothing for all of them.
    pub(super) fn bit_index(
        &mut self,
        scope: usize,
        bits: Bits<'t>,
        shape: Shape,
    ) -> Outcome<Option<u32>> {
        let range = shape.range.unwrap_or((0, 0));
        let falling = range.0 >= range.1;
        let (scale, add) = offset(range);
        match bits {
            Bits::All => Ok(None),
            Bits::Fixed(offset, width) => {
                self.push_number(offset);
                self.op(Op::Index { signed: true, scale: 1, add: 0, count: None });
                Ok(Some(width))
            }
            Bits::One(node) => {
                self.index(scope, node, (scale, add), None)?;
                Ok(Some(1))
            }
            Bits::Up(node, width) | Bits::Down(node, width) => {
                // The number of the lowest bit is the base, or the other end.
                let up = matches!(bits, Bits::Up(..));
                let shift = if up == falling { 0 } else { i64::from(width) - 1 };
                self.index(scope, node, (scale, add.saturating_sub(shift)), None)?;
                Ok(Some(width))
            }
        }
    }

    // --- Reading

    /// Where a net or variable of a design is.
    fn signal_of(&self, variable: usize) -> SignalId {
        self.variables[variable].signal
    }

    /// The place of a variable: in the present activation or a signal.
    pub(super) fn place_of(
        &mut self,
        variable: usize,
        node_place: crate::syntax::Place,
    ) -> Outcome<Place> {
        let own = &self.variables[variable];
        let automatic = self.scopes[own.scope].automatic;
        if let Some(slot) = own.slot.filter(|_| automatic || self.out.constant) {
            return Ok(Place::Local(slot));
        }
        if self.out.constant {
            let message = format!("`{}` is not constant", own.name);
            return Err(self.error(node_place, "not-constant", message));
        }
        Ok(Place::Signal(self.signal_of(variable)))
    }

    /// The bits of a net with a known element, as parts of signals.
    pub(super) fn net_parts(&self, net: usize, element: u32) -> Vec<Part> {
        let own = &self.nets[net];
        let width = own.shape.width;
        self.parts_of(own.first + element * width, width)
    }

    /// Puts the value of a net or variable on the stack.
    pub(super) fn load(&mut self, scope: usize, own: &Selected<'t>) -> Outcome<Type> {
        let kind = own.kind();
        if let Thing::Net(net) = own.thing {
            self.only_discrete(net, own.place)?;
        }
        if matches!(own.thing, Thing::Net(_))
            && !self.out.constant
            && let Some(parts) = self.quietly(|inner| inner.selected_parts(scope, own)).flatten()
        {
            self.out.reads.extend(&parts);
            self.load_parts(parts);
            return Ok(kind);
        }
        match own.thing {
            Thing::Variable(variable) => {
                let place = self.place_of(variable, own.place)?;
                let width = own.shape.width;
                match place {
                    Place::Signal(signal) => match own.bits {
                        Bits::Fixed(offset, count) if own.dimensions.is_empty() => {
                            // Bits that do not exist never change.
                            let first = offset.clamp(0, i64::from(width));
                            let last = (offset + i64::from(count)).clamp(first, i64::from(width));
                            let offset = u32::try_from(first).unwrap_or(0);
                            let width = u32::try_from(last - first).unwrap_or(0);
                            self.out.reads.push(Part { signal, offset, width });
                        }
                        _ => self.out.reads.push(Part { signal, offset: 0, width }),
                    },
                    Place::Local(_) => self.out.reads_local = true,
                }
                if own.dimensions.is_empty() {
                    // Some fixed bits of a signal need no calculation.
                    if let (Place::Signal(signal), Bits::Fixed(offset, width)) = (place, own.bits)
                        && let Some(offset) = u32::try_from(offset).ok().filter(|offset| {
                            u64::from(*offset) + u64::from(width) <= u64::from(own.shape.width)
                        })
                    {
                        let alias = self.alias(vec![Part { signal, offset, width }]);
                        self.op(Op::LoadAlias(alias));
                        return Ok(kind);
                    }
                    self.op(Op::Load(place));
                } else {
                    self.element_index(scope, &own.elements, &own.dimensions)?;
                    self.op(Op::LoadElement(place));
                }
            }
            Thing::Net(net) => self.load_net(scope, own, net)?,
        }
        if let Some(width) = self.bit_index(scope, own.bits, own.shape)? {
            self.op(Op::Extract(width));
        }
        Ok(kind)
    }

    fn load_net(&mut self, scope: usize, own: &Selected<'t>, net: usize) -> Outcome {
        if self.out.constant {
            let message = format!("the net `{}` is not constant", self.nets[net].name);
            return Err(self.error(own.place, "not-constant", message));
        }
        if own.dimensions.is_empty() {
            let parts = self.net_parts(net, 0);
            self.out.reads.extend(&parts);
            self.load_parts(parts);
            return Ok(());
        }
        let count = elements(&own.dimensions).and_then(|count| u32::try_from(count).ok());
        let count = count.unwrap_or(1);
        let first = if let Some(first) = self.nets[net].aliases {
            first
        } else {
            let first = super::emit::position(self.out.program.aliases.len());
            for element in 0..count {
                let parts = self.net_parts(net, element);
                self.out.program.aliases.push(parts);
            }
            self.nets[net].aliases = Some(first);
            first
        };
        for alias in first..first + count {
            let parts = &self.out.program.aliases[alias as usize];
            self.out.reads.extend(parts);
        }
        self.element_index(scope, &own.elements, &own.dimensions)?;
        self.op(Op::LoadAliasElement { first, count });
        Ok(())
    }

    /// Puts parts of signals on the stack as one vector.
    pub(super) fn load_parts(&mut self, parts: Vec<Part>) {
        if let [part] = parts[..]
            && part.offset == 0
            && (self.is_real(part.signal) || self.signal_width(part.signal) == Some(part.width))
        {
            self.op(Op::Load(Place::Signal(part.signal)));
            return;
        }
        let alias = self.alias(parts);
        self.op(Op::LoadAlias(alias));
    }

    /// The width of a signal with bits.
    pub(super) fn signal_width(&self, signal: SignalId) -> Option<u32> {
        match &self.out.program.signals.get(signal as usize)?.kind {
            rustscape_digital::SignalKind::Net { width, .. }
            | rustscape_digital::SignalKind::Bits(width) => Some(*width),
            _ => None,
        }
    }

    /// Whether a signal is a net with a real number.
    pub(super) fn is_real(&self, signal: SignalId) -> bool {
        let signal = self.out.program.signals.get(signal as usize);
        let kind = signal.map(|signal| &signal.kind);
        matches!(kind, Some(rustscape_digital::SignalKind::RealNet { .. }))
    }

    // --- Known places

    /// The parts of signals that a name with constant indices or a list of
    /// them stands for, the highest bits first. Nothing if an index is not
    /// constant or some bits do not exist.
    pub(super) fn fixed_parts(
        &mut self,
        scope: usize,
        node: Node<'t>,
    ) -> Outcome<Option<Vec<Part>>> {
        let node = plain(node);
        if node.kind() == Kind::Concat {
            let mut result = Vec::new();
            for part in node.expressions() {
                match self.fixed_parts(scope, part)? {
                    Some(parts) => result.extend(parts),
                    None => return Ok(None),
                }
            }
            return Ok(Some(result));
        }
        if node.kind() != Kind::Name {
            return Ok(None);
        }
        let own = self.select(scope, node)?;
        self.selected_parts(scope, &own)
    }

    fn selected_parts(&mut self, scope: usize, own: &Selected<'t>) -> Outcome<Option<Vec<Part>>> {
        let Some(element) = self.fixed_element(scope, own)? else { return Ok(None) };
        let (offset, width) = match own.bits {
            Bits::All => (0, own.shape.width),
            Bits::Fixed(offset, width) => {
                let Ok(offset) = u32::try_from(offset) else { return Ok(None) };
                if u64::from(offset) + u64::from(width) > u64::from(own.shape.width) {
                    return Ok(None);
                }
                (offset, width)
            }
            _ => return Ok(None),
        };
        Ok(match own.thing {
            Thing::Net(net) => {
                let first = self.nets[net].first + element * own.shape.width + offset;
                Some(self.parts_of(first, width))
            }
            Thing::Variable(variable) if own.dimensions.is_empty() => {
                match self.place_of(variable, own.place)? {
                    Place::Signal(signal) => Some(vec![Part { signal, offset, width }]),
                    Place::Local(_) => None,
                }
            }
            Thing::Variable(_) => None,
        })
    }

    /// The position of an element with constant indices.
    pub(super) fn fixed_element(
        &mut self,
        scope: usize,
        own: &Selected<'t>,
    ) -> Outcome<Option<u32>> {
        let mut result = 0_u64;
        for (node, limits) in own.elements.iter().zip(&own.dimensions) {
            let Some(value) = self.quietly(|own| own.constant(scope, *node)) else {
                return Ok(None);
            };
            let value = match &value.value {
                Value::Bits(bits) if value.signed => bits.to_i64(),
                Value::Bits(bits) => bits.to_u64().and_then(|value| i64::try_from(value).ok()),
                Value::Real(_) => None,
            };
            let size = elements(&[*limits]).unwrap_or(1);
            let index = value.map(|value| value.abs_diff(limits.0));
            let (low, high) = (limits.0.min(limits.1), limits.0.max(limits.1));
            if value.is_none_or(|value| value < low || value > high) {
                let message = format!("there is no element with this number in [{low}:{high}]");
                return Err(self.error(node.place(), "index-range", message));
            }
            result = result * size + index.unwrap_or(0);
        }
        Ok(u32::try_from(result).ok())
    }
}

/// An expression without parentheses around it.
pub(super) fn plain(node: Node<'_>) -> Node<'_> {
    let mut node = node;
    while node.kind() == Kind::Paren {
        let Some(inner) = node.expressions().next() else { break };
        node = inner;
    }
    node
}
