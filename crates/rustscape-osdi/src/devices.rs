//! Libraries as a front end whose components can be parts of others.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use rustscape_ir::{
    Assignment, Constant, ConstantKind, Diagnostic, ForeignParameter, ForeignPort, Guest, Host,
    Interface, Level, Library as Components, Made, NodeRef, Order, Origin, Severity,
};
use rustscape_units::Unit;

use crate::build::{Outside, build};
use crate::description::{Description, Item, Quantity, SUPPORTED, ValueKind, Version};
use crate::native::callback::Message;
use crate::native::instance::{Instance, Problems, Settings};
use crate::native::library::{Model, Refusal, load};
use crate::plan::{Failure, Notes, Plan};

/// The temperature of a device in kelvin, unless it is given.
const TEMPERATURE: f64 = 300.15;

/// A library of compiled models, which is loaded.
#[derive(Debug)]
pub struct Library {
    path: PathBuf,
    version: Version,
    entries: Vec<Entry>,
    notes: Vec<Diagnostic>,
}

/// A model with the names that it has outside.
#[derive(Debug)]
struct Entry {
    model: Model,
    ports: Vec<String>,
    parameters: Vec<ForeignParameter>,
    meanings: Vec<Meaning>,
}

/// What a parameter of a component is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Meaning {
    /// A parameter of the model, by its position.
    Model(usize),
    Temperature,
    Terminals,
    Results,
}

/// The parameters that every component has besides those of its model.
const OWN: [(&str, Meaning); 3] = [
    ("temperature", Meaning::Temperature),
    ("terminals", Meaning::Terminals),
    ("results", Meaning::Results),
];

/// The place of something in a library, for messages.
pub(crate) fn place(path: &Path) -> Origin {
    Origin::Source { file: path.display().to_string().into(), line: 1, column: 1 }
}

impl Library {
    /// The file.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The version of the interface that it has.
    #[must_use]
    pub fn version(&self) -> Version {
        self.version
    }

    /// Its models.
    pub fn models(&self) -> impl Iterator<Item = &Description> {
        self.entries.iter().map(|entry| &*entry.model.description)
    }

    /// What a component looks like, by the name of its model.
    #[must_use]
    pub fn interface(&self, model: &str) -> Option<Interface> {
        let mut entries = self.entries.iter();
        entries.find(|entry| entry.model.description.name == model).map(|own| self.outside(own))
    }

    /// What is worth knowing about it.
    #[must_use]
    pub fn notes(&self) -> &[Diagnostic] {
        &self.notes
    }

    fn outside(&self, entry: &Entry) -> Interface {
        let origin = place(&self.path);
        let port =
            |name: &String| ForeignPort { name: name.clone(), width: None, origin: origin.clone() };
        Interface {
            name: entry.model.description.name.clone(),
            ports: entry.ports.iter().map(port).collect(),
            parameters: entry.parameters.clone(),
            origin: origin.clone(),
        }
    }

    fn open(path: &Path, simulator: &[(String, f64)]) -> Result<Self, Diagnostic> {
        let shown = path.display().to_string();
        // A name without a directory would be searched for in those of the
        // system.
        let whole = std::fs::canonicalize(path).map_err(|problem| {
            Diagnostic::error("unreadable", format!("cannot open `{shown}`: {problem}"))
        })?;
        if !whole.is_file() {
            return Err(Diagnostic::error("unreadable", format!("`{shown}` is not a file")));
        }
        let models = load(&whole, path).map_err(|refusal| match refusal {
            Refusal::Version(found) => {
                let known = SUPPORTED.map(|version| version.to_string()).join(" and ");
                let text = format!(
                    "`{shown}` has version {found} of the OSDI interface; supported are {known}"
                );
                Diagnostic::error("unsupported-version", text)
                    .help("compile the model again with a compiler that writes one of these")
            }
            Refusal::Other(text) => {
                Diagnostic::error("invalid-library", format!("cannot use `{shown}`: {text}"))
            }
        })?;
        let units = Components::new();
        let version = models[0].library.version;
        let entries: Vec<Entry> =
            models.into_iter().map(|model| Entry::new(model, &units, simulator, path)).collect();
        let mut library = Self { path: path.to_owned(), version, entries, notes: Vec::new() };
        library.notes = library.remarks();
        Ok(library)
    }

