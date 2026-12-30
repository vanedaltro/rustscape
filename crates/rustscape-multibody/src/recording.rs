//! Motions as glTF, for viewers of 3-D scenes.

use rustscape_ir::{Diagnostic, Facets, Figure, Pose, Scenery, Strand, WaterSurface};
use serde_json::{Value, json};

use crate::assembled::{Assembled, State};
use crate::contact::Shape;
use crate::kept::HAS_ROOM;
use crate::math::{Frame, Vector};
use crate::mechanism::{Body, Closing, Solid};
use crate::seen;
use crate::surface::{Surface, bone};

/// The colours of bodies without a picture, one after another.
const COLORS: [[f64; 4]; 6] = [
    [0.85, 0.37, 0.10, 1.0],
    [0.12, 0.47, 0.71, 1.0],
    [0.20, 0.63, 0.35, 1.0],
    [0.58, 0.40, 0.74, 1.0],
    [0.90, 0.67, 0.01, 1.0],
    [0.45, 0.45, 0.48, 1.0],
];

/// The colour of planes without a picture.
const FLOOR: [f64; 4] = [0.66, 0.67, 0.68, 1.0];

/// The places of all bodies at some moments.
///
/// [`to_glb`](Self::to_glb) writes them as a file in the format glTF 2.0, which
/// common viewers, browsers and 3-D programs play at the right speed. The
/// scene has the shapes given to [`Mechanism::show`](crate::Mechanism::show).
/// Bodies without any get those of their contacts, or else rods between their
/// joints.
#[derive(Debug, Clone)]
pub struct Recording<'a> {
    own: &'a Assembled,
    times: Vec<f64>,
    /// For each moment the places of all bodies.
    poses: Vec<Vec<Frame>>,
}

impl Assembled {
    /// Begins a recording.
    ///
    /// ```
    /// use rustscape_multibody::{BodyId, Joint, MassProperties, Mechanism, State};
    ///
    /// let mut m = Mechanism::new("turntable");
    /// let disk = m.body("disk", MassProperties::cylinder(1.0, 0.2, 0.02));
    /// m.joint("axle", BodyId::GROUND, disk, Joint::revolute([0.0, 0.0, 1.0]));
    /// let m = m.assemble().map_err(|mut errors| errors.remove(0))?;
    ///
    /// let mut film = m.record();
    /// for step in 0..=20 {
    ///     let time = 0.1 * f64::from(step);
    ///     film.add(time, &State { positions: vec![3.0 * time], velocities: vec![3.0] })?;
    /// }
    /// let bytes = film.to_glb()?;
    /// assert_eq!(&bytes[..4], b"glTF");
    /// # Ok::<(), rustscape_ir::Diagnostic>(())
    /// ```
    #[must_use]
    pub fn record(&self) -> Recording<'_> {
        Recording { own: self, times: Vec::new(), poses: Vec::new() }
    }

    /// The shapes of a body and their colours.
    fn looks(&self, index: usize) -> Vec<(Solid, [f64; 4])> {
        let mechanism = &self.mechanism;
        let body = &mechanism.bodies[index];
        if !body.looks.is_empty() {
            return body.looks.clone();
        }
        let color = Recording::color(index);
        let touches = mechanism.touches.iter().flat_map(|touch| {
            touch.bodies.iter().zip(&touch.solids).filter(|(own, _)| **own == index)
        });
        let mut found: Vec<(Solid, [f64; 4])> = Vec::new();
        for (_, solid) in touches {
            if found.iter().all(|(known, _)| known != solid) {
                let is_floor = solid.shape == Shape::Plane;
                found.push((solid.clone(), if is_floor { FLOOR } else { color }));
            }
        }
        if !found.is_empty() || index == 0 {
            return found;
        }
        let closings = mechanism.closings.iter().filter_map(|closing| match closing {
            Closing::Joint(own) => Some(&**own),
            _ => None,
        });
        let joints = mechanism.joints.iter().chain(closings);
        let mut places: Vec<Vector> = joints
            .flat_map(|own| {
                let child = (own.child == index).then_some(own.joint.on_child.position);
                let parent = (own.parent == index).then_some(own.joint.on_parent.position);
                child.into_iter().chain(parent)
            })
            .collect();
        if body.mass.mass > 0.0 {
            places.push(body.mass.centre);
        }
        let radius = 0.03 * self.size;
        let Some((first, others)) = places.split_first() else { return Vec::new() };
        let bones = others.iter().filter_map(|other| bone(first, other, radius));
        found.extend(bones.map(|solid| (solid, color)));
        if found.is_empty() {
            let ball = Shape::Sphere { radius: 2.0 * radius };
            found.push((ball.at(Frame::at(*first)), color));
        }
        found
    }
}

