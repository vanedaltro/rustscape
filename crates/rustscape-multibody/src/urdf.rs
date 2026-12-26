//! Robots described in URDF, the Unified Robot Description Format.
//!
//! Links become bodies, and joints keep their kind, place, axis, damping,
//! friction and limits. What has no counterpart, such as transmissions, sensors
//! and meshes of unknown kinds, is named in a warning and left out.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;

use roxmltree::{Document, Node};
use rustscape_ir::{Diagnostic, Origin};

use crate::contact::{Contact, Shape};
use crate::joint::{Joint, Law, Limits};
use crate::mass::MassProperties;
use crate::math::{Frame, unit};
use crate::mechanism::{BodyId, JointId, Mechanism, Solid, invalid};
use crate::mesh::{Mesh, within};

/// The most bytes of a description.
const LARGEST_FILE: u64 = 64 << 20;

/// The most triangles of all meshes together.
const MOST_TRIANGLES: usize = 6_000_000;

/// The colour of shapes without a material.
const GREY: [f64; 4] = [0.6, 0.62, 0.65, 1.0];

/// How a robot description becomes a mechanism.
#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    /// Where the first link is, seen from the ground.
    pub place: Frame,
    /// Whether the first link moves freely, as for a robot on wheels or legs.
    /// Otherwise, it is fixed to the ground.
    pub floating: bool,
    /// Lets the collision shapes of all links touch the ground, which is then
    /// the plane z = 0.
    pub ground: Option<Contact>,
    /// Whether each driven joint gets a port with its name.
    pub ports: bool,
    /// The folder with the files that elements `mesh` name. Without it, they
    /// are left out. A path that begins with `package://` begins in this folder,
    /// or is that of a package with the name of the folder. Another one begins
    /// where the description is. No file outside this folder is opened, and
    /// nothing is fetched from the network.
    pub meshes: Option<PathBuf>,
}

impl Default for Import {
    fn default() -> Self {
        Self { place: Frame::identity(), floating: false, ground: None, ports: true, meshes: None }
    }
}

/// A joint of a robot that has one motion and follows no other joint.
#[derive(Debug, Clone, PartialEq)]
pub struct Drive {
    /// The joint.
    pub joint: JointId,
    /// Its name in the description.
    pub name: String,
    /// The largest torque or force of its motor in N*m or N, if it is known.
    /// Nothing in the mechanism enforces it.
    pub effort: Option<f64>,
    /// The largest velocity in rad/s or m/s, if it is known. Nothing in the
    /// mechanism enforces it.
    pub velocity: Option<f64>,
}

/// A robot that was read from a description.
#[derive(Debug, Clone)]
pub struct Robot {
    /// Its bodies and joints. Characters that are not possible in names became
    /// `_`, and [`Mechanism::warnings`] names what was left out.
    pub mechanism: Mechanism,
    /// The joints that motors can drive, in the order of the description.
    pub drives: Vec<Drive>,
    links: BTreeMap<String, BodyId>,
}

impl Robot {
    /// The body for a link, by its name in the description.
    #[must_use]
    pub fn link(&self, name: &str) -> Option<BodyId> {
        self.links.get(name).copied()
    }
}

/// Finds places in a text.
struct Places {
    file: Arc<str>,
    /// Where each line begins.
    lines: Vec<usize>,
}

impl Places {
    fn new(file: &str, text: &str) -> Self {
        let ends = text.bytes().enumerate().filter(|(_, byte)| *byte == b'\n');
        let lines = std::iter::once(0).chain(ends.map(|(k, _)| k + 1)).collect();
        Self { file: file.into(), lines }
    }

    fn at(&self, node: Node) -> Origin {
        let offset = node.range().start;
        let line = self.lines.partition_point(|start| *start <= offset).max(1);
        let column = offset - self.lines[line - 1] + 1;
        let small = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
        Origin::Source { file: self.file.clone(), line: small(line), column: small(column) }
    }
}

/// A joint as the file describes it.
struct Described<'a> {
    name: &'a str,
    node: Node<'a, 'a>,
    parent: &'a str,
    child: &'a str,
}

/// Finds and reads the files of meshes.
struct Meshes {
    /// Both without links.
    folder: PathBuf,
    /// Where the description is, if it is in the folder.
    beside: PathBuf,
    /// Those that were read, by their paths and scales.
    known: BTreeMap<(PathBuf, [u64; 3]), Result<Mesh, String>>,
    /// Triangles of all of them.
    triangles: usize,
}

