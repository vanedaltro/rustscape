//! Writes an assembly as a mechanism in Scape.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use rustscape_ir::Diagnostic;
use rustscape_multibody::{Frame, MassProperties};

use crate::assembly::{Names, is_name};
use crate::text::{Mark, Text, exact, quoted, refused, seat_settings, shape, six};
use crate::{Assembly, Part};

/// How the mass of a part is known.
#[derive(Debug, Clone, PartialEq)]
pub enum Mass {
    /// A density in kg/m^3.
    Density(f64),
    /// A total mass in kg, spread evenly over the part.
    Total(f64),
    /// Mass, centre and inertia, as the axes of the part see them. The file is
    /// not used for this part then, so it has no shape either. This is for
    /// parts that cannot be computed.
    Given(MassProperties),
}

impl Mass {
    /// Mass, centre and inertia of a part with this mass.
    ///
    /// # Errors
    ///
    /// Fails if a number is not above zero, or if the part cannot be computed
    /// and nothing is given by hand.
    pub fn of(&self, part: &Part) -> Result<MassProperties, Diagnostic> {
        check_mass(self, part.name())?;
        match self {
            Self::Density(own) => part.mass_properties(*own),
            Self::Total(own) => {
                let one = part.mass_properties(1.0)?;
                part.mass_properties(own / one.mass)
            }
            Self::Given(own) => Ok(*own),
        }
    }
}

/// How an assembly is written.
#[derive(Debug, Clone, PartialEq)]
pub struct Writing {
    /// The name of the mechanism, which is also that of its file.
    pub name: String,
    /// The path of the STEP file from the folder of the text, with `/`.
    pub file: String,
    /// The density of all parts for which `masses` has nothing else, in kg/m^3.
    pub density: f64,
    /// The masses of single parts, by their names as [`Model::find`] takes
    /// them.
    ///
    /// [`Model::find`]: crate::Model::find
    pub masses: BTreeMap<String, Mass>,
}

impl Writing {
    /// All parts with one density in kg/m^3.
    #[must_use]
    pub fn new(name: &str, file: &str, density: f64) -> Self {
        Self { name: name.into(), file: file.into(), density, masses: BTreeMap::new() }
    }

    /// The same for a file, with a name that is made from that of the file.
    #[must_use]
    pub fn of_file(file: &str, density: f64) -> Self {
        let stem = Path::new(file).file_stem().and_then(|own| own.to_str()).unwrap_or_default();
        Self::new(&Names::new([]).make(stem, "mechanism"), file, density)
    }

    /// The same with the mass of a part.
    #[must_use]
    pub fn mass(mut self, part: &str, mass: Mass) -> Self {
        self.masses.insert(part.into(), mass);
        self
    }
}

/// A text with what there is to say about it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Written {
    /// The mechanism in Scape.
    pub text: String,
    /// What was left out of the file, and which parts have no joint.
    pub messages: Vec<Diagnostic>,
}

/// Whether a file can be named in a text.
pub(crate) fn check_file(file: &str) -> Result<(), Diagnostic> {
    let wrong = |why: &str| {
        let text = format!("a text cannot name the file `{file}`: {why}");
        Err(Diagnostic::error("invalid-argument", text))
    };
    let lower = file.to_ascii_lowercase();
    let end = Path::new(&lower).extension().and_then(|own| own.to_str());
    if !end.is_some_and(|own| ["step", "stp"].contains(&own)) {
        return wrong("it does not end in `.step` or `.stp`");
    }
    if lower.contains(".step#") || lower.contains(".stp#") {
        return wrong("`#` stands for a part behind the name of a STEP file");
    }
    let colon = file.split('/').next().is_some_and(|own| own.contains(':'));
    if file.starts_with('/') || colon || file.contains('\\') || file.contains("://") {
        return wrong("it must be a relative path with `/`");
    }
    if file.split('/').any(|own| own == "..") {
        return wrong("it is outside the folder of the text");
    }
    if file.contains(char::is_control) {
        return wrong("it has a character that is no text");
    }
    Ok(())
}