impl Scenery for Assembled {
    fn needed(&self) -> Vec<String> {
        self.position_names()
    }

    fn poses(&self, values: &[f64]) -> Result<Vec<Pose>, Diagnostic> {
        let velocities = vec![0.0; self.layout.velocities];
        let poses = Self::poses(self, &State { positions: values.to_vec(), velocities })?;
        let pose = |own: &Frame| Pose { position: own.position, turn: own.quaternion() };
        Ok(poses.iter().map(pose).collect())
    }

    fn figures(&self, far: f64) -> Vec<Figure> {
        let facets = |(solid, color): (Solid, [f64; 4])| {
            let Surface { points, triangles } = Surface::of(&solid.shape, far);
            Facets {
                color,
                points: points.iter().map(|(own, _)| solid.frame.point(own)).collect(),
                normals: points.iter().map(|(_, own)| solid.frame.direction(own)).collect(),
                triangles,
                endless: solid.shape == Shape::Plane,
            }
        };
        let figure = |(index, body): (usize, &Body)| Figure {
            name: body.name.clone(),
            facets: self.looks(index).into_iter().map(facets).collect(),
        };
        self.mechanism.bodies.iter().enumerate().map(figure).collect()
    }

    fn water(&self) -> Option<WaterSurface> {
        if HAS_ROOM { seen::water(self) } else { None }
    }

    fn strands(&self) -> Vec<Strand> {
        if HAS_ROOM { seen::strands(self) } else { Vec::new() }
    }

    fn triangles(&self) -> usize {
        let solids = (0..self.mechanism.bodies.len()).flat_map(|index| self.looks(index));
        let count = |(solid, _): (Solid, _)| match &solid.shape {
            Shape::Mesh(mesh) => mesh.triangles().len(),
            other => Surface::of(other, 1.0).triangles.len(),
        };
        solids.map(count).sum()
    }
}

/// The parts of a glTF file with binary data.
struct File {
    bytes: Vec<u8>,
    views: Vec<Value>,
    accessors: Vec<Value>,
}

/// Kinds of data, with the numbers that glTF has for them.
const FLOAT: u32 = 5126;
const WHOLE: u32 = 5125;
const POINTS: u32 = 34962;
const INDICES: u32 = 34963;

impl File {
    fn view(&mut self, bytes: Vec<u8>, target: Option<u32>) -> usize {
        let mut view = json!({
            "buffer": 0, "byteOffset": self.bytes.len(), "byteLength": bytes.len()
        });
        if let Some(target) = target {
            view["target"] = json!(target);
        }
        self.bytes.extend(bytes);
        self.views.push(view);
        self.views.len() - 1
    }

    /// Adds rows of numbers. `limits` asks for their smallest and largest
    /// values, which some uses require.
    fn rows<const N: usize>(
        &mut self,
        rows: &[[f32; N]],
        target: Option<u32>,
        limits: bool,
    ) -> usize {
        let bytes = rows.iter().flatten().flat_map(|x| x.to_le_bytes()).collect();
        let view = self.view(bytes, target);
        let kind = ["SCALAR", "VEC2", "VEC3", "VEC4"][N - 1];
        let mut accessor = json!({
            "bufferView": view, "componentType": FLOAT, "count": rows.len(), "type": kind
        });
        if limits {
            let bound = |pick: fn(f32, f32) -> f32| -> Vec<f32> {
                let start = rows.first().copied().unwrap_or([0.0; N]);
                let most = rows
                    .iter()
                    .fold(start, |most, row| std::array::from_fn(|k| pick(most[k], row[k])));
                most.to_vec()
            };
            accessor["min"] = json!(bound(f32::min));
            accessor["max"] = json!(bound(f32::max));
        }
        self.accessors.push(accessor);
        self.accessors.len() - 1
    }

    fn indices(&mut self, triangles: &[[usize; 3]]) -> usize {
        let whole = |k: &usize| u32::try_from(*k).unwrap_or(0).to_le_bytes();
        let bytes = triangles.iter().flatten().flat_map(whole).collect();
        let view = self.view(bytes, Some(INDICES));
        self.accessors.push(json!({
            "bufferView": view, "componentType": WHOLE,
            "count": 3 * triangles.len(), "type": "SCALAR"
        }));
        self.accessors.len() - 1
    }

