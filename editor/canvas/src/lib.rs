//! Fills triangles in a picture that the processor computes, without a graphics card.
//!
//! The nearest triangle is in front at each point, or shines through by its opacity.

/// A corner of a triangle on its way to the picture. Everything but `w` is
/// divided by `w` later, which keeps it straight in the picture.
#[derive(Clone, Copy)]
pub struct Corner {
    /// Right and up in the picture, where 1 is its edge.
    pub x: f32,
    /// The second of them.
    pub y: f32,
    /// The distance in front of the eye.
    pub w: f32,
    /// How bright the surface is there.
    pub light: f32,
    /// The place on the surface, for the lines of an endless one.
    pub own: [f32; 2],
}

impl Corner {
    /// The place between two corners, with 0 for this one and 1 for the other.
    #[must_use]
    pub fn between(self, other: Self, share: f32) -> Self {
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
    /// In points.
    pub width: usize,
    /// The same downwards.
    pub height: usize,
    /// Red, green and blue.
    pub colors: Vec<[f32; 3]>,
    /// One over the distance of what was drawn last. More is nearer.
    depths: Vec<f32>,
}

/// How a triangle is filled.
#[derive(Clone, Copy)]
pub struct Fill {
    /// Red, green, blue and opacity.
    pub color: [f32; 4],
    /// The distance of the lines on it, or 0 for none.
    pub lines: f32,
}

/// The larger one of two numbers. In a browser, `f32::max` is a call that also looks for
/// what is no number, and here it would take a large part of the time.
const fn larger(a: f32, b: f32) -> f32 {
    if a > b { a } else { b }
}

/// How much of a line is at a place `here` on a surface. The place times the depth has
/// the first plane, and the depth, one over which is `whole`, has the second one.
#[inline]
fn line(here: f32, whole: f32, place: Plane, depth: Plane) -> f32 {
    // How far the next points are, to the right and below.
    let wide = ((place.0 - here * depth.0).abs() + (place.1 - here * depth.1).abs()) * whole;
    // The remainder of a division would take most of the time of a picture with water.
    let far = (here - (here + 0.5).floor()).abs();
    // Lines that stand too close together vanish, and most points have none.
    if far >= wide || wide >= 0.5 {
        return 0.0;
    }
    (1.0 - far / wide) * (1.0 - 2.0 * wide)
}

/// A value that is straight in the picture: how it grows to the right and downwards, and
/// what it is at the corner.
type Plane = (f32, f32, f32);

impl Canvas {
    /// An empty picture.
    #[must_use]
    pub fn new(width: usize, height: usize, ground: [f32; 3]) -> Self {
        let count = width * height;
        Self { width, height, colors: vec![ground; count], depths: vec![0.0; count] }
    }

    /// Fills a triangle whose corners are all in front of the eye.
    #[expect(clippy::many_single_char_names, reason = "coordinates")]
    pub fn triangle(&mut self, corners: [Corner; 3], fill: &Fill) {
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
                let at = |own: Plane| own.0 * x + own.1 * y + own.2;
                let near = at(depth);
                let index = start + column;
                if near <= self.depths[index] {
                    continue;
                }
                self.depths[index] = near;
                let mut bright = at(light);
                if fill.lines > 0.0 {
                    let whole = 1.0 / near;
                    let one = line(at(own[0]) * whole, whole, own[0], depth);
                    let other = line(at(own[1]) * whole, whole, own[1], depth);
                    bright *= 1.0 - 0.4 * larger(one, other);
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
    #[must_use]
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
