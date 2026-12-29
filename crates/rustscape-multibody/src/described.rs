//! Mechanisms that other languages describe.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustscape_ir::{
    Assembly, ComponentBuilder, Description, Diagnostic, DomainId, Expr, Given, Item, ItemClass,
    Library, Mechanics, NodeRef, Origin, Word,
};
use rustscape_units::Unit;
use rustscape_waves::{Harmonic, Sea, Wave};

use crate::assembled::Assembled;
use crate::beam::{Beam, Material, Profile};
use crate::cable::Cable;
use crate::contact::{Contact, Shape};
use crate::curve::Curve;
use crate::equations::{Domains, Nodes};
use crate::joint::{Joint, Law, Limits};
use crate::kept::{HAS_ROOM, miss};
use crate::lines::{Knot, MooringLine, Rope};
use crate::mass::MassProperties;
use crate::math::{Frame, Vector};
use crate::mechanism::{BodyId, JointId, Mechanism, Solid, invalid};
use crate::mesh::{Files, Mesh, within};
use crate::mooring::{Mooring, MooringTable};
use crate::pressure::Pressure;
use crate::sea::{Drag, Morison, Waves};
use crate::water::{AddedMass, Buoyancy, Memory};
use crate::words::WORDS;

/// The words for mechanisms, which languages use to describe them.
#[derive(Debug, Clone, Copy, Default)]
pub struct Vocabulary;

impl Mechanics for Vocabulary {
    fn words(&self) -> &[Word] {
        &WORDS
    }

    fn assemble(&self, description: &Description) -> Result<Box<dyn Assembly>, Vec<Diagnostic>> {
        Ok(Box::new(Mechanism::described(description)?.assemble()?))
    }
}

/// A solid that a [`Solids`] read from a file.
#[derive(Debug, Clone)]
pub struct Drawn {
    /// Its surface as triangles in m, for pictures and contact.
    pub mesh: Mesh,
    /// Its mass, centre and inertia for a density of 1 kg/m^3, or why they are
    /// not known. The error counts only if they are needed.
    pub mass: Result<MassProperties, Diagnostic>,
}

/// Reads solids from drawings, which say more than triangles do. A text names
/// one as `mesh('gearbox.step#lever')`: a file, and a part of it.
pub trait Solids {
    /// Reads the part with a name, or the only part of the file. The path has
    /// been checked: it is in the folder of the text.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read or has no such part.
    fn solid(&self, path: &Path, part: Option<&str>) -> Result<Drawn, Diagnostic>;

    /// The files that texts name, if they are not on the disk.
    fn files(&self) -> Option<Arc<Files>> {
        None
    }

    /// What a comment behind a body says about its part that is no longer true.
    /// Tools leave marks there when they write a text from a drawing. The path
    /// has been checked, and the part was read before.
    fn doubt(&self, _path: &Path, _part: Option<&str>, _comment: &str) -> Option<Diagnostic> {
        None
    }
}

/// Reads no drawings.
struct NoSolids;

impl Solids for NoSolids {
    fn solid(&self, path: &Path, _: Option<&str>) -> Result<Drawn, Diagnostic> {
        let text = format!("this program cannot read STEP files such as `{}`", path.display());
        Err(Diagnostic::error("unsupported", text))
    }
}

/// The file and the part that a text such as `gearbox.step#lever` names, if the
/// file is a STEP file.
fn drawing(name: &str) -> Option<(&str, Option<&str>)> {
    let step = |file: &str| {
        let end = Path::new(file).extension().and_then(|own| own.to_str()).unwrap_or_default();
        ["step", "stp"].iter().any(|own| end.eq_ignore_ascii_case(own))
    };
    let cuts = name.match_indices('#').map(|(at, _)| (&name[..at], Some(&name[at + 1..])));
    cuts.chain([(name, None)]).find(|(file, _)| step(file))
}

impl Assembly for Assembled {
    fn results(&self) -> Vec<(String, Unit)> {
        let mut library = Library::new();
        let domains = Domains::define(&mut library);
        // The values of motions refer to another component.
        let mut own = self.clone();
        for drive in &mut own.mechanism.drives {
            let motions = own.mechanism.joints[drive.joint].joint.kind.motions();
            let shifts = motions.get(drive.motion).is_some_and(|motion| motion.shifts());
            drive.value = Expr::quantity(0.0, if shifts { "m" } else { "rad" });
        }
        let component = domains.and_then(|domains| own.component(&library, &domains));
        let variables = component.map_or_else(|_| Vec::new(), |own| own.variables);
        let shown = variables.into_iter().filter(|own| !own.name.contains('#'));
        shown.map(|own| (own.name, own.unit)).collect()
    }

    fn warnings(&self) -> Vec<Diagnostic> {
        self.warnings().to_vec()
    }

    fn write<'l>(
        &self,
        component: &mut ComponentBuilder<'l>,
        library: &'l Library,
        nodes: &BTreeMap<String, (NodeRef, DomainId)>,
        known: &HashMap<String, Expr>,
    ) -> Result<(), Diagnostic> {
        let mut list = Vec::new();
        for port in &self.mechanism().ports {
            let node = nodes.get(&port.name).copied().ok_or_else(|| {
                let text = format!("the port `{}` has no node", port.name);
                Diagnostic::error("unknown-name", text).at(&port.origin, "given here")
            })?;
            list.push(node);
        }
        self.write(component, library, Nodes::Known(&list), known).map(drop)
    }
}

/// The settings of an item.
#[derive(Clone, Copy)]
struct Settings<'a>(&'a Item);

