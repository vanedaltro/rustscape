//! Pictures of bodies: triangles with light and depth, computed here.
//!
//! The drawing surface of the window has lines and areas but no depth, and a
//! second library for graphics would make the page much larger. A picture of
//! the usual size takes a few milliseconds.

use super::scene::{Facets, Pose, Scene, Vector, cross, dot, minus, plus};
use super::water;

/// Where the picture is seen from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// The angles of the view around the upright axis and above the ground.
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    /// What is in the middle of the picture.
    pub target: Vector,
}

/// The cotangent of half of the angle that the shorter side of a picture shows.
const ZOOM: f32 = 2.74;
/// The steepest view. Straight from above, there would be no upright axis.
const STEEP: f32 = 1.55;

impl Camera {
    /// Shows everything of this size around a place.
    pub fn around(target: Vector, size: f32) -> Self {
        Self { yaw: -std::f32::consts::FRAC_PI_3, pitch: 0.35, distance: 1.6 * size, target }
    }

    /// The axes of the picture: right, up and to the one who looks.
    fn axes(&self) -> [Vector; 3] {
        let (yaw, pitch) = (self.yaw.sin_cos(), self.pitch.sin_cos());
        let back = [pitch.1 * yaw.1, pitch.1 * yaw.0, pitch.0];
        let right = [-yaw.0, yaw.1, 0.0];
        [right, cross(back, right), back]
    }

    pub fn turn(&mut self, x: f32, y: f32) {
        self.yaw -= x;
        self.pitch = (self.pitch + y).clamp(-STEEP, STEEP);
    }

    /// Moves the picture by a part of its shorter side.
    pub fn shift(&mut self, x: f32, y: f32) {
        let far = 2.0 * self.distance / ZOOM;
        let [right, up, _] = self.axes();
        self.target = plus(plus(self.target, right, -x * far), up, y * far);
    }

    /// Goes nearer or farther. `size` is that of the scene.
    pub fn zoom(&mut self, factor: f32, size: f32) {
        self.distance = (self.distance * factor).clamp(size / 1e3, size * 1e3);
    }
}

/// A corner of a triangle on its way to the picture. Everything but `w` is
/// divided by `w` later, which keeps it straight in the picture.
#[derive(Clone, Copy)]
pub struct Corner {
    /// Right and up in the picture, where 1 is its edge.
    x: f32,
    y: f32,
    /// The distance in front of the eye.
    w: f32,
    light: f32,
    /// The place on the surface, for the lines of an endless one.
    own: [f32; 2],
}

impl Corner {
    fn between(self, other: Self, share: f32) -> Self {
        let mix = |a: f32, b: f32| a + share * (b - a);
        Self {
            x: mix(self.x, other.x),
            y: mix(self.y, other.y),
            w: mix(self.w, other.w),
            light: mix(self.light, other.light),
            own: [mix(self.own[0], other.own[0]), mix(self.own[1], other.own[1])],
        }
    }
}

/// Points of a picture with their depth, from the upper left corner.
pub struct Canvas {
    pub width: usize,
    pub height: usize,
    /// Red, green and blue.
    colors: Vec<[f32; 3]>,
    /// One over the distance of what was drawn last. More is nearer.
    depths: Vec<f32>,
}

/// How a triangle is filled.
#[derive(Clone, Copy)]
pub struct Fill {
    pub color: [f32; 4],
    /// The distance of the lines on it, or 0 for none.
    pub lines: f32,
}

/// How bright a surface is, by its direction and that to the eye.
fn light(normal: Vector, to: Vector) -> f32 {
    // The sun is at the upper left, in front.
    const SUN: Vector = [0.390, -0.488, 0.781];
    0.45 + 0.2 * normal[2] + 0.4 * dot(normal, SUN).max(0.0) + 0.1 * dot(normal, to).abs()
}

pub fn unit(own: Vector) -> Vector {
    let size = dot(own, own).sqrt();
    if size > 0.0 { own.map(|x| x / size) } else { own }
}

