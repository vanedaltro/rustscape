//! The sea around the bodies, and the lines in it.
//!
//! The engine gives the waves that push the bodies, and their heights are summed here
//! for the time that is shown. So the surface needs no data for each moment, and it is
//! right also between two of them.

use rustscape_canvas::{Canvas, Fill};
use serde::Deserialize;

use super::scene::{Facets, Pose, Scene, Vector, cross, dot, minus, plus};
use super::solid::{Camera, Eye, unit};

/// How many squares the drawn part of the sea has along each side.
const SQUARES: usize = 64;
/// The corners along each side.
const ROW: usize = SQUARES + 1;
/// Red, green, blue and opacity.
const COLOR: [f32; 4] = [0.08, 0.42, 0.62, 0.5];
/// How many sides a line has.
const SIDES: usize = 6;

/// The waves of the sea in a mechanism.
#[derive(Clone, Debug, Default)]
pub struct Sea {
    /// Their frequency, amplitude, phase, and wave number along x and along y.
    pub waves: Vec<[f64; 5]>,
    /// For how many seconds they grow.
    pub soft_start: f64,
}

/// A line between two bodies.
#[derive(Clone, Debug, Deserialize)]
pub struct Strand {
    diameter: f32,
    color: [f32; 4],
    /// The numbers of both bodies, with a place on each.
    pub ends: [(usize, Vector); 2],
    /// How many points it has between the ends.
    pub between: usize,
}

/// A square grid on the plane of the sea at rest.
struct Grid {
    low: [f64; 2],
    step: f64,
}

/// A size for the picture, which needs half the digits.
#[expect(clippy::cast_possible_truncation, reason = "a place in a picture")]
const fn small(own: f64) -> f32 {
    own as f32
}

/// The number of a corner.
#[expect(clippy::cast_precision_loss, reason = "a small count")]
const fn count(own: usize) -> f64 {
    own as f64
}

impl Sea {
    /// The height of the surface at a place.
    #[cfg(test)]
    pub fn height(&self, time: f64, place: [f64; 2]) -> f64 {
        self.heights(time, &Grid { low: place, step: 1.0 })[0]
    }

    /// How high the water is at all corners of a grid, line after line.
    fn heights(&self, time: f64, grid: &Grid) -> Vec<f64> {
        let grown = if time >= self.soft_start {
            1.0
        } else {
            0.5 - 0.5 * (std::f64::consts::PI * time.max(0.0) / self.soft_start).cos()
        };
        let mut all = vec![0.0; ROW * ROW];
        for [frequency, amplitude, phase, x, y] in &self.waves {
            let start = frequency * time + phase - x * grid.low[0] - y * grid.low[1];
            // The cosine of a sum needs only one of these for each line and column.
            let along: [(f64, f64); ROW] =
                std::array::from_fn(|k| (start - x * grid.step * count(k)).sin_cos());
            for (line, heights) in all.as_chunks_mut::<ROW>().0.iter_mut().enumerate() {
                let (sine, cosine) = (y * grid.step * count(line)).sin_cos();
                let (sine, cosine) = (grown * amplitude * sine, grown * amplitude * cosine);
                for (own, (s, c)) in heights.iter_mut().zip(along) {
                    *own += cosine * c + sine * s;
                }
            }
        }
        all
    }
}

/// How bright the water is. Its slopes count three times, or nobody would see long
/// waves.
fn light(slope: [f32; 2]) -> f32 {
    const SUN: Vector = [0.390, -0.488, 0.781];
    let normal = unit([-3.0 * slope[0], -3.0 * slope[1], 1.0]);
    0.65 + 0.4 * dot(normal, SUN).max(0.0)
}

/// Numbers of squares, with those near a place first.
fn sorted(from: f64) -> Vec<usize> {
    let mut all: Vec<usize> = (0..SQUARES).collect();
    let far = |own: &usize| (count(*own) + 0.5 - from).abs();
    all.sort_by(|a, b| far(a).total_cmp(&far(b)));
    all
}

