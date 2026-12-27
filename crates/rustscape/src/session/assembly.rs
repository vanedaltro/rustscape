//! Mechanisms from the assemblies of CAD files.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::OnceLock;

use super::Outcome;
use super::quantity::{like, list};
use crate::Diagnostic;
use crate::multibody::MassProperties;
use crate::step::{
    self, Chosen, Feature, JointKind, Mass, Model, Proposals, Site, Updating, Writing,
};

/// An assembly from a STEP file, which becomes a mechanism in Scape.
///
/// [`write`](Self::write) makes a text in which every part keeps its place,
/// [`joints`](Self::joints) lists the joints that the shapes suggest,
/// [`accept`](Self::accept) puts some of them into the text, and
/// [`update`](Self::update) brings a text up to date when the file has changed.
/// No file is ever written. `docs/cad.md` explains all of it.
///
/// ```
/// use rustscape::session::{Assembly, AssemblyOptions, JointChoice};
///
/// # let bytes = include_bytes!("../../../rustscape-step/tests/assemblies/hinge.step");
/// let assembly = Assembly::read("door.step", bytes)?;
/// let text = assembly.write(&AssemblyOptions::with_density(7850.0))?.text;
/// let clear = assembly.joints().iter().position(|own| own.clear).unwrap();
/// let text = assembly.accept(&text, &[JointChoice::new(clear).named("hinge")], Some("frame"))?;
/// assert!(text.text.contains("hinge = revolute(frame, wing"));
/// # Ok::<(), rustscape::session::Error>(())
/// ```
#[derive(Debug)]
pub struct Assembly {
    own: step::Assembly,
    /// The name of the file, without folders.
    file: String,
    found: OnceLock<(Proposals, Vec<AssemblyJoint>)>,
}

/// What a text needs that a STEP file does not say.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct AssemblyOptions {
    /// The name of the mechanism; one is made from that of the file if there is
    /// none. Only a new text gets a name.
    pub name: Option<String>,
    /// The path of the STEP file from the folder of the text, with `/`. Without
    /// one, a new text names the file as if both were in one folder, and an old
    /// one keeps its path.
    pub file: Option<String>,
    /// The density in kg/m^3 of all parts for which `masses` has nothing. An old
    /// text says it itself.
    pub density: Option<f64>,
    /// Pairs of a part and its mass: a density such as `2700 kg/m^3`, a total
    /// mass such as `0.8 kg`, or mass, centre and principal moments about the
    /// centre by hand such as `0.8 kg; [20 0 0] mm; [2 3 4] kg*cm^2`. A fourth
    /// list has the products of inertia xy, yz and zx.
    pub masses: Vec<(String, String)>,
}

impl AssemblyOptions {
    /// All parts with one density in kg/m^3.
    #[must_use]
    pub fn with_density(density: f64) -> Self {
        Self { density: Some(density), ..Self::default() }
    }
}

/// A part of the file that has solids.
#[derive(Debug, Clone)]
pub struct AssemblyPart {
    /// How texts and options name it, such as `bolt#2`. Hardly ever a part has no
    /// such name; then it is empty.
    pub name: String,
    /// The bodies that are this part.
    pub bodies: Vec<String>,
    /// How many solids it has.
    pub solids: usize,
    /// Its volume in m^3 and how much of it may be wrong, if it is known.
    pub volume: Option<(f64, f64)>,
    /// The centre of mass in m, if it is known.
    pub centre: Option<[f64; 3]>,
    /// Mass, centre and inertia, if its shape and its density or mass are known.
    pub mass: Option<MassProperties>,
    /// Why it cannot be computed.
    pub problem: Option<Diagnostic>,
}