impl Meshes {
    fn new(folder: &Path, file: &str) -> Result<Self, Diagnostic> {
        let folder = folder.canonicalize().map_err(|error| {
            let text = format!("cannot open the folder `{}`: {error}", folder.display());
            Diagnostic::error("unreadable-file", text)
        })?;
        let beside = Path::new(file).parent().and_then(|own| own.canonicalize().ok());
        let beside = beside.filter(|own| !file.is_empty() && own.starts_with(&folder));
        let beside = beside.unwrap_or_else(|| folder.clone());
        Ok(Self { folder, beside, known: BTreeMap::new(), triangles: 0 })
    }

    fn path(&self, name: &str) -> Result<PathBuf, Diagnostic> {
        let Some(own) = name.strip_prefix("package://") else {
            return within(&self.folder, &self.beside, name);
        };
        let found = within(&self.folder, &self.folder, own);
        let package = self.folder.file_name().and_then(|own| own.to_str());
        match own.split_once('/') {
            Some((first, rest)) if found.is_err() && Some(first) == package => {
                within(&self.folder, &self.folder, rest)
            }
            _ => found,
        }
    }

    fn mesh(&mut self, name: &str, scale: [f64; 3]) -> Result<Mesh, String> {
        let path = self.path(name).map_err(|error| error.message)?;
        let key = (path, scale.map(f64::to_bits));
        if let Some(known) = self.known.get(&key) {
            return known.clone();
        }
        let mut found =
            Mesh::open_within(&key.0, &self.folder, scale).map_err(|error| error.message);
        self.triangles += found.as_ref().map_or(0, |mesh| mesh.triangles().len());
        if self.triangles > MOST_TRIANGLES {
            found = Err(format!("the meshes have more than {MOST_TRIANGLES} triangles together"));
        }
        self.known.insert(key, found.clone());
        found
    }
}

/// Reads one file and collects all messages.
struct Reader<'a> {
    meshes: Option<Meshes>,
    places: Places,
    errors: Vec<Diagnostic>,
    warnings: Vec<Diagnostic>,
    /// Elements that were left out: the first place and how many there are.
    unknown: BTreeMap<String, (Origin, usize)>,
    colors: BTreeMap<&'a str, [f64; 4]>,
    names: BTreeSet<String>,
    /// How many names were made from the same one.
    counts: BTreeMap<String, usize>,
}

fn children<'a>(node: Node<'a, 'a>, name: &'static str) -> impl Iterator<Item = Node<'a, 'a>> {
    node.children().filter(move |own| own.tag_name().name() == name)
}

fn child<'a>(node: Node<'a, 'a>, name: &'static str) -> Option<Node<'a, 'a>> {
    children(node, name).next()
}

impl<'a> Reader<'a> {
    fn error(&mut self, node: Node, text: impl Into<String>) {
        let origin = self.places.at(node);
        self.errors.push(Diagnostic::error("invalid-urdf", text).at(&origin, "given here"));
    }

    fn warn(&mut self, node: Node, text: impl Into<String>, help: &str) {
        let origin = self.places.at(node);
        let message = Diagnostic::warning("urdf-simplified", text).at(&origin, "given here");
        self.warnings.push(if help.is_empty() { message } else { message.help(help) });
    }

    /// Remembers all elements with other names.
    fn only(&mut self, node: Node, known: &[&str]) {
        for own in node.children().filter(Node::is_element) {
            if !known.contains(&own.tag_name().name()) {
                self.left_out(own, own.tag_name().name());
            }
        }
    }

    fn left_out(&mut self, node: Node, name: &str) {
        let origin = self.places.at(node);
        self.unknown.entry(name.to_owned()).or_insert((origin, 0)).1 += 1;
    }