impl<'a> Settings<'a> {
    fn get(self, name: &str) -> Option<&'a Given> {
        self.0.settings.get(name).map(|(value, _)| value)
    }

    fn list(self, name: &str) -> Option<&'a [f64]> {
        match self.get(name)? {
            Given::Numbers(values, _) => Some(values),
            _ => None,
        }
    }

    fn number(self, name: &str) -> Option<f64> {
        self.list(name)?.first().copied()
    }

    /// A number that is needed. One that is not finite is reported later.
    fn needed(self, name: &str) -> f64 {
        self.number(name).unwrap_or(f64::NAN)
    }

    fn vector(self, name: &str) -> Option<Vector> {
        self.list(name)?.try_into().ok()
    }

    fn vector_or(self, name: &str, other: f64) -> Vector {
        self.vector(name).unwrap_or([other; 3])
    }

    fn truth(self, name: &str) -> bool {
        matches!(self.get(name), Some(Given::Truth(true)))
    }

    fn names(self, name: &str) -> &'a [String] {
        match self.get(name) {
            Some(Given::Names(names)) => names,
            _ => &[],
        }
    }

    fn points(self, name: &str) -> Vec<Vector> {
        self.list(name).unwrap_or_default().as_chunks().0.to_vec()
    }

    fn frame(self, at: &str, turn: &str) -> Frame {
        Frame::from_angles(self.vector_or(at, 0.0), self.vector_or(turn, 0.0))
    }

    fn curve(self) -> Curve {
        let points = self.points("points");
        if self.truth("closed") { Curve::around(&points) } else { Curve::through(&points) }
    }

    /// The cross section of a beam, or a setting with what is wrong with it.
    fn profile(self) -> Result<Profile, (&'static str, &'static str)> {
        let kinds = ["radius", "size", "area"].map(|name| (name, self.get(name).is_some()));
        let mut given = kinds.into_iter().filter(|(_, given)| *given).map(|(name, _)| name);
        let kind = given.next().ok_or((
            "",
            "a beam needs a cross section: `radius`, `size`, or `area` with `bending` and `torsion`",
        ))?;
        if let Some(other) = given.next() {
            return Err((other, "a beam has only one cross section"));
        }
        let owners = [
            ("inner", "radius", "`inner` needs `radius`, the outer one"),
            ("bending", "area", "`bending` needs `area`"),
            ("torsion", "area", "`torsion` needs `area`"),
            ("shear", "area", "`shear` needs `area`"),
        ];
        for (name, owner, text) in owners {
            if self.get(name).is_some() && kind != owner {
                return Err((name, text));
            }
        }
        let pair = |name: &str| <[f64; 2]>::try_from(self.list(name)?).ok();
        Ok(match kind {
            "radius" => match self.number("inner") {
                Some(inner) => Profile::tube(inner, self.needed("radius")),
                None => Profile::round(self.needed("radius")),
            },
            "size" => {
                let [y, z] = pair("size").unwrap_or([f64::NAN; 2]);
                Profile::rectangle(y, z)
            }
            _ => {
                let missing = "a cross section with `area` needs `bending` and `torsion` too";
                let bending = pair("bending").ok_or(("area", missing))?;
                let torsion = self.number("torsion").ok_or(("area", missing))?;
                let mut own = Profile::general(self.needed("area"), bending, torsion);
                own.shear = pair("shear").unwrap_or(own.shear);
                own
            }
        })
    }

    /// The shape that it is, if it is one.
    fn solid(self) -> Option<Solid> {
        let radius = self.needed("radius");
        let height = self.needed("height");
        let shape = match self.0.kind.as_str() {
            "plane" => Shape::Plane,
            "sphere" => Shape::Sphere { radius },
            "block" => Shape::Block { size: self.vector_or("size", f64::NAN) },
            "cylinder" => Shape::Cylinder { radius, height },
            "tube" => Shape::Cylinder { radius: self.needed("outer"), height },
            "capsule" => Shape::Capsule { radius, height },
            "hull" => Shape::Hull { corners: self.points("points") },
            _ => return None,
        };
        Some(shape.at(self.frame("at", "turn")))
    }

    fn mass(self) -> MassProperties {
        let mass = self.number("mass").unwrap_or(0.0);
        let (radius, height) = (self.needed("radius"), self.needed("height"));
        let own = match self.0.kind.as_str() {
            "point" => MassProperties::point(mass, [0.0; 3]),
            "sphere" => MassProperties::sphere(mass, radius),
            "block" => MassProperties::block(mass, self.vector_or("size", f64::NAN)),
            "cylinder" => MassProperties::cylinder(mass, radius, height),
            "capsule" => MassProperties::capsule(mass, radius, height),
            "tube" => {
                MassProperties::tube(mass, self.needed("inner"), self.needed("outer"), height)
            }
            "general" => {
                let mut own = MassProperties::principal(mass, self.vector_or("inertia", f64::NAN));
                let products = self.vector_or("products", 0.0);
                for (value, (i, k)) in products.into_iter().zip([(0, 1), (1, 2), (2, 0)]) {
                    (own.inertia[i][k], own.inertia[k][i]) = (value, value);
                }
                own.centre = self.vector_or("center", 0.0);
                own
            }
            _ => MassProperties::NONE,
        };
        own.placed(&self.frame("at", "turn"))
    }

    /// A joint without what is said about its motions, for those kinds that can
    /// also close loops.
    fn joint(self) -> Joint {
        let axis = self.vector_or("axis", f64::NAN);
        let joint = match self.0.kind.as_str() {
            "revolute" => Joint::revolute(axis),
            "prismatic" => Joint::prismatic(axis),
            "cylindrical" | "screw" => Joint::cylindrical(axis),
            "universal" => Joint::universal(axis, self.vector_or("second", f64::NAN)),
            "planar" => Joint::planar(self.vector_or("normal", f64::NAN)),
            "spherical" => Joint::spherical(),
            "free" => Joint::free(),
            "curve" => Joint::curve(self.curve()),
            _ => Joint::fixed(),
        };
        joint
            .on_parent(self.frame("on_parent", "turn_parent"))
            .on_child(self.frame("on_child", "turn_child"))
    }

    /// What acts in the motion with a number.
    fn law(self, number: &str) -> Law {
        let get = |name: &str| self.number(&format!("{name}{number}"));
        let ends = (get("lower"), get("upper"));
        let limits = (ends != (None, None)).then(|| {
            let usual =
                Limits::new(ends.0.unwrap_or(f64::NEG_INFINITY), ends.1.unwrap_or(f64::INFINITY));
            Limits {
                stiffness: get("stop_stiffness").unwrap_or(usual.stiffness),
                braking: get("stop_braking").unwrap_or(usual.braking),
                ..usual
            }
        });
        Law {
            stiffness: get("stiffness").unwrap_or(0.0),
            rest: get("rest").unwrap_or(0.0),
            damping: get("damping").unwrap_or(0.0),
            friction: get("friction").unwrap_or(0.0),
            limits,
        }
    }

    /// The numbers of the motions of a joint, as they are part of names.
    fn numbers(self) -> &'static [&'static str] {
        match self.0.kind.as_str() {
            "revolute" | "prismatic" | "curve" => &[""],
            "cylindrical" | "screw" | "universal" => &["1", "2"],
            "planar" => &["1", "2", "3"],
            _ => &[],
        }
    }

    /// Adds springs, limits and the start.
    fn moved(self, mut joint: Joint) -> Joint {
        let numbers = self.numbers();
        for (motion, number) in numbers.iter().enumerate() {
            joint = joint.with(motion, self.law(number));
        }
        let mut lists: [Option<Vec<f64>>; 2] = [None, None];
        for (list, name) in lists.iter_mut().zip(["start", "speed"]) {
            let own = numbers.iter().map(|number| self.number(&format!("{name}{number}")));
            let own: Vec<Option<f64>> = own.collect();
            if own.iter().any(Option::is_some) {
                *list = Some(own.into_iter().map(Option::unwrap_or_default).collect());
            }
        }
        let turned = |name: &str| {
            let quaternion = |angles| Frame::from_angles([0.0; 3], angles).quaternion();
            self.vector(name).map(|angles| quaternion(angles).to_vec())
        };
        match self.0.kind.as_str() {
            "spherical" => {
                joint = joint.with(0, self.law(""));
                lists = [turned("start"), self.vector("speed").map(Vec::from)];
            }
            "free" => {
                let pairs = [
                    (self.vector("start"), turned("start_turn"), vec![1.0, 0.0, 0.0, 0.0]),
                    (self.vector("speed"), self.vector("spin").map(Vec::from), vec![0.0; 3]),
                ];
                for (list, (shift, turn, none)) in lists.iter_mut().zip(pairs) {
                    if shift.is_some() || turn.is_some() {
                        let mut own = shift.unwrap_or_default().to_vec();
                        own.extend(turn.unwrap_or(none));
                        *list = Some(own);
                    }
                }
            }
            _ => {}
        }
        let [mut start, speed] = lists;
        if start.is_none() && self.truth("exact") {
            // Exactly where it is if nothing is said.
            start = Some(match self.0.kind.as_str() {
                "spherical" => vec![1.0, 0.0, 0.0, 0.0],
                "free" => vec![0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
                _ => vec![0.0; numbers.len()],
            });
        }
        if let Some(start) = start {
            joint = if self.truth("exact") {
                joint.starting_exactly_at(&start)
            } else {
                joint.starting_at(&start)
            };
        }
        match speed {
            Some(speed) => joint.moving_at(&speed),
            None => joint,
        }
    }
}