impl Assembly {
    /// Writes a mechanism in which every use of a part is a body that is fixed
    /// at its place in the file.
    ///
    /// The geometry stays in the STEP file: the text names its parts, and what
    /// reads the text computes mass, centre and inertia from their exact
    /// surfaces and the density. A part that is used several times is declared
    /// once and copied.
    ///
    /// # Errors
    ///
    /// Fails if the mass or the shape of a part cannot be computed and is not
    /// given; there is a message for each of them. Fails also if a name, a path
    /// or a number of `writing` cannot be used.
    pub fn write(&self, writing: &Writing) -> Result<Written, Vec<Diagnostic>> {
        let Writing { name, file, density, masses } = writing;
        let mut errors = Vec::new();
        if !is_name(name) {
            let text = format!("`{name}` cannot be the name of a mechanism");
            let help = "use letters, digits and `_`, and no word of the language";
            errors.push(Diagnostic::error("invalid-argument", text).help(help));
        }
        errors.extend(check_file(file).err());
        errors.extend(check_mass(&Mass::Density(*density), "all parts").err());
        let own = self.masses(masses).unwrap_or_else(|more| {
            errors.extend(more);
            BTreeMap::new()
        });
        if !errors.is_empty() {
            return Err(errors);
        }
        let references = self.model().references();
        let mut names = Names::new(self.bodies().iter().map(|own| own.name.clone()));
        names.make("density", "density");
        let mut bodies = vec![String::new(); self.bodies().len()];
        for (part, uses) in self.uses() {
            let first = &self.bodies()[uses[0]];
            let mass = own.get(&part).copied();
            match self.declared(part, file, mass, "density", &references) {
                Ok((value, shape)) => {
                    bodies[uses[0]] = body(&first.name, &value, &self.body_mark(uses[0], shape));
                }
                Err(error) => {
                    errors.push(error);
                    continue;
                }
            }
            for copy in &uses[1..] {
                let value = format!("copy({})", first.name);
                let mark = self.body_mark(*copy, None);
                bodies[*copy] = body(&self.bodies()[*copy].name, &value, &mark);
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let mut text = format!(
            "mechanism {name}\n\
             % From the STEP file {}. The marks @(...) say where in it things come from.\n\
             % They are needed to read it again after a change, so keep them.\n\
             \x20 parameters\n    \
             density = {{{}, 'kg/m^3'}};  % Of all parts with nothing else {}\n  \
             end\n",
            quoted(file),
            exact(*density),
            Mark::Density.write()
        );
        let mut section = |word: &str, items: &[String]| {
            text.extend(["  ", word, "\n"]);
            for item in items {
                text.extend(["    ", item, "\n"]);
            }
            text += "  end\n";
        };
        section("bodies", &bodies);
        let joints: Vec<String> = (0..bodies.len())
            .map(|k| {
                let own = &self.bodies()[k];
                let joint = names.make(&format!("{}_place", own.name), "place");
                place(&joint, &own.name, &own.frame)
            })
            .collect();
        section("joints", &joints);
        text += "end\n";
        let mut messages = self.model().warnings().to_vec();
        messages.extend(without_joint(&Text::new(&text)?));
        Ok(Written { text, messages })
    }

    /// The masses of parts by their places in the model. A part can have several
    /// names, such as `bolt` and `#2`, but only one mass.
    pub(crate) fn masses<'m>(
        &self,
        masses: &'m BTreeMap<String, Mass>,
    ) -> Result<BTreeMap<usize, &'m Mass>, Vec<Diagnostic>> {
        let (mut found, mut errors) = (BTreeMap::new(), Vec::new());
        for (part, mass) in masses {
            match self.model().find(Some(part)) {
                Ok(place) => {
                    if found.insert(place, mass).is_some() {
                        let text = format!("the part `{part}` has two masses");
                        let help = "it is also given with another name";
                        errors.push(Diagnostic::error("invalid-argument", text).help(help));
                    }
                }
                Err(error) => errors.push(error),
            }
            errors.extend(check_mass(mass, part).err());
        }
        if errors.is_empty() { Ok(found) } else { Err(errors) }
    }