    fn required(&mut self, node: Node<'a, 'a>, name: &str) -> Option<&'a str> {
        let found = node.attribute(name).filter(|text| !text.is_empty());
        if found.is_none() {
            let text = format!("`{}` needs the attribute `{name}`", node.tag_name().name());
            self.error(node, text);
        }
        found
    }

    /// Numbers of an attribute, or `None` if there is no such attribute.
    fn numbers<const N: usize>(&mut self, node: Node, name: &str) -> Option<[f64; N]> {
        let text = node.attribute(name)?;
        let found: Vec<f64> = text
            .split_whitespace()
            .map_while(|part| f64::from_str(part).ok().filter(|x| x.is_finite()))
            .collect();
        let parts = text.split_whitespace().count();
        match <[f64; N]>::try_from(found) {
            Ok(found) if parts == N => Some(found),
            _ => {
                let numbers = if N == 1 { "a finite number" } else { "finite numbers" };
                let count = if N == 1 { String::new() } else { format!("{N} ") };
                let tag = node.tag_name().name();
                self.error(node, format!("`{name}` of `{tag}` is not {count}{numbers}"));
                None
            }
        }
    }

    fn number(&mut self, node: Node, name: &str) -> Option<f64> {
        self.numbers::<1>(node, name).map(|[own]| own)
    }

    fn needed(&mut self, node: Node<'a, 'a>, name: &str) -> f64 {
        self.required(node, name);
        self.number(node, name).unwrap_or(0.0)
    }

    fn frame(&mut self, node: Node<'a, 'a>) -> Frame {
        let Some(origin) = child(node, "origin") else { return Frame::identity() };
        let place = self.numbers(origin, "xyz").unwrap_or_default();
        Frame::from_angles(place, self.numbers(origin, "rpy").unwrap_or_default())
    }

    /// A name that other languages accept and that nothing else has.
    fn name(&mut self, own: &str, what: &str) -> String {
        let clean = |c: char| if c.is_ascii_alphanumeric() { c } else { '_' };
        let mut name: String = own.chars().map(clean).collect();
        if !name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            name.insert(0, '_');
        }
        if self.names.contains(&name) {
            name = format!("{name}_{what}");
        }
        let mut unique = name.clone();
        // Goes on where the last search for this name ended, since files can
        // have thousands of parts with the same one.
        let count = self.counts.entry(name.clone()).or_insert(1);
        while !self.names.insert(unique.clone()) {
            *count += 1;
            unique = format!("{name}_{count}");
        }
        unique
    }

    fn mass(&mut self, link: Node<'a, 'a>, name: &str) -> MassProperties {
        let Some(own) = child(link, "inertial") else { return MassProperties::NONE };
        self.only(own, &["origin", "mass", "inertia"]);
        let mass = child(own, "mass").map_or(0.0, |mass| self.needed(mass, "value"));
        let frame = self.frame(own);
        let mut inertia = [[0.0; 3]; 3];
        if let Some(node) = child(own, "inertia") {
            let [xx, xy, xz, yy, yz, zz] = ["ixx", "ixy", "ixz", "iyy", "iyz", "izz"]
                .map(|entry| self.number(node, entry).unwrap_or(0.0));
            inertia = [[xx, xy, xz], [xy, yy, yz], [xz, yz, zz]];
        }
        if mass == 0.0 && inertia != [[0.0; 3]; 3] {
            self.warn(
                own,
                format!("the link `{name}` has inertia but no mass"),
                "it counts as none",
            );
            return MassProperties::NONE;
        }
        let mut found = MassProperties { mass, centre: [0.0; 3], inertia };
        if let Some(problem) = found.problem() {
            let [a, b, c] = found.principal_moments();
            if mass > 0.0 && c.is_finite() {
                // Such data are common, and small changes make them possible:
                // no moment may be negative or exceed the sum of the others.
                let lift = (-a).max(0.0);
                let missing = (lift + (c - a - b - lift).max(0.0)) * (1.0 + 1e-9);
                for (k, row) in found.inertia.iter_mut().enumerate() {
                    row[k] += missing;
                }
                if missing > 1e-6 * c {
                    let help = format!("{missing:.3e} kg*m^2 were added to each moment");
                    self.warn(own, format!("the link `{name}` is impossible: {problem}"), &help);
                }
            } else {
                self.error(own, format!("the link `{name}` is impossible: {problem}"));
            }
        }
        found.placed(&frame)
    }

    /// The shape of a `visual` or `collision`, or `None` if it has none that is
    /// supported.
    fn solid(&mut self, node: Node<'a, 'a>) -> Option<Solid> {
        let frame = self.frame(node);
        let geometry = child(node, "geometry")?;
        let own = geometry.children().find(Node::is_element)?;
        let shape = match own.tag_name().name() {
            "box" => {
                self.required(own, "size")?;
                Shape::Block { size: self.numbers(own, "size")? }
            }
            "sphere" => Shape::Sphere { radius: self.needed(own, "radius") },
            "cylinder" => Shape::Cylinder {
                radius: self.needed(own, "radius"),
                height: self.needed(own, "length"),
            },
            "capsule" => Shape::Capsule {
                radius: self.needed(own, "radius"),
                height: self.needed(own, "length"),
            },
            "mesh" if self.meshes.is_some() => Shape::Mesh(self.mesh(own)?),
            other => {
                self.left_out(own, other);
                return None;
            }
        };
        if let Some(problem) = shape.problem() {
            self.warn(own, format!("this shape is left out: {problem}"), "");
            return None;
        }
        Some(shape.at(frame))
    }

    /// The mesh of an element, or `None` with a warning.
    fn mesh(&mut self, own: Node<'a, 'a>) -> Option<Mesh> {
        let name = self.required(own, "filename")?;
        let scale = self.numbers(own, "scale").unwrap_or([1.0; 3]);
        let found = self.meshes.as_mut()?.mesh(name, scale);
        found
            .map_err(|why| {
                let origin = self.places.at(own);
                let text = format!("the mesh `{name}` is left out: {why}");
                let warning = Diagnostic::warning("urdf-mesh", text).at(&origin, "given here");
                self.warnings.push(warning);
            })
            .ok()
    }

    /// The colour of a material. One with only a name was defined elsewhere.
    fn color(&mut self, material: Node<'a, 'a>) -> Option<[f64; 4]> {
        let own = child(material, "color").and_then(|own| self.numbers::<4>(own, "rgba"));
        let own = own.map(|parts| parts.map(|part| part.clamp(0.0, 1.0)));
        own.or_else(|| self.colors.get(material.attribute("name")?).copied())
    }

    fn joints(&mut self, robot: Node<'a, 'a>) -> Vec<Described<'a>> {
        let mut found = Vec::new();
        for node in children(robot, "joint") {
            let name = self.required(node, "name");
            let mut link = |which: &'static str| {
                let own = child(node, which);
                if own.is_none() {
                    self.error(node, format!("a joint needs a `{which}`"));
                }
                self.required(own?, "link")
            };
            let (parent, child) = (link("parent"), link("child"));
            if let (Some(name), Some(parent), Some(child)) = (name, parent, child) {
                found.push(Described { name, node, parent, child });
            }
        }
        found
    }

    /// The joint with its law, and what its motor can do.
    fn joint(&mut self, own: &Described<'a>) -> Joint {
        let node = own.node;
        self.only(
            node,
            &[
                "origin",
                "parent",
                "child",
                "axis",
                "dynamics",
                "limit",
                "mimic",
                "calibration",
                "safety_controller",
            ],
        );
        let mut axis = [1.0, 0.0, 0.0];
        if let Some(node) = child(node, "axis") {
            axis = self.numbers(node, "xyz").unwrap_or(axis);
            let turns = !matches!(
                node.parent_element().and_then(|j| j.attribute("type")),
                Some("fixed" | "floating")
            );
            if turns && unit(&axis).is_none() {
                self.error(node, format!("the axis of `{}` has no direction", own.name));
                axis = [1.0, 0.0, 0.0];
            }
        }
        let kind = node.attribute("type").unwrap_or_default();
        let joint = match kind {
            "revolute" | "continuous" => Joint::revolute(axis),
            "prismatic" => Joint::prismatic(axis),
            "fixed" => Joint::fixed(),
            "floating" => Joint::free(),
            "planar" => Joint::planar(axis),
            _ => {
                self.error(node, format!("the joint `{}` has no known type: `{kind}`", own.name));
                Joint::fixed()
            }
        };
        let place = self.frame(node);
        let mut law = Law::default();
        if let Some(node) = child(node, "dynamics") {
            law.damping = self.number(node, "damping").unwrap_or(0.0);
            law.friction = self.number(node, "friction").unwrap_or(0.0);
        }
        let mut start = 0.0;
        if matches!(kind, "revolute" | "prismatic") {
            let range = child(node, "limit")
                .map(|node| ["lower", "upper"].map(|end| self.number(node, end).unwrap_or(0.0)));
            match range {
                Some([lower, upper]) if lower < upper => {
                    law.limits = Some(Limits::new(lower, upper));
                    start = 0.0_f64.clamp(lower, upper);
                }
                _ => {
                    let text = format!("the joint `{}` has no range of motion", own.name);
                    self.warn(node, text, "it moves without limits");
                }
            }
        }
        let count = joint.laws.len();
        let joint = (0..count).fold(joint, |joint, k| joint.with(k, law));
        let joint = if start == 0.0 { joint } else { joint.starting_at(&[start]) };
        joint.on_parent(place)
    }
}

