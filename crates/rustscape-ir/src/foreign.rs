//! What front ends for different languages tell each other, so that components
//! of one language can be parts of those of another.
//!
//! One front end leads: it owns the [`Library`] and implements [`Host`]. The
//! others are [`Guest`]s, which add their components to it on request and can
//! ask the host for its own.

use std::fmt;
use std::panic::{RefUnwindSafe, UnwindSafe};
use std::sync::Arc;

use rustscape_units::Unit;

use crate::diagnostic::{Diagnostic, Origin};
use crate::graph::{ComponentId, DomainId, NodeRef};
use crate::model::Library;

/// A constant that is passed from one language to another.
#[derive(Debug, Clone, PartialEq)]
pub enum Constant {
    /// A number, in the unit of the parameter it belongs to.
    Number(f64),
    /// A text.
    Text(Arc<str>),
}

/// What values a parameter takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConstantKind {
    /// Any number.
    Number,
    /// Whole numbers. Zero and one also stand for false and true.
    Whole,
    /// Texts.
    Text,
}

/// A connection point, or a row of them, as another language sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct ForeignPort {
    /// Name.
    pub name: String,
    /// How many points it has, or `None` if it is a single one and no row.
    pub width: Option<usize>,
    /// Where it was declared.
    pub origin: Origin,
}

/// A parameter as another language sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct ForeignParameter {
    /// Name.
    pub name: String,
    /// What values it takes.
    pub kind: ConstantKind,
    /// The sizes of an array; none for a single value.
    pub dims: Vec<usize>,
    /// The unit that its numbers have, if it is known.
    pub unit: Option<Unit>,
    /// The value, or those of all elements with the last index fastest.
    pub values: Vec<Constant>,
    /// Where it was declared.
    pub origin: Origin,
}

/// What must be known about a component to use it as a part.
#[derive(Debug, Clone, PartialEq)]
pub struct Interface {
    /// Its name.
    pub name: String,
    /// Its connection points, in the order in which they were declared.
    pub ports: Vec<ForeignPort>,
    /// Its parameters.
    pub parameters: Vec<ForeignParameter>,
    /// Where it was declared.
    pub origin: Origin,
}

/// A value for a parameter of a component in another language.
#[derive(Debug, Clone, PartialEq)]
pub struct Assignment {
    /// The parameter.
    pub name: String,
    /// The sizes of an array; none for a single value.
    pub dims: Vec<usize>,
    /// The value, or those of all elements with the last index fastest, in the
    /// unit of the [`ForeignParameter`].
    pub values: Vec<Constant>,
    /// Where it is given.
    pub origin: Origin,
}

/// A request for a component with certain parameter values.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Order {
    /// The name of the component.
    pub name: String,
    /// Values for its parameters. The others keep their defaults.
    pub parameters: Vec<Assignment>,
    /// Values that the user gives in the notation of the component's own
    /// language, by the names of parameters. Those of parts have the names of
    /// the parts in front.
    pub overrides: Vec<(String, String)>,
    /// Whether it is the whole model and no part of another component, so that
    /// nothing will be connected to it.
    pub whole: bool,
    /// The names of the ports that nothing is connected to, as far as the one
    /// who orders knows them.
    pub open: Vec<String>,
}

/// A component that was made for an [`Order`].
#[derive(Debug, Clone)]
pub struct Made {
    /// The component in the library.
    pub component: ComponentId,
    /// For each of the ports the points that it consists of.
    pub nodes: Vec<Vec<NodeRef>>,
    /// What it looks like with these parameter values.
    pub interface: Interface,
    /// Parameters of the component in the library that must be set for each
    /// part made from it, with values in units.
    pub settings: Vec<(String, f64, Unit)>,
    /// What is probably wrong.
    pub warnings: Vec<Diagnostic>,
}

/// The front end that owns the library.
///
/// It may report mistakes itself. Then a list of errors is empty.
pub trait Host {
    /// The library to which components are added.
    fn library(&mut self) -> &mut Library;

    /// The domain with a qualified name, or `None` if there is none.
    ///
    /// # Errors
    ///
    /// The mistakes in its definition.
    fn domain(&mut self, name: &str) -> Result<Option<DomainId>, Vec<Diagnostic>>;

    /// Advice on what connects networks of two domains, if there is something.
    fn converter(&self, domains: [&str; 2]) -> Option<String>;

    /// What a component of the host, or of another guest of it, looks like with
    /// the default values of its parameters, by its qualified name, or `None` if
    /// there is none.
    ///
    /// # Errors
    ///
    /// The mistakes in its definition, or why it cannot be used from outside.
    fn describe(&mut self, name: &str) -> Result<Option<Interface>, Vec<Diagnostic>>;

    /// Makes a component of the host or of another guest of it.
    ///
    /// # Errors
    ///
    /// All mistakes that were found.
    fn part(&mut self, order: &Order) -> Result<Made, Vec<Diagnostic>>;
}

/// A front end whose components can be parts of those of a [`Host`].
///
/// It must stay usable after a caught panic, like the projects that hold it.
pub trait Guest: fmt::Debug + Send + Sync + UnwindSafe + RefUnwindSafe {
    /// What the components look like with default values.
    ///
    /// # Errors
    ///
    /// The mistakes that prevent the use of all of them.
    fn interfaces(&self) -> Result<Vec<Interface>, Vec<Diagnostic>>;

    /// Adds a component to the library of the host.
    ///
    /// # Errors
    ///
    /// All mistakes that were found.
    fn make(&self, order: &Order, host: &mut dyn Host) -> Result<Made, Vec<Diagnostic>>;

    /// Looks for mistakes in all components.
    fn check(&self, host: &mut dyn Host) -> Vec<Diagnostic>;

    /// Adds the source line to a message about this language, if it has none.
    fn with_line(&self, message: Diagnostic) -> Diagnostic;
}
