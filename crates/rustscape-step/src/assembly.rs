//! The parts of an assembly as bodies of a mechanism, each in its place.

use std::collections::{BTreeMap, BTreeSet};

use rustscape_ir::Diagnostic;
use rustscape_multibody::Frame;

use crate::vocabulary::clean;
use crate::{Model, Part};

/// The most bodies of a mechanism from a file.
const BODIES: usize = 5_000;

/// How deep assemblies can be in each other.
const DEPTH: usize = 64;

/// The most characters of a name that is made.
const LONGEST: usize = 40;

/// The parts of a file as bodies: each use of a part in an assembly is one.
///
/// A file says where its parts are, but not how they move. So
/// [`write`](Self::write) makes a text in which all of them are fixed at their
/// places, [`propose`](Self::propose) lists joints that their geometry
/// suggests, [`accept`](Self::accept) puts the chosen ones into the text, and
/// [`update`](Self::update) brings a text up to date when the file has changed.
///
/// ```
/// use rustscape_step::{Assembly, Chosen, Model, Writing};
///
/// # let bytes = include_bytes!("../tests/assemblies/hinge.step");
/// let assembly = Assembly::new(Model::read("hinge.step", bytes)?)?;
/// // All parts are of steel.
/// let text = assembly.write(&Writing::new("door", "hinge.step", 7850.0)).unwrap().text;
/// assert!(text.contains("frame = mesh('hinge.step#frame', density = density);"));
/// // Nothing moves until a joint is chosen.
/// let proposals = assembly.propose().proposals;
/// let hinge = Chosen::new(&proposals[0]).named("hinge");
/// let text = assembly.accept(&text, &[hinge], Some("frame")).unwrap().text;
/// assert!(text.contains("hinge = revolute(frame, wing, [0 0 1]"));
/// # Ok::<(), rustscape_ir::Diagnostic>(())
/// ```
#[derive(Debug, Clone)]
pub struct Assembly {
    model: Model,
    bodies: Vec<Placement>,
}

/// One use of a part: a body in its place.
#[derive(Debug, Clone, PartialEq)]
pub struct Placement {
    /// Its name in texts, which is made from the names in the file.
    pub name: String,
    /// The names in the file of the assemblies around it and its own, with `/`
    /// between them. Copies of a part may share one.
    pub path: String,
    /// Its part, as a place in the list of [parts](Model::parts).
    pub part: usize,
    /// Where it is in the whole file.
    pub frame: Frame,
}

/// Whether a program made up a name of a use, so that it says nothing.
fn is_empty_name(name: &str) -> bool {
    !name.contains(char::is_alphabetic)
        || name.starts_with("=>")
        || name.strip_prefix("NAUO").is_some_and(|own| !own.contains(char::is_alphabetic))
}

/// Whether a text can be a name in Scape.
pub(crate) fn is_name(name: &str) -> bool {
    use rustscape_lang::syntax::ast::{Definition, Section, Target};
    if !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return false;
    }
    let text = format!("mechanism {name}\nbodies\n{name} = massless;\nend\nend\n");
    let parse = rustscape_lang::syntax::parse("name", &text, crate::text::NATIVE);
    let ast = parse.ast();
    let Some(Definition::Component(own)) = &ast.definition else { return false };
    let [Section::Mechanism(section)] = own.sections.as_slice() else { return false };
    let [member] = section.members.as_slice() else { return false };
    parse.is_valid() && matches!(&member.target, Target::Name(own) if own.text == name)
}

/// A name for a body or a mechanism that is as similar as possible to a text,
/// such as the name of a file.
#[must_use]
pub fn name_like(text: &str) -> String {
    Names::new([]).make(text, "part")
}

/// Words that would be a name but mean something else to most readers or to a
/// mechanism.
const TAKEN: [&str; 7] = ["ground", "time", "pi", "inf", "nan", "true", "false"];

/// Names that are valid and used once.
pub(crate) struct Names {
    taken: BTreeSet<String>,
    /// The last number behind a name.
    last: BTreeMap<String, usize>,
}

impl Names {
    pub fn new(taken: impl IntoIterator<Item = String>) -> Self {
        let mut own: BTreeSet<String> = taken.into_iter().collect();
        own.extend(TAKEN.map(str::to_owned));
        Self { taken: own, last: BTreeMap::new() }
    }