/// The links in an order in which each follows its parent, and the first one.
/// Reports links that are not in one tree.
fn order<'a>(
    reader: &mut Reader<'a>,
    whole: Node<'a, 'a>,
    links: &BTreeMap<&'a str, Node<'a, 'a>>,
    joints: &[Described<'a>],
) -> Option<&'a str> {
    let mut parents: BTreeMap<&str, usize> = BTreeMap::new();
    let mut below: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (index, joint) in joints.iter().enumerate() {
        for link in [joint.parent, joint.child] {
            if !links.contains_key(link) {
                reader.error(joint.node, format!("there is no link `{link}`"));
            }
        }
        if let Some(first) = parents.insert(joint.child, index) {
            let text = format!(
                "the link `{}` has two parents, in `{}` and `{}`",
                joint.child, joints[first].name, joint.name
            );
            reader.error(joint.node, text);
        }
        below.entry(joint.parent).or_default().push(joint.child);
    }
    if !reader.errors.is_empty() {
        return None;
    }
    let roots: Vec<&str> =
        links.keys().filter(|own| !parents.contains_key(*own)).copied().collect();
    let [root] = roots[..] else {
        let text = if links.is_empty() {
            "the robot has no links".to_owned()
        } else if roots.is_empty() {
            "the joints form a ring, so that no link is the first".to_owned()
        } else {
            format!("the links `{}` and `{}` are not connected", roots[0], roots[1])
        };
        reader.error(whole, text);
        return None;
    };
    let (mut reached, mut open) = (BTreeSet::from([root]), vec![root]);
    while let Some(link) = open.pop() {
        for next in below.get(link).into_iter().flatten() {
            reached.insert(*next);
            open.push(next);
        }
    }
    if let Some((name, node)) = links.iter().find(|(name, _)| !reached.contains(*name)) {
        reader.error(*node, format!("the link `{name}` is part of a ring of joints"));
        return None;
    }
    Some(root)
}

