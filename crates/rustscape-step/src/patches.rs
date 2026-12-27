//! Faces as triangles of their own, for pictures in which somebody chooses.

use rustscape_ir::Diagnostic;
use rustscape_multibody::Vector;

use crate::vector::{add, cross, sub, unit};
use crate::{Part, Solid};

/// One face of a solid as triangles.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct Patch {
    /// The corners in m, as the part sees them.
    pub points: Vec<Vector>,
    /// The direction out of the solid at each corner, so that a round face
    /// looks smooth and has sharp edges.
    pub normals: Vec<Vector>,
    /// The triangles, as places in the list of corners.
    pub triangles: Vec<[usize; 3]>,
    /// Red, green and blue from 0 to 1, if the file says them.
    pub colour: Option<[f64; 3]>,
}

impl Solid {
    /// Its faces one by one, as [`mesh`](Self::mesh) has them together.
    ///
    /// # Errors
    ///
    /// Fails as [`mesh`](Self::mesh) does.
    pub fn patches(&self) -> Result<Vec<Patch>, Diagnostic> {
        let own = self.triangles()?;
        let faces = &self.measured()?.body.faces;
        let empty = |colour: Option<[f64; 3]>| Patch {
            points: Vec::new(),
            normals: Vec::new(),
            triangles: Vec::new(),
            colour,
        };
        let mut found: Vec<Patch> =
            faces.iter().map(|face| empty(face.colour.or(self.colour()))).collect();
        // The face that had each corner last, and its place there.
        let mut places = vec![(usize::MAX, 0); own.points.len()];
        let mut order: Vec<usize> = (0..own.all.len()).collect();
        order.sort_by_key(|k| own.faces[*k]);
        for k in order {
            let (face, triangle) = (own.faces[k], own.all[k]);
            let patch = &mut found[face];
            let [a, b, c] = triangle.map(|k| own.points[k]);
            // Its length is twice the area, so that large triangles count more.
            let normal = cross(sub(b, a), sub(c, a));
            let triangle = triangle.map(|corner| {
                if places[corner].0 != face {
                    places[corner] = (face, patch.points.len());
                    patch.points.push(own.points[corner]);
                    patch.normals.push([0.0; 3]);
                }
                let place = places[corner].1;
                patch.normals[place] = add(patch.normals[place], normal);
                place
            });
            patch.triangles.push(triangle);
        }
        for normal in found.iter_mut().flat_map(|own| &mut own.normals) {
            *normal = unit(*normal).unwrap_or([0.0, 0.0, 1.0]);
        }
        Ok(found)
    }
}

impl Part {
    /// The faces of all its solids.
    ///
    /// # Errors
    ///
    /// Fails as [`mesh`](Self::mesh) does.
    pub fn patches(&self) -> Result<Vec<Patch>, Diagnostic> {
        let mut found = Vec::new();
        for own in self.solids() {
            found.extend(own.patches()?);
        }
        Ok(found)
    }
}