/// Draws the surface around the middle of the picture, over all bodies.
pub fn draw(scene: &Scene, time: f64, eye: &Eye, camera: &Camera, canvas: &mut Canvas) {
    let Some(sea) = &scene.sea else { return };
    let half = 1.25 * f64::from(camera.distance);
    let step = 2.0 * half / count(SQUARES);
    // Its points stay at their places when the middle moves.
    let low = [0, 1].map(|k| ((f64::from(eye.centre[k]) - half) / step).round() * step);
    let grid = Grid { low, step };
    let heights = sea.heights(time, &grid);
    let slope = |before: usize, after: usize, squares: usize| {
        small((heights[after] - heights[before]) / (step * count(squares)))
    };
    let mut corners = Vec::with_capacity(ROW * ROW);
    for line in 0..ROW {
        for k in 0..ROW {
            let at = line * ROW + k;
            let (left, right) = (k.saturating_sub(1), (k + 1).min(SQUARES));
            let (below, above) = (line.saturating_sub(1), (line + 1).min(SQUARES));
            let slopes = [
                slope(line * ROW + left, line * ROW + right, right - left),
                slope(below * ROW + k, above * ROW + k, above - below),
            ];
            let own = [low[0] + step * count(k), low[1] + step * count(line)].map(small);
            let place = [own[0], own[1], small(heights[at])];
            let away = minus(place, eye.centre);
            corners.push((eye.corner(away, light(slopes), own), away[0].hypot(away[1])));
        }
    }
    let lines = 10_f32.powf((camera.distance / 8.0).log10().round());
    // What is near comes first, and hides the waves behind it.
    let from = [0, 1].map(|k| (f64::from(eye.place[k] + eye.centre[k]) - low[k]) / step);
    let (columns, rows) = (sorted(from[0]), sorted(from[1]));
    for line in rows {
        for k in &columns {
            let at = line * ROW + k;
            for own in [[at, at + 1, at + ROW], [at + 1, at + ROW + 1, at + ROW]] {
                let own = own.map(|at| &corners[at]);
                // It has no edge: what is far away fades.
                let far = own.iter().map(|own| own.1).sum::<f32>() / 3.0 / small(half);
                let part = ((1.0 - far) / 0.4).clamp(0.0, 1.0);
                let opacity = COLOR[3] * part * part * (3.0 - 2.0 * part);
                if opacity > 0.0 {
                    let [red, green, blue, _] = COLOR;
                    let fill = Fill { color: [red, green, blue, opacity], lines };
                    eye.cut(own.map(|own| own.0), &fill, canvas);
                }
            }
        }
    }
}

