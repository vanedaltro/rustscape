//! The drawings in blocks, made for this program from simple strokes. Circuit
//! symbols follow the general forms of IEC 60617.

use std::f32::consts::{PI, TAU};

use super::Spot;

/// What is drawn in a block. The ports of all of them are at the left and the
/// right, as the engine gives them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    Battery,
    Resistor,
    Inductor,
    Machine,
    Inertia,
    Damper,
    Ground,
    Frame,
}

impl Symbol {
    /// The symbol of a component of the library, by its full name.
    pub fn of(component: &str) -> Option<Self> {
        Some(match component.strip_prefix("foundation.")? {
            "electrical.sources.dc_voltage" => Self::Battery,
            "electrical.elements.resistor" => Self::Resistor,
            "electrical.elements.inductor" => Self::Inductor,
            "electrical.elements.rotational_converter" => Self::Machine,
            "electrical.elements.reference" => Self::Ground,
            "mechanical.rotational.inertia" => Self::Inertia,
            "mechanical.rotational.damper" => Self::Damper,
            "mechanical.rotational.reference" => Self::Frame,
            _ => return None,
        })
    }

    /// The steps from the left to the right, before it is turned.
    pub fn width(self) -> i32 {
        if matches!(self, Self::Ground | Self::Frame) { 4 } else { 8 }
    }
}

/// A line through these places, in steps of the grid. The middle of the block
/// is `(0, 0)`.
pub type Stroke = Vec<Spot>;

/// Turns a stroke clockwise by some quarters.
pub fn turned(stroke: Stroke, quarters: u8) -> Stroke {
    let turn = |(x, y): Spot| match quarters {
        1 => (-y, x),
        2 => (-x, -y),
        3 => (y, -x),
        _ => (x, y),
    };
    stroke.into_iter().map(turn).collect()
}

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

/// The strokes of a symbol, before it is turned.
pub fn strokes(symbol: Symbol) -> Vec<Stroke> {
    match symbol {
        Symbol::Battery => vec![
            arc((0.0, 0.0), 1.25, 0.0, TAU),
            vec![(-0.9, 0.0), (-0.3, 0.0)],
            vec![(-0.6, -0.3), (-0.6, 0.3)],
            vec![(0.6, -0.3), (0.6, 0.3)],
            vec![(-4.0, 0.0), (-1.25, 0.0)],
            vec![(1.25, 0.0), (4.0, 0.0)],
        ],
        Symbol::Resistor => vec![
            frame(-2.2, -0.76, 2.2, 0.76),
            vec![(-4.0, 0.0), (-2.2, 0.0)],
            vec![(2.2, 0.0), (4.0, 0.0)],
        ],
        Symbol::Inductor => {
            let mut all = vec![vec![(-4.0, 0.0), (-2.4, 0.0)], vec![(2.4, 0.0), (4.0, 0.0)]];
            all.extend([-1.8, -0.6, 0.6, 1.8].map(|x| arc((x, 0.0), 0.6, PI, TAU)));
            all
        }
        // Three of its ports are at the right, two steps from each other.
        Symbol::Machine => vec![
            arc((0.0, 0.0), 1.9, 0.0, TAU),
            vec![(-0.8, 0.8), (-0.8, -0.8), (0.0, 0.2), (0.8, -0.8), (0.8, 0.8)],
            vec![(-4.0, 0.0), (-1.9, 0.0)],
            vec![(1.3, -1.39), (1.3, -2.0), (4.0, -2.0)],
            vec![(1.9, 0.0), (4.0, 0.0)],
            vec![(1.3, 1.39), (1.3, 2.0), (4.0, 2.0)],
        ],
        Symbol::Inertia => vec![
            frame(-0.6, -1.5, 0.6, 1.5),
            vec![(-4.0, 0.0), (-0.6, 0.0)],
            vec![(0.6, 0.0), (4.0, 0.0)],
        ],
        Symbol::Damper => vec![
            vec![(1.1, -1.0), (-0.9, -1.0), (-0.9, 1.0), (1.1, 1.0)],
            vec![(0.3, -0.65), (0.3, 0.65)],
            vec![(-4.0, 0.0), (-0.9, 0.0)],
            vec![(0.3, 0.0), (4.0, 0.0)],
        ],
        Symbol::Ground => vec![
            vec![(-2.0, 0.0), (0.0, 0.0)],
            vec![(0.0, -1.2), (0.0, 1.2)],
            vec![(0.55, -0.76), (0.55, 0.76)],
            vec![(1.1, -0.32), (1.1, 0.32)],
        ],
        Symbol::Frame => {
            let mut all = vec![vec![(-2.0, 0.0), (0.0, 0.0)], vec![(0.0, -1.4), (0.0, 1.4)]];
            all.extend([-0.6, 0.2, 1.0].map(|y| vec![(0.0, y), (0.8, y - 0.6)]));
            all
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strokes_turn_clockwise() {
        // From the left to the top, and on to the right.
        let turned = |quarters| turned(vec![(-1.0, 0.5)], quarters)[0];
        assert_eq!([turned(0), turned(1)], [(-1.0, 0.5), (-0.5, -1.0)]);
        assert_eq!([turned(2), turned(3)], [(1.0, -0.5), (0.5, 1.0)]);
    }
}
