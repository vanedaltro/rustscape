//! The water and the lines in it, for all programs that draw a motion.

use serde_json::{Value, json};

use super::{Simulation, doubles, singles};
use crate::{Scene, Strand, SurfaceWave};

/// Whether mechanisms can have water. Without it, no page has code for it.
const HAS_WATER: bool = cfg!(feature = "water");

/// The lines of all mechanisms whose points a run knows. Their names, and the places
/// of their bodies in the list of all, are those in the whole model.
pub fn strands(scenes: &[Scene], knows: impl Fn(&str) -> bool) -> Vec<Strand> {
    let (mut all, mut before) = (Vec::new(), 0);
    if !HAS_WATER {
        return all;
    }
    for scene in scenes {
        for mut own in scene.strands() {
            for end in &mut own.ends {
                end.0 += before;
            }
            if own.between.iter().flatten().all(|own| knows(own)) {
                all.push(own);
            }
        }
        before += scene.scenery.figures(1.0).len();
    }
    all
}

/// The names of the variables with all their points, in their order.
pub fn needed(strands: &[Strand]) -> impl Iterator<Item = &String> {
    strands.iter().flat_map(|own| &own.between).flatten()
}

/// Adds the water of the first mechanism that has any, and the lines.
pub fn add(data: &mut Value, scenes: &[Scene], strands: &[Strand]) {
    if !HAS_WATER {
        return;
    }
    if let Some(own) = scenes.iter().find_map(|own| own.scenery.water()) {
        let numbers = |own: &SurfaceWave| {
            let [x, y] = own.number;
            [own.frequency, own.amplitude, own.phase, x, y]
        };
        let waves: Vec<f64> = own.waves.iter().flat_map(numbers).collect();
        data["sea"] = json!({ "waves": doubles(&waves), "soft_start": own.soft_start });
    }
    if !strands.is_empty() {
        let one = |own: &Strand| {
            json!({
                "name": own.name, "diameter": own.diameter, "color": own.color,
                "ends": own.ends, "between": own.between.len()
            })
        };
        data["strands"] = strands.iter().map(one).collect();
    }
}

impl Simulation {
    /// Where the points of these lines are now.
    pub(super) fn bends_now(&self, strands: &[Strand]) -> String {
        singles(needed(strands).map(|name| self.run.value(name).unwrap_or(0.0)))
    }
}
