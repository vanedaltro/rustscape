//! The strokes of all symbols.

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::{Stroke, Symbol};
use crate::diagram::Spot;

/// The radius of round symbols.
const ROUND: f32 = 1.4;

/// A part of a circle between two angles.
fn arc((x, y): Spot, radius: f32, from: f32, to: f32) -> Stroke {
    let pieces = 24_u8;
    (0..=pieces)
        .map(|number| from + (to - from) * f32::from(number) / f32::from(pieces))
        .map(|angle| (x + radius * angle.cos(), y + radius * angle.sin()))
        .collect()
}

fn circle(at: Spot, radius: f32) -> Stroke {
    arc(at, radius, 0.0, TAU)
}

fn frame(left: f32, top: f32, right: f32, bottom: f32) -> Stroke {
    vec![(left, top), (right, top), (right, bottom), (left, bottom), (left, top)]
}

/// The head of an arrow that ends at a place.
fn head(from: Spot, to: Spot) -> Stroke {
    let (x, y) = (to.0 - from.0, to.1 - from.1);
    let long = x.hypot(y).max(0.1);
    let (x, y) = (x / long * 0.45, y / long * 0.45);
    vec![(to.0 - x - y * 0.7, to.1 - y + x * 0.7), to, (to.0 - x + y * 0.7, to.1 - y - x * 0.7)]
}

fn arrow(from: Spot, to: Spot) -> Vec<Stroke> {
    vec![vec![from, to], head(from, to)]
}

/// One turn of a sine from one place on a level line to another.
fn wave(from: f32, to: f32, down: f32, high: f32) -> Stroke {
    let pieces = 20_u8;
    let at = |own: u8| f32::from(own) / f32::from(pieces);
    (0..=pieces)
        .map(|own| (from + (to - from) * at(own), down - high * (TAU * at(own)).sin()))
        .collect()
}

/// The axes of a small picture of a signal, and the picture.
fn plot(own: Stroke) -> Vec<Stroke> {
    vec![vec![(-1.5, -1.1), (-1.5, 1.1), (1.5, 1.1)], own]
}

fn diamond(wide: f32, high: f32) -> Stroke {
    vec![(-wide, 0.0), (0.0, -high), (wide, 0.0), (0.0, high), (-wide, 0.0)]
}

/// A plus at the left and a minus at the right.
fn signs() -> Vec<Stroke> {
    vec![
        vec![(-0.9, 0.0), (-0.3, 0.0)],
        vec![(-0.6, -0.3), (-0.6, 0.3)],
        vec![(0.3, 0.0), (0.9, 0.0)],
    ]
}

/// The long arrow through something that can be varied.
fn varied() -> Vec<Stroke> {
    arrow((-1.4, 1.5), (1.4, -1.5))
}

fn resistor() -> Stroke {
    frame(-2.2, -0.76, 2.2, 0.76)
}

fn plates() -> Vec<Stroke> {
    vec![vec![(-0.3, -1.2), (-0.3, 1.2)], vec![(0.3, -1.2), (0.3, 1.2)]]
}

fn turns() -> Vec<Stroke> {
    [-1.8, -0.6, 0.6, 1.8].map(|x| arc((x, 0.0), 0.6, PI, TAU)).to_vec()
}

fn diode() -> Vec<Stroke> {
    vec![vec![(-0.9, -1.0), (-0.9, 1.0), (0.9, 0.0), (-0.9, -1.0)], vec![(0.9, -1.0), (0.9, 1.0)]]
}

/// Two walls that come near to each other.
fn restriction() -> Vec<Stroke> {
    let wall = |up: f32| {
        let mut line = vec![(-1.4, 0.9 * up)];
        line.extend(arc((0.0, 0.9 * up), 0.7, PI, PI + PI * up));
        line.push((1.4, 0.9 * up));
        line
    };
    [1.0, -1.0].map(wall).to_vec()
}