impl Strand {
    /// A tube around the points of the line that is never too thin to be seen.
    fn tube(&self, points: &[Vector], least: f32) -> Facets {
        let radius = least.max(self.diameter / 2.0);
        let mut own = Facets { color: self.color, ..Facets::default() };
        let mut across: Option<Vector> = None;
        for (k, point) in points.iter().enumerate() {
            let next = points[(k + 1).min(points.len() - 1)];
            let along = unit(minus(next, points[k.saturating_sub(1)]));
            // Each ring is turned as little as possible against the one before.
            let upright = if along[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
            let start = across.unwrap_or(upright);
            let first = unit(plus(start, along, -dot(start, along)));
            let second = cross(along, first);
            across = Some(first);
            for ring in 0..SIDES {
                let (sine, cosine) =
                    small(std::f64::consts::TAU * count(ring) / count(SIDES)).sin_cos();
                let normal = plus(first.map(|x| x * cosine), second, sine);
                own.points.push(plus(*point, normal, radius));
                own.normals.push(normal);
            }
        }
        for ring in 1..points.len() {
            for side in 0..SIDES {
                let first = (ring - 1) * SIDES;
                let (a, b) = (first + side, first + (side + 1) % SIDES);
                let corners = [[a, b, a + SIDES], [b, b + SIDES, a + SIDES]];
                let whole = |k: usize| u32::try_from(k).unwrap_or(0);
                own.triangles.extend(corners.map(|own| own.map(whole)));
            }
        }
        own
    }
}

/// The tubes of all lines at a time.
pub fn tubes(scene: &Scene, time: f64, poses: &[Pose], camera: &Camera) -> Vec<Facets> {
    let lines = scene.strung(time, poses);
    let least = camera.distance / 500.0;
    scene.strands.iter().zip(lines).map(|(own, points)| own.tube(&points, least)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sea() -> Sea {
        // Deep water: the wave number is the square of the frequency over gravity.
        let wave = |frequency: f64, amplitude: f64, phase: f64, direction: f64| {
            let number = frequency * frequency / 9.81;
            let (sine, cosine) = direction.sin_cos();
            [frequency, amplitude, phase, number * cosine, number * sine]
        };
        let waves = vec![wave(0.8, 0.7, 0.3, 0.0), wave(1.1, 0.4, 2.0, 1.2)];
        Sea { waves, soft_start: 10.0 }
    }

    /// Water without bodies.
    fn with(sea: Option<Sea>) -> Scene {
        let mut own = Scene::still(Vec::new(), Vec::new());
        own.sea = sea;
        own
    }

    #[test]
    fn the_grid_has_the_heights_of_the_sum() {
        let (own, grid) = (sea(), Grid { low: [-31.0, 12.0], step: 0.7 });
        for (time, grown) in [(0.0, 0.0), (5.0, 0.5), (10.0, 1.0), (1234.5, 1.0)] {
            let heights = own.heights(time, &grid);
            for (line, k) in [(0, 0), (3, 60), (64, 64), (40, 0)] {
                let place = [grid.low[0] + 0.7 * count(k), grid.low[1] + 0.7 * count(line)];
                let one = |[w, a, phase, x, y]: &[f64; 5]| {
                    a * (w * time - x * place[0] - y * place[1] + phase).cos()
                };
                let sum: f64 = own.waves.iter().map(one).sum::<f64>() * grown;
                let found = heights[line * ROW + k];
                assert!((found - sum).abs() < 1e-9, "{found} {sum} at {time}");
            }
        }
        let always = Sea { soft_start: 0.0, ..own };
        assert!(always.heights(0.0, &grid)[0].abs() > 0.01);
    }

    #[test]
    fn the_sea_is_around_the_middle() {
        let scene = with(Some(sea()));
        let camera = Camera::around([0.0; 3], 5.0);
        let mut canvas = Canvas::new(200, 150, [0.0; 3]);
        let eye = super::super::solid::draw(&scene, 30.0, &camera, None, 5.0, &[], &mut canvas);
        draw(&scene, 30.0, &eye, &camera, &mut canvas);
        let bytes = canvas.bytes(1);
        let blue = |x: usize, y: usize| bytes[4 * (y * 200 + x)];
        assert!(blue(100, 75) > 60 && blue(100, 149) > 60 && blue(100, 0) == 0);
        // Whoever is under water sees the surface from below.
        let camera = Camera { pitch: -0.5, ..camera };
        let mut canvas = Canvas::new(200, 150, [0.0; 3]);
        let eye = super::super::solid::draw(&scene, 30.0, &camera, None, 5.0, &[], &mut canvas);
        draw(&scene, 30.0, &eye, &camera, &mut canvas);
        assert!(canvas.bytes(1)[4 * (75 * 200 + 100)] > 60);
    }

    /// Poles stand in the sea. What is above the height of the waves there looks as
    /// without water, and what is below does not.
    #[test]
    fn poles_are_wet_up_to_the_surface() {
        let places = [[0.0, 0.0], [3.0, -2.0], [-4.0, 1.0], [1.0, 5.0]];
        let pole = |[x, y]: [f64; 2]| {
            // It is turned to the one who looks.
            let (wide, high) = (0.1, 3.0);
            let side = |k: f64, z: f32| [small(x + k * wide), small(y + k * wide * 0.577), z];
            let points =
                vec![side(-1.0, -high), side(1.0, -high), side(1.0, high), side(-1.0, high)];
            let facets = Facets {
                points,
                normals: vec![[0.5, -0.866, 0.0]; 4],
                triangles: vec![[0, 1, 2], [0, 2, 3]],
                color: [0.9, 0.3, 0.1, 1.0],
                endless: false,
            };
            super::super::scene::Body { facets: vec![facets], ..Default::default() }
        };
        let still = Pose { place: [0.0; 3], turn: [0.0, 0.0, 0.0, 1.0] };
        let mut scene = Scene::still(places.map(pole).to_vec(), vec![still; 4]);
        scene.sea = Some(sea());
        let camera = Camera::around([0.0; 3], 10.0);
        let (width, height) = (900, 700);
        let mut heights = Vec::new();
        for time in [0.0, 6.0, 11.0, 14.5, 100.0] {
            let new = || Canvas::new(width, height, [0.0; 3]);
            let (mut dry, mut wet) = (new(), new());
            super::super::solid::draw(&scene, time, &camera, None, 10.0, &[], &mut dry);
            let eye = super::super::solid::draw(&scene, time, &camera, None, 10.0, &[], &mut wet);
            draw(&scene, time, &eye, &camera, &mut wet);
            let (dry, wet) = (dry.bytes(1), wet.bytes(1));
            for [x, y] in places {
                let surface = scene.sea.as_ref().unwrap().height(time, [x, y]);
                heights.push(surface);
                let is_wet = |z: f64| {
                    let [right, up] = eye.point([x, y, z].map(small)).unwrap();
                    #[expect(
                        clippy::cast_possible_truncation,
                        clippy::cast_sign_loss,
                        reason = "in the picture"
                    )]
                    let at = |part: f32, size: usize| {
                        (f32::midpoint(part, 1.0) * small(count(size))) as usize
                    };
                    let index = 4 * (at(-up, height) * width + at(right, width));
                    assert!(dry[index + 2] > 60, "no pole at {x}, {y}, {z}");
                    dry[index..index + 4] != wet[index..index + 4]
                };
                // A point of the picture is about 2 cm high here.
                let found = [0.05, -0.05].map(|by| is_wet(surface + by));
                assert_eq!(found, [false, true], "{surface} at {x}, {y} after {time} s");
            }
        }
        assert!(heights.iter().any(|own| *own > 0.4) && heights.iter().any(|own| *own < -0.4));
    }

