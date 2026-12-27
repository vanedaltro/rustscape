//! Answers about CAD files, for a window that shows their parts.
//!
//! The files were given to the engine before and have the paths by which texts
//! name them. The last STEP file stays in memory, because reading a large one
//! takes seconds.

use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;

use rustscape::multibody::{Files, MassProperties, Mesh};
use rustscape::session::{
    Assembly, AssemblyBody, AssemblyJoint, AssemblyOptions, AssemblyPart, AssemblyText, Error,
    JointChoice, Outcome, PartsPicture, density, mesh_picture, part_mass,
};
use rustscape::step::{Feature, FeatureKind, Mass, Spot, name_like};
use rustscape::{Diagnostic, Severity};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::reply;

/// The most triangles of a picture.
const TRIANGLES: usize = 400_000;

/// What the parts are made of, as far as the user said it.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Matter {
    /// Such as `2700 kg/m^3`, of all parts without a mass.
    density: Option<String>,
    /// Parts with their masses, as on the command line.
    #[serde(default)]
    masses: Vec<(String, String)>,
    /// The length in m of a unit in a file with triangles.
    scale: Option<f64>,
}

/// What to do with a CAD file.
#[derive(Debug, Deserialize)]
#[serde(tag = "step", rename_all = "lowercase", deny_unknown_fields)]
pub enum Action {
    /// Its parts with their masses, its bodies, and the joints that the shapes
    /// suggest.
    Parts {
        #[serde(default)]
        matter: Matter,
    },
    /// What the bodies look like.
    Picture {
        #[serde(default)]
        matter: Matter,
    },
    /// The features at a place of a body, as the whole file sees them.
    Spots { body: usize, near: [f64; 3], within: f64 },
    /// A mechanism in which all bodies keep their places. `name` is that of the
    /// mechanism, and `path` that of the CAD file as the text names it.
    Write { name: Option<String>, path: String, matter: Matter },
    /// Which of the proposed joints a text can still take.
    Open { text: String },
    /// Puts joints into a text: proposals by their places in the list, or all
    /// that are clear, and those on places that somebody chose.
    Accept {
        text: String,
        #[serde(default)]
        joints: Vec<Choice>,
        #[serde(default)]
        clear: bool,
        #[serde(default)]
        places: Vec<Own>,
        base: Option<String>,
    },
    /// What a newer file changes in a text.
    Update { text: String, path: Option<String>, matter: Matter },
}

/// A proposal that is accepted.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    joint: usize,
    kind: Option<String>,
    name: Option<String>,
}

/// A joint on two chosen places.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Own {
    kind: String,
    name: Option<String>,
    sides: [Side; 2],
}

/// A feature of a body, as `spots` gives it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Side {
    body: usize,
    feature: String,
    /// As the part sees it, in m.
    near: [f64; 3],
    radius: Option<f64>,
}

impl Side {
    fn read(self) -> Outcome<(usize, Feature)> {
        let kind = FeatureKind::marked(&self.feature).ok_or_else(|| {
            let text = format!("there is no feature `{}`", self.feature);
            Error::from(Diagnostic::error("invalid-request", text))
        })?;
        let near = self.near;
        Ok((self.body, Feature { kind, near, radius: self.radius, within: None }))
    }
}

impl Matter {
    fn options(self) -> Outcome<AssemblyOptions> {
        let density = self.density.as_deref().map(density).transpose()?;
        Ok(AssemblyOptions { density, masses: self.masses, ..AssemblyOptions::default() })
    }
}

/// The last file that was read.
#[derive(Debug, Default)]
pub struct Cad {
    known: Option<(Arc<[u8]>, String, Assembly)>,
}

/// Whether the end of a path is that of a STEP file.
fn is_step(path: &str) -> bool {
    let end = Path::new(path).extension().and_then(|own| own.to_str()).unwrap_or_default();
    ["step", "stp"].iter().any(|own| end.eq_ignore_ascii_case(own))
}

fn refused(text: String) -> Error {
    Diagnostic::error("invalid-request", text).into()
}

impl Cad {
    /// Nothing was read yet.
    pub const fn new() -> Self {
        Self { known: None }
    }

    /// Forgets the file.
    pub fn clear(&mut self) {
        self.known = None;
    }

    fn assembly(&mut self, files: &Files, path: &str) -> Outcome<&Assembly> {
        let bytes = files.read(Path::new(path))?;
        let same =
            |own: &(Arc<[u8]>, String, Assembly)| Arc::ptr_eq(&own.0, &bytes) && own.1 == path;
        let known = if let Some(own) = self.known.take().filter(same) {
            own
        } else {
            let name = path.rsplit('/').next().unwrap_or(path);
            let own = Assembly::read(name, &bytes)?;
            (bytes, path.to_owned(), own)
        };
        Ok(&self.known.insert(known).2)
    }