/// One use of a part, which is a body of the mechanism.
#[derive(Debug, Clone, PartialEq)]
pub struct AssemblyBody {
    /// Its name in the text.
    pub name: String,
    /// The names in the file of the assemblies around it and its own, with `/`
    /// between them.
    pub path: String,
    /// The part, as texts and options name it.
    pub part: String,
    /// Where it is in the whole file, in m.
    pub position: [f64; 3],
    /// How it is turned, row by row: the columns are its axes.
    pub rotation: [[f64; 3]; 3],
}

/// A joint that the shapes of two bodies suggest.
#[derive(Debug, Clone, PartialEq)]
pub struct AssemblyJoint {
    /// The word for it in texts, such as `revolute`.
    pub kind: &'static str,
    /// What else the shapes permit.
    pub others: Vec<&'static str>,
    /// `high`, `medium` or `low`.
    pub confidence: &'static str,
    /// Whether nothing speaks against accepting it without a look.
    pub clear: bool,
    /// Why it is proposed.
    pub reason: String,
    /// The names of the two bodies, in the order of the file.
    pub bodies: [String; 2],
    /// A place on its axis in the whole file, in m.
    pub position: [f64; 3],
    /// The direction of its axis in the whole file.
    pub axis: [f64; 3],
}

/// A joint that the user wants.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JointChoice {
    /// Its place in the list of [`Assembly::joints`], counted from zero.
    pub joint: usize,
    /// Another kind than the proposed one: `revolute`, `prismatic`,
    /// `cylindrical` or `fixed`.
    pub kind: Option<String>,
    /// Its name in the text; one is made if there is none.
    pub name: Option<String>,
}

impl JointChoice {
    /// A joint as it was proposed.
    #[must_use]
    pub fn new(joint: usize) -> Self {
        Self { joint, ..Self::default() }
    }

    /// The same with a name.
    #[must_use]
    pub fn named(self, name: &str) -> Self {
        Self { name: Some(name.into()), ..self }
    }

    /// The same as another kind of joint.
    #[must_use]
    pub fn of_kind(self, kind: &str) -> Self {
        Self { kind: Some(kind.into()), ..self }
    }
}

/// A mechanism as text, with what there is to say about it.
#[derive(Debug, Clone)]
pub struct AssemblyText {
    /// The mechanism in Scape.
    pub text: String,
    /// What an update found to be different in the file.
    pub changes: Vec<AssemblyChange>,
    /// Warnings and notes, such as which bodies have no joint yet.
    pub messages: Vec<Diagnostic>,
}

/// One difference between a file and the text that was made from it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssemblyChange {
    /// `added`, `removed`, `reshaped`, `moved` or `renamed`.
    pub kind: &'static str,
    /// The bodies that it is about.
    pub bodies: Vec<String>,
    /// The change in words.
    pub text: String,
}

/// A mass as a text, whose units say what is meant.
fn mass(part: &str, text: &str) -> Result<Mass, Diagnostic> {
    let wrong = || {
        let message = format!("`{text}` is not the mass of the part `{part}`");
        let help = "write a density such as `2700 kg/m^3`, a mass such as `0.8 kg`, or mass, \
                    centre and moments of inertia such as `0.8 kg; [20 0 0] mm; [2 3 4] kg*cm^2`";
        Diagnostic::error("invalid-value", message).help(help)
    };
    if text.trim().parse::<f64>().is_ok() {
        return Err(wrong());
    }
    let mut fields = text.split(';');
    let first = fields.next().unwrap_or_default();
    let mut three = |unit: &str| {
        let field = fields.next()?;
        Some(list(field, unit).and_then(|own| <[f64; 3]>::try_from(own).ok()).ok_or_else(wrong))
    };
    let Some(centre) = three("m").transpose()? else {
        let density = like(first, "kg/m^3").map(Mass::Density);
        return density.or_else(|| like(first, "kg").map(Mass::Total)).ok_or_else(wrong);
    };
    let moments = three("kg*m^2").ok_or_else(wrong)??;
    let products = three("kg*m^2").transpose()?.unwrap_or_default();
    let total = like(first, "kg").ok_or_else(wrong)?;
    if first.trim().parse::<f64>().is_ok() || fields.next().is_some() {
        return Err(wrong());
    }
    let mut own = MassProperties::principal(total, moments);
    for (value, (i, k)) in products.into_iter().zip([(0, 1), (1, 2), (2, 0)]) {
        (own.inertia[i][k], own.inertia[k][i]) = (value, value);
    }
    own.centre = centre;
    Ok(Mass::Given(own))
}