/// Many short lines at a wall, which show that it does not move.
fn hatched(x: f32, from: f32, to: f32) -> Vec<Stroke> {
    let mut all = vec![vec![(x, from), (x, to)]];
    let mut y = from + 0.4;
    while y <= to + 0.05 {
        all.push(vec![(x, y), (x + 0.6, y - 0.5)]);
        y += 0.6;
    }
    all
}

fn joined<const N: usize>(parts: [Vec<Stroke>; N]) -> Vec<Stroke> {
    parts.into_iter().flatten().collect()
}

/// A valve with squares side by side, each with its ways.
fn positions(count: u8) -> Vec<Stroke> {
    let wide = 4.8 / f32::from(count);
    let left = |own: u8| -2.4 + wide * f32::from(own);
    let mut all: Vec<Stroke> =
        (0..count).map(|own| frame(left(own), -1.2, left(own) + wide, 1.2)).collect();
    let (first, last) = (left(0), left(count - 1));
    let (a, b) = (0.25 * wide, 0.75 * wide);
    all.extend(arrow((first + a, 0.9), (first + a, -0.9)));
    all.extend(arrow((first + b, -0.9), (first + b, 0.9)));
    all.extend(arrow((last + a, 0.9), (last + b, -0.9)));
    all.extend(arrow((last + a, -0.9), (last + b, 0.9)));
    all
}

fn sources(symbol: Symbol) -> Vec<Stroke> {
    let round = || vec![circle((0.0, 0.0), ROUND)];
    let edge = || vec![diamond(1.6, 1.5)];
    let flow = || arrow((-0.8, 0.0), (0.8, 0.0));
    match symbol {
        Symbol::Flow => joined([round(), flow()]),
        Symbol::PotentialBySignal => joined([edge(), signs()]),
        Symbol::FlowBySignal => joined([edge(), flow()]),
        Symbol::Waves => joined([round(), vec![wave(-0.8, 0.8, 0.0, 0.6)]]),
        Symbol::Pulses => {
            let line =
                [(-0.9, 0.4), (-0.4, 0.4), (-0.4, -0.5), (0.2, -0.5), (0.2, 0.4), (0.9, 0.4)];
            joined([round(), vec![line.to_vec()]])
        }
        Symbol::Meter => joined([
            round(),
            arrow((-0.6, 0.7), (0.6, -0.7)),
            vec![arc((0.0, 0.3), 1.0, 1.25 * PI, 1.75 * PI)],
        ]),
        Symbol::Cell => vec![
            vec![(-0.9, -1.2), (-0.9, 1.2)],
            vec![(-0.3, -0.6), (-0.3, 0.6)],
            vec![(0.3, -1.2), (0.3, 1.2)],
            vec![(0.9, -0.6), (0.9, 0.6)],
        ],
        Symbol::Solar => vec![
            frame(-1.8, -1.4, 1.8, 1.4),
            vec![(-0.6, -1.4), (-0.6, 1.4)],
            vec![(0.6, -1.4), (0.6, 1.4)],
            vec![(-1.8, 0.0), (1.8, 0.0)],
        ],
        _ => joined([round(), signs()]),
    }
}