    /// Works on a file.
    pub fn answer(&mut self, files: &Files, path: &str, action: Action) -> Outcome<Value> {
        if !is_step(path) {
            return mesh(files, path, action);
        }
        let own = self.assembly(files, path)?;
        match action {
            Action::Parts { matter } => parts(own, matter),
            Action::Picture { .. } => Ok(picture(&own.picture(TRIANGLES))),
            Action::Spots { body, near, within } => spots(own, body, near, within),
            Action::Write { name, path, matter } => {
                let options = AssemblyOptions { name, file: Some(path), ..matter.options()? };
                Ok(text(&own.write(&options)?))
            }
            Action::Open { text } => Ok(json!({"ok": true, "joints": own.open_joints(&text)?})),
            Action::Accept { text: old, joints, clear, places, base } => {
                let mut choices: Vec<JointChoice> = joints
                    .into_iter()
                    .map(|own| JointChoice { joint: own.joint, kind: own.kind, name: own.name })
                    .collect();
                if clear {
                    choices.extend(own.clear_joints(&old)?);
                }
                let mut new = own.accept(&old, &choices, base.as_deref())?;
                for Own { kind, name, sides: [first, second] } in places {
                    let sides = [first.read()?, second.read()?];
                    new = own.join(&new.text, &kind, sides, name.as_deref(), base.as_deref())?;
                }
                Ok(text(&new))
            }
            Action::Update { text: old, path, matter } => {
                let options = AssemblyOptions { file: path, ..matter.options()? };
                Ok(text(&own.update(&old, &options)?))
            }
        }
    }
}

fn picture(own: &PartsPicture) -> Value {
    json!({"ok": true, "picture": own.json, "messages": reply::messages(&own.messages)})
}

fn text(own: &AssemblyText) -> Value {
    let change = |own: &rustscape::session::AssemblyChange| json!({"kind": own.kind, "bodies": own.bodies, "text": own.text});
    json!({
        "ok": true,
        "text": own.text,
        "changes": own.changes.iter().map(change).collect::<Vec<_>>(),
        "messages": reply::messages(&own.messages)
    })
}

fn mass(own: Option<&MassProperties>) -> Value {
    json!(own.map(|own| json!({"mass": own.mass, "centre": own.centre, "inertia": own.inertia})))
}

fn part(own: &AssemblyPart) -> Value {
    json!({
        "name": own.name,
        "bodies": own.bodies,
        "volume": own.volume.map(|own| own.0),
        "centre": own.centre,
        "mass": mass(own.mass.as_ref()),
        "problem": own.problem.as_ref().map(|own| reply::messages([own]))
    })
}

fn joint(own: &AssemblyJoint) -> Value {
    json!({
        "kind": own.kind,
        "others": own.others,
        "confidence": own.confidence,
        "clear": own.clear,
        "reason": own.reason,
        "bodies": own.bodies,
        "position": own.position,
        "axis": own.axis
    })
}

fn body(own: &AssemblyBody) -> Value {
    json!({"name": own.name, "path": own.path, "part": own.part})
}

fn parts(own: &Assembly, matter: Matter) -> Outcome<Value> {
    let parts = own.parts(&matter.options()?)?;
    Ok(json!({
        "ok": true,
        "parts": parts.iter().map(part).collect::<Vec<_>>(),
        "bodies": own.bodies().iter().map(body).collect::<Vec<_>>(),
        "joints": own.joints().iter().map(joint).collect::<Vec<_>>(),
        "messages": reply::messages(own.warnings().iter().chain(own.notes()))
    }))
}

fn spots(own: &Assembly, body: usize, near: [f64; 3], within: f64) -> Outcome<Value> {
    let own = own.inner();
    let Some(placed) = own.bodies().get(body) else {
        return Err(refused(format!("the file has no body {body}")));
    };
    let part = &own.model().parts()[placed.part];
    let spot = |own: &Spot| {
        let frame = placed.frame.then(&own.frame);
        let axis = |k: usize| frame.rotation.map(|row| row[k]);
        json!({
            "feature": own.feature.kind.mark(),
            "near": own.feature.near,
            "radius": own.feature.radius,
            "away": own.away,
            "position": frame.position,
            "axes": [axis(0), axis(1), axis(2)]
        })
    };
    let found = part.spots(placed.frame.inverse().point(&near), within)?;
    Ok(json!({"ok": true, "spots": found.iter().map(spot).collect::<Vec<_>>()}))
}

/// Reads a file with triangles, whose data can be in others beside it.
fn read(files: &Files, path: &str, scale: Option<f64>) -> Outcome<Mesh> {
    Ok(Mesh::open_given(files, path, scale.unwrap_or(1.0))?)
}

