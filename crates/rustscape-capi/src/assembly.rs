//! Mechanisms from the assemblies of CAD files.

use std::ffi::CString;

use rustscape::session::{
    Assembly, AssemblyBody, AssemblyChange, AssemblyJoint, AssemblyOptions, AssemblyPart,
    AssemblyText, JointChoice, Outcome,
};
use rustscape::step::Site;

use crate::foreign::{
    Give, In, Items, Made, Numbers, Out, OutText, RecordIn, RecordOut, Text, Texts,
};
use crate::list::{entry, texts};
use crate::message::{Messages, rustscape_messages};
use crate::object::Opaque;
use crate::status::{c_text, call, rustscape_status};

/// The parts of a STEP file in their places, which become a mechanism.
pub struct rustscape_assembly {
    _private: [u8; 0],
}

impl Opaque for rustscape_assembly {
    type Value = Assembly;
    const NAME: &'static str = "assembly";
}

/// Reads a STEP file, which ends in `.step` or `.stp`. `docs/cad.md` describes
/// what can be read.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_open(
    path: Text,
    assembly: Made<rustscape_assembly>,
) -> rustscape_status {
    call(|| {
        assembly.clear("assembly")?;
        assembly.put(Assembly::open(path.get("path")?)?);
        Ok(())
    })
}

/// Reads a STEP file whose content the program has already. Texts name it by
/// `name`.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_from_text(
    name: Text,
    text: Text,
    assembly: Made<rustscape_assembly>,
) -> rustscape_status {
    call(|| {
        assembly.clear("assembly")?;
        assembly.put(Assembly::read(name.get("name")?, text.get("text")?.as_bytes())?);
        Ok(())
    })
}

/// Gives what was left out of the file or is not known.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_warnings(
    assembly: In<rustscape_assembly>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(assembly.get()?.warnings()));
        Ok(())
    })
}

/// Releases an assembly.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_release(
    assembly: Give<rustscape_assembly>,
) -> rustscape_status {
    call(|| assembly.release())
}

/// What a text needs that a STEP file does not say.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_assembly_options {
    /// The size of this struct.
    pub size: usize,
    /// The name of a new mechanism, or null for one that is made from the name of
    /// the file.
    pub name: Text,
    /// The path of the STEP file from the folder of the text, with `/`. If it is
    /// null, a new text names the file as if both were in one folder, and an old
    /// one keeps its path.
    pub file: Text,
    /// The density in kg/m^3 of all parts that are not in `parts`, or 0 if it is
    /// not known.
    pub density: f64,
    /// Parts with a mass of their own, such as `bolt#2`.
    pub parts: Texts,
    /// Their masses: a density such as `2700 kg/m^3`, a mass such as `0.8 kg`, or
    /// mass, centre and principal moments about the centre by hand, such as
    /// `0.8 kg; [20 0 0] mm; [2 3 4] kg*cm^2`.
    pub masses: Texts,
    /// How many there are.
    pub mass_count: usize,
}

/// Sets the defaults. Pass the size of the struct.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_options_init(
    options: RecordOut<rustscape_assembly_options>,
    size: usize,
) -> rustscape_status {
    let defaults = rustscape_assembly_options {
        size,
        name: Text::NONE,
        file: Text::NONE,
        density: 0.0,
        parts: Texts::NONE,
        masses: Texts::NONE,
        mass_count: 0,
    };
    call(|| options.begin(&defaults, size, "options"))
}

fn options(own: &RecordIn<rustscape_assembly_options>) -> Outcome<AssemblyOptions> {
    let Some(own) = own.optional("options")? else { return Ok(AssemblyOptions::default()) };
    let owned = |text: &Text, what| -> Outcome<Option<String>> {
        Ok(text.optional(what)?.map(str::to_owned))
    };
    let parts = own.parts.get(own.mass_count, "parts")?;
    let masses = own.masses.get(own.mass_count, "masses")?;
    let pairs = parts.into_iter().zip(masses);
    Ok(AssemblyOptions {
        name: owned(&own.name, "name")?,
        file: owned(&own.file, "file")?,
        density: (own.density != 0.0).then_some(own.density),
        masses: pairs.map(|(part, mass)| (part.to_owned(), mass.to_owned())).collect(),
    })
}