fn circuits(symbol: Symbol) -> Vec<Stroke> {
    match symbol {
        Symbol::VariableResistor => joined([vec![resistor()], varied()]),
        Symbol::CurvedResistor => {
            vec![resistor(), vec![(-1.6, 1.3), (-0.9, 1.3), (0.9, -1.3), (1.6, -1.3)]]
        }
        Symbol::Fuse => vec![resistor(), vec![(-2.2, 0.0), (2.2, 0.0)]],
        Symbol::Capacitor => plates(),
        Symbol::VariableCapacitor => joined([plates(), varied()]),
        Symbol::Inductor => turns(),
        Symbol::VariableInductor => joined([turns(), varied()]),
        Symbol::Transformer => {
            let mut all = vec![vec![(-0.2, -1.4), (-0.2, 1.4)], vec![(0.2, -1.4), (0.2, 1.4)]];
            for down in [-0.9, 0.0, 0.9] {
                all.push(arc((-1.1, down), 0.45, -FRAC_PI_2, FRAC_PI_2));
                all.push(arc((1.1, down), 0.45, FRAC_PI_2, 3.0 * FRAC_PI_2));
            }
            for out in [-1.0, 1.0] {
                all.push(vec![(1.7 * out, -1.35), (1.1 * out, -1.35)]);
                all.push(vec![(1.7 * out, 1.35), (1.1 * out, 1.35)]);
            }
            all
        }
        Symbol::Diode => diode(),
        Symbol::LightDiode => {
            joined([diode(), arrow((0.0, -0.9), (0.6, -1.7)), arrow((0.7, -0.9), (1.3, -1.7))])
        }
        Symbol::PhotoDiode => {
            joined([diode(), arrow((0.6, -1.7), (0.0, -0.9)), arrow((1.3, -1.7), (0.7, -0.9))])
        }
        Symbol::ZenerDiode => {
            joined([diode(), vec![vec![(0.9, -1.0), (0.5, -1.0)], vec![(0.9, 1.0), (1.3, 1.0)]]])
        }
        Symbol::Transistor => joined([
            vec![
                vec![(-0.9, -0.9), (-0.9, 0.9)],
                vec![(-0.5, -1.2), (-0.5, 1.2)],
                vec![(-1.7, 0.0), (-0.9, 0.0)],
                vec![(-0.5, -0.8), (0.9, -0.8), (0.9, -1.5)],
                vec![(-0.5, 0.8), (0.9, 0.8), (0.9, 1.5)],
                vec![(0.9, 0.0), (1.7, 0.0)],
            ],
            arrow((0.9, 0.0), (-0.45, 0.0)),
        ]),
        Symbol::Amplifier => vec![
            vec![(-1.7, -1.5), (-1.7, 1.5), (1.7, 0.0), (-1.7, -1.5)],
            vec![(-1.4, -0.6), (-0.8, -0.6)],
            vec![(-1.4, 0.6), (-0.8, 0.6)],
            vec![(-1.1, -0.9), (-1.1, -0.3)],
        ],
        Symbol::Switch => vec![
            vec![(-2.0, 0.0), (-1.1, 0.0)],
            vec![(-1.0, 0.0), (1.0, -1.0)],
            vec![(1.1, 0.0), (2.0, 0.0)],
            circle((-1.1, 0.0), 0.12),
            circle((1.1, 0.0), 0.12),
        ],
        Symbol::Gap => vec![
            vec![(-2.0, 0.0), (-0.8, 0.0)],
            vec![(0.8, 0.0), (2.0, 0.0)],
            circle((-0.65, 0.0), 0.15),
            circle((0.65, 0.0), 0.15),
        ],
        Symbol::Converter => vec![
            frame(-1.8, -1.4, 1.8, 1.4),
            vec![(-1.8, 1.4), (1.8, -1.4)],
            vec![(-1.4, -0.9), (-0.4, -0.9)],
            vec![(-1.4, -0.6), (-0.4, -0.6)],
            wave(0.4, 1.4, 0.8, 0.3),
        ],
        Symbol::Machine => vec![
            circle((0.0, 0.0), ROUND),
            vec![(-0.6, 0.6), (-0.6, -0.6), (0.0, 0.2), (0.6, -0.6), (0.6, 0.6)],
        ],
        Symbol::Ground => vec![
            vec![(0.0, -1.2), (0.0, 1.2)],
            vec![(0.55, -0.76), (0.55, 0.76)],
            vec![(1.1, -0.32), (1.1, 0.32)],
        ],
        _ => vec![resistor()],
    }
}