    /// The declaration of a part and what tells whether it is still the same.
    /// `density` names the parameter that counts if there is no mass.
    pub(crate) fn declared(
        &self,
        part: usize,
        file: &str,
        mass: Option<&Mass>,
        density: &str,
        references: &[Option<String>],
    ) -> Result<(String, Option<Vec<f64>>), Diagnostic> {
        let own = &self.model().parts()[part];
        let mark = own.mass_properties(1.0).map(|own| shape(&own));
        let setting = match mass {
            Some(Mass::Given(mass)) => {
                let i = &mass.inertia;
                let three = |own: [f64; 3]| own.map(exact).join(" ");
                let value = format!(
                    "general({{{}, 'kg'}}, {{[{}], 'kg*m^2'}}, center = {{[{}], 'm'}}, products = \
                     {{[{}], 'kg*m^2'}})",
                    exact(mass.mass),
                    three([i[0][0], i[1][1], i[2][2]]),
                    three(mass.centre),
                    three([i[0][1], i[1][2], i[2][0]])
                );
                return Ok((value, mark.ok()));
            }
            Some(Mass::Density(own)) => format!("density = {{{}, 'kg/m^3'}}", exact(*own)),
            Some(Mass::Total(own)) => format!("mass = {{{}, 'kg'}}", exact(*own)),
            None => format!("density = {density}"),
        };
        let help = "repair the part, or give its mass, centre and inertia as `Mass::Given`";
        let failed = |error: Diagnostic| Diagnostic {
            message: format!("the part `{}`: {}", own.name(), error.message),
            ..error.help(help)
        };
        let mark = mark.map_err(failed)?;
        own.mesh(None).map_err(failed)?;
        let Some(reference) = &references[part] else {
            let text = format!("a text cannot name the part `{}`", own.name());
            let help = "give it another name in the program that made the file";
            return Err(refused(text).help(help));
        };
        let file = quoted(&format!("{file}#{reference}"));
        Ok((format!("mesh({file}, {setting})"), Some(mark)))
    }

    pub(crate) fn body_mark(&self, body: usize, shape: Option<Vec<f64>>) -> Mark {
        let own = &self.bodies()[body];
        Mark::Body { path: own.path.clone(), at: six(&own.frame), shape }
    }
}

fn check_mass(mass: &Mass, part: &str) -> Result<(), Diagnostic> {
    let (what, unit, value) = match mass {
        Mass::Density(own) => ("density", "kg/m^3", *own),
        Mass::Total(own) => ("mass", "kg", *own),
        Mass::Given(own) => {
            let all = own.inertia.iter().flatten().chain(&own.centre);
            if !all.clone().all(|x| x.is_finite()) {
                let text = format!("the inertia of `{part}` is not finite");
                return Err(Diagnostic::error("invalid-argument", text));
            }
            ("mass", "kg", own.mass)
        }
    };
    if value > 0.0 && value.is_finite() {
        return Ok(());
    }
    let text = format!("the {what} {value} {unit} of `{part}` is not above zero");
    Err(Diagnostic::error("invalid-argument", text))
}

/// The line of a body.
pub(crate) fn body(name: &str, value: &str, mark: &Mark) -> String {
    format!("{name} = {value};  % {}", mark.write())
}

/// The line that keeps a body at its place in the file.
pub(crate) fn place(joint: &str, body: &str, frame: &Frame) -> String {
    let mut item = format!("{joint} = fixed(ground, {body}");
    for (name, value) in seat_settings(frame, "parent") {
        item.extend([", ", &name, " = ", &value]);
    }
    item += ");";
    let sum = sum(&item);
    format!("{item}  % {}", Mark::Place { sum }.write())
}

/// The number for the places in the text of a joint, as [`Text::sum`] finds it.
pub(crate) fn sum(item: &str) -> u32 {
    let text = format!("mechanism m\njoints\n{item}\nend\nend\n");
    let Ok(text) = Text::new(&text) else { return 0 };
    text.items.first().map_or(0, |own| text.sum(own))
}

/// Which bodies still wait for a joint.
pub(crate) fn without_joint(text: &Text) -> Option<Diagnostic> {
    let waiting: Vec<String> =
        text.items.iter().filter_map(|own| Some(format!("`{}`", own.holds()?))).collect();
    if waiting.is_empty() {
        return None;
    }
    let more = waiting.len().saturating_sub(20);
    let mut names = waiting.into_iter().take(20).collect::<Vec<_>>().join(", ");
    if more > 0 {
        let _ = write!(names, " and {more} more");
    }
    let text = format!("no joint is stated for {names}; they stay at their places in the file");
    let help = "accept a proposal, or write a joint in place of `fixed`";
    Some(Diagnostic::note("no-joint", text).help(help))
}