/// How much of a line is at a place `at` that is `wide` from the next point.
fn line(at: f32, wide: f32) -> f32 {
    // The remainder of a division would take most of the time of a picture with water.
    let far = (at - (at + 0.5).floor()).abs() / wide.max(1e-6);
    // Lines that stand too close together vanish.
    (1.0 - far).max(0.0) * (1.0 - 2.0 * wide).clamp(0.0, 1.0)
}

impl Canvas {
    /// An empty picture.
    pub fn new(width: usize, height: usize, ground: [f32; 3]) -> Self {
        let count = width * height;
        Self { width, height, colors: vec![ground; count], depths: vec![0.0; count] }
    }

    /// Fills a triangle whose corners are all in front of the eye.
    #[expect(clippy::many_single_char_names, reason = "coordinates")]
    fn triangle(&mut self, corners: [Corner; 3], fill: &Fill) {
        #[expect(clippy::cast_precision_loss, reason = "sizes of pictures")]
        let (width, height) = (self.width as f32, self.height as f32);
        let project = |own: Corner| {
            let over = 1.0 / own.w;
            ((own.x * over + 1.0) * width / 2.0, (1.0 - own.y * over) * height / 2.0, over)
        };
        let [a, b, c] = corners.map(project);
        let area = (b.0 - a.0) * (c.1 - a.1) - (c.0 - a.0) * (b.1 - a.1);
        if area == 0.0 || !area.is_finite() {
            return;
        }
        let ends = |all: [f32; 3], most: f32| {
            let low = all.into_iter().fold(f32::INFINITY, f32::min).clamp(0.0, most);
            let high = all.into_iter().fold(f32::NEG_INFINITY, f32::max).clamp(0.0, most);
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped")]
            (low.floor() as usize, high.ceil() as usize)
        };
        let (left, right) = ends([a.0, b.0, c.0], width);
        let (top, bottom) = ends([a.1, b.1, c.1], height);
        // The share of each corner grows evenly to the right and downwards.
        let share = |p: (f32, f32, f32), q: (f32, f32, f32)| {
            let (across, down) = ((p.1 - q.1) / area, (q.0 - p.0) / area);
            (across, down, -(across * p.0 + down * p.1))
        };
        let shares = [share(b, c), share(c, a), share(a, b)];
        // A value that is straight in the picture, as its slopes and its beginning.
        let plane = |values: [f32; 3]| {
            let sum = |pick: fn(&(f32, f32, f32)) -> f32| {
                shares.iter().zip(values).map(|(own, value)| pick(own) * value).sum::<f32>()
            };
            (sum(|own| own.0), sum(|own| own.1), sum(|own| own.2))
        };
        let depth = plane([a.2, b.2, c.2]);
        let light = plane([0, 1, 2].map(|k| corners[k].light));
        let over = [a.2, b.2, c.2];
        // Places count in distances of lines.
        let per = if fill.lines > 0.0 { 1.0 / fill.lines } else { 0.0 };
        let own = [0, 1].map(|axis| plane([0, 1, 2].map(|k| corners[k].own[axis] * over[k] * per)));
        for row in top..bottom {
            #[expect(clippy::cast_precision_loss, reason = "sizes of pictures")]
            let y = row as f32 + 0.5;
            // The points of this row that all three edges have inside.
            #[expect(clippy::cast_precision_loss, reason = "sizes of pictures")]
            let (mut from, mut to) = (left as f32, right as f32);
            for (across, down, start) in shares {
                let here = down * y + start;
                if across > 0.0 {
                    from = from.max(-here / across);
                } else if across < 0.0 {
                    to = to.min(-here / across);
                } else if here < 0.0 {
                    to = from;
                }
            }
            #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "clamped")]
            let (from, to) =
                ((from - 0.5).ceil().max(0.0) as usize, (to - 0.5).ceil().max(0.0) as usize);
            let start = row * self.width;
            for column in from..to.min(self.width) {
                #[expect(clippy::cast_precision_loss, reason = "sizes of pictures")]
                let x = column as f32 + 0.5;
                let at = |own: (f32, f32, f32)| own.0 * x + own.1 * y + own.2;
                let near = at(depth);
                let index = start + column;
                if near <= self.depths[index] {
                    continue;
                }
                self.depths[index] = near;
                let mut bright = at(light);
                if fill.lines > 0.0 {
                    // The place on the surface here, and how far the next points are.
                    let whole = 1.0 / near;
                    let part = |own: (f32, f32, f32)| {
                        let here = at(own) * whole;
                        let next = own.0 - here * depth.0;
                        let below = own.1 - here * depth.1;
                        (here, (next.abs() + below.abs()) * whole)
                    };
                    let mark = own.map(part).map(|(at, wide)| line(at, wide));
                    bright *= 1.0 - 0.4 * mark[0].max(mark[1]);
                }
                let below = &mut self.colors[index];
                for (own, color) in below.iter_mut().zip(fill.color) {
                    *own += fill.color[3] * (color * bright - *own);
                }
            }
        }
    }

