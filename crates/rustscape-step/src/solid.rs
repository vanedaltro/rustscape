//! One solid and what is computed for it.

use std::fmt;
use std::sync::{Arc, OnceLock};

use rustscape_ir::Diagnostic;
use rustscape_multibody::{Frame, MassProperties, Mesh, Vector};

use crate::body::Body;
use crate::mass::{self, Sum};
use crate::mesh::{self, Triangles};
use crate::vector::Work;
use crate::{Feature, features};

/// How far triangles may be from the surfaces, relative to the size of the
/// solid, if nothing else is given.
const DEVIATION: f64 = 1e-3;

/// The largest error of a volume that is accepted.
const ERROR: f64 = 1e-3;

/// One solid of a part. Copies share what was computed.
#[derive(Clone)]
pub struct Solid(Arc<Inner>);

struct Inner {
    name: String,
    colour: Option<[f64; 3]>,
    body: Body,
    work: u64,
    measured: OnceLock<Result<Measured, Diagnostic>>,
    triangles: OnceLock<Result<Triangles, Diagnostic>>,
}

/// A solid with its faces turned the right way, and its integrals.
pub(crate) struct Measured {
    pub body: Body,
    pub sum: Sum,
}

/// A face as messages and pictures need it.
#[derive(Debug, Clone, PartialEq)]
pub struct Face {
    /// Its name in the file, often empty.
    pub name: String,
    /// What kind of surface it is, such as `a plane`.
    pub kind: &'static str,
    /// Its own colour or that of the solid: red, green and blue from 0 to 1.
    pub colour: Option<[f64; 3]>,
    /// Its area in m^2.
    pub area: f64,
    /// The centre of its area in m.
    pub centre: Vector,
}

impl fmt::Debug for Solid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = self.0.body.faces.len();
        f.debug_struct("Solid").field("name", &self.0.name).field("faces", &count).finish()
    }
}

impl Solid {
    pub(crate) fn new(name: String, colour: Option<[f64; 3]>, body: Body, work: u64) -> Self {
        let (measured, triangles) = (OnceLock::new(), OnceLock::new());
        Self(Arc::new(Inner { name, colour, body, work, measured, triangles }))
    }

    /// Its name in the file, or that of its part.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// Its colour: red, green and blue from 0 to 1.
    #[must_use]
    pub fn colour(&self) -> Option<[f64; 3]> {
        self.0.colour
    }

    /// The length in m of the diagonal of the box around it, about.
    #[must_use]
    pub fn size(&self) -> f64 {
        self.0.body.size
    }

    fn named(&self, own: Diagnostic) -> Diagnostic {
        Diagnostic { message: format!("the solid `{}`: {}", self.0.name, own.message), ..own }
    }

    pub(crate) fn measured(&self) -> Result<&Measured, Diagnostic> {
        let own = self.0.measured.get_or_init(|| self.measure().map_err(|own| self.named(own)));
        own.as_ref().map_err(Clone::clone)
    }

    fn measure(&self) -> Result<Measured, Diagnostic> {
        let mut body = self.0.body.clone();
        if let Some((edge, face)) = body.loose().first() {
            let own = &body.edges[*edge];
            let middle = own.curve.eval(f64::midpoint(own.from, own.to)).0;
            let text = format!(
                "it is not closed: the edge #{} near {} does not have one face on each side; one \
                 is {}",
                own.number,
                crate::place(middle),
                body.face(*face)
            );
            let help = "repair the part in the program that made it, or give its mass and inertia";
            return Err(Diagnostic::error("open-solid", text).help(help));
        }
        let work = Work::new(self.0.work);
        let traced = body.trace(DEVIATION * body.size, &work)?;
        let mut sum = mass::measure(&body, &traced, &work)?;
        // Outer shells have a positive volume and holes a negative one. Some
        // programs write the faces of holes the other way round.
        let shells = body.faces.iter().map(|face| face.shell).max().unwrap_or(0);
        for shell in 0..=shells {
            let volume = mass::shell_volume(&body, &sum, shell);
            if (volume < 0.0) == (shell == 0) && volume != 0.0 {
                mass::turn(&mut body, &mut sum, shell);
            }
        }
        if !(sum.volume.is_finite() && sum.error.is_finite() && sum.volume > 0.0) {
            return Err(Diagnostic::error("open-solid", "its faces enclose no volume"));
        }
        Ok(Measured { body, sum })
    }

    /// Its volume in m^3, and how much of it may be wrong: 1e-6 is one part
    /// in a million.
    ///
    /// # Errors
    ///
    /// Fails if its faces do not enclose it, or it is not understood.
    pub fn volume(&self) -> Result<(f64, f64), Diagnostic> {
        let own = &self.measured()?.sum;
        Ok((own.volume, own.error))
    }

