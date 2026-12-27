//! Mechanisms that a language describes in words.
//!
//! A front end knows the words from [`Mechanics::words`], reads items such as
//! `elbow = revolute(upper, lower)` with them, and hands the whole list over as
//! a [`Description`]. What comes back can write the equations into a
//! component, which may have further variables and equations of its own.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::panic::{RefUnwindSafe, UnwindSafe};

use rustscape_units::Unit;

use crate::{ComponentBuilder, Diagnostic, DomainId, Expr, Library, NodeRef, Origin};

/// What an item of a mechanism is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemClass {
    /// A rigid body.
    Body,
    /// A joint that hangs a body on another one.
    Joint,
    /// What closes a loop or ties motions together.
    Constraint,
    /// Two bodies that can touch.
    Contact,
    /// Where a node acts.
    Port,
    /// What is recorded.
    Sensor,
    /// The shape of something, which is only part of other items.
    Shape,
}

/// How many numbers a setting has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Count {
    /// One.
    One,
    /// A row or column of this length.
    Exactly(usize),
    /// A row or column of any length.
    Any,
    /// Any number of rows of this length.
    Rows(usize),
}

/// What a setting of an item must be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Wants {
    /// The name of a body or `ground`.
    Body,
    /// Names of bodies.
    Bodies,
    /// The name of a joint.
    Joint,
    /// Names of joints.
    Joints,
    /// Numbers that can be converted to one of these units.
    Numbers(&'static [&'static str], Count),
    /// A truth value.
    Truth,
    /// A single value with this unit that may change during a run.
    Motion(&'static str),
    /// A nested item of the class [`ItemClass::Shape`].
    Shape,
    /// The path of a file.
    File,
}

/// A setting that an item can have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Setting {
    /// Its name.
    pub name: String,
    /// What it must be.
    pub wants: Wants,
    /// Whether the item needs it.
    pub needed: bool,
    /// What it means, in one sentence.
    pub text: String,
}

/// A kind of item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Word {
    /// What it is a kind of.
    pub class: ItemClass,
    /// Its name.
    pub name: String,
    /// What it means, in one sentence.
    pub text: String,
    /// Its settings. They may be given in this order without their names.
    pub settings: Vec<Setting>,
    /// What an item of this kind can compute, and what each result is. Some
    /// exist only with certain settings.
    pub results: Vec<(String, String)>,
}

/// The value of a setting.
#[derive(Debug, Clone)]
pub enum Given {
    /// Names of bodies or joints, which exist.
    Names(Vec<String>),
    /// Numbers in SI units, row by row, with the unit in which they were given.
    Numbers(Vec<f64>, Unit),
    /// A truth value.
    Truth(bool),
    /// A value that may change during a run. The second one is the same with
    /// all parameters replaced by the values that they have now.
    Motion(Expr, Expr),
    /// A nested item.
    Shape(Box<Item>),
    /// The path of a file as it was written. The file with the description is
    /// part of the place of the setting.
    File(String),
}

/// One item of a mechanism.
#[derive(Debug, Clone)]
pub struct Item {
    /// What it is.
    pub class: ItemClass,
    /// The name of its [`Word`].
    pub kind: String,
    /// Its own name, or nothing for a nested item.
    pub name: String,
    /// The settings that were given, by name, with their places.
    pub settings: BTreeMap<String, (Given, Origin)>,
    /// The comment after it on the same line, or nothing. It has no meaning in
    /// the language, but tools leave marks there.
    pub comment: String,
    /// Where it is.
    pub origin: Origin,
}

/// A whole mechanism.
#[derive(Debug, Clone)]
pub struct Description {
    /// Its name.
    pub name: String,
    /// Its items in the order in which they were written.
    pub items: Vec<Item>,
    /// Where its name is.
    pub origin: Origin,
}

/// Turns descriptions of mechanisms into equations.
///
/// It must stay usable after a caught panic, like the projects that hold it.
pub trait Mechanics: fmt::Debug + Send + Sync + UnwindSafe + RefUnwindSafe {
    /// The kinds of items that it knows.
    fn words(&self) -> &[Word];

    /// Puts a mechanism together. All settings are such as their words want
    /// them, and none that is needed is missing.
    ///
    /// # Errors
    ///
    /// All mistakes that were found.
    fn assemble(&self, description: &Description) -> Result<Box<dyn Assembly>, Vec<Diagnostic>>;
}

/// A mechanism whose equations can be written.
pub trait Assembly: fmt::Debug {
    /// The names of all results with their units, such as `elbow.q`.
    fn results(&self) -> Vec<(String, Unit)>;

    /// What is probably wrong.
    fn warnings(&self) -> Vec<Diagnostic>;

    /// Adds the equations to a component. `nodes` holds the nodes of the ports
    /// with their domains, by name, and `known` the results for which the
    /// component has variables already; the others are added.
    ///
    /// # Errors
    ///
    /// Fails if a node does not have a velocity and a force of the right units.
    fn write<'l>(
        &self,
        component: &mut ComponentBuilder<'l>,
        library: &'l Library,
        nodes: &BTreeMap<String, (NodeRef, DomainId)>,
        known: &HashMap<String, Expr>,
    ) -> Result<(), Diagnostic>;
}