    /// The bytes for the window: blue, green, red and opacity of each point.
    /// Each is the mean of `by` times `by` points of this picture.
    pub fn bytes(&self, by: usize) -> Vec<u8> {
        let (width, height) = (self.width / by, self.height / by);
        #[expect(clippy::cast_precision_loss, reason = "a small count")]
        let part = 255.0 / (by * by) as f32;
        let mut all = Vec::with_capacity(4 * width * height);
        for row in 0..height {
            for column in 0..width {
                let mut sum = [0.0; 3];
                for down in 0..by {
                    let start = (row * by + down) * self.width + column * by;
                    for own in &self.colors[start..start + by] {
                        for (sum, own) in sum.iter_mut().zip(own) {
                            *sum += own.min(1.0);
                        }
                    }
                }
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "in range"
                )]
                let [red, green, blue] = sum.map(|own| (own * part + 0.5) as u8);
                all.extend([blue, green, red, 255]);
            }
        }
        all
    }
}

/// Triangles of a body that have another colour, so that somebody finds them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lit {
    pub body: usize,
    /// The first one, and the one after the last.
    pub triangles: (u32, u32),
    pub color: [f32; 3],
}

/// How a camera sees a picture: everything that is the same for all triangles.
pub struct Eye {
    axes: [Vector; 3],
    /// The eye and the middle of the picture, seen from the middle.
    pub place: Vector,
    pub centre: Vector,
    distance: f32,
    wide: f32,
    high: f32,
    near: f32,
}

impl Eye {
    /// `centre` is added to the place that the camera looks at.
    pub fn new(camera: &Camera, centre: Vector, width: f32, height: f32) -> Self {
        let axes = camera.axes();
        let wide = ZOOM * (height / width).min(1.0);
        Self {
            axes,
            place: axes[2].map(|own| own * camera.distance),
            centre: plus(camera.target, centre, 1.0),
            distance: camera.distance,
            wide,
            high: wide * width / height,
            near: camera.distance / 100.0,
        }
    }

    /// Where a place is in the picture, from -1 to 1 to the right and upwards, if
    /// it is in front of the eye.
    pub fn point(&self, place: Vector) -> Option<[f32; 2]> {
        let at = minus(place, self.centre);
        let far = self.distance - dot(self.axes[2], at);
        let [right, up, _] = self.axes;
        (far >= self.near)
            .then(|| [self.wide * dot(right, at) / far, self.high * dot(up, at) / far])
    }

    /// The eye and the direction in which it sees a place of the picture. Its part
    /// away from the eye is 1.
    pub fn look(&self, [x, y]: [f32; 2]) -> (Vector, Vector) {
        let [right, up, back] = self.axes;
        let to = plus(plus(back.map(|own| -own), right, x / self.wide), up, y / self.high);
        (plus(self.place, self.centre, 1.0), to)
    }