#[expect(clippy::too_many_lines, reason = "a table")]
fn mechanics(symbol: Symbol) -> Vec<Stroke> {
    let round = || vec![circle((0.0, 0.0), ROUND)];
    match symbol {
        Symbol::Inertia => vec![frame(-0.6, -1.5, 0.6, 1.5)],
        Symbol::Damper => vec![
            vec![(1.1, -1.0), (-1.2, -1.0), (-1.2, 1.0), (1.1, 1.0)],
            vec![(0.3, -0.65), (0.3, 0.65)],
            vec![(0.3, 0.0), (1.2, 0.0)],
        ],
        Symbol::Spring => vec![vec![
            (-2.0, 0.0),
            (-1.5, 0.0),
            (-1.2, -0.8),
            (-0.6, 0.8),
            (0.0, -0.8),
            (0.6, 0.8),
            (1.2, -0.8),
            (1.5, 0.0),
            (2.0, 0.0),
        ]],
        Symbol::Friction => vec![
            frame(-1.2, -1.0, 1.2, 0.0),
            vec![(-1.2, 0.3), (1.2, 0.3)],
            vec![(-0.9, 0.9), (-0.5, 0.3)],
            vec![(-0.1, 0.9), (0.3, 0.3)],
            vec![(0.7, 0.9), (1.1, 0.3)],
        ],
        Symbol::Stop => vec![
            vec![(-0.6, -1.0), (-1.2, -1.0), (-1.2, 1.0), (-0.6, 1.0)],
            vec![(0.6, -1.0), (1.2, -1.0), (1.2, 1.0), (0.6, 1.0)],
            frame(-0.4, -0.4, 0.4, 0.4),
        ],
        Symbol::Frame => hatched(0.0, -1.4, 1.4),
        Symbol::FreeEnd => vec![circle((0.0, 0.0), 0.2)],
        Symbol::Gear => vec![frame(-1.1, -1.5, -0.1, 0.3), frame(0.1, -0.3, 1.1, 1.5)],
        Symbol::Planets => vec![
            circle((0.0, 0.0), 1.6),
            circle((0.0, 0.0), 0.5),
            circle((0.0, -1.05), 0.5),
            circle((0.91, 0.53), 0.5),
            circle((-0.91, 0.53), 0.5),
        ],
        Symbol::Belt => vec![
            circle((-1.6, 0.0), 0.7),
            circle((1.4, 0.0), 1.1),
            vec![(-1.7, -0.7), (1.25, -1.1)],
            vec![(-1.7, 0.7), (1.25, 1.1)],
        ],
        Symbol::Rack => vec![
            circle((0.0, -0.5), 1.0),
            circle((0.0, -0.5), 0.15),
            vec![(-2.4, 0.5), (2.4, 0.5)],
            frame(-2.4, 0.5, 2.4, 1.2),
        ],
        Symbol::Screw => vec![
            vec![(-2.0, -0.5), (2.0, -0.5)],
            vec![(-2.0, 0.5), (2.0, 0.5)],
            vec![
                (-1.6, 0.5),
                (-1.2, -0.5),
                (-0.8, 0.5),
                (-0.4, -0.5),
                (0.0, 0.5),
                (0.4, -0.5),
                (0.8, 0.5),
                (1.2, -0.5),
                (1.6, 0.5),
            ],
            frame(-0.6, -0.9, 0.6, 0.9),
        ],
        Symbol::Lever => vec![
            vec![(-2.6, -0.6), (2.6, -0.6)],
            vec![(-0.6, 1.0), (0.0, -0.6), (0.6, 1.0), (-0.6, 1.0)],
        ],
        Symbol::Wheel => {
            joined([round(), vec![circle((0.0, 0.0), 0.25), vec![(-1.4, 1.4), (1.4, 1.4)]]])
        }
        Symbol::Clutch => vec![
            vec![(-0.9, 0.0), (-0.2, 0.0)],
            vec![(-0.2, -1.1), (-0.2, 1.1)],
            vec![(0.2, -1.1), (0.2, 1.1)],
            vec![(0.2, 0.0), (0.9, 0.0)],
        ],
        Symbol::Brake => vec![
            vec![(-0.9, 0.0), (0.0, 0.0)],
            vec![(0.0, -1.1), (0.0, 1.1)],
            frame(-0.6, -1.1, -0.2, -0.5),
            frame(0.2, -1.1, 0.6, -0.5),
            vec![(0.6, -0.8), (0.9, -0.8), (0.9, 0.0)],
        ],
        Symbol::Bearing => {
            let mut all = round();
            all.push(circle((0.0, 0.0), 0.6));
            for number in 0_u8..6 {
                let angle = TAU * f32::from(number) / 6.0;
                all.push(circle((angle.cos(), angle.sin()), 0.35));
            }
            all
        }
        Symbol::Freewheel => joined([
            round(),
            vec![arc((0.0, 0.0), 0.8, -PI, 0.3), head((0.95, -0.35), (0.75, 0.25))],
        ]),
        Symbol::Fan => {
            let blade = |turn: f32| {
                let at = |angle: f32, far: f32| (far * angle.cos(), far * angle.sin());
                vec![
                    (0.0, 0.0),
                    at(turn, 0.7),
                    at(turn + 0.35, 1.2),
                    at(turn + 0.8, 1.0),
                    (0.0, 0.0),
                ]
            };
            joined([round(), [0.0, TAU / 3.0, 2.0 * TAU / 3.0].map(blade).to_vec()])
        }
        Symbol::Vehicle => vec![
            vec![
                (-2.4, 0.7),
                (-2.4, -0.1),
                (-1.5, -0.2),
                (-0.9, -1.0),
                (0.7, -1.0),
                (1.4, -0.2),
                (2.4, 0.0),
                (2.4, 0.7),
                (-2.4, 0.7),
            ],
            circle((-1.3, 0.8), 0.45),
            circle((1.3, 0.8), 0.45),
        ],
        _ => vec![frame(-0.9, -1.1, 0.9, 1.1), circle((0.0, 0.0), 0.12)],
    }
}