/// The parts of an assembly that have solids.
pub struct rustscape_assembly_parts {
    _private: [u8; 0],
}

/// A part with its texts for C.
#[derive(Debug)]
pub struct Piece {
    name: CString,
    problem: Option<CString>,
    bodies: Vec<CString>,
    inertia: Option<[f64; 9]>,
    own: AssemblyPart,
}

impl Opaque for rustscape_assembly_parts {
    type Value = Vec<Piece>;
    const NAME: &'static str = "list of parts";
}

fn nine(rows: [[f64; 3]; 3]) -> [f64; 9] {
    std::array::from_fn(|k| rows[k / 3][k % 3])
}

impl From<AssemblyPart> for Piece {
    fn from(own: AssemblyPart) -> Self {
        Self {
            name: c_text(&own.name),
            problem: own.problem.as_ref().map(|own| c_text(&own.message)),
            bodies: texts(&own.bodies),
            inertia: own.mass.as_ref().map(|own| nine(own.inertia)),
            own,
        }
    }
}

/// A part of the file. Set `size` before asking for it. What it points to belongs
/// to the list. Numbers that are not known are NaN, or a null pointer for lists.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_assembly_part {
    /// The size of this struct.
    pub size: usize,
    /// How texts and options name it, such as `bolt#2`.
    pub name: Text,
    /// Why it cannot be computed, or null.
    pub problem: Text,
    /// How many bodies are this part.
    pub body_count: usize,
    /// How many solids it has.
    pub solid_count: usize,
    /// Its volume in m^3.
    pub volume: f64,
    /// How much of the volume may be wrong, in m^3.
    pub volume_error: f64,
    /// Its mass in kg, if the options say its density or mass.
    pub mass: f64,
    /// The three coordinates of its centre of mass in m.
    pub centre: Numbers,
    /// Its inertia about the centre in kg*m^2: a symmetric matrix of three rows,
    /// with nine numbers in all, and the products of inertia as they are in it.
    pub inertia: Numbers,
}

/// Gives the parts with their masses. The options can be null; then no mass is
/// known. A part that cannot be computed has a problem, and the others are there.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_list_parts(
    assembly: In<rustscape_assembly>,
    options: RecordIn<rustscape_assembly_options>,
    parts: Made<rustscape_assembly_parts>,
) -> rustscape_status {
    call(|| {
        parts.clear("parts")?;
        let found = assembly.get()?.parts(&self::options(&options)?)?;
        parts.put(found.into_iter().map(Piece::from).collect());
        Ok(())
    })
}

/// Gives the number of parts.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_parts_count(
    parts: In<rustscape_assembly_parts>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(parts.get()?.len(), "count"))
}

/// Gives a part. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_parts_get(
    parts: In<rustscape_assembly_parts>,
    index: usize,
    part: RecordOut<rustscape_assembly_part>,
) -> rustscape_status {
    call(|| {
        let list = parts.get()?;
        let piece = entry(&list, index, "part")?;
        let own = &piece.own;
        let (volume, volume_error) = own.volume.unwrap_or((f64::NAN, f64::NAN));
        let record = rustscape_assembly_part {
            size: 0,
            name: Text::of(&piece.name),
            problem: Text::of_optional(piece.problem.as_ref()),
            body_count: piece.bodies.len(),
            solid_count: own.solids,
            volume,
            volume_error,
            mass: own.mass.as_ref().map_or(f64::NAN, |own| own.mass),
            centre: Numbers::of_optional(own.centre.as_ref().map(<[f64; 3]>::as_slice)),
            inertia: Numbers::of_optional(piece.inertia.as_ref().map(<[f64; 9]>::as_slice)),
        };
        part.put(&record, "part")
    })
}