    fn remarks(&self) -> Vec<Diagnostic> {
        let note = |text: String| {
            Diagnostic::new(Severity::Note, text).at(&place(&self.path), "in this library")
        };
        let mut notes = Vec::new();
        let unknown = &self.entries[0].model.library.unknown_limiters;
        if !unknown.is_empty() {
            let text = format!(
                "the simulator has no limiter `{}`, so nothing is limited; the solution is the same",
                unknown.join("`, `")
            );
            notes.push(note(text));
        }
        for entry in &self.entries {
            let name = &entry.model.description.name;
            if !is_simple(name) {
                let text = format!("the name of the model `{name}` cannot be written in Scape");
                notes.push(note(text));
            }
            for ((parameter, meaning), own) in
                entry.parameters.iter().zip(&entry.meanings).zip(entry.originals())
            {
                if matches!(meaning, Meaning::Model(_)) && parameter.name != own {
                    let text = format!("`{own}` of `{name}` is named `{}`", parameter.name);
                    notes.push(note(text));
                }
            }
        }
        notes
    }
}

fn is_simple(name: &str) -> bool {
    let mut characters = name.chars();
    characters.next().is_some_and(char::is_alphabetic)
        && characters.all(|c| c.is_alphanumeric() || c == '_')
}

/// A name that can be written in other languages and that nothing else has.
fn outer_name(quantity: &Quantity, taken: &mut HashSet<String>) -> String {
    let all = || std::iter::once(&quantity.name).chain(&quantity.others);
    if let Some(name) = all().find(|name| is_simple(name) && !taken.contains(*name)) {
        taken.insert(name.clone());
        return name.clone();
    }
    // How many devices are parallel has this name in every simulator.
    let name =
        if quantity.name == "$mfactor" { "m" } else { quantity.name.trim_start_matches('$') };
    unused(name, taken)
}

fn unused(wanted: &str, taken: &mut HashSet<String>) -> String {
    let simple = |c: char| if c.is_alphanumeric() || c == '_' { c } else { '_' };
    let mut name: String = wanted.chars().map(simple).collect();
    if !name.starts_with(char::is_alphabetic) {
        name.insert(0, 'p');
    }
    while !taken.insert(name.clone()) {
        name.push('_');
    }
    name
}

impl Entry {
    fn new(model: Model, units: &Components, simulator: &[(String, f64)], path: &Path) -> Self {
        let known = Arc::clone(&model.description);
        let mut taken = HashSet::new();
        let ports = known.terminals().iter().map(|node| unused(&node.name, &mut taken)).collect();
        let settings = Settings {
            parameters: Vec::new(),
            temperature: TEMPERATURE,
            terminals: known.terminals,
            simulator: simulator.to_vec(),
        };
        let device = Instance::with_defaults(&model, &settings);
        let origin = place(path);
        let mut parameters = Vec::new();
        let mut meanings = Vec::new();
        // Names without a change have the first right to them.
        let mut names = vec![None; known.parameters.len()];
        for unchanged in [true, false] {
            for (name, quantity) in names.iter_mut().zip(&known.parameters) {
                if name.is_none() && is_simple(&quantity.name) == unchanged {
                    *name = Some(outer_name(quantity, &mut taken));
                }
            }
        }
        for (k, (quantity, name)) in known.parameters.iter().zip(names).enumerate() {
            let count = quantity.length.unwrap_or(1);
            let values = device.read(k).unwrap_or_default().into_iter().map(|item| match item {
                Item::Number(value) => Constant::Number(value),
                Item::Whole(value) => Constant::Number(f64::from(value)),
                Item::Text(text) => Constant::Text(text.into()),
            });
            let mut values: Vec<Constant> = values.collect();
            let empty = match quantity.kind {
                ValueKind::Text => Constant::Text("".into()),
                _ => Constant::Number(0.0),
            };
            values.resize(count, empty);
            let (kind, unit) = match quantity.kind {
                ValueKind::Number if quantity.unit.is_empty() => {
                    (ConstantKind::Number, Some(Unit::one()))
                }
                ValueKind::Number => (ConstantKind::Number, units.units.parse(&quantity.unit).ok()),
                ValueKind::Whole => (ConstantKind::Whole, None),
                ValueKind::Text => (ConstantKind::Text, None),
            };
            parameters.push(ForeignParameter {
                name: name.unwrap_or_default(),
                kind,
                dims: quantity.length.into_iter().collect(),
                unit,
                values,
                origin: origin.clone(),
            });
            meanings.push(Meaning::Model(k));
        }
        for (name, meaning) in OWN {
            #[expect(clippy::cast_precision_loss, reason = "there are few terminals")]
            let (kind, unit, value) = match meaning {
                Meaning::Results => (ConstantKind::Text, None, Constant::Text("".into())),
                Meaning::Terminals => {
                    (ConstantKind::Whole, None, Constant::Number(known.terminals as f64))
                }
                _ => {
                    let unit = units.units.parse("K").ok();
                    (ConstantKind::Number, unit, Constant::Number(TEMPERATURE))
                }
            };
            parameters.push(ForeignParameter {
                name: unused(name, &mut taken),
                kind,
                dims: Vec::new(),
                unit,
                values: vec![value],
                origin: origin.clone(),
            });
            meanings.push(meaning);
        }
        Self { model, ports, parameters, meanings }
    }

