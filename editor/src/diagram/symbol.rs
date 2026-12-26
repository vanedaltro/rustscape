//! The drawings in blocks, made for this program from simple strokes. Circuit
//! symbols follow the general forms of IEC 60617.

use std::f32::consts::{PI, TAU};

use super::{Spot, Symbol};

/// A line through these places. The middle of a block is `(0, 0)`, and one is
/// half of its shorter side.
pub type Stroke = Vec<Spot>;

/// A part of a circle between two angles.
fn arc((x, y): Spot, radius: f32, from: f32, to: f32) -> Stroke {
    let pieces = 24_u8;
    (0..=pieces)
        .map(|number| from + (to - from) * f32::from(number) / f32::from(pieces))
        .map(|angle| (x + radius * angle.cos(), y + radius * angle.sin()))
        .collect()
}

fn frame(left: f32, top: f32, right: f32, bottom: f32) -> Stroke {
    vec![(left, top), (right, top), (right, bottom), (left, bottom), (left, top)]
}

/// The strokes of a symbol.
pub fn strokes(symbol: Symbol) -> Vec<Stroke> {
    match symbol {
        Symbol::Battery => vec![
            arc((0.0, 0.0), 0.62, 0.0, TAU),
            vec![(-0.16, -0.3), (0.16, -0.3)],
            vec![(0.0, -0.46), (0.0, -0.14)],
            vec![(-0.16, 0.3), (0.16, 0.3)],
            vec![(0.0, -1.0), (0.0, -0.62)],
            vec![(0.0, 0.62), (0.0, 1.0)],
        ],
        Symbol::Resistor => vec![
            frame(-1.1, -0.38, 1.1, 0.38),
            vec![(-2.0, 0.0), (-1.1, 0.0)],
            vec![(1.1, 0.0), (2.0, 0.0)],
        ],
        Symbol::Inductor => {
            let mut all = vec![vec![(-2.0, 0.0), (-1.2, 0.0)], vec![(1.2, 0.0), (2.0, 0.0)]];
            all.extend([-0.9, -0.3, 0.3, 0.9].map(|x| arc((x, 0.0), 0.3, PI, TAU)));
            all
        }
        Symbol::Machine => vec![
            arc((0.0, 0.0), 0.6, 0.0, TAU),
            vec![(-0.26, 0.26), (-0.26, -0.26), (0.0, 0.06), (0.26, -0.26), (0.26, 0.26)],
            vec![(-1.0, -0.5), (-0.33, -0.5)],
            vec![(-1.0, 0.5), (-0.33, 0.5)],
            vec![(0.33, -0.5), (1.0, -0.5)],
            vec![(0.33, 0.5), (1.0, 0.5)],
        ],
        Symbol::Inertia => vec![
            frame(-0.28, -0.7, 0.28, 0.7),
            vec![(-1.17, 0.0), (-0.28, 0.0)],
            vec![(0.28, 0.0), (1.17, 0.0)],
        ],
        Symbol::Damper => vec![
            vec![(0.45, -0.4), (-0.35, -0.4), (-0.35, 0.4), (0.45, 0.4)],
            vec![(0.1, -0.26), (0.1, 0.26)],
            vec![(-1.33, 0.0), (-0.35, 0.0)],
            vec![(0.1, 0.0), (1.33, 0.0)],
        ],
        Symbol::Ground => vec![
            vec![(0.0, -1.0), (0.0, 0.0)],
            vec![(-0.6, 0.0), (0.6, 0.0)],
            vec![(-0.38, 0.28), (0.38, 0.28)],
            vec![(-0.16, 0.56), (0.16, 0.56)],
        ],
        Symbol::Frame => {
            let mut all = vec![vec![(0.0, -1.0), (0.0, 0.0)], vec![(-0.7, 0.0), (0.7, 0.0)]];
            all.extend([-0.5, -0.1, 0.3, 0.7].map(|x| vec![(x, 0.0), (x - 0.3, 0.4)]));
            all
        }
    }
}