    /// One picture of a shape, as a primitive of a mesh.
    fn primitive(&mut self, solid: &Solid, far: f64, material: usize) -> Option<Value> {
        let surface = Surface::of(&solid.shape, far);
        if surface.triangles.is_empty() {
            return None;
        }
        let points: Vec<[f32; 3]> =
            surface.points.iter().map(|(point, _)| solid.frame.point(point).map(small)).collect();
        let normals: Vec<[f32; 3]> = surface
            .points
            .iter()
            .map(|(_, normal)| solid.frame.direction(normal).map(small))
            .collect();
        let points = self.rows(&points, Some(POINTS), true);
        let normals = self.rows(&normals, Some(POINTS), false);
        let indices = self.indices(&surface.triangles);
        Some(json!({
            "attributes": { "POSITION": points, "NORMAL": normals },
            "indices": indices, "material": material
        }))
    }
}

/// Numbers in these files have half the digits.
#[allow(clippy::cast_possible_truncation)]
fn small(x: f64) -> f32 {
    x as f32
}

/// A quaternion with the real part last, as glTF has it, that is the nearer
/// one of the two for a rotation.
fn quaternion(frame: &Frame, before: Option<&[f64; 4]>) -> [f64; 4] {
    let [w, x, y, z] = frame.quaternion();
    let own = [x, y, z, w];
    let away = before.is_some_and(|b| b.iter().zip(own).map(|(a, b)| a * b).sum::<f64>() < 0.0);
    if away { own.map(|x| -x) } else { own }
}