fn heat(symbol: Symbol) -> Vec<Stroke> {
    let flow = |from: f32, to: f32, down: f32| {
        let mut line = wave(from, to - 0.3, down, 0.25);
        line.push((to, down));
        vec![line, head((to - 0.5, down), (to, down))]
    };
    match symbol {
        Symbol::Conduction => joined([
            vec![frame(-0.9, -1.1, 0.9, 1.1)],
            arrow((-0.6, 0.0), (0.6, 0.0)),
            arrow((-0.6, -0.6), (0.6, -0.6)),
            arrow((-0.6, 0.6), (0.6, 0.6)),
        ]),
        Symbol::Convection => joined([
            vec![vec![(-1.5, -1.0), (-1.5, 1.0)]],
            flow(-1.2, 1.5, -0.6),
            flow(-1.2, 1.5, 0.0),
            flow(-1.2, 1.5, 0.6),
        ]),
        Symbol::Radiation => joined([
            vec![vec![(-1.5, -1.0), (-1.5, 1.0)], vec![(1.5, -1.0), (1.5, 1.0)]],
            flow(-1.2, 1.2, -0.4),
            flow(-1.2, 1.2, 0.4),
        ]),
        Symbol::Insulator => joined([hatched(0.0, -1.2, 1.2), vec![vec![(0.6, -1.2), (0.6, 1.2)]]]),
        // A thermometer in a body.
        _ => vec![
            frame(-0.9, -1.1, 0.9, 1.1),
            circle((0.0, 0.5), 0.3),
            vec![(-0.15, 0.25), (-0.15, -0.8), (0.15, -0.8), (0.15, 0.25)],
        ],
    }
}