    /// Keeps a name from being made.
    pub fn take(&mut self, name: &str) {
        self.taken.insert(name.to_owned());
    }

    /// A free name that is as similar as possible.
    pub fn make(&mut self, from: &str, other: &str) -> String {
        let mut name = String::new();
        for c in from.chars() {
            if c.is_ascii_alphanumeric() {
                name.push(c);
            } else if !name.ends_with('_') && !name.is_empty() {
                name.push('_');
            }
            if name.len() >= LONGEST {
                break;
            }
        }
        let mut name = name.trim_matches('_').to_owned();
        if name.is_empty() {
            other.clone_into(&mut name);
        } else if name.starts_with(|c: char| c.is_ascii_digit()) {
            name = format!("{other}_{name}");
        }
        if !is_name(&name) {
            name += "_";
            name += other;
        }
        if self.taken.insert(name.clone()) {
            return name;
        }
        let number = self.last.entry(name.clone()).or_insert(1);
        loop {
            *number += 1;
            let own = format!("{name}_{number}");
            if self.taken.insert(own.clone()) {
                return own;
            }
        }
    }
}

/// A part or assembly whose own parts are still to be found.
struct Open {
    part: usize,
    path: Vec<String>,
    name: String,
    frame: Frame,
}

impl Assembly {
    /// Finds all uses of parts with solids.
    ///
    /// # Errors
    ///
    /// Fails if there are more than 5000, or assemblies are in each other more
    /// than 64 deep.
    pub fn new(model: Model) -> Result<Self, Diagnostic> {
        let roots = model.roots();
        let mut bodies = Vec::new();
        let limit = |text: String| Err(Diagnostic::error("step-limit", text));
        let own_name = |part: usize| clean(model.parts()[part].name());
        let mut open: Vec<Open> = Vec::new();
        for part in roots.iter().rev() {
            // The name of the only root is often that of the file.
            let path = if roots.len() > 1 { vec![own_name(*part)] } else { Vec::new() };
            open.push(Open { part: *part, path, name: own_name(*part), frame: Frame::identity() });
        }
        let mut visited = 0;
        while let Some(own) = open.pop() {
            visited += 1;
            let part = &model.parts()[own.part];
            if !part.solids().is_empty() {
                let path = if own.path.is_empty() { ".".into() } else { own.path.join("/") };
                let Open { part, name, frame, .. } = own;
                bodies.push(Placement { name, path, part, frame });
            }
            if bodies.len() > BODIES || visited > 20 * BODIES {
                return limit(format!("the assembly has more than {BODIES} parts"));
            }
            if own.path.len() > DEPTH {
                return limit(format!("assemblies are in each other more than {DEPTH} deep"));
            }
            if open.len() + part.children().len() > 20 * BODIES {
                return limit(format!("the assembly has more than {} places", 20 * BODIES));
            }
            for child in part.children().iter().rev() {
                let name = clean(&child.name);
                let name = if is_empty_name(&name) { own_name(child.part) } else { name };
                let mut path = own.path.clone();
                // The name of a long file could be repeated many times.
                path.push(name.chars().take(100).collect::<String>().replace('/', "|"));
                let frame = own.frame.then(&child.frame);
                open.push(Open { part: child.part, path, name, frame });
            }
        }
        let mut names = Names::new(["density".into()]);
        for body in &mut bodies {
            body.name = names.make(&body.name, "part");
        }
        Ok(Self { model, bodies })
    }

    /// The file.
    #[must_use]
    pub fn model(&self) -> &Model {
        &self.model
    }

    /// All uses of parts, in the order of the file.
    #[must_use]
    pub fn bodies(&self) -> &[Placement] {
        &self.bodies
    }

    pub(crate) fn part(&self, body: usize) -> &Part {
        &self.model.parts()[self.bodies[body].part]
    }

    /// How often each part is used, for those that are.
    pub(crate) fn uses(&self) -> BTreeMap<usize, Vec<usize>> {
        let mut found: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for (k, body) in self.bodies.iter().enumerate() {
            found.entry(body.part).or_default().push(k);
        }
        found
    }
}