/// The same for a file with triangles, which is one part without a place.
fn mesh(files: &Files, path: &str, action: Action) -> Outcome<Value> {
    let stem = Path::new(path).file_stem().and_then(|own| own.to_str()).unwrap_or_default();
    match action {
        Action::Parts { matter } => {
            let own = read(files, path, matter.scale)?;
            let shape = own.mass_properties(1.0);
            let mass = match (&shape, given(stem, &matter)?) {
                (Ok(shape), Some(Mass::Density(own))) => Some(scaled(shape, own)),
                (Ok(shape), Some(Mass::Total(own))) => Some(scaled(shape, own / shape.mass)),
                _ => None,
            };
            let part = part(&AssemblyPart {
                name: stem.to_owned(),
                bodies: vec![name_like(stem)],
                solids: 1,
                volume: shape.as_ref().ok().map(|own| (own.mass, 0.0)),
                centre: shape.as_ref().ok().map(|own| own.centre),
                mass,
                problem: shape.err(),
            });
            let name = name_like(stem);
            Ok(json!({
                "ok": true,
                "parts": [part],
                "bodies": [{"name": name, "path": ".", "part": stem}],
                "joints": [],
                "messages": []
            }))
        }
        Action::Picture { matter } => {
            let own = read(files, path, matter.scale)?;
            Ok(picture(&mesh_picture(stem, &own, TRIANGLES)?))
        }
        Action::Write { name, path: named, matter } => {
            let own = read(files, path, matter.scale)?;
            own.mass_properties(1.0)?;
            written(stem, name, &named, &matter)
        }
        Action::Spots { .. } | Action::Open { .. } | Action::Accept { .. } => {
            let text = format!("`{path}` has only triangles, so it has no faces to choose");
            Err(refused(text))
        }
        Action::Update { text: old, .. } => {
            // The text names the file, and nothing in it depends on the shape.
            read(files, path, None)?.mass_properties(1.0)?;
            Ok(json!({"ok": true, "text": old, "changes": [], "messages": []}))
        }
    }
}

/// The density or the mass that somebody gave for the only part.
fn given(part: &str, matter: &Matter) -> Outcome<Option<Mass>> {
    let own = match (matter.masses.first(), &matter.density) {
        (Some((_, text)), _) => part_mass(part, text)?,
        (None, Some(text)) => Mass::Density(density(text)?),
        (None, None) => return Ok(None),
    };
    match own {
        Mass::Density(own) | Mass::Total(own) if own > 0.0 && own.is_finite() => {}
        Mass::Given(_) => {
            let text = "a part with triangles needs a density or a mass alone";
            let help = "write `general(...)` in the text for a centre and moments by hand";
            return Err(Diagnostic::error("invalid-value", text).help(help).into());
        }
        _ => {
            let text = format!("the density or mass of `{part}` is not above zero");
            return Err(Diagnostic::error("invalid-value", text).into());
        }
    }
    Ok(Some(own))
}

fn scaled(shape: &MassProperties, by: f64) -> MassProperties {
    let inertia = shape.inertia.map(|row| row.map(|x| by * x));
    MassProperties { mass: by * shape.mass, inertia, ..*shape }
}

/// A mechanism with one body that is at the origin.
fn written(stem: &str, name: Option<String>, file: &str, matter: &Matter) -> Outcome<Value> {
    let weight = match given(stem, matter)? {
        Some(Mass::Density(own)) => format!("density = {{{own}, 'kg/m^3'}}"),
        Some(Mass::Total(own)) => format!("mass = {{{own}, 'kg'}}"),
        _ => {
            let text = "a file with triangles does not say what its part is made of";
            let help = "give its density, such as 7850 kg/m^3 for steel, or its mass";
            return Err(Diagnostic::error("unknown-density", text).help(help).into());
        }
    };
    if file.contains(char::is_control) {
        return Err(refused("a text cannot name this file".to_owned()));
    }
    let body = name_like(stem);
    let name = name.unwrap_or_else(|| name_like(stem));
    let mut own = format!("mechanism {name}\n  bodies\n    ");
    let _ = write!(own, "{body} = mesh('{}', {weight}", file.replace('\'', "''"));
    if let Some(scale) = matter.scale.filter(|own| own.to_bits() != 1.0_f64.to_bits()) {
        let _ = write!(own, ", scale = {{{}, 'mm'}}", scale * 1e3);
    }
    let _ =
        write!(own, ");\n  end\n  joints\n    {body}_place = fixed(ground, {body});\n  end\nend\n");
    let note = Diagnostic::new(
        Severity::Note,
        format!("no joint is stated for `{body}`; it stays where the file has it"),
    );
    Ok(json!({
        "ok": true, "text": own, "changes": [], "messages": reply::messages([&note])
    }))
}
