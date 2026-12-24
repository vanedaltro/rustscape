//! Names and units of what appears in results.

use rustscape_compile::{SymbolId, System};
use rustscape_ir::{Graph, Model, Op};
use rustscape_units::{Base, Dimension, Ratio, Unit};

/// An input, output, state or parameter in a result.
#[derive(Debug, Clone, PartialEq)]
pub struct Channel {
    /// The full name in the model.
    pub name: String,
    /// The unit that values are in, which is always the SI unit.
    pub unit: Unit,
}

/// The SI unit of a variable that is differentiated `order` times by time. A
/// declared unit that is an SI unit already, such as `V`, is kept.
#[must_use]
pub fn si_unit(unit: &Unit, order: u32) -> Unit {
    let seconds = Dimension::base(Base::Second);
    let power = Ratio::new(-i64::from(order), 1).and_then(|power| seconds.power(power));
    if unit.scale() == 1.0 && unit.offset() == 0.0 {
        let whole = power.and_then(|power| unit.multiply(&Unit::si(power)));
        return if order == 0 { unit.clone() } else { whole.unwrap_or_else(|| unit.clone()) };
    }
    let dimension = power.and_then(|power| unit.dimension().multiply(&power));
    Unit::si(dimension.unwrap_or_else(|| unit.dimension()))
}

/// The name and unit of a symbol. A derivative that is also a variable of its
/// own is given by that variable.
pub(crate) fn channel(system: &System, model: &Model, id: SymbolId) -> Channel {
    let is_same = |graph: &Graph, definition| match graph.op(definition) {
        Op::Variable(other) => other.index() == id.index(),
        _ => false,
    };
    let mut id = id;
    if system.symbol(id).order > 0 {
        let own = system.eliminated().iter().find(|(other, definition)| {
            system.symbol(*other).order == 0 && is_same(system.graph(), *definition)
        });
        id = own.map_or(id, |(other, _)| *other);
    }
    let symbol = system.symbol(id);
    let unit = &model.variables[symbol.variable.index()].unit;
    Channel { name: system.name(id), unit: si_unit(unit, symbol.order) }
}