    /// The names of the parameters in the source text of the model.
    fn originals(&self) -> impl Iterator<Item = &str> {
        let own = self.model.description.parameters.iter().map(|own| own.name.as_str());
        own.chain(OWN.iter().map(|(name, _)| *name))
    }
}

/// Libraries of compiled models that a project uses, together with the devices
/// that were made from them.
///
/// It is a [`Guest`], so that a project in Scape can use the models as
/// components.
#[derive(Debug, Clone, Default)]
pub struct Devices(Arc<Shared>);

#[derive(Debug, Default)]
struct Shared {
    libraries: Vec<Arc<Library>>,
    /// What the simulator says about itself.
    simulator: Vec<(String, f64)>,
    plans: Mutex<BTreeMap<String, Arc<Plan>>>,
}

impl Devices {
    /// Devices from libraries that are loaded.
    #[must_use]
    pub fn new(libraries: Vec<Arc<Library>>) -> Self {
        Self::with_simulator_values(libraries, Vec::new())
    }

    /// Like [`Devices::new`], with values for what models ask of the simulator
    /// with `$simparam`, such as `gmin`. Without one, the default in the model
    /// counts, and a model without a default fails.
    #[must_use]
    pub fn with_simulator_values(
        libraries: Vec<Arc<Library>>,
        simulator: Vec<(String, f64)>,
    ) -> Self {
        Self(Arc::new(Shared { libraries, simulator, plans: Mutex::default() }))
    }

    /// Loads a library. **Its code runs from now on, with all rights of this
    /// program.** Nothing else in this crate loads one.
    ///
    /// # Errors
    ///
    /// Fails if the file is no library with models in a supported version, or
    /// what it says about them makes no sense.
    pub fn load(path: impl AsRef<Path>) -> Result<Arc<Library>, Diagnostic> {
        Library::open(path.as_ref(), &[]).map(Arc::new)
    }

    /// The libraries.
    #[must_use]
    pub fn libraries(&self) -> &[Arc<Library>] {
        &self.0.libraries
    }

    /// Whether there are none.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.libraries.is_empty()
    }

    pub(crate) fn plan(&self, key: &str) -> Option<Arc<Plan>> {
        self.0.plans.lock().unwrap_or_else(PoisonError::into_inner).get(key).cloned()
    }

    fn entry(&self, name: &str) -> Option<(&Library, &Entry)> {
        self.0.libraries.iter().find_map(|library| {
            let entry =
                library.entries.iter().find(|entry| entry.model.description.name == name)?;
            Some((&**library, entry))
        })
    }

    /// What an order says about a device.
    fn settings(
        &self,
        library: &Library,
        entry: &Entry,
        order: &Order,
    ) -> Result<(Settings, Vec<usize>), Vec<Diagnostic>> {
        let known = &entry.model.description;
        let mut settings = Settings {
            parameters: Vec::new(),
            temperature: TEMPERATURE,
            terminals: known.terminals,
            simulator: self.0.simulator.clone(),
        };
        let mut shown = Vec::new();
        let mut errors = Vec::new();
        for (name, _) in &order.overrides {
            let text = format!("`{}` has no part `{name}`", known.name);
            errors.push(Diagnostic::error("unknown-name", text).at(&place(&library.path), "here"));
        }
        for given in &order.parameters {
            let mut names = entry.parameters.iter().zip(&entry.meanings);
            let Some((_, meaning)) = names.find(|(own, _)| own.name == given.name) else {
                let text = format!("`{}` has no parameter `{}`", known.name, given.name);
                errors.push(Diagnostic::error("unknown-name", text).at(&given.origin, "here"));
                continue;
            };
            let result = match meaning {
                Meaning::Model(k) => items(&known.parameters[*k], given)
                    .map(|items| settings.parameters.push((*k, items))),
                Meaning::Temperature => match given.values.as_slice() {
                    [Constant::Number(value)] if *value > 0.0 && value.is_finite() => {
                        settings.temperature = *value;
                        Ok(())
                    }
                    _ => Err("must be a temperature above absolute zero".to_owned()),
                },
                Meaning::Terminals => {
                    terminals(known.terminals, given).map(|count| settings.terminals = count)
                }
                Meaning::Results => results(known, given).map(|positions| shown = positions),
            };
            if let Err(text) = result {
                let text = format!("`{}` {text}", given.name);
                errors.push(Diagnostic::error("invalid-value", text).at(&given.origin, "here"));
            }
        }
        // The same parameters in another order make the same device.
        settings.parameters.sort_by_key(|(k, _)| *k);
        if errors.is_empty() { Ok((settings, shown)) } else { Err(errors) }
    }
}