    /// How large something is at a place that has this part of the width.
    pub fn width(&self, place: Vector, part: f32) -> f32 {
        let far = self.distance - dot(self.axes[2], minus(place, self.centre));
        2.0 * part * far.max(self.near) / self.wide
    }

    fn facets(
        &self,
        own: &Facets,
        pose: &Pose,
        (lines, first, lit): (f32, u32, &[Lit]),
        canvas: &mut Canvas,
    ) {
        let shift = minus(pose.place, self.centre);
        let seen: Vec<Vector> =
            own.points.iter().map(|point| plus(pose.turned(*point), shift, 1.0)).collect();
        let normals: Vec<Vector> = own.normals.iter().map(|own| unit(pose.turned(*own))).collect();
        let fill = Fill { color: own.color, lines: if own.endless { lines } else { 0.0 } };
        for (number, triangle) in (first..).zip(&own.triangles) {
            let is_in = |own: &&Lit| (own.triangles.0..own.triangles.1).contains(&number);
            let [red, green, blue] = lit
                .iter()
                .find(is_in)
                .map_or([own.color[0], own.color[1], own.color[2]], |own| own.color);
            let fill = Fill { color: [red, green, blue, own.color[3]], ..fill };
            let corners = triangle.map(|own| own as usize);
            let to = corners.map(|own| unit(minus(self.place, seen[own])));
            // Both sides of a surface can be seen. The whole triangle has one side.
            let faces: f32 = corners.iter().zip(to).map(|(own, to)| dot(normals[*own], to)).sum();
            let side = if faces < 0.0 { -1.0 } else { 1.0 };
            let corner = |k: usize| {
                let bright = light(normals[corners[k]].map(|x| x * side), to[k]);
                let [x, y, _] = own.points[corners[k]];
                self.corner(seen[corners[k]], bright, [x, y])
            };
            self.cut([corner(0), corner(1), corner(2)], &fill, canvas);
        }
    }

    /// A corner at a place as seen from the middle, and `own` for its lines.
    pub fn corner(&self, at: Vector, light: f32, own: [f32; 2]) -> Corner {
        Corner {
            x: self.wide * dot(self.axes[0], at),
            y: self.high * dot(self.axes[1], at),
            w: self.distance - dot(self.axes[2], at),
            light,
            own,
        }
    }

    /// Draws the part of a triangle that is in front of the eye.
    pub fn cut(&self, corners: [Corner; 3], fill: &Fill, canvas: &mut Canvas) {
        let outside = |far: fn(&Corner) -> f32| corners.iter().all(|own| far(own) > own.w);
        if outside(|own| own.x)
            || outside(|own| -own.x)
            || outside(|own| own.y)
            || outside(|own| -own.y)
        {
            return;
        }
        if corners.iter().all(|own| own.w >= self.near) {
            canvas.triangle(corners, fill);
            return;
        }
        let mut all: Vec<Corner> = Vec::with_capacity(4);
        for k in 0..3 {
            let (own, next) = (corners[k], corners[(k + 1) % 3]);
            if own.w >= self.near {
                all.push(own);
            }
            if (own.w >= self.near) != (next.w >= self.near) {
                all.push(own.between(next, (self.near - own.w) / (next.w - own.w)));
            }
        }
        for k in 2..all.len() {
            canvas.triangle([all[0], all[k - 1], all[k]], fill);
        }
    }
}

