//! What pictures show of the water: its surface, and the lines in it.

use rustscape_ir::{Strand, SurfaceWave, WaterSurface};
use rustscape_waves::{Wave, wave_number};

use crate::assembled::Assembled;
use crate::water::{Water, Wet};

/// The colour of lines: that of rope, which is seen on light and dark ground.
const ROPE: [f64; 4] = [0.72, 0.58, 0.32, 1.0];
/// The most points between the ends of a line that a picture needs.
const MOST: usize = 40;

/// The waves as the forces on bodies have them. Without waves, water that presses on
/// a body has a level surface.
pub fn water(own: &Assembled) -> Option<WaterSurface> {
    let Some((_, waves)) = own.mechanism.sea() else {
        let presses = |own: &Wet| matches!(own.water, Water::Pressure(_));
        return own.mechanism.waters.iter().any(presses).then(WaterSurface::default);
    };
    let sea = &waves.sea;
    let wave = |own: &Wave| {
        let number = wave_number(own.frequency, sea.depth, sea.gravity);
        let (sine, cosine) = libm::sincos(own.direction);
        SurfaceWave {
            frequency: own.frequency,
            amplitude: own.amplitude,
            phase: own.phase,
            number: [number * cosine, number * sine],
        }
    };
    Some(WaterSurface { waves: sea.waves.iter().map(wave).collect(), soft_start: sea.soft_start })
}

/// All mooring lines. Of one with many pieces, points at equal distances are enough.
pub fn strands(own: &Assembled) -> Vec<Strand> {
    let lines = own.mechanism.waters.iter().zip(&own.streams).filter_map(|(wet, stream)| {
        let Water::Line(line) = &wet.water else { return None };
        // The states have numbers from one, and the ends have none.
        let inner = stream.hung.as_deref()?.start().len() / 6;
        let step = inner.div_ceil(MOST).max(1);
        let names = |k: usize| ["x", "y", "z"].map(|axis| format!("{}.{axis}{k}", wet.name));
        Some(Strand {
            name: wet.name.clone(),
            diameter: line.diameter(),
            color: ROPE,
            ends: line.ends.map(|(body, point)| (body.0, point)),
            between: (1..=inner).skip(step / 2).step_by(step).map(names).collect(),
        })
    });
    lines.collect()
}