fn terminals(all: usize, given: &Assignment) -> Result<usize, String> {
    let counts = 1..=all;
    #[expect(clippy::cast_precision_loss, reason = "there are few terminals")]
    let fits = |count: &usize| given.values == [Constant::Number(*count as f64)];
    counts.into_iter().find(fits).ok_or_else(|| format!("must be a whole number from 1 to {all}"))
}

/// The results with the names in a text.
fn results(known: &Description, given: &Assignment) -> Result<Vec<usize>, String> {
    let [Constant::Text(text)] = given.values.as_slice() else {
        return Err("must be a text with names".to_owned());
    };
    let names = text.split(|c: char| c == ',' || c.is_whitespace()).filter(|name| !name.is_empty());
    let mut found = Vec::new();
    for name in names {
        let is = |own: &Quantity| own.name == name || own.others.iter().any(|other| other == name);
        let Some(position) = known.results.iter().position(is) else {
            let known: Vec<&str> = known.results.iter().map(|own| own.name.as_str()).collect();
            return Err(match known.as_slice() {
                [] => format!("names `{name}`, but the model gives no results"),
                _ => format!("names `{name}`; the model gives {}", known.join(", ")),
            });
        };
        let own = &known.results[position];
        if own.kind == ValueKind::Text || own.length.is_some() {
            return Err(format!("names `{name}`, which is no single number"));
        }
        if !found.contains(&position) {
            found.push(position);
        }
    }
    Ok(found)
}

/// The values of a parameter in the form of the model.
fn items(quantity: &Quantity, given: &Assignment) -> Result<Vec<Item>, String> {
    let count = quantity.length.unwrap_or(1);
    if given.values.len() != count {
        return Err(format!("must have {count} elements, not {}", given.values.len()));
    }
    let item = |value: &Constant| match (quantity.kind, value) {
        (ValueKind::Number, Constant::Number(value)) => Ok(Item::Number(*value)),
        (ValueKind::Whole, Constant::Number(value)) => {
            let fits =
                value.fract() == 0.0 && (f64::from(i32::MIN)..=f64::from(i32::MAX)).contains(value);
            #[expect(clippy::cast_possible_truncation, reason = "it is whole and in range")]
            fits.then_some(Item::Whole(*value as i32))
                .ok_or_else(|| "must be a whole number of 32 bits".to_owned())
        }
        (ValueKind::Text, Constant::Text(text)) => Ok(Item::Text(text.to_string())),
        (ValueKind::Text, _) => Err("must be a text".to_owned()),
        _ => Err("must be a number".to_owned()),
    };
    given.values.iter().map(item).collect()
}

/// What a model says while it is set up, as messages about it.
fn told(messages: &[Message], library: &Library, model: &str) -> Vec<Diagnostic> {
    let message = |own: &Message| {
        let severity = match own.level {
            Level::Warning | Level::Error | Level::Fatal => Severity::Warning,
            Level::Output | Level::Info => Severity::Note,
        };
        let text = format!("`{model}` says: {}", own.text.trim());
        Diagnostic::new(severity, text).at(&place(&library.path), "in this library")
    };
    messages.iter().filter(|own| !own.text.trim().is_empty()).map(message).collect()
}