/// The folder of the text in which something stands, from which paths begin.
fn folder_of(origin: &Origin) -> &Path {
    let text = match origin {
        Origin::Source { file, .. } => Path::new(&**file),
        Origin::Generated { .. } => Path::new(""),
    };
    let folder = text.parent().filter(|own| !own.as_os_str().is_empty());
    folder.unwrap_or(Path::new("."))
}

/// The path of a file that a text in a folder names.
fn path_of(solids: &dyn Solids, folder: &Path, name: &str) -> Result<PathBuf, Diagnostic> {
    if solids.files().is_some() {
        Files::within(folder, folder, name)
    } else {
        within(folder, folder, name)
    }
}

impl Settings<'_> {
    /// The mesh of an item of that kind.
    fn mesh(self, solids: &dyn Solids) -> Result<Drawn, Diagnostic> {
        let Some((Given::File(name), origin)) = self.0.settings.get("file") else {
            return Err(invalid("a mesh needs a file", &self.0.origin));
        };
        let folder = folder_of(origin);
        let scale = self.number("scale");
        let own = if let Some((file, part)) = drawing(name) {
            if scale.is_some() {
                let text = "a STEP file says its unit of length, so `scale` has no meaning here";
                return Err(invalid(text, origin));
            }
            path_of(solids, folder, file).and_then(|path| solids.solid(&path, part))
        } else {
            let scale = [scale.unwrap_or(1.0); 3];
            path_of(solids, folder, name)
                .and_then(|path| match solids.files() {
                    Some(files) => Mesh::given(&files, &path, folder, scale),
                    None => Mesh::open_within(&path, folder, scale),
                })
                .map(|mesh| Drawn { mass: mesh.mass_properties(1.0), mesh })
        };
        own.map_err(|error| error.at(origin, "given here"))
    }

    /// What the comment behind a part of a drawing says that is not true.
    fn doubt(self, solids: &dyn Solids) -> Option<Diagnostic> {
        let (Given::File(name), origin) = self.0.settings.get("file")? else { return None };
        let (file, part) = drawing(name)?;
        let folder = folder_of(origin);
        let path = path_of(solids, folder, file).ok()?;
        Some(solids.doubt(&path, part, &self.0.comment)?.at(origin, "given here"))
    }

    /// The shape that it is, if it is one, read from a file if need be.
    fn loaded(self, solids: &dyn Solids) -> Result<Option<Solid>, Diagnostic> {
        if self.0.kind != "mesh" {
            return Ok(self.solid());
        }
        Ok(Some(Shape::Mesh(self.mesh(solids)?.mesh).at(self.frame("at", "turn"))))
    }

    /// The mass of a solid with a closed surface.
    fn mass_of(self, drawn: Drawn) -> Result<MassProperties, Diagnostic> {
        let origin = &self.0.origin;
        let above = |x: f64, what: &str, unit: &str| {
            if x > 0.0 && x.is_finite() {
                return Ok(x);
            }
            let text = format!("the {what} {x} {unit} is not above zero");
            Err(Diagnostic::error("invalid-argument", text))
        };
        let by = match (self.number("density"), self.number("mass")) {
            (Some(density), None) => above(density, "density", "kg/m^3"),
            (None, Some(mass)) => match &drawn.mass {
                Ok(own) => Ok(mass / own.mass),
                Err(_) => Ok(1.0),
            },
            _ => Err(Diagnostic::error("invalid-argument", "a mesh needs `density` or `mass`")
                .help("give one of them, and not both")),
        };
        let own = by.and_then(|by| {
            let own = drawn.mass?;
            let inertia = own.inertia.map(|row| row.map(|x| by * x));
            Ok(MassProperties { mass: by * own.mass, inertia, ..own })
        });
        own.map(|own| own.placed(&self.frame("at", "turn")))
            .map_err(|error| error.at(origin, "needed here"))
    }
}

/// Builds a mechanism from its description.
struct Reader<'a> {
    own: Mechanism,
    files: &'a dyn Solids,
    /// Shapes of the bodies.
    solids: BTreeMap<usize, Solid>,
    /// Bodies that are copies of others.
    copies: BTreeSet<usize>,
    found: Vec<Diagnostic>,
}

impl Mechanism {
    /// The mechanism that another language describes.
    ///
    /// # Errors
    ///
    /// Fails if the numbers of an item do not fit together. Other mistakes are
    /// found by [`assemble`](Self::assemble).
    pub fn described(description: &Description) -> Result<Self, Vec<Diagnostic>> {
        Self::described_with(description, &NoSolids)
    }

    /// The same with something that reads parts of STEP files.
    ///
    /// # Errors
    ///
    /// Fails as [`described`](Self::described) does.
    pub fn described_with(
        description: &Description,
        files: &dyn Solids,
    ) -> Result<Self, Vec<Diagnostic>> {
        let mut own = Self::new(&description.name);
        own.origin = description.origin.clone();
        own.bodies[0].origin = description.origin.clone();
        let mut reader = Reader {
            own,
            files,
            solids: BTreeMap::new(),
            copies: BTreeSet::new(),
            found: Vec::new(),
        };
        // Names can be used before the items that have them.
        let order = [
            ItemClass::Body,
            ItemClass::Joint,
            ItemClass::Constraint,
            ItemClass::Contact,
            ItemClass::Port,
            ItemClass::Sensor,
        ];
        for class in order {
            // Copies come after what they copy, wherever they are in the text.
            let copies = |item: &&Item| class == ItemClass::Body && item.kind == "copy";
            let items = || description.items.iter().filter(|item| item.class == class);
            for item in items().filter(|own| !copies(own)).chain(items().filter(copies)) {
                reader.own.place = Some(item.origin.clone());
                reader.item(item);
            }
        }
        reader.own.place = None;
        if reader.found.is_empty() { Ok(reader.own) } else { Err(reader.found) }
    }
}