/// The mass of a part as [`AssemblyOptions::masses`](field@AssemblyOptions::masses)
/// has it: a density, a total mass, or mass, centre and moments by hand.
///
/// # Errors
///
/// Fails if the text is none of these.
pub fn part_mass(part: &str, text: &str) -> Outcome<Mass> {
    Ok(mass(part, text)?)
}

impl AssemblyOptions {
    fn masses(&self) -> Result<BTreeMap<String, Mass>, Vec<Diagnostic>> {
        let (mut found, mut errors) = (BTreeMap::new(), Vec::new());
        for (part, text) in &self.masses {
            match mass(part, text) {
                Ok(own) => {
                    if found.insert(part.clone(), own).is_some() {
                        let text = format!("the part `{part}` has two masses");
                        errors.push(Diagnostic::error("invalid-argument", text));
                    }
                }
                Err(error) => errors.push(error),
            }
        }
        if errors.is_empty() { Ok(found) } else { Err(errors) }
    }
}

/// The kind of joint with a word.
fn kind(word: &str) -> Result<JointKind, Diagnostic> {
    const ALL: [JointKind; 4] =
        [JointKind::Revolute, JointKind::Prismatic, JointKind::Cylindrical, JointKind::Fixed];
    ALL.into_iter().find(|own| own.word() == word).ok_or_else(|| {
        let text = format!("there is no kind of joint `{word}` for an assembly");
        let help = "use `revolute`, `prismatic`, `cylindrical` or `fixed`";
        Diagnostic::error("invalid-argument", text).help(help)
    })
}

