//! What a model looks like, for pictures of its motion.

use std::fmt;
use std::panic::{RefUnwindSafe, UnwindSafe};
use std::sync::Arc;

use crate::Diagnostic;

/// Triangles of one colour that move together.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Facets {
    /// Red, green, blue and how opaque it is, each from 0 to 1.
    pub color: [f64; 4],
    /// Places in m in the axes of the body.
    pub points: Vec<[f64; 3]>,
    /// The direction outwards at each point.
    pub normals: Vec<[f64; 3]>,
    /// Which points make a triangle, anticlockwise as seen from outside.
    pub triangles: Vec<[usize; 3]>,
    /// Whether it stands for something without an end, such as a plane, and
    /// says nothing about the size of the scene.
    pub endless: bool,
}

/// Something that moves without changing its form.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Figure {
    /// Its name in the component.
    pub name: String,
    /// Its surface.
    pub facets: Vec<Facets>,
}

/// Where a body is and how it is turned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    /// The place of its origin in m, with z upwards.
    pub position: [f64; 3],
    /// A unit quaternion with the real part first.
    pub turn: [f64; 4],
}

/// One wave of a [`WaterSurface`]. At a time `t` and a place `x`, `y` it has the height
/// `amplitude * cos(frequency * t - number[0] * x - number[1] * y + phase)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfaceWave {
    /// In rad/s.
    pub frequency: f64,
    /// In m.
    pub amplitude: f64,
    /// In rad.
    pub phase: f64,
    /// By how many rad the wave is late for each metre along x and along y.
    pub number: [f64; 2],
}

/// The surface of the water around the bodies. At rest it is the plane `z = 0`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WaterSurface {
    /// Their heights add up.
    pub waves: Vec<SurfaceWave>,
    /// For how many seconds from the time zero the waves grow, by the factor
    /// `(1 - cos(pi * t / soft_start)) / 2`. They have their full height after that,
    /// or always if this is zero.
    pub soft_start: f64,
}

/// A line that bends, such as the chain of a mooring.
#[derive(Debug, Clone, PartialEq)]
pub struct Strand {
    /// Its name in the component.
    pub name: String,
    /// Its thickness in m.
    pub diameter: f64,
    /// Red, green, blue and how opaque it is, each from 0 to 1.
    pub color: [f64; 4],
    /// Where it begins and ends: the place of a body in the list of
    /// [`Scenery::figures`], and a point in m in the axes of that body.
    pub ends: [(usize, [f64; 3]); 2],
    /// The names in the component of the variables with the places of some points
    /// between the ends, in this order: x, y and z of each.
    pub between: Vec<[String; 3]>,
}

/// How a component can be drawn.
pub trait Scenery: fmt::Debug + Send + Sync + UnwindSafe + RefUnwindSafe {
    /// The names in the component of the variables that decide where bodies are.
    fn needed(&self) -> Vec<String>;

    /// Where all bodies are for values of these variables in SI units.
    ///
    /// # Errors
    ///
    /// Fails if a value is not usable.
    fn poses(&self, values: &[f64]) -> Result<Vec<Pose>, Diagnostic>;

    /// What the bodies look like, in the same order. Something endless is drawn
    /// to a distance of `far` in m.
    fn figures(&self, far: f64) -> Vec<Figure>;

    /// The surface of the water, if there is any.
    fn water(&self) -> Option<WaterSurface> {
        None
    }

    /// Lines that bend.
    fn strands(&self) -> Vec<Strand> {
        Vec::new()
    }

    /// How many triangles [`figures`](Self::figures) has. Large drawings should
    /// know this without making them.
    fn triangles(&self) -> usize {
        let figures = self.figures(1.0);
        figures.iter().flat_map(|own| &own.facets).map(|own| own.triangles.len()).sum()
    }
}

/// The drawing of a part of a model.
///
/// It has no influence on the equations. It is not kept when a model is
/// written to a file, and comparisons of models look only at where scenes are.
#[derive(Debug, Clone)]
pub struct Scene {
    /// The part, such as `cell.robot`; empty for the model itself.
    pub path: String,
    /// How it can be drawn.
    pub scenery: Arc<dyn Scenery>,
}

impl PartialEq for Scene {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

impl Scene {
    /// The names in the model of the variables that decide where bodies are.
    #[must_use]
    pub fn needed(&self) -> Vec<String> {
        let own = self.scenery.needed();
        if self.path.is_empty() {
            return own;
        }
        own.into_iter().map(|name| self.named(&name)).collect()
    }

    /// The lines that bend, with the names that they and their variables have in the
    /// model. The bodies at their ends are still those of [`Scenery::figures`].
    #[must_use]
    pub fn strands(&self) -> Vec<Strand> {
        let named = |own: Strand| Strand {
            name: self.named(&own.name),
            between: own.between.iter().map(|own| own.each_ref().map(|k| self.named(k))).collect(),
            ..own
        };
        self.scenery.strands().into_iter().map(named).collect()
    }

    fn named(&self, own: &str) -> String {
        if self.path.is_empty() { own.to_owned() } else { format!("{}.{own}", self.path) }
    }
}