/// What a robot becomes, while links and joints are added.
struct Builder<'a> {
    mechanism: Mechanism,
    links: BTreeMap<String, BodyId>,
    joints: BTreeMap<&'a str, JointId>,
    drives: Vec<Drive>,
}

impl<'a> Builder<'a> {
    fn link(&mut self, reader: &mut Reader<'a>, name: &str, node: Node<'a, 'a>, import: &Import) {
        reader.only(node, &["inertial", "visual", "collision"]);
        let mass = reader.mass(node, name);
        self.mechanism.place = Some(reader.places.at(node));
        let own = reader.name(name, "link");
        let body = self.mechanism.body(&own, mass);
        self.links.insert(name.to_owned(), body);
        for visual in children(node, "visual") {
            let material = child(visual, "material");
            let color = material.and_then(|own| reader.color(own)).unwrap_or(GREY);
            if let Some(solid) = reader.solid(visual) {
                self.mechanism.show(body, solid, color);
            }
        }
        for collision in children(node, "collision") {
            let Some(solid) = reader.solid(collision) else { continue };
            let Some(contact) = import.ground else { continue };
            if let Shape::Mesh(mesh) = &solid.shape
                && mesh.hull(4).is_none()
            {
                let text = format!("`{}` is flat and touches nothing", mesh.name());
                reader.warn(collision, text, "");
                continue;
            }
            let name = reader.name(&format!("{own}_contact"), "contact");
            self.mechanism.place = Some(reader.places.at(collision));
            self.mechanism.contact(&name, (BodyId::GROUND, Shape::Plane), (body, solid), contact);
        }
    }