/// Gives the name of a body that is this part. It belongs to the list.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_parts_body(
    parts: In<rustscape_assembly_parts>,
    index: usize,
    body: usize,
    name: OutText,
) -> rustscape_status {
    call(|| {
        let list = parts.get()?;
        name.put(entry(&entry(&list, index, "part")?.bodies, body, "body")?, "name")
    })
}

/// Releases a list of parts.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_parts_release(
    parts: Give<rustscape_assembly_parts>,
) -> rustscape_status {
    call(|| parts.release())
}

/// The holes, pins and flat faces of a part.
pub struct rustscape_assembly_features {
    _private: [u8; 0],
}

/// A feature with its texts for C.
#[derive(Debug)]
pub struct Shown {
    kind: CString,
    axis: [f64; 3],
    own: Site,
}

impl Opaque for rustscape_assembly_features {
    type Value = Vec<Shown>;
    const NAME: &'static str = "list of features";
}

/// A hole, a pin or a flat face, as the part sees it. Set `size` before asking
/// for it. What it points to belongs to the list. Numbers that it does not have
/// are NaN.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_assembly_feature {
    /// The size of this struct.
    pub size: usize,
    /// `hole`, `pin` or `flat`.
    pub kind: Text,
    /// The three coordinates of its middle in m.
    pub position: Numbers,
    /// The direction of its axis, or out of a flat face: three numbers.
    pub axis: Numbers,
    /// The radius of a hole or pin in m.
    pub radius: f64,
    /// The length of a hole or pin in m.
    pub length: f64,
    /// The area of a flat face in m^2.
    pub area: f64,
}

/// Gives the features of a part, which can be null if it is the only one. Holes
/// come first, then pins, then flat faces, the largest first.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_list_features(
    assembly: In<rustscape_assembly>,
    part: Text,
    features: Made<rustscape_assembly_features>,
) -> rustscape_status {
    call(|| {
        features.clear("features")?;
        let found = assembly.get()?.features(part.optional("part")?)?;
        let shown = |own: Site| Shown {
            kind: c_text(own.kind.word()),
            axis: own.frame.rotation.map(|row| row[2]),
            own,
        };
        features.put(found.into_iter().map(shown).collect());
        Ok(())
    })
}

/// Gives the number of features.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_features_count(
    features: In<rustscape_assembly_features>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(features.get()?.len(), "count"))
}

/// Gives a feature. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_features_get(
    features: In<rustscape_assembly_features>,
    index: usize,
    feature: RecordOut<rustscape_assembly_feature>,
) -> rustscape_status {
    call(|| {
        let list = features.get()?;
        let shown = entry(&list, index, "feature")?;
        let record = rustscape_assembly_feature {
            size: 0,
            kind: Text::of(&shown.kind),
            position: Numbers::of(&shown.own.frame.position),
            axis: Numbers::of(&shown.axis),
            radius: shown.own.radius.unwrap_or(f64::NAN),
            length: shown.own.length.unwrap_or(f64::NAN),
            area: shown.own.area.unwrap_or(f64::NAN),
        };
        feature.put(&record, "feature")
    })
}

/// Releases a list of features.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_features_release(
    features: Give<rustscape_assembly_features>,
) -> rustscape_status {
    call(|| features.release())
}

/// The uses of parts in an assembly, each of which is a body.
pub struct rustscape_assembly_bodies {
    _private: [u8; 0],
}

/// A body with its texts for C.
#[derive(Debug)]
pub struct Placed {
    /// Its name, its path and its part.
    texts: [CString; 3],
    position: [f64; 3],
    rotation: [f64; 9],
}

impl Opaque for rustscape_assembly_bodies {
    type Value = Vec<Placed>;
    const NAME: &'static str = "list of bodies";
}