fn fluids(symbol: Symbol) -> Vec<Stroke> {
    let round = || vec![circle((0.0, 0.0), ROUND)];
    match symbol {
        Symbol::Pipe => vec![frame(-2.0, -0.5, 2.0, 0.5), vec![(-1.2, 0.0), (1.2, 0.0)]],
        Symbol::Restriction => restriction(),
        Symbol::VariableRestriction => joined([restriction(), varied()]),
        Symbol::CheckValve => vec![
            vec![(-1.2, 0.0), (-0.7, 0.0)],
            vec![(-0.1, -0.8), (-0.8, 0.0), (-0.1, 0.8)],
            circle((-0.1, 0.0), 0.45),
            vec![(0.35, 0.0), (1.2, 0.0)],
        ],
        Symbol::ReliefValve => joined([
            vec![
                frame(-1.3, -1.3, 1.3, 1.3),
                vec![(0.0, -1.3), (0.3, -1.5), (-0.3, -1.7), (0.3, -1.9)],
            ],
            arrow((-1.3, 0.5), (1.2, 0.5)),
        ]),
        Symbol::TwoPositions => positions(2),
        Symbol::ThreePositions => positions(3),
        Symbol::Tank => vec![
            vec![(-1.3, -1.3), (-1.3, 1.3), (1.3, 1.3), (1.3, -1.3)],
            vec![(-1.3, -0.4), (1.3, -0.4)],
            vec![(-0.4, 0.0), (0.4, 0.0)],
        ],
        Symbol::Chamber => {
            let mut line = arc((0.6, 0.0), 1.3, -FRAC_PI_2, FRAC_PI_2);
            line.extend(arc((-0.6, 0.0), 1.3, FRAC_PI_2, 3.0 * FRAC_PI_2));
            line.push((0.6, -1.3));
            // The lines from the ports end at the sides of a round box.
            vec![line.into_iter().map(|(x, y)| (x * 1.3 / 1.9, y)).collect()]
        }
        Symbol::Accumulator => {
            let mut line = arc((0.0, -0.4), 0.9, PI, TAU);
            line.extend(arc((0.0, 0.4), 0.9, 0.0, PI));
            line.push((-0.9, -0.4));
            vec![
                line,
                vec![(-0.9, 0.0), (0.9, 0.0)],
                vec![(-1.3, 0.0), (-0.9, 0.0)],
                vec![(-0.3, -0.7), (0.3, -0.7), (0.0, -0.3), (-0.3, -0.7)],
            ]
        }
        Symbol::Cap => vec![vec![(0.2, -0.9), (0.2, 0.9)], vec![(-0.2, 0.0), (0.2, 0.0)]],
        Symbol::Cylinder => vec![
            frame(-2.4, -1.0, 1.2, 1.0),
            vec![(-0.6, -1.0), (-0.6, 1.0)],
            vec![(-0.3, -1.0), (-0.3, 1.0)],
            vec![(-0.3, -0.2), (2.6, -0.2), (2.6, 0.2), (-0.3, 0.2)],
        ],
        Symbol::Pump => {
            joined([round(), vec![vec![(0.6, -0.5), (1.35, 0.0), (0.6, 0.5), (0.6, -0.5)]]])
        }
        Symbol::Motor => joined([round(), vec![vec![(-1.35, -0.5), (-0.6, 0.0), (-1.35, 0.5)]]]),
        Symbol::Exchanger => vec![
            frame(-1.8, -1.4, 1.8, 1.4),
            vec![
                (-1.8, 0.0),
                (-1.2, 0.0),
                (-0.8, -0.9),
                (0.0, 0.9),
                (0.8, -0.9),
                (1.2, 0.0),
                (1.8, 0.0),
            ],
        ],
        Symbol::Filter => vec![
            diamond(1.6, 1.5),
            vec![(0.0, -1.5), (0.0, -0.9)],
            vec![(0.0, -0.3), (0.0, 0.3)],
            vec![(0.0, 0.9), (0.0, 1.5)],
        ],
        _ => {
            let mut line = arc((0.0, 0.5), 0.9, -0.25 * PI, 1.25 * PI);
            line.insert(0, (0.0, -1.4));
            line.push((0.0, -1.4));
            vec![line]
        }
    }
}