/// Why a device could not be set up.
fn refused(entry: &Entry, order: &Order, problems: &Problems, notes: &Notes) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    let said: Vec<&str> = notes.messages.iter().map(|own| own.text.trim()).collect();
    for k in &problems.out_of_range {
        let name = &entry.parameters[*k].name;
        let text = format!(
            "the model `{}` does not accept the value of `{name}`",
            entry.model.description.name
        );
        let error = Diagnostic::error("invalid-value", text);
        let given = order.parameters.iter().find(|given| given.name == *name);
        errors.push(match given {
            Some(given) => error.at(&given.origin, "is given here"),
            None => error.help("its default is outside of the range, so it must be given"),
        });
    }
    for problem in &problems.others {
        let mut text = format!("cannot set up `{}`: {problem}", entry.model.description.name);
        if !said.is_empty() {
            text = format!("{text}: {}", said.join("; "));
        }
        errors.push(Diagnostic::error("library-failed", text));
    }
    errors
}

impl Guest for Devices {
    fn interfaces(&self) -> Result<Vec<Interface>, Vec<Diagnostic>> {
        let mut found: Vec<Interface> = Vec::new();
        let mut errors = Vec::new();
        for library in self.libraries() {
            for entry in &library.entries {
                let own = library.outside(entry);
                if let Some(other) = found.iter().find(|other| other.name == own.name) {
                    let text = format!("two libraries have a model `{}`", own.name);
                    let error = Diagnostic::error("duplicate-name", text);
                    errors.push(error.at(&own.origin, "here").at(&other.origin, "and here"));
                } else {
                    found.push(own);
                }
            }
        }
        if errors.is_empty() { Ok(found) } else { Err(errors) }
    }

    fn make(&self, order: &Order, host: &mut dyn Host) -> Result<Made, Vec<Diagnostic>> {
        let Some((library, entry)) = self.entry(&order.name) else {
            let text = format!("there is no compiled model `{}`", order.name);
            return Err(vec![Diagnostic::error("unknown-name", text)]);
        };
        let name = &entry.model.description.name;
        let origin = place(&library.path);
        let here = |errors: Vec<Diagnostic>| -> Vec<Diagnostic> {
            let add = |error: Diagnostic| {
                if error.labels.is_empty() { error.at(&origin, "in this library") } else { error }
            };
            errors.into_iter().map(add).collect()
        };
        let (settings, shown) = self.settings(library, entry, order)?;
        let (plan, notes) = Plan::new(&entry.model, settings, shown);
        let plan = plan.map_err(|failure| {
            here(match failure {
                Failure::Setup(problems) => refused(entry, order, &problems, &notes),
                Failure::Unsupported(text) => {
                    let text = format!("cannot use the model `{name}`: {text}");
                    vec![Diagnostic::error("unsupported", text)]
                }
            })
        })?;
        let mut warnings = told(&notes.messages, library, name);
        for k in &notes.unnoticed {
            let text = format!(
                "the model `{name}` does not notice that `{}` is given",
                entry.parameters[*k].name
            );
            warnings.push(Diagnostic::warning("not-given", text));
        }
        for what in &notes.unlimited {
            let text =
                format!("`{name}` limits `{what}`, which is not known here, so nothing is limited");
            warnings.push(
                Diagnostic::warning("unknown-limiter", text).help("the solution is the same"),
            );
        }
        let outside = Outside {
            name,
            origin: &origin,
            ports: &entry.ports,
            parameters: entry.parameters.iter().map(|own| own.name.clone()).collect(),
        };
        let (component, points) = build(&plan, &outside, host).map_err(here)?;
        let mut interface = library.outside(entry);
        for given in &order.parameters {
            let own = interface.parameters.iter_mut().find(|own| own.name == given.name);
            if let Some(own) = own {
                own.values.clone_from(&given.values);
            }
        }
        // A terminal that is not connected has no points.
        let ends = (0..entry.ports.len()).map(|k| points.get(k).copied().into_iter().collect());
        let ends: Vec<Vec<NodeRef>> = ends.collect();
        let key = plan.key.clone();
        let mut plans = self.0.plans.lock().unwrap_or_else(PoisonError::into_inner);
        plans.entry(key).or_insert_with(|| Arc::new(plan));
        let warnings = here(warnings);
        Ok(Made { component, nodes: ends, interface, settings: Vec::new(), warnings })
    }

    fn check(&self, _host: &mut dyn Host) -> Vec<Diagnostic> {
        self.libraries().iter().flat_map(|library| library.notes.iter().cloned()).collect()
    }

    fn with_line(&self, message: Diagnostic) -> Diagnostic {
        message
    }
}