/// One use of a part. Set `size` before asking for it. What it points to belongs
/// to the list.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_assembly_body {
    /// The size of this struct.
    pub size: usize,
    /// Its name in the text.
    pub name: Text,
    /// The names in the file of the assemblies around it and its own, with `/`
    /// between them.
    pub path: Text,
    /// Its part, as texts and options name it.
    pub part: Text,
    /// Where it is in the whole file: three coordinates in m.
    pub position: Numbers,
    /// How it is turned: a matrix of three rows, with nine numbers in all. Its
    /// columns are the axes of the part.
    pub rotation: Numbers,
}

/// Gives the bodies in the order of the file.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_list_bodies(
    assembly: In<rustscape_assembly>,
    bodies: Made<rustscape_assembly_bodies>,
) -> rustscape_status {
    call(|| {
        bodies.clear("bodies")?;
        let placed = |own: AssemblyBody| Placed {
            texts: [&own.name, &own.path, &own.part].map(|own| c_text(own)),
            position: own.position,
            rotation: nine(own.rotation),
        };
        bodies.put(assembly.get()?.bodies().into_iter().map(placed).collect());
        Ok(())
    })
}

/// Gives the number of bodies.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_bodies_count(
    bodies: In<rustscape_assembly_bodies>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(bodies.get()?.len(), "count"))
}

/// Gives a body. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_bodies_get(
    bodies: In<rustscape_assembly_bodies>,
    index: usize,
    body: RecordOut<rustscape_assembly_body>,
) -> rustscape_status {
    call(|| {
        let list = bodies.get()?;
        let own = entry(&list, index, "body")?;
        let [name, path, part] = own.texts.each_ref().map(|own| Text::of(own));
        let record = rustscape_assembly_body {
            size: 0,
            name,
            path,
            part,
            position: Numbers::of(&own.position),
            rotation: Numbers::of(&own.rotation),
        };
        body.put(&record, "body")
    })
}

/// Releases a list of bodies.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_bodies_release(
    bodies: Give<rustscape_assembly_bodies>,
) -> rustscape_status {
    call(|| bodies.release())
}

/// The joints that the shapes of an assembly suggest.
pub struct rustscape_assembly_joints {
    _private: [u8; 0],
}

/// A joint with its texts for C.
#[derive(Debug)]
pub struct Suggested {
    /// Its kind, the confidence, the reason and the two bodies.
    texts: [CString; 5],
    others: Vec<CString>,
    clear: bool,
    position: [f64; 3],
    axis: [f64; 3],
}

impl From<&AssemblyJoint> for Suggested {
    fn from(own: &AssemblyJoint) -> Self {
        let [first, second] = &own.bodies;
        Self {
            texts: [own.kind, own.confidence, &own.reason, first, second].map(c_text),
            others: own.others.iter().map(|own| c_text(own)).collect(),
            clear: own.clear,
            position: own.position,
            axis: own.axis,
        }
    }
}

impl Opaque for rustscape_assembly_joints {
    type Value = Vec<Suggested>;
    const NAME: &'static str = "list of joints";
}

/// A joint that the shapes of two bodies suggest. Set `size` before asking for
/// it. What it points to belongs to the list.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_assembly_joint {
    /// The size of this struct.
    pub size: usize,
    /// The word for it in texts, such as `revolute`.
    pub kind: Text,
    /// `high`, `medium` or `low`.
    pub confidence: Text,
    /// Why it is proposed.
    pub reason: Text,
    /// The name of the first of the two bodies, in the order of the file.
    pub first: Text,
    /// The name of the second one.
    pub second: Text,
    /// 1 if nothing speaks against accepting it without a look, otherwise 0.
    pub clear: i32,
    /// Has no meaning yet, and is 0.
    pub reserved: i32,
    /// A place on its axis in the whole file: three coordinates in m.
    pub position: Numbers,
    /// The direction of its axis in the whole file: three numbers.
    pub axis: Numbers,
    /// How many other kinds the shapes permit too.
    pub other_count: usize,
}