#[expect(clippy::too_many_lines, reason = "a table")]
fn signals(symbol: Symbol) -> Vec<Stroke> {
    /// A curve over 21 places from the left to the right.
    fn curve(own: impl Fn(f32) -> f32) -> Vec<Stroke> {
        plot((0_u8..=20).map(|x| f32::from(x) / 20.0).map(|x| (3.0 * x - 1.5, own(x))).collect())
    }
    let cross = || vec![vec![(-1.6, 0.0), (1.6, 0.0)], vec![(0.0, -1.2), (0.0, 1.2)]];
    match symbol {
        Symbol::Gain => vec![vec![(-1.4, -1.3), (-1.4, 1.3), (1.6, 0.0), (-1.4, -1.3)]],
        Symbol::Integral => {
            let mut line = arc((0.5, -0.9), 0.4, -0.1, -PI);
            line.extend(arc((-0.3, 0.9), 0.4, 0.0, PI - 0.1));
            vec![line]
        }
        Symbol::Rate => vec![
            vec![(-1.1, 0.0), (1.1, 0.0)],
            circle((-0.2, -0.6), 0.3),
            vec![(0.1, -1.4), (0.1, -0.3)],
            vec![(-0.2, 0.3), (-0.2, 1.1), (0.2, 1.1)],
            vec![(-0.5, 0.6), (0.2, 0.6)],
        ],
        Symbol::Lag => curve(|x| 1.1 - 1.9 * (1.0 - (-4.0 * x).exp())),
        Symbol::Swing => curve(|x| 1.1 - 1.4 * (1.0 - (-3.0 * x).exp() * (14.0 * x).cos())),
        Symbol::Fraction => vec![
            vec![(-1.6, 0.0), (1.6, 0.0)],
            vec![(0.0, -1.2), (0.0, -0.4)],
            vec![(-0.9, 0.9), (-0.8, 0.5), (-0.4, 0.5), (-0.3, 0.9), (-0.7, 1.2), (-0.9, 0.9)],
            vec![(0.2, 0.85), (0.8, 0.85)],
            vec![(0.5, 0.55), (0.5, 1.15)],
        ],
        Symbol::Delay => {
            let first = vec![(-1.5, 0.8), (-0.9, 0.8), (-0.9, -0.8), (0.0, -0.8)];
            let mut all = plot(first);
            all.push(vec![(0.0, 0.8), (0.4, 0.8), (0.4, -0.8), (1.4, -0.8)]);
            all
        }
        Symbol::Stairs => plot(vec![
            (-1.5, 0.7),
            (-0.8, 0.7),
            (-0.8, 0.0),
            (0.0, 0.0),
            (0.0, -0.6),
            (0.8, -0.6),
            (0.8, -1.0),
            (1.5, -1.0),
        ]),
        Symbol::Constant => plot(vec![(-1.5, -0.4), (1.5, -0.4)]),
        Symbol::Step => plot(vec![(-1.5, 0.8), (-0.3, 0.8), (-0.3, -0.7), (1.5, -0.7)]),
        Symbol::Ramp => plot(vec![(-1.5, 0.8), (-0.8, 0.8), (1.0, -0.8), (1.5, -0.8)]),
        Symbol::Sine => plot(wave(-1.5, 1.5, 0.0, 0.9)),
        Symbol::PulseTrain => plot(vec![
            (-1.5, 0.7),
            (-1.1, 0.7),
            (-1.1, -0.7),
            (-0.4, -0.7),
            (-0.4, 0.7),
            (0.3, 0.7),
            (0.3, -0.7),
            (1.0, -0.7),
            (1.0, 0.7),
            (1.5, 0.7),
        ]),
        Symbol::Noise => plot(vec![
            (-1.5, 0.1),
            (-1.2, -0.6),
            (-1.0, 0.5),
            (-0.7, -0.2),
            (-0.5, -0.9),
            (-0.2, 0.7),
            (0.1, -0.4),
            (0.3, 0.3),
            (0.6, -0.8),
            (0.9, 0.6),
            (1.2, -0.3),
            (1.5, 0.2),
        ]),
        Symbol::Clock => vec![circle((0.0, 0.0), 1.4), vec![(0.0, -0.9), (0.0, 0.0), (0.6, 0.4)]],
        Symbol::Table => vec![
            frame(-1.5, -1.1, 1.5, 1.1),
            vec![(-1.5, -0.4), (1.5, -0.4)],
            vec![(-1.5, 0.35), (1.5, 0.35)],
            vec![(-0.5, -1.1), (-0.5, 1.1)],
            vec![(0.5, -1.1), (0.5, 1.1)],
        ],
        Symbol::Chooser => vec![
            vec![(-1.6, -0.9), (-0.8, -0.9)],
            vec![(-1.6, 0.9), (-0.8, 0.9)],
            vec![(-0.7, -0.8), (0.8, 0.0), (1.6, 0.0)],
        ],
        Symbol::Saturation => {
            joined([cross(), vec![vec![(-1.5, 0.9), (-0.7, 0.9), (0.7, -0.9), (1.5, -0.9)]]])
        }
        Symbol::DeadZone => {
            joined([cross(), vec![vec![(-1.5, 0.9), (-0.6, 0.0), (0.6, 0.0), (1.5, -0.9)]]])
        }
        Symbol::Hysteresis => joined([
            cross(),
            vec![
                vec![(-1.5, 0.8), (0.6, 0.8), (0.6, -0.8), (1.5, -0.8)],
                vec![(0.6, -0.8), (-0.6, -0.8), (-0.6, 0.8)],
            ],
        ]),
        _ => curve(|x| 0.8 - 1.7 * x * x),
    }
}