impl Assembly {
    /// Reads a STEP file.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read, is damaged or has nothing that is
    /// known, or if it has more than is allowed.
    pub fn open(path: impl AsRef<Path>) -> Outcome<Self> {
        let path = path.as_ref();
        // Opening a pipe could wait for ever.
        if path.exists() && !path.is_file() {
            let text = format!("cannot read `{}`: it is no file", path.display());
            return Err(Diagnostic::error("unreadable-file", text).into());
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        Self::new(&name, Model::open(path)?)
    }

    /// The same for the content of a file. Texts name it by `name`.
    ///
    /// # Errors
    ///
    /// Fails as [`open`](Self::open) does.
    pub fn read(name: &str, bytes: &[u8]) -> Outcome<Self> {
        Self::new(name, Model::read(name, bytes)?)
    }

    fn new(file: &str, model: Model) -> Outcome<Self> {
        let own = step::Assembly::new(model)?;
        Ok(Self { own, file: file.to_owned(), found: OnceLock::new() })
    }

    /// The assembly of the crate that reads the file, for pictures of its parts
    /// and for what is at a place of them.
    #[must_use]
    pub fn inner(&self) -> &step::Assembly {
        &self.own
    }

    /// What was left out of the file or is not known.
    #[must_use]
    pub fn warnings(&self) -> &[Diagnostic] {
        self.own.model().warnings()
    }

    /// How texts name a part.
    fn reference(names: &[Option<String>], part: usize) -> String {
        names[part].clone().unwrap_or_default()
    }

    /// The parts that have solids, with the masses that the options give them. A
    /// part that cannot be computed has a `problem`; the others are there.
    ///
    /// # Errors
    ///
    /// Fails if the options name a part that is not there, or have a wrong mass.
    pub fn parts(&self, options: &AssemblyOptions) -> Outcome<Vec<AssemblyPart>> {
        let model = self.own.model();
        let mut masses = BTreeMap::new();
        for (part, mass) in options.masses()? {
            if masses.insert(model.find(Some(&part))?, mass).is_some() {
                let text = format!("the part `{part}` has two masses");
                let help = "it is also given with another name";
                return Err(Diagnostic::error("invalid-argument", text).help(help).into());
            }
        }
        let all = options.density.map(Mass::Density);
        let names = model.references();
        let mut found = Vec::new();
        for (k, part) in model.parts().iter().enumerate() {
            if part.solids().is_empty() {
                continue;
            }
            let bodies = self.own.bodies().iter().filter(|own| own.part == k);
            let volume = part.solids().iter().try_fold((0.0, 0.0), |sum, own| {
                let own = own.volume()?;
                Ok::<_, Diagnostic>((sum.0 + own.0, sum.1 + own.1))
            });
            let mass = masses.get(&k).or(all.as_ref()).map(|own| own.of(part)).transpose();
            let mass = match mass {
                // The numbers of the user are wrong, and not the part.
                Err(error) if error.code.as_deref() == Some("invalid-argument") => {
                    return Err(error.into());
                }
                own => own,
            };
            let shape = part.mass_properties(1.0);
            let centre = mass.as_ref().ok().and_then(|own| own.as_ref()).map(|own| own.centre);
            found.push(AssemblyPart {
                name: Self::reference(&names, k),
                bodies: bodies.map(|own| own.name.clone()).collect(),
                solids: part.solids().len(),
                problem: volume
                    .as_ref()
                    .err()
                    .or(mass.as_ref().err())
                    .cloned()
                    .or(shape.clone().err()),
                centre: centre.or(shape.ok().map(|own| own.centre)),
                volume: volume.ok(),
                mass: mass.ok().flatten(),
            });
        }
        Ok(found)
    }

    /// The holes, pins and flat faces of a part, which can be without a name if
    /// it is the only one. Holes come first, then pins, then faces, the largest
    /// first.
    ///
    /// # Errors
    ///
    /// Fails if there is no such part, or if its shape cannot be computed.
    pub fn features(&self, part: Option<&str>) -> Outcome<Vec<Site>> {
        let model = self.own.model();
        Ok(model.parts()[model.find(part)?].sites()?)
    }

    /// The place in the list of [`parts`](Self::parts) of the one with a name.
    ///
    /// # Errors
    ///
    /// Fails if there is no such part, or more than one.
    pub fn find(&self, part: &str) -> Outcome<usize> {
        let model = self.own.model();
        let found = model.find(Some(part))?;
        Ok(model.parts()[..found].iter().filter(|own| !own.solids().is_empty()).count())
    }

    /// All uses of parts, in the order of the file.
    #[must_use]
    pub fn bodies(&self) -> Vec<AssemblyBody> {
        let names = self.own.model().references();
        let body = |own: &step::Placement| AssemblyBody {
            name: own.name.clone(),
            path: own.path.clone(),
            part: Self::reference(&names, own.part),
            position: own.frame.position,
            rotation: own.frame.rotation,
        };
        self.own.bodies().iter().map(body).collect()
    }

    fn found(&self) -> &(Proposals, Vec<AssemblyJoint>) {
        self.found.get_or_init(|| {
            let found = self.own.propose();
            let joint = |own: &step::Proposal| {
                let [first, second] = own.sides.each_ref().map(|own| &self.own.bodies()[own.body]);
                let at = first.frame.then(&own.sides[0].frame);
                AssemblyJoint {
                    kind: own.kind.word(),
                    others: own.others.iter().map(|own| own.word()).collect(),
                    confidence: own.confidence.word(),
                    clear: own.clear,
                    reason: own.reason.clone(),
                    bodies: [first.name.clone(), second.name.clone()],
                    position: at.position,
                    axis: at.rotation.map(|row| row[2]),
                }
            };
            let joints = found.proposals.iter().map(joint).collect();
            (found, joints)
        })
    }

    /// The joints that the shapes suggest, those with the highest confidence
    /// first. The same file always gives the same list.
    #[must_use]
    pub fn joints(&self) -> &[AssemblyJoint] {
        &self.found().1
    }

    /// What about the joints is not certain or not possible.
    #[must_use]
    pub fn notes(&self) -> &[Diagnostic] {
        &self.found().0.notes
    }

    /// A mechanism in which every use of a part is a body that keeps its place
    /// in the file. The options must have a density.
    ///
    /// # Errors
    ///
    /// Fails if the density is missing, if a part cannot be computed and its mass
    /// is not given, or if an option cannot be used.
    pub fn write(&self, options: &AssemblyOptions) -> Outcome<AssemblyText> {
        let masses = options.masses()?;
        let Some(density) = options.density else {
            let text = "a STEP file does not say what its parts are made of";
            let help = "give the density of all parts for which no mass is given, such as 7850 \
                        kg/m^3 for steel";
            return Err(Diagnostic::error("unknown-density", text).help(help).into());
        };
        let file = options.file.as_deref().unwrap_or(&self.file);
        let mut writing = Writing { masses, ..Writing::of_file(file, density) };
        if let Some(name) = &options.name {
            writing.name.clone_from(name);
        }
        let own = self.own.write(&writing)?;
        Ok(AssemblyText { text: own.text, changes: Vec::new(), messages: own.messages })
    }

    /// The joints that are clear and that a text can still take, as they were
    /// proposed. Joints of bodies that are joined already are left out.
    ///
    /// # Errors
    ///
    /// Fails if the text cannot be read.
    pub fn clear_joints(&self, text: &str) -> Outcome<Vec<JointChoice>> {
        let joints = self.joints();
        let open = self.open_joints(text)?;
        Ok(open.into_iter().filter(|k| joints[*k].clear).map(JointChoice::new).collect())
    }

    /// The places in the list of [`joints`](Self::joints) of all that a text can
    /// still take, clear or not.
    ///
    /// # Errors
    ///
    /// Fails if the text cannot be read.
    pub fn open_joints(&self, text: &str) -> Outcome<Vec<usize>> {
        Ok(self.own.open(text, &self.found().0.proposals)?)
    }

    /// Puts a joint into a text that is on two places which the user chose, and
    /// not on a proposal. Each side is a place in the list of
    /// [`bodies`](Self::bodies) and a feature of its part. The rest is as for
    /// [`accept`](Self::accept).
    ///
    /// # Errors
    ///
    /// Fails if there is no such feature, if both are not in one line, or as
    /// [`accept`](Self::accept) does.
    pub fn join(
        &self,
        text: &str,
        kind: &str,
        sides: [(usize, Feature); 2],
        name: Option<&str>,
        base: Option<&str>,
    ) -> Outcome<AssemblyText> {
        let proposal = self.own.between(self::kind(kind)?, sides)?;
        let chosen = Chosen { name: name.map(str::to_owned), ..Chosen::new(&proposal) };
        let own = self.own.accept(text, &[chosen], base)?;
        Ok(AssemblyText { text: own.text, changes: Vec::new(), messages: own.messages })
    }

    /// Puts joints of [`joints`](Self::joints) into a text in place of `fixed`.
    /// `base` is the body from which the others are reached; it is needed if
    /// neither of two bodies hangs on something yet.
    ///
    /// # Errors
    ///
    /// Fails if there is no such joint, if it does not fit the text, or if it is
    /// not known which body hangs on which.
    pub fn accept(
        &self,
        text: &str,
        joints: &[JointChoice],
        base: Option<&str>,
    ) -> Outcome<AssemblyText> {
        let found = &self.found().0.proposals;
        let mut chosen = Vec::new();
        for choice in joints {
            let Some(proposal) = found.get(choice.joint) else {
                let (joint, count) = (choice.joint, found.len());
                let text = format!("there is no joint {joint}; counted from 0, there are {count}");
                return Err(Diagnostic::error("invalid-argument", text).into());
            };
            let mut own = Chosen::new(proposal);
            if let Some(word) = &choice.kind {
                own.kind = kind(word)?;
            }
            own.name.clone_from(&choice.name);
            chosen.push(own);
        }
        let own = self.own.accept(text, &chosen, base)?;
        let mut messages = own.messages;
        let named = step::Assembly::file_of(text)?;
        let name = named.as_deref().map(|own| own.rsplit('/').next().unwrap_or(own));
        if !chosen.is_empty()
            && let Some(name) = name.filter(|own| *own != self.file)
        {
            let text = format!(
                "the parts of the text are from `{name}`, but the joints from `{}`",
                self.file
            );
            let help = "bring the text up to date with this file first, or check the joints";
            messages.push(Diagnostic::warning("other-file", text).help(help));
        }
        Ok(AssemblyText { text: own.text, changes: Vec::new(), messages })
    }

    /// Puts all [`clear_joints`](Self::clear_joints) into a text, as
    /// [`accept`](Self::accept) does. If there are none, the text stays as it is.
    ///
    /// # Errors
    ///
    /// Fails as [`accept`](Self::accept) does.
    pub fn accept_clear(&self, text: &str, base: Option<&str>) -> Outcome<AssemblyText> {
        self.accept(text, &self.clear_joints(text)?, base)
    }

    /// Brings a text up to date with this file, which is a newer version of the
    /// one that the text was made from. Joints, names and comments of the user
    /// stay. The options are about new parts only.
    ///
    /// # Errors
    ///
    /// Fails if the text is no mechanism from one STEP file, or if a new part has
    /// no density.
    pub fn update(&self, text: &str, options: &AssemblyOptions) -> Outcome<AssemblyText> {
        if options.name.is_some() {
            let text = "a text keeps its name when it is brought up to date";
            return Err(Diagnostic::error("invalid-argument", text).into());
        }
        let masses = options.masses()?;
        let updating = Updating { file: options.file.clone(), density: options.density, masses };
        let own = self.own.update(text, &updating)?;
        let change = |own: &step::Change| AssemblyChange {
            kind: own.word(),
            bodies: own.bodies().to_vec(),
            text: own.to_string(),
        };
        let changes = own.changes.iter().map(change).collect();
        Ok(AssemblyText { text: own.text, changes, messages: own.messages })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masses_say_by_their_units_what_they_are() {
        let read = |text: &str| mass("lever", text);
        assert_eq!(read("2.7 g/cm^3"), Ok(Mass::Density(2700.0)));
        assert_eq!(read(" 800 g "), Ok(Mass::Total(0.8)));
        let by_hand = read("0.5 kg; [20, 0 0] mm; [2 3 4] kg*m^2; [0 0 0.5] kg*m^2").unwrap();
        let Mass::Given(own) = by_hand else { panic!("{by_hand:?}") };
        assert!((own.centre[0] - 0.02).abs() < 1e-15 && own.mass.to_bits() == 0.5_f64.to_bits());
        assert_eq!(own.inertia, [[2.0, 0.0, 0.5], [0.0, 3.0, 0.0], [0.5, 0.0, 4.0]]);
        for text in [
            "",
            "3",
            "3 m",
            "kg",
            "1 kg; [0 0 0] m",
            "1 kg; [0 0] m; [1 1 1] kg*m^2",
            "1 kg; [0 0 0] m; [1 1 1] kg",
            "1; [0 0 0] m; [1 1 1] kg*m^2",
            "1 kg; [0 0 0] m; [1 1 1] kg*m^2; [0 0 0] kg*m^2; 1",
            "1 kg/m^3; [0 0 0] m; [1 1 1] kg*m^2",
        ] {
            let code = read(text).unwrap_err().code;
            assert_eq!(code.as_deref(), Some("invalid-value"), "`{text}`");
        }
    }
}