impl Reader<'_> {
    fn item(&mut self, item: &Item) {
        match item.class {
            ItemClass::Body => self.body(item),
            ItemClass::Joint => self.joint(item),
            ItemClass::Constraint => self.constraint(item),
            ItemClass::Contact => self.contact(item),
            ItemClass::Port => self.port(item),
            ItemClass::Sensor => self.sensor(item),
            ItemClass::Shape => {}
        }
    }

    /// A body by its name. The language has checked that there is one.
    fn body_named(&self, name: &str) -> BodyId {
        self.own.find_body(name).unwrap_or(BodyId(usize::MAX))
    }

    fn body_of(&self, item: &Item, setting: &str) -> BodyId {
        self.seat_of(item, setting, [0.0; 3]).0
    }

    /// The body with a name and a place on it. Of a beam it is the nearest plate.
    fn seat(&self, name: &str, place: Vector) -> (BodyId, Vector) {
        match self.own.find_beam(name) {
            Some(beam) => self.own.on_beam(beam, place),
            None => (self.body_named(name), place),
        }
    }

    fn seat_of(&self, item: &Item, setting: &str, place: Vector) -> (BodyId, Vector) {
        let name = Settings(item).names(setting).first().map_or("", String::as_str);
        self.seat(name, place)
    }

    /// The two bodies of a joint. Where it is on them is measured from the plates
    /// of beams.
    fn seated(&self, item: &Item, joint: &mut Joint) -> (BodyId, BodyId) {
        let (parent, on_parent) = self.seat_of(item, "parent", joint.on_parent.position);
        let (child, on_child) = self.seat_of(item, "child", joint.on_child.position);
        (joint.on_parent.position, joint.on_child.position) = (on_parent, on_child);
        (parent, child)
    }

    fn joint_named(&self, name: &str) -> JointId {
        self.own.find_joint(name).unwrap_or(JointId(usize::MAX))
    }

    fn joint_of(&self, item: &Item, setting: &str) -> JointId {
        let name = Settings(item).names(setting).first().map_or("", String::as_str);
        self.joint_named(name)
    }

    fn wrong(&mut self, item: &Item, setting: &str, text: &str) {
        let origin = item.settings.get(setting).map_or(&item.origin, |(_, origin)| origin);
        self.found.push(invalid(text, origin));
    }

    fn body(&mut self, item: &Item) {
        let own = Settings(item);
        if (item.kind == "world") != (item.name == "ground") {
            let text = "only `ground` is a `world`, and it is nothing else";
            self.found.push(invalid(text, &item.origin));
            return;
        }
        if item.kind == "world" {
            if let Some(gravity) = own.vector("gravity") {
                self.own.set_gravity(gravity);
            }
            return;
        }
        if item.kind == "beam" {
            self.beam(item);
            return;
        }
        if item.kind == "knot" {
            self.knot(item);
            return;
        }
        if item.kind == "copy" {
            self.copy(item);
            return;
        }
        let solid = if item.kind == "mesh" {
            own.mesh(self.files).and_then(|drawn| {
                let solid = Shape::Mesh(drawn.mesh.clone()).at(own.frame("at", "turn"));
                Ok((own.mass_of(drawn)?, Some(solid)))
            })
        } else {
            Ok((own.mass(), own.solid()))
        };
        if solid.is_ok() && item.kind == "mesh" && !item.comment.is_empty() {
            self.own.warnings.extend(own.doubt(self.files));
        }
        let (mass, solid) = solid.unwrap_or_else(|error| {
            self.found.push(error);
            // Others still find the body.
            (MassProperties::NONE, None)
        });
        let body = self.own.body(&item.name, mass);
        let Some(solid) = solid else { return };
        let Some(color) = self.color(item) else { return };
        self.own.show(body, solid.clone(), color);
        self.solids.insert(body.0, solid);
    }

    /// A body with the mass and the shape of another one.
    fn copy(&mut self, item: &Item) {
        let name = Settings(item).names("body").first().map_or("", String::as_str);
        let is_beam = self.own.find_beam(name).is_some();
        // Copies are not there yet, unless they were listed before this one.
        let source = self.own.find_body(name).filter(|own| *own != BodyId::GROUND && !is_beam);
        let source = source.filter(|own| !self.copies.contains(&own.0));
        let Some(source) = source else {
            let text = format!("`{name}` cannot be copied");
            let help = "name a body with a mass of its own: no beam, not the ground and no copy";
            let origin = item.settings.get("body").map_or(&item.origin, |(_, origin)| origin);
            self.found.push(invalid(&text, origin).help(help));
            // Others still find the body.
            self.own.body(&item.name, MassProperties::NONE);
            return;
        };
        let mass = self.own.bodies[source.0].mass;
        let looks = self.own.bodies[source.0].looks.clone();
        let body = self.own.body(&item.name, mass);
        self.copies.insert(body.0);
        for (solid, color) in looks {
            self.own.show(body, solid, color);
        }
        if let Some(solid) = self.solids.get(&source.0).cloned() {
            self.solids.insert(body.0, solid);
        }
    }

    fn color(&mut self, item: &Item) -> Option<[f64; 4]> {
        match *Settings(item).list("color").unwrap_or(&[0.6, 0.65, 0.7]) {
            [red, green, blue] => Some([red, green, blue, 1.0]),
            [red, green, blue, opacity] => Some([red, green, blue, opacity]),
            _ => {
                self.wrong(item, "color", "a colour has three or four numbers");
                None
            }
        }
    }

    fn beam(&mut self, item: &Item) {
        let own = Settings(item);
        let profile = own.profile().unwrap_or_else(|(setting, text)| {
            self.wrong(item, setting, text);
            // Others still find the beam.
            Profile::round(1.0)
        });
        let poisson = own.number("poisson").unwrap_or(0.3);
        if !(poisson > -1.0 && poisson <= 0.5) {
            self.wrong(item, "poisson", "Poisson's ratio is above -1 and at most 0.5");
        }
        let mut material = Material::new(own.needed("young"), poisson, own.needed("density"));
        material.damping = own.number("damping");
        let mut beam = Beam::new(own.needed("length"), profile, material);
        if let Some(asked) = own.number("sections") {
            let most = crate::beam::MOST;
            if let Some(count) = (1..=most).find(|k| crate::float(*k).total_cmp(&asked).is_eq()) {
                beam = beam.divided(count);
            } else {
                let text = format!("a beam has a whole number of sections from 1 to {most}");
                self.wrong(item, "sections", &text);
            }
        }
        beam.color = self.color(item).unwrap_or(beam.color);
        self.own.beam(&item.name, beam);
    }

    fn joint(&mut self, item: &Item) {
        let own = Settings(item);
        let mut joint = own.moved(own.joint());
        let (parent, child) = self.seated(item, &mut joint);
        for number in own.numbers().iter().chain((item.kind == "spherical").then_some(&"")) {
            self.check_law(item, number);
        }
        let id = if item.kind == "screw" {
            self.own.screw(&item.name, parent, child, joint, own.needed("lead"))
        } else {
            self.own.joint(&item.name, parent, child, joint)
        };
        for (motion, number) in own.numbers().iter().enumerate() {
            let name = format!("follow{number}");
            if let Some((Given::Motion(value, now), origin)) = item.settings.get(&name) {
                self.own.place = Some(origin.clone());
                let start = crate::drive::start(now);
                self.own.drive_from(id, motion, value.clone(), start);
            }
        }
    }

    /// Reports settings that would do nothing without another one.
    fn check_law(&mut self, item: &Item, number: &str) {
        let given = |name: &str| item.settings.contains_key(&format!("{name}{number}"));
        let stops = given("lower") || given("upper");
        let ends = format!("an end of the range, `lower{number}` or `upper{number}`");
        let spring = format!("`stiffness{number}`");
        let pairs = [
            ("stop_stiffness", stops, &ends),
            ("stop_braking", stops, &ends),
            ("rest", given("stiffness"), &spring),
        ];
        for (name, _, needs) in pairs.into_iter().filter(|(name, good, _)| given(name) && !good) {
            let text = format!("`{name}{number}` does nothing without {needs}");
            self.wrong(item, &format!("{name}{number}"), &text);
        }
    }

    fn constraint(&mut self, item: &Item) {
        let own = Settings(item);
        let name = &item.name;
        let point = |setting: &str| own.vector_or(setting, 0.0);
        let offset = own.number("offset").unwrap_or(0.0);
        match item.kind.as_str() {
            "rod" => {
                let first = self.seat_of(item, "first", point("on_first"));
                let second = self.seat_of(item, "second", point("on_second"));
                self.own.rod(name, first, second, own.needed("length"));
            }
            "gear" => {
                let (joint, by) = (self.joint_of(item, "joint"), self.joint_of(item, "by"));
                self.check_gear(item, [joint, by]);
                self.own.gear(name, joint, by, own.needed("ratio"), offset);
            }
            "rack" => {
                let slide = self.joint_of(item, "slide");
                let pinion = self.joint_of(item, "pinion");
                self.check_moves(item, "slide", slide, true);
                self.check_moves(item, "pinion", pinion, false);
                self.own.rack(name, slide, pinion, own.needed("radius"), offset);
            }
            "belt" => {
                let [own_side, other] = ["driven", "driver"].map(|which| {
                    let joint = self.joint_of(item, which);
                    self.check_moves(item, which, joint, false);
                    let setting = format!("{which}_radius");
                    let radius = own.needed(&setting);
                    if radius <= 0.0 {
                        let text = format!("a pulley of `{name}` needs a radius above zero");
                        self.wrong(item, &setting, &text);
                    }
                    (joint, radius)
                });
                self.own.belt(name, own_side, other, own.truth("crossed"));
            }
            "cable" => self.cable(item),
            "on_curve" => {
                let track = self.body_of(item, "track");
                if own.names("track").first().is_some_and(|own| self.own.find_beam(own).is_some()) {
                    let text = "a curve cannot be on a beam; put it on a body that is fixed to it";
                    self.wrong(item, "track", text);
                }
                let start = own.number("start").unwrap_or(0.0);
                let bead = self.seat_of(item, "body", point("at"));
                self.own.follow(name, track, bead, own.curve(), start);
            }
            _ => {
                let mut joint = own.joint();
                let (parent, child) = self.seated(item, &mut joint);
                self.own.close(name, parent, child, joint);
            }
        }
    }

    /// Whether the only motion of a joint is a shift.
    fn shifts(&self, joint: JointId) -> Option<bool> {
        match self.own.joint_of(joint)?.kind.motions()[..] {
            [motion] if motion.sizes().1 == 1 => Some(motion.shifts()),
            _ => None,
        }
    }

    fn check_moves(&mut self, item: &Item, setting: &str, joint: JointId, shift: bool) {
        if self.shifts(joint).is_some_and(|own| own != shift) {
            let motion = if shift { "slides" } else { "turns" };
            let text = format!("`{}` needs a joint here that {motion}", item.name);
            self.wrong(item, setting, &text);
        }
    }

    fn check_gear(&mut self, item: &Item, [joint, by]: [JointId; 2]) {
        let (own, other) = (self.shifts(joint), self.shifts(by));
        if own.is_some() && other.is_some() && own != other {
            let text = format!("`{}` ties a turn to a shift; use `rack`", item.name);
            self.wrong(item, "by", &text);
        }
        if let (Some(Given::Numbers(_, unit)), Some(shifts)) = (Settings(item).get("offset"), own)
            && unit.dimension().is_none() == shifts
        {
            let unit = if shifts { "m" } else { "rad" };
            self.wrong(item, "offset", &format!("the offset needs the unit `{unit}`"));
        }
    }

    fn cable(&mut self, item: &Item) {
        let own = Settings(item);
        let bodies = own.names("bodies");
        let points = own.points("points");
        let radii = own.list("radii").map_or_else(|| vec![0.0; bodies.len()], <[f64]>::to_vec);
        if points.len() != bodies.len() || radii.len() != bodies.len() {
            let text = format!(
                "the cable `{}` has {} bodies, {} points and {} radii",
                item.name,
                bodies.len(),
                points.len(),
                radii.len()
            );
            self.found.push(invalid(&text, &item.origin).help("give one of each"));
            return;
        }
        let ids = bodies.iter().zip(points).map(|(name, point)| self.seat(name, point));
        let ids: Vec<(BodyId, Vector)> = ids.collect();
        let mut supports = ids.into_iter().zip(radii);
        let Some(((body, point), radius)) = supports.next() else {
            self.wrong(item, "bodies", "a cable needs two ends");
            return;
        };
        let mut cable = Cable::from(body, point);
        if radius != 0.0 {
            self.wrong(item, "radii", "a cable begins at a point, with the radius zero");
        }
        for ((body, point), radius) in supports {
            cable = cable.over(body, point, radius);
        }
        if let Some(normal) = own.vector("normal") {
            cable = cable.in_plane(normal);
        }
        if let Some(length) = own.number("length") {
            cable = cable.of_length(length);
        }
        let (drums, radii) = (own.names("wound_on"), own.list("drum_radii").unwrap_or_default());
        if drums.len() != radii.len() {
            let text = format!(
                "the cable `{}` has {} drums with {} radii",
                item.name,
                drums.len(),
                radii.len()
            );
            self.found.push(invalid(&text, &item.origin).help("give `drum_radii` for `wound_on`"));
        }
        for (joint, radius) in drums.iter().zip(radii) {
            cable = cable.wound_on(self.joint_named(joint), *radius);
        }
        self.own.cable(&item.name, cable);
    }

    /// The bodies of an item for water, with the axes of the matrices on them.
    fn afloat(&mut self, item: &Item) -> Vec<(BodyId, Frame)> {
        let own = Settings(item);
        let names = own.names("bodies");
        let mut places = ["at", "turn"].map(|setting| own.points(setting));
        for (list, setting) in places.iter_mut().zip(["at", "turn"]) {
            if !list.is_empty() && list.len() != names.len() {
                let text = format!("`{setting}` needs one row for each of {} bodies", names.len());
                self.wrong(item, setting, &text);
            }
            list.resize(names.len(), [0.0; 3]);
        }
        let [at, turn] = places;
        let frames = at.into_iter().zip(turn).map(|(at, turn)| Frame::from_angles(at, turn));
        names.iter().map(|name| self.body_named(name)).zip(frames).collect()
    }

    /// Reads a matrix whose parts have units of their own: rows of three numbers,
    /// for each of `count` forces and motions. A part that is left out is zero.
    fn part(&mut self, item: &Item, setting: &str, count: usize) -> Vec<Vector> {
        let mut own = Settings(item).points(setting);
        if !own.is_empty() && own.len() != count {
            let text = format!("`{setting}` needs {count} rows here and has {}", own.len());
            self.wrong(item, setting, &text);
        }
        own.resize(count, [0.0; 3]);
        own
    }

    /// A matrix of six rows and columns for each body from its four parts: the
    /// force and then the moment for a shift and for a turn. The part for the
    /// moment by a shift can follow from the one beside it.
    fn joined(&mut self, item: &Item, bodies: usize, parts: [Option<&str>; 4]) -> Vec<Vec<f64>> {
        let mut matrix = vec![vec![0.0; 6 * bodies]; 6 * bodies];
        for (place, setting) in parts.into_iter().enumerate() {
            let Some(setting) = setting else { continue };
            let rows = self.part(item, setting, 3 * bodies * bodies);
            let (down, right) = (3 * (place / 2), 3 * (place % 2));
            for (number, row) in rows.into_iter().enumerate() {
                let (body, other) = (number / 3 / bodies, number / 3 % bodies);
                for (k, x) in row.into_iter().enumerate() {
                    let (i, k) = (6 * body + down + number % 3, 6 * other + right + k);
                    matrix[i][k] = x;
                    if parts[2].is_none() && place == 1 {
                        matrix[k][i] = x;
                    }
                }
            }
        }
        matrix
    }

    fn added_mass(&mut self, item: &Item) {
        let seats = self.afloat(item);
        let parts = [Some("mass"), Some("coupling"), None, Some("inertia")];
        let own = AddedMass::new(&seats, self.joined(item, seats.len(), parts));
        let is_even = !Settings(item).truth("symmetric");
        self.own.added_mass(&item.name, if is_even { own } else { own.made_symmetric() });
    }

    fn buoyancy(&mut self, item: &Item) {
        let own = Settings(item);
        let parts = [Some("stiffness"), Some("coupling"), None, Some("turning")];
        let matrix = self.joined(item, 1, parts);
        let body = own.names("body").first().map_or("", String::as_str);
        let made = Buoyancy::new(self.body_named(body), own.frame("at", "turn"), matrix)
            .resting_at(own.frame("rest", "rest_turn"))
            .lifting(own.number("lift").unwrap_or(0.0));
        let made = own.number("size").map_or(made.clone(), |size| made.of_size(size));
        let is_even = !own.truth("symmetric");
        self.own.buoyancy(&item.name, if is_even { made } else { made.made_symmetric() });
    }

    fn memory(&mut self, item: &Item) {
        let seats = self.afloat(item);
        let rates = Settings(item).list("rates").unwrap_or_default();
        let count = rates.len().isqrt();
        if count * count != rates.len() {
            let text = format!("`rates` has {} numbers, which fill no square", rates.len());
            self.wrong(item, "rates", &text);
            return;
        }
        let a = rates.chunks(count.max(1)).map(<[f64]>::to_vec).collect();
        let mut b = vec![vec![0.0; 6 * seats.len()]; count];
        let mut c = vec![vec![0.0; count]; 6 * seats.len()];
        let parts =
            [("from_v", true, 0), ("from_w", true, 3), ("force", false, 0), ("moment", false, 3)];
        for (setting, enters, first) in parts {
            let rows = self.part(item, setting, count * seats.len());
            for (number, row) in rows.into_iter().enumerate() {
                let (body, state) = (number / count, number % count);
                for (k, x) in row.into_iter().enumerate() {
                    let place = 6 * body + first + k;
                    *(if enters { &mut b[state][place] } else { &mut c[place][state] }) = x;
                }
            }
        }
        let parts = ["force_v", "force_w", "moment_v", "moment_w"].map(Some);
        let d = self.joined(item, seats.len(), parts);
        self.own.memory(&item.name, Memory::new(&seats, a, b, c, d));
    }

    /// A list with a number for each wave. A single one can count for all.
    fn waved(&mut self, item: &Item, setting: &str, count: usize, single: bool) -> Vec<f64> {
        let own = Settings(item).list(setting).unwrap_or_default();
        match own {
            [] => vec![0.0; count],
            [only] if single => vec![*only; count],
            _ if own.len() == count => own.to_vec(),
            _ => {
                let text = format!("`{setting}` has {} numbers for {count} waves", own.len());
                self.wrong(item, setting, &text);
                vec![0.0; count]
            }
        }
    }

    fn waves(&mut self, item: &Item) {
        let own = Settings(item);
        let frequencies = own.list("frequencies").unwrap_or_default();
        let count = frequencies.len();
        let [amplitudes, phases, directions] = ["amplitudes", "phases", "directions"]
            .map(|setting| self.waved(item, setting, count, setting == "directions"));
        if count > 0 && own.list("amplitudes").is_none() {
            self.wrong(item, "frequencies", "`frequencies` need `amplitudes`, one for each wave");
        }
        let waves = (0..count).map(|k| Wave {
            frequency: frequencies[k],
            amplitude: amplitudes[k],
            phase: phases[k],
            direction: directions[k],
        });
        // Without weight, the length of the waves still needs a gravity.
        let gravity = Some(crate::math::length(&self.own.gravity)).filter(|own| *own > 0.0);
        let depth = own.number("depth").unwrap_or(f64::INFINITY);
        let mut sea = Sea::of(waves.collect(), depth, gravity.unwrap_or(9.80665));
        sea.soft_start = own.number("soft_start").unwrap_or(0.0);

        let seats = self.afloat(item);
        let tables = ["force", "force_phase", "moment", "moment_phase"]
            .map(|setting| self.part(item, setting, count * seats.len()));
        let force = |body: usize, motion: usize| {
            let (sizes, phases) = (&tables[motion / 3 * 2], &tables[motion / 3 * 2 + 1]);
            let one = |k: usize| Harmonic {
                frequency: frequencies[k],
                amplitude: sizes[body * count + k][motion % 3],
                phase: phases[body * count + k][motion % 3],
            };
            (0..count).map(one).collect::<Vec<_>>()
        };
        let forces: Vec<_> = (0..6 * seats.len()).map(|k| force(k / 6, k % 6)).collect();
        let points: Vec<_> = seats.iter().map(|(body, frame)| (*body, frame.position)).collect();
        let mut made =
            Waves::new(&sea).pushing(&points, &forces).with_current(own.vector_or("current", 0.0));
        match (own.number("current_depth"), own.number("current_power")) {
            (Some(depth), power) => made = made.fading(depth, power.unwrap_or(1.0)),
            (None, Some(_)) => {
                self.wrong(item, "current_power", "`current_power` needs `current_depth`");
            }
            (None, None) => {}
        }
        self.own.waves(&item.name, made);
    }

    fn drag(&mut self, item: &Item) {
        let linear = ["force_v", "force_w", "moment_v", "moment_w"].map(Some);
        let square = ["force_vv", "force_ww", "moment_vv", "moment_ww"].map(Some);
        let [linear, square] = [linear, square].map(|parts| self.joined(item, 1, parts));
        let own = Settings(item);
        let body = self.body_named(own.names("body").first().map_or("", String::as_str));
        self.own.drag(&item.name, Drag::new(body, own.frame("at", "turn"), linear, square));
    }

    fn morison(&mut self, item: &Item) {
        let own = Settings(item);
        let body = self.body_named(own.names("body").first().map_or("", String::as_str));
        let pair = |name: &str| match own.list(name) {
            Some([along, across]) => [*along, *across],
            _ => [0.0; 2],
        };
        let ([drag, added], displaced) = (["drag", "added"].map(pair), own.number("displaced"));
        let made = Morison::new(body, own.vector_or("at", 0.0), own.vector_or("axis", f64::NAN))
            .with_drag(drag[0], drag[1])
            .with_inertia(displaced.unwrap_or(0.0), added[0], added[1]);
        self.own.morison(&item.name, made);
    }

    fn pressure(&mut self, item: &Item) {
        let own = Settings(item);
        let body = self.body_named(own.names("body").first().map_or("", String::as_str));
        let given = match own.get("shape") {
            Some(Given::Shape(shape)) => match Settings(shape).loaded(self.files) {
                Ok(solid) => solid,
                Err(error) => {
                    self.found.push(error);
                    return;
                }
            },
            _ => self.solids.get(&body.0).cloned(),
        };
        let Some(solid) = given else {
            let text = format!("the body of `{}` has no shape", item.name);
            self.found.push(invalid(&text, &item.origin).help("give `shape`"));
            return;
        };
        let mut made = Pressure::new(body, solid, own.number("density").unwrap_or(f64::NAN));
        if let Some(panels) = own.number("panels") {
            let Some(most) = (0..=100_000).find(|k| crate::float(*k).total_cmp(&panels).is_eq())
            else {
                self.wrong(item, "panels", "`panels` is a whole number from 32 to 5000");
                return;
            };
            made = made.with_panels(most);
        }
        if own.truth("scattered") {
            made = made.with_scattered_waves();
        }
        self.own.pressure(&item.name, made);
    }

    fn knot(&mut self, item: &Item) {
        if !HAS_ROOM {
            self.own.body(&item.name, MassProperties::point(1.0, [0.0; 3]));
            miss(&mut self.own.waters);
            return;
        }
        let own = Settings(item);
        let mut made = Knot::new(own.needed("mass"))
            .with_volume(own.number("volume").unwrap_or(0.0), own.number("area").unwrap_or(0.0));
        if let Some(density) = own.number("density") {
            made = made.in_water(density);
        }
        if let Some(start) = own.vector("start") {
            made = made.starting_at(start);
        }
        self.own.knot(&item.name, made);
    }

    fn mooring(&mut self, item: &Item) {
        let parts = [Some("stiffness"), Some("coupling"), None, Some("turning")];
        let stiffness = self.joined(item, 1, parts);
        let parts = ["force_v", "force_w", "moment_v", "moment_w"].map(Some);
        let damping = self.joined(item, 1, parts);
        let own = Settings(item);
        let body = self.body_named(own.names("body").first().map_or("", String::as_str));
        let made = Mooring::new(body, own.frame("at", "turn"), stiffness)
            .damped(damping)
            .resting_at(own.frame("rest", "rest_turn"))
            .pulling(own.vector_or("force", 0.0), own.vector_or("moment", 0.0));
        let is_even = !own.truth("symmetric");
        self.own.mooring(&item.name, if is_even { made } else { made.made_symmetric() });
    }

    fn mooring_table(&mut self, item: &Item) {
        let own = Settings(item);
        let body = self.body_named(own.names("body").first().map_or("", String::as_str));
        let list = |name: &str| own.list(name).unwrap_or_default();
        let made = MooringTable::new(
            (body, own.vector_or("at", 0.0)),
            own.vector_or("anchor", f64::NAN),
            list("distances"),
            list("level"),
        );
        self.own.mooring_table(&item.name, made.over_heights(list("heights"), list("down")));
    }

    /// Numbers for the sections of a line, or for what is between them. A single
    /// one counts for all.
    fn each(&mut self, item: &Item, setting: &str, count: usize) -> Option<Vec<f64>> {
        let own = Settings(item).list(setting)?;
        if count == 0 {
            let text = format!(
                "`{setting}` are for places where two sections meet, and this line has only one"
            );
            self.wrong(item, setting, &text);
            return Some(Vec::new());
        }
        if let [only] = own {
            return Some(vec![*only; count]);
        }
        if own.len() != count {
            let text = format!("`{setting}` has {} numbers, and {count} are needed", own.len());
            self.wrong(item, setting, &text);
            return Some(vec![1.0; count]);
        }
        Some(own.to_vec())
    }

    fn mooring_line(&mut self, item: &Item) {
        let own = Settings(item);
        let lengths = own.list("length").unwrap_or_default();
        let count = lengths.len();
        let [masses, diameters, stiffnesses, damping, pieces] =
            ["mass", "diameter", "stiffness", "damping", "pieces"]
                .map(|setting| self.each(item, setting, count));
        let [weights, volumes, areas] = ["weights", "volumes", "areas"]
            .map(|setting| self.each(item, setting, count.saturating_sub(1)));
        let [drag, added] = ["drag", "added"].map(|setting| {
            let rows = own.list(setting)?.as_chunks::<2>().0;
            if rows.len() != 1 && rows.len() != count {
                let text =
                    format!("`{setting}` needs one row, or one for each of {count} sections");
                self.wrong(item, setting, &text);
            }
            Some(move |k: usize| rows.get(k).or(rows.first()).copied().unwrap_or_default())
        });
        let first = self.seat_of(item, "first", own.vector_or("on_first", 0.0));
        let second = self.seat_of(item, "second", own.vector_or("on_second", 0.0));
        let mut line = MooringLine::new(first, second);
        let at = |list: &Option<Vec<f64>>, k: usize| list.as_ref().map(|own| own[k]);
        for (k, length) in lengths.iter().enumerate() {
            let number = |list| at(list, k).unwrap_or(f64::NAN);
            let mut rope = Rope::new(number(&masses), number(&diameters), number(&stiffnesses));
            rope.damping = at(&damping, k);
            rope.drag = drag.map_or(rope.drag, |own| own(k));
            rope.added = added.map_or(rope.added, |own| own(k));
            line = line.section(*length, rope);
            if let Some(asked) = at(&pieces, k) {
                let Some(count) =
                    (1..=crate::lines::MOST).find(|k| crate::float(*k).total_cmp(&asked).is_eq())
                else {
                    let text = format!(
                        "a section has a whole number of pieces from 1 to {}",
                        crate::lines::MOST
                    );
                    self.wrong(item, "pieces", &text);
                    return;
                };
                line = line.in_pieces(count);
            }
            if k + 1 < count {
                let hung = [&weights, &volumes, &areas].map(|own| at(own, k).unwrap_or(0.0));
                line = line.carrying(hung[0], hung[1], hung[2]);
            }
        }
        if let Some(density) = own.number("density") {
            line = line.in_water(density);
        }
        if let Some(depth) = own.number("depth") {
            line = line.on_seabed(depth);
        }
        line = line.with_ground(
            own.number("ground_stiffness").unwrap_or(3e5),
            own.number("ground_braking").unwrap_or(10.0),
            own.number("friction").unwrap_or(0.0),
        );
        if own.truth("calm") {
            line = line.in_calm_water();
        }
        if own.truth("energy") {
            line = line.with_energy();
        }
        self.own.mooring_line(&item.name, line);
    }

    /// What water does, and what holds a body in it.
    fn watery(&mut self, item: &Item) {
        if !HAS_ROOM {
            miss(&mut self.own.waters);
            return;
        }
        match item.kind.as_str() {
            "mooring" => self.mooring(item),
            "mooring_table" => self.mooring_table(item),
            "mooring_line" => self.mooring_line(item),
            "added_mass" => self.added_mass(item),
            "buoyancy" => self.buoyancy(item),
            "memory" => self.memory(item),
            "waves" => self.waves(item),
            "drag" => self.drag(item),
            "morison" => self.morison(item),
            _ => self.pressure(item),
        }
    }

    fn contact(&mut self, item: &Item) {
        if item.kind != "touch" {
            self.watery(item);
            return;
        }
        let own = Settings(item);
        let mut sides = Vec::new();
        for which in ["first", "second"] {
            let body = self.body_of(item, which);
            let given = match own.get(&format!("{which}_shape")) {
                Some(Given::Shape(shape)) => match Settings(shape).loaded(self.files) {
                    Ok(solid) => solid,
                    Err(error) => {
                        self.found.push(error);
                        continue;
                    }
                },
                _ if body == BodyId::GROUND => Some(Shape::Plane.into()),
                _ => self.solids.get(&body.0).cloned(),
            };
            let Some(mut solid) = given else {
                let text = format!("the {which} body of `{}` has no shape", item.name);
                let error = invalid(&text, &item.origin);
                self.found.push(error.help(format!("give `{which}_shape`")));
                continue;
            };
            // On a beam it moves with the nearest plate.
            let (body, place) = self.seat_of(item, which, solid.frame.position);
            solid.frame.position = place;
            sides.push((body, solid));
        }
        let Ok([first, second]) = <[_; 2]>::try_from(sides) else { return };
        let usual = Contact::default();
        let friction = own.number("friction").unwrap_or(usual.friction);
        let contact = Contact {
            stiffness: own.number("stiffness").unwrap_or(usual.stiffness),
            braking: own.number("braking").unwrap_or(usual.braking),
            friction,
            static_friction: own.number("static_friction").unwrap_or(friction),
            creep: own.number("creep").unwrap_or(usual.creep),
        };
        self.own.contact(&item.name, first, second, contact);
    }

    fn port(&mut self, item: &Item) {
        let own = Settings(item);
        let name = &item.name;
        let point = |setting: &str| own.vector_or(setting, 0.0);
        match item.kind.as_str() {
            "joint" => {
                let joint = self.joint_of(item, "joint");
                let motion = own.number("motion").unwrap_or(1.0);
                let several = self.own.joint_of(joint).map_or(0, |own| own.kind.motions().len());
                let Some(motion) =
                    (0..several).find(|k| crate::float(*k + 1).total_cmp(&motion).is_eq())
                else {
                    let text = format!("the joint has {several} motions, counted from 1");
                    self.wrong(item, "motion", &text);
                    return;
                };
                let kinds = self.own.joint_of(joint).map(|own| own.kind.motions());
                if kinds.is_some_and(|own| own[motion].sizes().1 != 1) {
                    let text = "a ball has no single axis for a port; use `spin` on its body";
                    self.wrong(item, "joint", text);
                    return;
                }
                self.own.port_on(name, joint, motion);
            }
            "spin" => {
                let (body, _) = self.seat_of(item, "body", point("at"));
                self.own.spin_port(name, body, own.vector_or("axis", f64::NAN));
            }
            "push" => {
                let seat = self.seat_of(item, "body", point("at"));
                self.own.push_port(name, seat, own.vector_or("direction", f64::NAN));
            }
            _ => {
                let first = self.seat_of(item, "first", point("on_first"));
                let second = self.seat_of(item, "second", point("on_second"));
                self.own.line_port(name, first, second);
            }
        }
    }

    fn sensor(&mut self, item: &Item) {
        let own = Settings(item);
        if item.kind == "force" {
            let joint = self.joint_of(item, "joint");
            self.own.sense_force(&item.name, joint);
            return;
        }
        let (body, point) = self.seat_of(item, "body", own.vector_or("at", 0.0));
        if own.truth("acceleration") {
            self.own.sense(&item.name, body, point);
        } else {
            self.own.observe(&item.name, body, point);
        }
    }
}