/// The strokes of a symbol, before it is turned. The lines from the ports to it
/// are the matter of [`leads`](super::leads).
pub fn strokes(symbol: Symbol) -> Vec<Stroke> {
    use Symbol as S;
    match symbol {
        S::Potential
        | S::Flow
        | S::PotentialBySignal
        | S::FlowBySignal
        | S::Waves
        | S::Pulses
        | S::Cell
        | S::Solar
        | S::Meter => sources(symbol),
        S::Resistor
        | S::VariableResistor
        | S::CurvedResistor
        | S::Capacitor
        | S::VariableCapacitor
        | S::Inductor
        | S::VariableInductor
        | S::Transformer
        | S::Diode
        | S::LightDiode
        | S::PhotoDiode
        | S::ZenerDiode
        | S::Transistor
        | S::Amplifier
        | S::Switch
        | S::Fuse
        | S::Converter
        | S::Machine
        | S::Ground
        | S::Gap => circuits(symbol),
        S::Inertia
        | S::Mass
        | S::Damper
        | S::Spring
        | S::Friction
        | S::Stop
        | S::Frame
        | S::FreeEnd
        | S::Gear
        | S::Planets
        | S::Belt
        | S::Rack
        | S::Screw
        | S::Lever
        | S::Wheel
        | S::Clutch
        | S::Brake
        | S::Bearing
        | S::Freewheel
        | S::Fan
        | S::Vehicle => mechanics(symbol),
        S::Conduction | S::Convection | S::Radiation | S::Warmth | S::Insulator => heat(symbol),
        S::Pipe
        | S::Restriction
        | S::VariableRestriction
        | S::CheckValve
        | S::ReliefValve
        | S::TwoPositions
        | S::ThreePositions
        | S::Tank
        | S::Chamber
        | S::Accumulator
        | S::Cap
        | S::Cylinder
        | S::Pump
        | S::Motor
        | S::Exchanger
        | S::Filter
        | S::Drop => fluids(symbol),
        _ => signals(symbol),
    }
}
