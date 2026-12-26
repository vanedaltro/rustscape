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
        own.into_iter().map(|name| format!("{}.{name}", self.path)).collect()
    }
}