    fn joint(&mut self, reader: &mut Reader<'a>, own: &Described<'a>) {
        let joint = reader.joint(own);
        let (parent, child) = (self.links[own.parent], self.links[own.child]);
        let name = reader.name(own.name, "joint");
        self.mechanism.place = Some(reader.places.at(own.node));
        let single = joint.degrees_of_freedom() == 1;
        let id = self.mechanism.joint(&name, parent, child, joint);
        if self.joints.insert(own.name, id).is_some() {
            reader.error(own.node, format!("two joints have the name `{}`", own.name));
        }
        if single && self::child(own.node, "mimic").is_none() {
            let limit = self::child(own.node, "limit");
            let mut known = |name| limit.and_then(|own| reader.number(own, name));
            let (effort, velocity) = (known("effort"), known("velocity"));
            self.drives.push(Drive { joint: id, name: own.name.to_owned(), effort, velocity });
        }
    }

    fn follow(&mut self, reader: &mut Reader<'a>, own: &Described<'a>) {
        let Some(mimic) = child(own.node, "mimic") else { return };
        let Some(leader) = reader.required(mimic, "joint") else { return };
        let Some(driver) = self.joints.get(leader).copied() else {
            return reader.error(mimic, format!("there is no joint `{leader}`"));
        };
        let ratio = reader.number(mimic, "multiplier").unwrap_or(1.0);
        let offset = reader.number(mimic, "offset").unwrap_or(0.0);
        let name = reader.name(&format!("{}_mimic", own.name), "gear");
        self.mechanism.place = Some(reader.places.at(mimic));
        self.mechanism.gear(&name, self.joints[own.name], driver, ratio, offset);
        // The driver starts where it would without a follower.
        if self.drives.iter().any(|drive| drive.joint == driver)
            && let Some(joint) = self.mechanism.joint_mut(driver)
        {
            let start = joint.position.take().unwrap_or_else(|| vec![0.0]);
            *joint = joint.clone().starting_exactly_at(&start);
        }
    }
}

impl Robot {
    /// Reads a description in URDF.
    ///
    /// The first link is connected to the ground by the joint `to_ground`.
    /// Limits of joints become stiff stops, and joints start at zero or at the
    /// nearest end of their range. The largest efforts and velocities of motors
    /// are kept in [`Robot::drives`].
    ///
    /// ```
    /// use rustscape_multibody::{Import, Robot};
    ///
    /// let text = r#"<robot name="door">
    ///   <link name="wall"/>
    ///   <link name="leaf"><inertial>
    ///     <origin xyz="0.4 0 1"/><mass value="20"/>
    ///     <inertia ixx="6.7" ixy="0" ixz="0" iyy="7.7" iyz="0" izz="1.07"/>
    ///   </inertial></link>
    ///   <joint name="hinge" type="revolute">
    ///     <parent link="wall"/><child link="leaf"/><axis xyz="0 0 1"/>
    ///     <limit lower="0" upper="1.6" effort="10" velocity="1"/>
    ///   </joint>
    /// </robot>"#;
    /// let robot = Robot::from_urdf("door.urdf", text, &Import::default());
    /// let robot = robot.map_err(|mut errors| errors.remove(0))?;
    /// assert_eq!(robot.drives[0].effort, Some(10.0));
    /// # Ok::<(), rustscape_ir::Diagnostic>(())
    /// ```
    ///
    /// # Errors
    ///
    /// All mistakes in the text with their places.
    pub fn from_urdf(file: &str, text: &str, import: &Import) -> Result<Self, Vec<Diagnostic>> {
        let mut places = Places::new(file, text);
        let document = Document::parse(text).map_err(|error| {
            let position = error.pos();
            let (line, column) = (position.row, position.col);
            let origin = Origin::Source { file: file.into(), line, column };
            let text = format!("this is no valid XML: {error}");
            vec![Diagnostic::error("invalid-urdf", text).at(&origin, "found here")]
        })?;
        let root = document.root_element();
        places.file = file.into();
        let meshes = import.meshes.as_deref().map(|folder| Meshes::new(folder, file));
        let mut reader = Reader {
            meshes: meshes.transpose().map_err(|error| vec![error])?,
            places,
            errors: Vec::new(),
            warnings: Vec::new(),
            unknown: BTreeMap::new(),
            colors: BTreeMap::new(),
            // The ground and its joint are there already.
            names: ["ground", "to_ground"].map(str::to_owned).into(),
            counts: BTreeMap::new(),
        };
        let built = read(&mut reader, root, import);
        let mut errors = std::mem::take(&mut reader.errors);
        let Some(built) = built.filter(|_| errors.is_empty()) else {
            if errors.is_empty() {
                errors.push(invalid("the robot is empty", &reader.places.at(root)));
            }
            return Err(errors);
        };
        let Builder { mut mechanism, links, drives, .. } = built;
        mechanism.place = None;
        mechanism.warnings.extend(reader.warnings);
        for (name, (origin, count)) in reader.unknown {
            let why = if name == "mesh" {
                "left out, since no folder with their files was given"
            } else {
                "not supported and are left out"
            };
            let text = if count == 1 {
                let why = why.replace("are", "is").replace("their files", "its file");
                format!("the element `{name}` is {why}")
            } else {
                format!("{count} elements `{name}` are {why}")
            };
            let message = Diagnostic::warning("urdf-unsupported", text);
            mechanism.warnings.push(message.at(&origin, "the first is here"));
        }
        Ok(Self { mechanism, drives, links })
    }

