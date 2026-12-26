//! What tools show of a project: its definitions, and components as they are
//! before everything inside them is joined to one list of equations.

use std::collections::BTreeMap;

use rustscape_ir::{ComponentId, Diagnostic, Library};
use rustscape_units::Unit;

use super::attributes::Access;
use super::index::{Index, SourceFile, Target};
use super::project::{Project, compiled, sorted, with_stack};
use super::report::Reports;
use super::scope::{Binding, Compiled};
use super::session::Session;
use super::term::Term;
use crate::syntax::Parse;
use crate::syntax::ast::{File, MemberClass, Path};
use crate::value::Value;

/// A file of a project with what it defines.
#[derive(Debug, Clone, Copy)]
pub struct Listing<'p> {
    /// The qualified name of the definition.
    pub name: &'p str,
    /// The name of the file in messages.
    pub path: &'p str,
    /// The text.
    pub parse: &'p Parse,
    /// The content.
    pub file: &'p File,
    /// Whether it belongs to the built-in library.
    pub builtin: bool,
}

/// What a member of a component is.
#[derive(Debug, Clone, PartialEq)]
pub enum Nature {
    /// Numbers with a unit.
    Number(Unit),
    /// Truth values.
    Truth,
    /// Text.
    Text,
    /// A choice from an enumeration, by its qualified name.
    Choice(String),
    /// Nodes of a domain, by its qualified name.
    Node(String),
    /// Parts, by the qualified names of their components.
    Parts(Vec<String>),
}

/// A member of a component, also one that it inherits.
#[derive(Debug, Clone, PartialEq)]
pub struct Described {
    /// The kind of section it is declared in.
    pub class: MemberClass,
    /// Whether others may use it.
    pub public: bool,
    /// What it is.
    pub nature: Nature,
    /// The number of rows, columns and so on.
    pub size: Vec<usize>,
}

/// A component as it was built for some parameter values.
#[derive(Debug, Clone)]
pub struct Built {
    /// The component and everything that it contains, each on its own.
    pub library: Library,
    /// The component.
    pub component: ComponentId,
    /// Its members by name.
    pub members: BTreeMap<String, Described>,
}

fn listing(source: &SourceFile) -> Listing<'_> {
    let SourceFile { parse, ast, name, path, builtin, .. } = source;
    Listing { name, path, parse, file: ast, builtin: *builtin }
}

fn nature(term: &Term, choice: Option<&str>) -> Nature {
    if let Some(choice) = choice {
        return Nature::Choice(choice.to_owned());
    }
    match (&term.run, &term.known) {
        (Some(run), _) => run.unit.clone().map_or(Nature::Truth, Nature::Number),
        (None, Some(Value::Real(quantity))) => Nature::Number(quantity.measure.unit().clone()),
        (None, Some(Value::Characters(_) | Value::Strings(_))) => Nature::Text,
        (None, Some(Value::Logical(_) | Value::Members(_)) | None) => Nature::Truth,
    }
}

/// What the members of a component are.
fn described(index: &Index, made: &Compiled) -> BTreeMap<String, Described> {
    let mut members = BTreeMap::new();
    for (name, member) in &made.members {
        let (nature, size) = match &member.binding {
            Binding::Value(term) => (nature(term, member.choice.as_deref()), term.dims().to_vec()),
            Binding::Node(node) => (Nature::Node(node.domain.name.clone()), vec![1, 1]),
            Binding::Nodes(nodes) => {
                let domain = nodes.items.first().map(|node| node.domain.name.clone());
                (Nature::Node(domain.unwrap_or_default()), nodes.dims.clone())
            }
            Binding::Parts(parts) => {
                let name = |file: usize| index.files[file].name.clone();
                let mut names: Vec<String> =
                    parts.items.iter().map(|part| name(part.compiled.file)).collect();
                names.dedup();
                (Nature::Parts(names), parts.dims.clone())
            }
        };
        let public = member.access == Access::Public;
        members.insert(name.clone(), Described { class: member.class, public, nature, size });
    }
    members
}