/// Gives the joints that the shapes suggest, those with the highest confidence
/// first. `notes` gets what is not certain or not possible, and can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_list_joints(
    assembly: In<rustscape_assembly>,
    joints: Made<rustscape_assembly_joints>,
    notes: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        joints.clear("joints")?;
        if !notes.is_null() {
            notes.clear("notes")?;
        }
        let own = assembly.get()?;
        let found = own.joints().iter().map(Suggested::from).collect();
        notes.put(Messages::new(own.notes()));
        joints.put(found);
        Ok(())
    })
}

/// Gives the number of joints.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_joints_count(
    joints: In<rustscape_assembly_joints>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(joints.get()?.len(), "count"))
}

/// Gives a joint. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_joints_get(
    joints: In<rustscape_assembly_joints>,
    index: usize,
    joint: RecordOut<rustscape_assembly_joint>,
) -> rustscape_status {
    call(|| {
        let list = joints.get()?;
        let own = entry(&list, index, "joint")?;
        let [kind, confidence, reason, first, second] =
            own.texts.each_ref().map(|own| Text::of(own));
        let record = rustscape_assembly_joint {
            size: 0,
            kind,
            confidence,
            reason,
            first,
            second,
            clear: i32::from(own.clear),
            reserved: 0,
            position: Numbers::of(&own.position),
            axis: Numbers::of(&own.axis),
            other_count: own.others.len(),
        };
        joint.put(&record, "joint")
    })
}

/// Gives another kind that the shapes permit for a joint. It belongs to the list.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_joints_other(
    joints: In<rustscape_assembly_joints>,
    index: usize,
    other: usize,
    kind: OutText,
) -> rustscape_status {
    call(|| {
        let list = joints.get()?;
        kind.put(entry(&entry(&list, index, "joint")?.others, other, "other kind")?, "kind")
    })
}

/// Releases a list of joints.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_joints_release(
    joints: Give<rustscape_assembly_joints>,
) -> rustscape_status {
    call(|| joints.release())
}

/// A mechanism as text, with what there is to say about it.
pub struct rustscape_assembly_text {
    _private: [u8; 0],
}

/// A text for C.
#[derive(Debug)]
pub struct Drafted {
    text: CString,
    /// The kind and the words of each change, and its bodies.
    changes: Vec<([CString; 2], Vec<CString>)>,
    own: AssemblyText,
}

impl Opaque for rustscape_assembly_text {
    type Value = Drafted;
    const NAME: &'static str = "text of an assembly";
}

impl From<AssemblyText> for Drafted {
    fn from(own: AssemblyText) -> Self {
        let change = |own: &AssemblyChange| ([own.kind, &own.text].map(c_text), texts(&own.bodies));
        Self { text: c_text(&own.text), changes: own.changes.iter().map(change).collect(), own }
    }
}

/// One difference between a file and the text that was made from it. Set `size`
/// before asking for it. The texts belong to the object that was asked.
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct rustscape_assembly_change {
    /// The size of this struct.
    pub size: usize,
    /// `added`, `removed`, `reshaped`, `moved` or `renamed`.
    pub kind: Text,
    /// The change in words.
    pub text: Text,
    /// How many bodies it is about.
    pub body_count: usize,
}

/// Makes a mechanism in which every use of a part is a body that keeps its place
/// in the file. The options must have a density. No file is written.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_write(
    assembly: In<rustscape_assembly>,
    options: RecordIn<rustscape_assembly_options>,
    text: Made<rustscape_assembly_text>,
) -> rustscape_status {
    call(|| {
        text.clear("text")?;
        text.put(assembly.get()?.write(&self::options(&options)?)?.into());
        Ok(())
    })
}

/// The entries of a list that can be null, without empty ones.
fn chosen(list: &Texts, count: usize, what: &str) -> Outcome<Vec<Option<String>>> {
    if list.is_null() {
        return Ok(vec![None; count]);
    }
    let texts = list.get(count, what)?.into_iter();
    Ok(texts.map(|own| (!own.is_empty()).then(|| own.to_owned())).collect())
}

