//! Pictures of parts of CAD files, for programs in which somebody looks at them.

use std::fmt::Write as _;

use serde_json::{Value, json};

use super::view::{doubles, facet, radius, singles};
use super::{Assembly, Outcome};
use crate::multibody::{BodyId, Frame, Joint, MassProperties, Mechanism, Mesh, Recording};
use crate::{Diagnostic, Facets, Figure, Scenery as _};

/// What parts look like where the file has them.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct PartsPicture {
    /// The parts as JSON in the form of [`Simulation::motion`], with one moment
    /// and one body for each use of a part. In addition, each body has `faces`:
    /// how many triangles each face of the part has, in the order of the
    /// triangles.
    ///
    /// [`Simulation::motion`]: super::Simulation::motion
    pub json: String,
    /// The bodies without a picture, and why.
    pub messages: Vec<Diagnostic>,
}

fn drawing(bodies: &[Value], frames: &[Frame]) -> String {
    let numbers = frames.iter().flat_map(|own| {
        // The real part comes last here.
        let [real, turn @ ..] = own.quaternion();
        own.position.into_iter().chain(turn).chain([real])
    });
    json!({"times": doubles(&[0.0]), "poses": singles(numbers), "bodies": bodies}).to_string()
}

fn body(figure: &Figure, faces: &[usize]) -> Value {
    json!({
        "name": figure.name,
        "radius": radius(figure),
        "facets": figure.facets.iter().map(facet).collect::<Vec<_>>(),
        "faces": faces
    })
}

impl Assembly {
    /// A picture of all bodies with at most this many triangles. Of a body that
    /// has too many, or whose shape cannot be computed, only the name and the
    /// place are there, and a message says so.
    #[must_use]
    pub fn picture(&self, most: usize) -> PartsPicture {
        let (own, mut left) = (self.inner(), most);
        let mut messages = Vec::new();
        let mut made: Vec<Option<(Facets, Vec<usize>)>> = vec![None; own.model().parts().len()];
        let (mut bodies, mut large) = (Vec::new(), Vec::new());
        for (k, use_of) in own.bodies().iter().enumerate() {
            let part = &own.model().parts()[use_of.part];
            if made[use_of.part].is_none() {
                let patches = part.patches().unwrap_or_else(|error| {
                    messages.push(Diagnostic {
                        message: format!("`{}` has no picture: {}", part.name(), error.message),
                        severity: crate::Severity::Warning,
                        ..error
                    });
                    Vec::new()
                });
                let given = part.solids().iter().find_map(crate::step::Solid::colour);
                // Something that nobody sees stands for an unknown colour.
                let color = given.map_or([0.0; 4], |[r, g, b]| [r, g, b, 1.0]);
                let mut all = Facets { color, ..Facets::default() };
                let faces = patches.iter().map(|own| own.triangles.len()).collect();
                for patch in patches {
                    let first = all.points.len();
                    all.points.extend(patch.points);
                    all.normals.extend(patch.normals);
                    all.triangles.extend(patch.triangles.iter().map(|own| own.map(|k| first + k)));
                }
                made[use_of.part] = Some((all, faces));
            }
            let (whole, faces) = made[use_of.part].clone().unwrap_or_default();
            let mut figure = Figure { name: use_of.name.clone(), facets: Vec::new() };
            if whole.triangles.len() > left {
                large.push(format!("`{}`", use_of.name));
                bodies.push(body(&figure, &[]));
                continue;
            }
            left -= whole.triangles.len();
            let known = whole.color[3] > 0.0;
            // The ground is the first body of a mechanism.
            let color = if known { whole.color } else { Recording::color(k + 1) };
            figure.facets.push(Facets { color, ..whole });
            bodies.push(body(&figure, &faces));
        }
        if !large.is_empty() {
            let more = large.len().saturating_sub(10);
            let mut names = large.into_iter().take(10).collect::<Vec<_>>().join(", ");
            if more > 0 {
                let _ = write!(names, " and {more} more");
            }
            let text =
                format!("the picture has room for {most} triangles, so it leaves out {names}");
            messages.push(Diagnostic::warning("too-large", text));
        }
        let frames: Vec<Frame> = own.bodies().iter().map(|own| own.frame).collect();
        PartsPicture { json: drawing(&bodies, &frames), messages }
    }
}

/// A picture of a mesh in the form of [`Assembly::picture`], as one body.
///
/// # Errors
///
/// Fails if it has more triangles than `most`.
pub fn mesh_picture(name: &str, mesh: &Mesh, most: usize) -> Outcome<PartsPicture> {
    let count = mesh.triangles().len();
    if count > most {
        let text = format!("the mesh has {count} triangles, and a picture has room for {most}");
        return Err(Diagnostic::error("too-large", text).into());
    }
    let mut own = Mechanism::new("picture");
    let single = own.body("part", MassProperties::cylinder(1.0, 1.0, 1.0));
    own.joint("place", BodyId::GROUND, single, Joint::fixed());
    own.show(single, crate::multibody::Shape::Mesh(mesh.clone()), Recording::color(1));
    let figures = own.assemble()?.figures(1.0);
    let figure = figures.into_iter().find(|own| own.name == "part").unwrap_or_default();
    // The name of a file can be more than that of a body.
    let figure = Figure { name: name.to_owned(), ..figure };
    let bodies = [body(&figure, &[count])];
    Ok(PartsPicture { json: drawing(&bodies, &[Frame::identity()]), messages: Vec::new() })
}