impl Recording<'_> {
    /// The colour of a body without a picture by its place in the mechanism,
    /// where the ground is the first one: red, green, blue and opacity from 0 to
    /// 1.
    #[must_use]
    pub fn color(index: usize) -> [f64; 4] {
        COLORS[index % COLORS.len()]
    }

    /// Adds the places of all bodies at a time in s.
    ///
    /// # Errors
    ///
    /// Fails if the state has the wrong length, or if the time is not later
    /// than the one before.
    pub fn add(&mut self, time: f64, state: &State) -> Result<(), Diagnostic> {
        let later = self.times.last().is_none_or(|last| time > *last);
        if !(later && time.is_finite()) {
            let text = format!("the times of a recording must increase, unlike {time}");
            return Err(Diagnostic::error("invalid-argument", text));
        }
        let poses = self.own.poses(state)?;
        self.times.push(time);
        self.poses.push(poses);
        Ok(())
    }

    /// How many moments were added.
    #[must_use]
    pub fn len(&self) -> usize {
        self.times.len()
    }

    /// Whether nothing was added yet.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.times.is_empty()
    }

    /// The moments that remain distinct in the shorter numbers of the file,
    /// beginning with zero.
    fn moments(&self) -> Vec<(usize, f32)> {
        let first = self.times.first().copied().unwrap_or(0.0);
        let mut found: Vec<(usize, f32)> = Vec::new();
        for (index, time) in self.times.iter().enumerate() {
            let time = small(time - first);
            if found.last().is_none_or(|(_, last)| time > *last) {
                found.push((index, time));
            }
        }
        found
    }

    /// The recording as a binary file in the format glTF 2.0, usually with the
    /// extension `.glb`. The time begins with zero at the first moment, and y
    /// points upwards instead of z, as the format demands.
    ///
    /// # Errors
    ///
    /// Fails if nothing was recorded, if a place is beyond the range of numbers
    /// in the file, or if the file would have more than 4 GiB.
    pub fn to_glb(&self) -> Result<Vec<u8>, Diagnostic> {
        let wrong = |text: &str| Diagnostic::error("invalid-recording", text);
        let Some(first) = self.poses.first() else {
            return Err(wrong("the recording has no moments"));
        };
        let everything = self.poses.iter().flatten().flat_map(|pose| pose.position);
        let mut reach = self.own.size;
        for x in everything {
            reach = reach.max(x.abs());
        }
        if reach > 1e30 {
            return Err(wrong("a body is too far away for a picture"));
        }
        let bodies = &self.own.mechanism.bodies;
        let mut file = File { bytes: Vec::new(), views: Vec::new(), accessors: Vec::new() };
        let mut materials: Vec<[f64; 4]> = Vec::new();
        let (mut meshes, mut nodes) = (Vec::new(), Vec::new());
        for (index, (body, pose)) in bodies.iter().zip(first).enumerate() {
            let mut node = json!({
                "name": body.name,
                "translation": pose.position.map(small),
                "rotation": quaternion(pose, None).map(small)
            });
            let mut primitives = Vec::new();
            for (solid, color) in self.own.looks(index) {
                let known = materials.iter().position(|own| *own == color);
                let material = known.unwrap_or(materials.len());
                if known.is_none() {
                    materials.push(color);
                }
                primitives.extend(file.primitive(&solid, 1.5 * reach, material));
            }
            if !primitives.is_empty() {
                node["mesh"] = json!(meshes.len());
                meshes.push(json!({ "name": body.name, "primitives": primitives }));
            }
            nodes.push(node);
        }
        // Turns the axis z upwards.
        let half = std::f64::consts::FRAC_1_SQRT_2;
        nodes.push(json!({
            "name": self.own.mechanism.name,
            "rotation": [small(-half), 0.0, 0.0, small(half)],
            "children": (0..bodies.len()).collect::<Vec<_>>()
        }));
        let mut root = json!({
            "asset": { "version": "2.0", "generator": "rustscape" },
            "scene": 0,
            "scenes": [{ "nodes": [bodies.len()] }],
            "nodes": nodes
        });
        if !meshes.is_empty() {
            root["meshes"] = json!(meshes);
            root["materials"] = materials.iter().map(material).collect();
        }
        if let Some(animation) = self.animation(&mut file) {
            root["animations"] = json!([animation]);
        }
        pack(root, file).ok_or_else(|| wrong("the recording is too long for one file"))
    }

    fn animation(&self, file: &mut File) -> Option<Value> {
        let moments = self.moments();
        if moments.len() < 2 {
            return None;
        }
        let times: Vec<[f32; 1]> = moments.iter().map(|(_, time)| [*time]).collect();
        let input = file.rows(&times, None, true);
        let (mut channels, mut samplers) = (Vec::new(), Vec::new());
        let mut channel = |node: usize, path: &str, output: usize| {
            samplers.push(json!({ "input": input, "output": output, "interpolation": "LINEAR" }));
            let target = json!({ "node": node, "path": path });
            channels.push(json!({ "sampler": samplers.len() - 1, "target": target }));
        };
        for body in 1..self.own.mechanism.bodies.len() {
            let own = || moments.iter().filter_map(|(index, _)| self.poses[*index].get(body));
            let places: Vec<[f32; 3]> = own().map(|pose| pose.position.map(small)).collect();
            let mut before: Option<[f64; 4]> = None;
            let turns: Vec<[f32; 4]> = own()
                .map(|pose| {
                    let next = quaternion(pose, before.as_ref());
                    before = Some(next);
                    next.map(small)
                })
                .collect();
            channel(body, "translation", file.rows(&places, None, false));
            channel(body, "rotation", file.rows(&turns, None, false));
        }
        if channels.is_empty() {
            return None;
        }
        Some(json!({ "name": "motion", "channels": channels, "samplers": samplers }))
    }
}

fn material(color: &[f64; 4]) -> Value {
    let mut own = json!({
        "pbrMetallicRoughness": {
            "baseColorFactor": color, "metallicFactor": 0.0, "roughnessFactor": 0.7
        },
        "doubleSided": true
    });
    if color[3] < 1.0 {
        own["alphaMode"] = json!("BLEND");
    }
    own
}

/// Puts the description and the data into one file.
fn pack(mut root: Value, file: File) -> Option<Vec<u8>> {
    let File { bytes: mut data, views, accessors } = file;
    if !data.is_empty() {
        root["buffers"] = json!([{ "byteLength": data.len() }]);
        root["bufferViews"] = json!(views);
        root["accessors"] = json!(accessors);
    }
    let mut text = root.to_string().into_bytes();
    text.resize(text.len().next_multiple_of(4), b' ');
    data.resize(data.len().next_multiple_of(4), 0);
    let size = |bytes: usize| u32::try_from(bytes).ok().map(u32::to_le_bytes);
    let total = 12 + 8 + text.len() + if data.is_empty() { 0 } else { 8 + data.len() };
    let mut all = Vec::with_capacity(total);
    all.extend(b"glTF");
    all.extend(2_u32.to_le_bytes());
    all.extend(size(total)?);
    all.extend(size(text.len())?);
    all.extend(b"JSON");
    all.extend(text);
    if !data.is_empty() {
        all.extend(size(data.len())?);
        all.extend(b"BIN\0");
        all.extend(data);
    }
    Some(all)
}