/// Puts joints into a text in place of those that keep the bodies at their places.
///
/// `joints` has `count` places in the list of `rustscape_assembly_list_joints`.
/// `kinds` has another kind for each of them, or an empty text for the one that is
/// proposed; `names` has its name, or an empty text for one that is made. Both can
/// be null. `base` is the body from which the others are reached; it can be null
/// if the text already says which of two bodies hangs on the other.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_accept(
    assembly: In<rustscape_assembly>,
    old: Text,
    joints: Items<usize>,
    kinds: Texts,
    names: Texts,
    count: usize,
    base: Text,
    text: Made<rustscape_assembly_text>,
) -> rustscape_status {
    call(|| {
        text.clear("text")?;
        let joints = joints.get(count, "joints")?;
        let kinds = chosen(&kinds, count, "kinds")?;
        let names = chosen(&names, count, "names")?;
        let choices: Vec<JointChoice> = joints
            .iter()
            .zip(kinds.into_iter().zip(names))
            .map(|(joint, (kind, name))| JointChoice { joint: *joint, kind, name })
            .collect();
        let own = assembly.get()?;
        text.put(own.accept(old.get("old")?, &choices, base.optional("base")?)?.into());
        Ok(())
    })
}

/// Puts all joints into a text that are clear and that it does not have yet, as
/// `rustscape_assembly_accept` does.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_accept_clear(
    assembly: In<rustscape_assembly>,
    old: Text,
    base: Text,
    text: Made<rustscape_assembly_text>,
) -> rustscape_status {
    call(|| {
        text.clear("text")?;
        let own = assembly.get()?;
        text.put(own.accept_clear(old.get("old")?, base.optional("base")?)?.into());
        Ok(())
    })
}

/// Brings a text up to date with a newer state of the file that it was made from.
/// Joints, names and comments of the user stay. The options are about new parts,
/// and can be null.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_update(
    assembly: In<rustscape_assembly>,
    old: Text,
    options: RecordIn<rustscape_assembly_options>,
    text: Made<rustscape_assembly_text>,
) -> rustscape_status {
    call(|| {
        text.clear("text")?;
        let own = assembly.get()?;
        text.put(own.update(old.get("old")?, &self::options(&options)?)?.into());
        Ok(())
    })
}

/// Gives the mechanism in Scape. The text belongs to the object.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_text_get(
    text: In<rustscape_assembly_text>,
    own: OutText,
) -> rustscape_status {
    call(|| own.put(&text.get()?.text, "own"))
}

/// Gives warnings and notes, such as which bodies have no joint yet.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_text_messages(
    text: In<rustscape_assembly_text>,
    messages: Made<rustscape_messages>,
) -> rustscape_status {
    call(|| {
        messages.clear("messages")?;
        messages.put(Messages::new(&text.get()?.own.messages));
        Ok(())
    })
}

/// Gives the number of changes that an update found.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_text_change_count(
    text: In<rustscape_assembly_text>,
    count: Out<usize>,
) -> rustscape_status {
    call(|| count.put(text.get()?.changes.len(), "count"))
}

/// Gives a change. The first has the index 0.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_text_change(
    text: In<rustscape_assembly_text>,
    index: usize,
    change: RecordOut<rustscape_assembly_change>,
) -> rustscape_status {
    call(|| {
        let own = text.get()?;
        let ([kind, words], bodies) = entry(&own.changes, index, "change")?;
        let record = rustscape_assembly_change {
            size: 0,
            kind: Text::of(kind),
            text: Text::of(words),
            body_count: bodies.len(),
        };
        change.put(&record, "change")
    })
}

/// Gives the name of a body that a change is about. It belongs to the object.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_text_change_body(
    text: In<rustscape_assembly_text>,
    index: usize,
    body: usize,
    name: OutText,
) -> rustscape_status {
    call(|| {
        let own = text.get()?;
        name.put(entry(&entry(&own.changes, index, "change")?.1, body, "body")?, "name")
    })
}

/// Releases a text.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_assembly_text_release(
    text: Give<rustscape_assembly_text>,
) -> rustscape_status {
    call(|| text.release())
}
