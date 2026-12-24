//! Components that come from files in other languages.
//!
//! A [`Supplier`] says what such a file defines. Each definition gets a text
//! in Scape that declares its nodes and parameters, so that everything that
//! uses a component works as for any other; only its equations come from the
//! supplier.

use std::collections::BTreeMap;
use std::fmt::{Debug, Write};
use std::panic::RefUnwindSafe;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use rustscape_ir::{
    ComponentId, Diagnostic, DomainId, Expr, ExprKind, Library, Origin, ParameterId,
};

use super::elaborate::{Elaborator, State};
use super::index::SourceFile;
use super::report::{Outcome, Reported};
use super::scope::{Binding, renamed};
use crate::syntax::ast::MemberClass;

/// The domain of the nodes of all supplied components.
pub(super) const DOMAIN: &str = "foundation.electrical.electrical";

/// Reads files in another language.
pub trait Supplier: Debug + Send + Sync + RefUnwindSafe {
    /// Whether files with this path are in this language, by their ending.
    fn reads(&self, path: &Path) -> bool;

    /// What a file defines.
    ///
    /// # Errors
    ///
    /// Fails with all mistakes in it.
    fn open(&self, path: &Path) -> Result<Vec<Supplied>, Vec<Diagnostic>>;

    /// What a text defines. `name` stands for its file.
    ///
    /// # Errors
    ///
    /// Fails with all mistakes in it.
    fn parse(&self, name: &str, text: &str) -> Result<Vec<Supplied>, Vec<Diagnostic>>;
}

/// The file that a supplied component came from.
pub trait Supply: Debug + Send + Sync + RefUnwindSafe {
    /// Adds the component with a name to the library. Its first nodes are those
    /// of [`Supplied::nodes`]; it has a parameter for each of
    /// [`Supplied::parameters`], in any order. `network` is the domain of the
    /// nodes, and `values` has the parameters that are known not to have their
    /// default. Those whose value decided how it was built must be marked as
    /// structural.
    ///
    /// Also returns what is probably wrong.
    ///
    /// # Errors
    ///
    /// Fails with all mistakes in the definition.
    fn build(
        &self,
        library: &mut Library,
        network: DomainId,
        name: &str,
        values: &BTreeMap<String, f64>,
    ) -> Result<(ComponentId, Vec<Diagnostic>), Vec<Diagnostic>>;

    /// Adds the source line to a message about this file or one it includes.
    fn explain(&self, message: Diagnostic) -> Diagnostic;
}

/// A component of a file in another language. All names must be valid in Scape.
#[derive(Debug, Clone)]
pub struct Supplied {
    /// Its name.
    pub name: String,
    /// Its electrical nodes.
    pub nodes: Vec<String>,
    /// Its parameters, which have no unit, with their defaults if these are known.
    pub parameters: Vec<(String, Option<f64>)>,
    /// Where it is defined.
    pub origin: Origin,
    /// The file.
    pub source: Arc<dyn Supply>,
}

impl Supplied {
    /// The declarations in Scape.
    pub(super) fn outline(&self) -> String {
        let mut text = format!("component {}\nnodes\n", self.name);
        for node in &self.nodes {
            let _ = writeln!(text, "{node} = {DOMAIN};");
        }
        text.push_str("end\nparameters\n");
        for (name, default) in &self.parameters {
            // Without a default, building it fails unless there is a value.
            let _ = writeln!(text, "{name} = {:?};", default.unwrap_or_default());
        }
        text.push_str("end\nend\n");
        text
    }
}

impl Elaborator<'_, '_> {
    /// Builds a supplied component, and makes the members of its outline stand
    /// for the parts of the real one.
    pub fn build_supplied(
        &mut self,
        file: &SourceFile,
        supplied: &Supplied,
    ) -> Outcome<ComponentId> {
        let index = self.session.index;
        let network = index.names().find(|(name, _)| *name == DOMAIN);
        let network = network.and_then(|(_, files)| files.first()).ok_or(Reported)?;
        let network = self.session.domain(*network)?.id;
        let mut values = BTreeMap::new();
        let mut parameters = BTreeMap::new();
        for (id, entry) in self.entries.iter().enumerate() {
            let State::Ready(Binding::Value(term)) = &entry.state else { continue };
            parameters.insert(entry.name, id);
            let known = term
                .known
                .as_ref()
                .and_then(|value| value.as_quantity()?.to_si().single().copied());
            if let Some(known) = known.filter(|_| self.given.parameters.contains_key(entry.name)) {
                values.insert(entry.name.to_owned(), known);
            }
        }
        let library = &mut self.session.library;
        let built = supplied.source.build(library, network, &supplied.name, &values);
        let (id, warnings) = built.map_err(|errors| {
            for error in errors {
                self.session.report(error);
            }
            Reported
        })?;
        for warning in warnings {
            self.report(warning);
        }
        let component = self.session.library.component(id);
        let own = component.parameters.iter().map(|own| (own.name.clone(), own.structural));
        let own: Vec<(String, bool)> = own.collect();
        let fits = self.plan.nodes.iter().zip(&component.nodes);
        let fits = self.plan.nodes.len() <= component.nodes.len()
            && fits.into_iter().all(|((name, ..), node)| *name == node.name);
        let position = |name: &str| own.iter().position(|(other, _)| other == name);
        let places: Option<Vec<ParameterId>> =
            self.plan.parameters.iter().map(|own| position(&own.name).and_then(id_of)).collect();
        let (true, Some(places)) = (fits, places) else {
            let message =
                format!("`{}` does not have the nodes and parameters it shows", file.name);
            return Err(self.report(Diagnostic::error("internal", message)));
        };
        for name in own.iter().filter(|(_, structural)| *structural).map(|(name, _)| name) {
            let Some(id) = parameters.get(name.as_str()).copied() else { continue };
            let State::Ready(Binding::Value(term)) = self.entries[id].state.clone() else {
                continue;
            };
            let span = self.entries[id].declarations[0].span;
            self.known(&term, span)?;
            // The outline does not say that it matters.
            self.settle(&[id].into());
        }
        for entry in &mut self.entries {
            if let (MemberClass::Parameters, State::Ready(Binding::Value(term))) =
                (entry.class, &mut entry.state)
                && let Some(run) = &term.run
            {
                let run = renamed(run, |own| match own.kind() {
                    ExprKind::Parameter(id) => {
                        let id = places.get(id.index()).copied().unwrap_or(*id);
                        Expr::new(ExprKind::Parameter(id), own.origin().clone())
                    }
                    _ => own.clone(),
                });
                term.run = Some(Rc::new(run));
            }
        }
        Ok(id)
    }
}

fn id_of(position: usize) -> Option<ParameterId> {
    u32::try_from(position).ok().map(ParameterId::from_index)
}