    /// Run with `cargo test --release how_long -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement"]
    fn how_long_a_picture_takes() {
        let mut large = sea();
        large.waves = (1..=200).map(|k| [0.01 * count(k), 0.05, count(k), 0.02, 0.01]).collect();
        for (name, own) in [("none", None), ("2 waves", Some(sea())), ("200 waves", Some(large))] {
            let scene = with(own);
            let camera = Camera::around([0.0; 3], 5.0);
            let mut times: Vec<f64> = (0..41)
                .map(|k| {
                    let start = std::time::Instant::now();
                    let mut canvas = Canvas::new(1400, 800, [0.0; 3]);
                    let time = count(k);
                    let eye = super::super::solid::draw(
                        &scene,
                        time,
                        &camera,
                        None,
                        5.0,
                        &[],
                        &mut canvas,
                    );
                    draw(&scene, time, &eye, &camera, &mut canvas);
                    std::hint::black_box(canvas.bytes(2));
                    start.elapsed().as_secs_f64() * 1e3
                })
                .collect();
            times.sort_by(f64::total_cmp);
            println!("{name}: {:.1} ms", times[20]);
        }
    }

    #[test]
    fn a_tube_is_around_its_line() {
        let own = Strand { diameter: 0.2, color: [1.0; 4], ends: [(0, [0.0; 3]); 2], between: 1 };
        let points = [[0.0, 0.0, 0.0], [1.0, 0.0, -1.0], [1.0, 0.0, -9.0]];
        for (least, radius) in [(0.01, 0.1), (0.5, 0.5)] {
            let tube = own.tube(&points, least);
            assert_eq!((tube.points.len(), tube.triangles.len()), (18, 24));
            for (ring, middle) in tube.points.chunks(SIDES).zip(points) {
                for own in ring {
                    let by = minus(*own, middle);
                    assert!((dot(by, by).sqrt() - radius).abs() < 1e-5, "{by:?}");
                }
            }
        }
    }
}