impl Project {
    /// All definitions in the order of their names, without components from
    /// other languages.
    pub fn listings(&self) -> impl Iterator<Item = Listing<'_>> {
        let index = self.index();
        let files = index.names().flat_map(|(_, files)| files);
        files
            .map(|file| &*index.files[*file])
            .filter(|file| file.outer.is_none() && file.supplied.is_none())
            .map(listing)
    }

    /// The definition with a qualified name, if there is exactly one.
    #[must_use]
    pub fn listing(&self, name: &str) -> Option<Listing<'_>> {
        let index = self.index();
        let (_, files) = index.names().find(|(other, _)| *other == name)?;
        let [file] = files else { return None };
        Some(&*index.files[*file])
            .filter(|file| file.outer.is_none() && file.supplied.is_none())
            .map(listing)
    }

    /// The qualified name of the definition that a path means in the file of
    /// the definition `from`.
    #[must_use]
    pub fn resolve(&self, from: &str, path: &Path) -> Option<String> {
        let index = self.index();
        let (_, files) = index.names().find(|(other, _)| *other == from)?;
        match index.resolve(*files.first()?, path).ok()?.target {
            Target::File(file) => Some(index.files[file].name.clone()),
            _ => None,
        }
    }

    /// Builds a component without joining what is inside it. `overrides` is as
    /// for [`Project::model`]. Unlike a model, the component may lack a
    /// reference or have open ends.
    ///
    /// The result is `None` if the component has no mistake but can be built
    /// only inside others, such as one with inputs that take any unit.
    ///
    /// # Errors
    ///
    /// Returns all errors, in the order of files and lines.
    pub fn build(
        &self,
        name: &str,
        overrides: &[(&str, &str)],
    ) -> Result<Option<Built>, Vec<Diagnostic>> {
        let index = self.index();
        with_stack(|| {
            let mut session = Session::new(index);
            session.checking = true;
            let made = compiled(&mut session, name, overrides);
            if session.reports.has_errors() {
                return Err(sorted(session.reports.into_list()));
            }
            let Ok(made) = made else { return Ok(None) };
            let members = described(index, &made);
            Ok(Some(Built { library: session.library, component: made.id, members }))
        })
    }

    /// The members of several components with their default values, in the order
    /// of the names. This is faster than [`Project::build`] for each of them,
    /// since they often share domains, bases and parts.
    ///
    /// Where `build` has no result, there is `None`.
    #[must_use]
    pub fn members(&self, names: &[&str]) -> Vec<Option<BTreeMap<String, Described>>> {
        let index = self.index();
        with_stack(|| {
            let mut session = Session::new(index);
            let one = |name: &&str| {
                if session.exhausted {
                    session = Session::new(index);
                }
                session.checking = true;
                let made = compiled(&mut session, name, &[]);
                let reports = std::mem::replace(&mut session.reports, Reports::new());
                let failed = reports.has_errors();
                made.ok().filter(|_| !failed).map(|made| described(index, &made))
            };
            names.iter().map(one).collect()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn components_are_described_without_a_whole_model() {
        let project = Project::new()
            .source(
                "a/base.scape",
                "component base\n parameters\n  n = 2;\n  R = {1, 'kOhm'};\n end\n nodes\n  \
                 p = foundation.electrical.electrical;\n end\n parameters (Access = private)\n  \
                 on = true;\n end\nend",
            )
            .source(
                "a/pair.scape",
                "import a.base\ncomponent pair < base(n = 3)\n parameters\n  model = a.detail.fine;\n end\n variables\n  \
                 x = zeros(n, 1)*{1, 'm'};\n end\n components\n  r = foundation.electrical.\
                 elements.resistor;\n end\n connections\n  connect(p, r.p);\n end\n equations\n  \
                 x == zeros(n, 1)*{1, 'm'};\n end\nend",
            )
            .source("a/detail.scape", "enumeration detail\n fine = 1\n coarse = 2\nend")
            .source(
                "open.scape",
                "component open\n inputs\n  u;\n end\n outputs\n  y;\n end\n \
                 equations\n  y == u + {1, 'm'};\n end\nend",
            );
        let built = project.build("a.pair", &[]).unwrap().unwrap();
        assert_eq!(built.library.component(built.component).children.len(), 1);
        let member = |name: &str| &built.members[name];
        let unit = |text: &str| super::super::units().parse(text).unwrap();
        assert_eq!(member("R").nature, Nature::Number(unit("kOhm")));
        assert_eq!(
            (&member("x").size, &member("x").nature),
            (&vec![3, 1], &Nature::Number(unit("m")))
        );
        assert_eq!((member("on").public, &member("on").nature), (false, &Nature::Truth));
        assert_eq!(member("model").nature, Nature::Choice("a.detail".into()));
        assert_eq!(member("p").nature, Nature::Node("foundation.electrical.electrical".into()));
        let resistor = "foundation.electrical.elements.resistor".to_owned();
        assert_eq!(member("r").nature, Nature::Parts(vec![resistor]));

        let names = ["a.pair", "open", "a.none", "a.base"];
        let [pair, open, none, base] = project.members(&names).try_into().unwrap();
        assert_eq!((pair.as_ref(), open, none), (Some(&built.members), None, None));
        assert_eq!(base.unwrap()["R"], pair.unwrap()["R"]);

        assert!(project.build("open", &[]).unwrap().is_none());
        assert!(project.build("a.none", &[]).is_err());
        assert!(project.build("a.pair", &[("R", "1 m")]).is_err());

        let names: Vec<&str> =
            project.listings().filter(|own| !own.builtin).map(|own| own.name).collect();
        assert_eq!(names, ["a.base", "a.detail", "a.pair", "open"]);
        let pair = project.listing("a.pair").unwrap();
        let Some(crate::syntax::ast::Definition::Component(own)) = &pair.file.definition else {
            panic!("not a component")
        };
        let base = &own.base.as_ref().unwrap().path;
        assert_eq!(project.resolve("a.pair", base).as_deref(), Some("a.base"));
        assert_eq!(project.resolve("open", base), None);
    }
}