    /// Mass, centre of mass and inertia for a density in kg/m^3.
    ///
    /// They come from integrals over the exact surfaces, not from triangles.
    ///
    /// # Errors
    ///
    /// Fails if the density is not above zero, if the faces do not enclose the
    /// solid, or if its volume may be wrong by more than 0.1 percent. The
    /// message then names the face that is not exact enough. Such a solid
    /// needs [`MassProperties`] given by hand.
    pub fn mass_properties(&self, density: f64) -> Result<MassProperties, Diagnostic> {
        if !(density > 0.0 && density.is_finite()) {
            let text = format!("the density {density} kg/m^3 is not above zero");
            return Err(Diagnostic::error("invalid-argument", text));
        }
        let Measured { body, sum, .. } = self.measured()?;
        if sum.error > ERROR {
            let face = body.face(sum.worst);
            let why = if sum.apart {
                format!("because its faces do not fit together; the least exact is the {face}")
            } else {
                format!("mostly because of the {face}, whose edges are not on its surface")
            };
            let text =
                format!("its volume may be wrong by {:.2} percent, {why}", 100.0 * sum.error);
            let help = "export the part with a finer tolerance, or give its mass and inertia";
            return Err(self.named(Diagnostic::error("step-inexact", text).help(help)));
        }
        Ok(MassProperties {
            mass: density * sum.volume,
            centre: sum.centre,
            inertia: sum.inertia.map(|row| row.map(|x| density * x)),
        })
    }

    /// The same for a total mass in kg, spread evenly.
    ///
    /// # Errors
    ///
    /// Fails as [`mass_properties`](Self::mass_properties) does.
    pub fn with_mass(&self, mass: f64) -> Result<MassProperties, Diagnostic> {
        if !(mass > 0.0 && mass.is_finite()) {
            let text = format!("the mass {mass} kg is not above zero");
            return Err(Diagnostic::error("invalid-argument", text));
        }
        let own = self.mass_properties(1.0)?;
        let by = mass / own.mass;
        let inertia = own.inertia.map(|row| row.map(|x| by * x));
        Ok(MassProperties { mass, inertia, ..own })
    }

    /// Its faces, in the order of the file.
    ///
    /// # Errors
    ///
    /// Fails as [`volume`](Self::volume) does.
    pub fn faces(&self) -> Result<Vec<Face>, Diagnostic> {
        let own = self.measured()?;
        let faces = own.body.faces.iter().zip(&own.sum.sides);
        let faces = faces.map(|(face, side)| Face {
            name: face.name.clone(),
            kind: face.surface.kind.word(),
            colour: face.colour,
            area: side.area,
            centre: side.centre,
        });
        Ok(faces.collect())
    }

    pub(crate) fn triangles(&self) -> Result<&Triangles, Diagnostic> {
        let own = self.0.triangles.get_or_init(|| self.meshed(DEVIATION * self.0.body.size));
        own.as_ref().map_err(Clone::clone)
    }

    fn meshed(&self, deviation: f64) -> Result<Triangles, Diagnostic> {
        let own = self.measured()?;
        let work = Work::new(self.0.work);
        let mut result = Err(Diagnostic::error("invalid-argument", "no triangles"));
        // Where edges are close to each other, coarse lines along them may
        // cross. Finer ones do not.
        for finer in [1.0, 0.2, 0.04] {
            let deviation = deviation * finer;
            let mut body = own.body.clone();
            let traced = body.trace(deviation, &work)?;
            result = mesh::triangles(&body, &traced, deviation, &work);
            if !result.as_ref().is_err_and(|own| own.code.as_deref() == Some("open-solid")) {
                break;
            }
        }
        result.map_err(|own| self.named(own))
    }

    /// Triangles whose edges are at most `deviation` in m from the surfaces,
    /// or a thousandth of the size of the solid if nothing is given. The mesh
    /// is closed.
    ///
    /// # Errors
    ///
    /// Fails if the deviation is not above zero, or the solid cannot be used;
    /// the message then names the face.
    pub fn mesh(&self, deviation: Option<f64>) -> Result<Mesh, Diagnostic> {
        let size = self.0.body.size;
        if let Some(own) = deviation
            && !(own > 0.0 && own.is_finite())
        {
            let text = format!("the deviation {own} m is not above zero");
            return Err(Diagnostic::error("invalid-argument", text));
        }
        let made;
        let own = match deviation {
            None => self.triangles()?,
            Some(own) => {
                made = self.meshed(own.max(1e-7 * size))?;
                &made
            }
        };
        let mesh = Mesh::new(&self.0.name, own.points.clone(), own.all.clone())?;
        if mesh.is_closed() {
            return Ok(mesh);
        }
        let text = "its triangles are not closed; the file may have edges that are almost points";
        Err(self.named(Diagnostic::error("open-solid", text)))
    }

    /// A frame on a feature that is named by a place near it. `name` is for
    /// messages.
    ///
    /// # Errors
    ///
    /// Fails if no such feature is near, with those that are nearest, or if
    /// several are equally near.
    pub fn frame(&self, name: &str, feature: &Feature) -> Result<Frame, Diagnostic> {
        Ok(features::find(self, name, feature)?.0)
    }
}