    /// Reads a file in URDF.
    ///
    /// # Errors
    ///
    /// As for [`from_urdf`](Self::from_urdf), or if the file cannot be read.
    pub fn open(path: impl AsRef<Path>, import: &Import) -> Result<Self, Vec<Diagnostic>> {
        let path = path.as_ref();
        let name = path.display().to_string();
        let wrong = |why: String| {
            vec![Diagnostic::error("unreadable-file", format!("cannot read `{name}`: {why}"))]
        };
        let mut text = String::new();
        // Some paths, such as those of devices, have no end.
        let read = std::fs::File::open(path)
            .and_then(|file| file.take(LARGEST_FILE + 1).read_to_string(&mut text));
        let size = read.map_err(|error| wrong(error.to_string()))?;
        if size as u64 > LARGEST_FILE {
            return Err(wrong("it has more than 64 MiB".to_owned()));
        }
        Self::from_urdf(&name, &text, import)
    }
}

fn read<'a>(reader: &mut Reader<'a>, root: Node<'a, 'a>, import: &Import) -> Option<Builder<'a>> {
    if root.tag_name().name() != "robot" {
        let text = format!("the outermost element is `{}`, not `robot`", root.tag_name().name());
        reader.error(root, text);
        return None;
    }
    let macros = root
        .descendants()
        .find(|node| node.tag_name().namespace().is_some_and(|name| name.contains("xacro")));
    if let Some(node) = macros {
        reader.error(node, "this file has macros of xacro; expand them with that program first");
        return None;
    }
    reader.only(root, &["link", "joint", "material"]);
    let materials = children(root, "material").chain(
        children(root, "link")
            .flat_map(|l| children(l, "visual"))
            .filter_map(|v| child(v, "material")),
    );
    for material in materials {
        if let (Some(name), Some(color)) = (material.attribute("name"), reader.color(material)) {
            reader.colors.entry(name).or_insert(color);
        }
    }
    let (mut links, mut sequence) = (BTreeMap::new(), Vec::new());
    for node in children(root, "link") {
        if let Some(name) = reader.required(node, "name") {
            if links.insert(name, node).is_some() {
                reader.error(node, format!("two links have the name `{name}`"));
            }
            sequence.push((name, node));
        }
    }
    let joints = reader.joints(root);
    let first = order(reader, root, &links, &joints)?;

    let given = root.attribute("name").unwrap_or("robot");
    let name = reader.name(given, "robot");
    reader.names.remove(&name);
    let mut mechanism = Mechanism::new(&name);
    mechanism.origin = reader.places.at(root);
    let (links, joint_ids, drives) = (BTreeMap::new(), BTreeMap::new(), Vec::new());
    let mut builder = Builder { mechanism, links, joints: joint_ids, drives };
    for (name, node) in sequence {
        builder.link(reader, name, node, import);
    }
    builder.mechanism.place = Some(reader.places.at(links_node(root, first)));
    let base = if import.floating { Joint::free() } else { Joint::fixed() };
    let base = base.on_parent(import.place);
    let first = builder.links[first];
    builder.mechanism.joint("to_ground", BodyId::GROUND, first, base);
    for own in &joints {
        builder.joint(reader, own);
    }
    for own in &joints {
        builder.follow(reader, own);
    }
    if import.ports {
        for index in 0..builder.drives.len() {
            builder.mechanism.port(builder.drives[index].joint);
        }
    }
    Some(builder)
}

fn links_node<'a>(root: Node<'a, 'a>, name: &str) -> Node<'a, 'a> {
    children(root, "link").find(|own| own.attribute("name") == Some(name)).unwrap_or(root)
}