/// Draws all bodies and lines where they are at a time, without the sea. `follow` is
/// the body that stays in the middle. `size` is that of the scene, and `lit` are
/// triangles with other colours. Gives how all that was seen.
pub fn draw(
    scene: &Scene,
    time: f64,
    camera: &Camera,
    follow: Option<usize>,
    size: f32,
    lit: &[Lit],
    canvas: &mut Canvas,
) -> Eye {
    let poses = scene.poses_at(time);
    let centre = follow.and_then(|own| poses.get(own)).map_or([0.0; 3], |own| own.place);
    #[expect(clippy::cast_precision_loss, reason = "sizes of pictures")]
    let (width, height) = (canvas.width as f32, canvas.height as f32);
    let eye = Eye::new(camera, centre, width, height);
    let lines = 10_f32.powf((size / 5.0).log10().round());
    let still = Pose { place: [0.0; 3], turn: [0.0, 0.0, 0.0, 1.0] };
    for own in water::tubes(scene, time, &poses, camera) {
        eye.facets(&own, &still, (lines, 0, &[]), canvas);
    }
    let mut clear = Vec::new();
    for (number, (body, pose)) in scene.bodies.iter().zip(&poses).enumerate() {
        let lit: Vec<Lit> = lit.iter().filter(|own| own.body == number).copied().collect();
        let mut first = 0;
        for own in &body.facets {
            if own.color[3] < 1.0 {
                let far = minus(minus(pose.place, eye.centre), eye.place);
                clear.push((dot(far, far), own, pose, first, lit.clone()));
            } else {
                eye.facets(own, pose, (lines, first, &lit), canvas);
            }
            first += u32::try_from(own.triangles.len()).unwrap_or(u32::MAX);
        }
    }
    // What one can see through comes last, and the nearest of it at the end.
    clear.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (_, own, pose, first, lit) in clear {
        eye.facets(own, pose, (lines, first, &lit), canvas);
    }
    eye
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::scene::Body;

    /// A square of side 1 at a height, seen from above.
    fn square(height: f32, color: [f32; 4]) -> Body {
        let points = vec![
            [-0.5, -0.5, height],
            [0.5, -0.5, height],
            [0.5, 0.5, height],
            [-0.5, 0.5, height],
        ];
        let facets = Facets {
            points,
            normals: vec![[0.0, 0.0, 1.0]; 4],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            color,
            endless: false,
        };
        Body { name: String::new(), radius: 1.0, facets: vec![facets], faces: vec![2] }
    }

    fn seen(bodies: Vec<Body>, distance: f32) -> Canvas {
        let pose = Pose { place: [0.0; 3], turn: [0.0, 0.0, 0.0, 1.0] };
        let poses = vec![pose; bodies.len()];
        let scene = Scene::still(bodies, poses);
        let camera =
            Camera { yaw: -std::f32::consts::FRAC_PI_2, pitch: STEEP, distance, target: [0.0; 3] };
        let mut canvas = Canvas::new(100, 100, [0.0; 3]);
        draw(&scene, 0.0, &camera, None, 1.0, &[], &mut canvas);
        canvas
    }

    #[test]
    fn a_square_has_its_size_in_the_picture() {
        let canvas = seen(vec![square(0.0, [1.0, 0.0, 0.0, 1.0])], 5.48);
        // It is 2.74/5.48/2 of the picture wide and nearly as high.
        let count = canvas.colors.iter().filter(|own| own[0] > 0.5).count();
        assert!((600..=650).contains(&count), "{count}");
        assert!(canvas.colors[50 * 100 + 50][0] > 0.9 && canvas.colors[0] == [0.0; 3]);
        // No point is drawn twice, and none between the two triangles is left out.
        let row = &canvas.colors[50 * 100 + 38..50 * 100 + 62];
        assert!(row.iter().all(|own| own[0] > 0.5));
    }

    #[test]
    fn the_nearer_one_is_seen_in_any_order() {
        let (red, green) = (square(0.0, [1.0, 0.0, 0.0, 1.0]), square(1.0, [0.0, 1.0, 0.0, 1.0]));
        for bodies in [vec![red.clone(), green.clone()], vec![green, red.clone()]] {
            let middle = seen(bodies, 5.0).colors[50 * 100 + 50];
            assert!(middle[1] > 0.5 && middle[0] == 0.0, "{middle:?}");
        }
        // Through half of a blue one, the red one can be seen.
        let blue = square(1.0, [0.0, 0.0, 1.0, 0.5]);
        let middle = seen(vec![blue, red], 5.0).colors[50 * 100 + 50];
        assert!(middle[0] > 0.3 && middle[2] > 0.3, "{middle:?}");
    }

    #[test]
    fn what_is_behind_the_eye_is_cut_off() {
        let mut ground = square(0.0, [1.0, 1.0, 1.0, 1.0]);
        for own in &mut ground.facets[0].points {
            *own = own.map(|x| x * 1e4);
        }
        ground.facets[0].endless = true;
        let scene =
            Scene::still(vec![ground], vec![Pose { place: [0.0; 3], turn: [0.0, 0.0, 0.0, 1.0] }]);
        let camera = Camera { pitch: 0.1, ..Camera::around([0.0; 3], 1.0) };
        let mut canvas = Canvas::new(80, 60, [0.0; 3]);
        draw(&scene, 0.0, &camera, None, 1.0, &[], &mut canvas);
        // The view is flat: the ground fills the lower part, and above is the sky.
        assert!(canvas.colors[59 * 80..].iter().all(|own| own[0] > 0.2));
        assert_eq!(canvas.colors[0], [0.0; 3]);
        let bytes = canvas.bytes(2);
        assert_eq!((bytes.len(), bytes[3]), (40 * 30 * 4, 255));
    }

    #[test]
    fn a_place_is_seen_where_the_eye_looks_for_it() {
        let camera = Camera { target: [0.1, 0.2, 0.3], ..Camera::around([0.0; 3], 2.0) };
        let eye = Eye::new(&camera, [1.0, 0.0, 0.0], 300.0, 200.0);
        assert!(eye.point([1.1, 0.2, 0.3]).unwrap().iter().all(|own| own.abs() < 1e-6));
        let place = [0.7, 0.5, 0.1];
        let at = eye.point(place).unwrap();
        let (from, to) = eye.look(at);
        let far = dot(minus(place, from), to) / dot(to, to);
        let found = plus(from, to, far);
        assert!(found.iter().zip(place).all(|(a, b)| (a - b).abs() < 1e-5), "{found:?}");
        // From the middle to the edge it is as far as a half of the width.
        let half = eye.width([1.1, 0.2, 0.3], 0.5);
        let [right, _, _] = camera.axes();
        let edge = eye.point(plus([1.1, 0.2, 0.3], right, half)).unwrap();
        assert!((edge[0] - 1.0).abs() < 1e-5, "{edge:?}");
        assert_eq!(eye.point(plus(from, camera.axes()[2], 1.0)), None);
    }

    #[test]
    fn some_triangles_can_have_another_colour() {
        let pose = Pose { place: [0.0; 3], turn: [0.0, 0.0, 0.0, 1.0] };
        let scene = Scene::still(vec![square(0.0, [1.0, 0.0, 0.0, 1.0])], vec![pose]);
        let yaw = -std::f32::consts::FRAC_PI_2;
        let camera = Camera { yaw, pitch: STEEP, distance: 5.48, target: [0.0; 3] };
        let mut canvas = Canvas::new(100, 100, [0.0; 3]);
        let lit = Lit { body: 0, triangles: (1, 2), color: [0.0, 0.0, 1.0] };
        draw(&scene, 0.0, &camera, None, 1.0, &[lit], &mut canvas);
        let count = |axis: usize| canvas.colors.iter().filter(|own| own[axis] > 0.5).count();
        assert!(count(0) > 250 && count(2) > 250 && count(1) == 0);
    }

    #[test]
    fn a_shift_moves_what_is_in_the_middle() {
        let mut camera = Camera {
            yaw: -std::f32::consts::FRAC_PI_2,
            pitch: 0.0,
            distance: 2.74,
            target: [0.0; 3],
        };
        camera.shift(0.5, 0.25);
        let expected = [-1.0, 0.0, 0.5];
        assert!(
            camera.target.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-5),
            "{camera:?}"
        );
        camera.turn(0.0, 9.0);
        assert_eq!(camera.pitch, STEEP);
    }
}
