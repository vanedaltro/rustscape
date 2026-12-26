//! Vectors, axes, and searches with one unknown.

use std::array::from_fn;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use rustscape_ir::Diagnostic;
pub(crate) use rustscape_multibody::Vector;

pub(crate) fn add(a: Vector, b: Vector) -> Vector {
    from_fn(|k| a[k] + b[k])
}

pub(crate) fn sub(a: Vector, b: Vector) -> Vector {
    from_fn(|k| a[k] - b[k])
}

pub(crate) fn scale(a: Vector, by: f64) -> Vector {
    a.map(|x| x * by)
}

pub(crate) fn dot(a: Vector, b: Vector) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub(crate) fn cross(a: Vector, b: Vector) -> Vector {
    from_fn(|i| a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3])
}

pub(crate) fn length(a: Vector) -> f64 {
    dot(a, a).sqrt()
}

pub(crate) fn distance(a: Vector, b: Vector) -> f64 {
    length(sub(a, b))
}

/// The vector with length one, unless it has no direction.
pub(crate) fn unit(a: Vector) -> Option<Vector> {
    // The largest component first, because squares may vanish or overflow.
    let most = a.iter().fold(0.0_f64, |most, x| most.max(x.abs()));
    if !(most > 0.0 && most.is_finite()) {
        return None;
    }
    let a = scale(a, most.recip());
    Some(scale(a, length(a).recip()))
}

/// The point at this part of the way from one to the other.
pub(crate) fn between(a: Vector, b: Vector, part: f64) -> Vector {
    from_fn(|k| a[k] + (b[k] - a[k]) * part)
}

/// Any unit vector across a unit vector.
pub(crate) fn across(z: Vector) -> Vector {
    // The axis that differs most from z; the first of equal ones.
    let least = (0..3).fold(0, |best, k| if z[k].abs() < z[best].abs() - 1e-6 { k } else { best });
    let axis = from_fn(|k| if k == least { 1.0 } else { 0.0 });
    let flat = sub(axis, scale(z, z[least]));
    unit(flat).unwrap_or([1.0, 0.0, 0.0])
}

/// A place with three axes at right angles.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Axes {
    pub origin: Vector,
    pub x: Vector,
    pub y: Vector,
    pub z: Vector,
}

impl Axes {
    /// Axes with z along one direction and x near another one.
    pub fn new(origin: Vector, z: Option<Vector>, x: Option<Vector>) -> Self {
        let z = z.and_then(unit).unwrap_or([0.0, 0.0, 1.0]);
        let flat = |x: Vector| {
            let x = unit(x)?;
            let flat = sub(x, scale(z, dot(x, z)));
            if length(flat) > 1e-9 { unit(flat) } else { None }
        };
        let x = x.or(Some([1.0, 0.0, 0.0])).and_then(flat).unwrap_or_else(|| across(z));
        Self { origin, x, y: cross(z, x), z }
    }

    pub fn point(&self, [x, y, z]: Vector) -> Vector {
        add(self.origin, self.direction([x, y, z]))
    }

    pub fn direction(&self, [x, y, z]: Vector) -> Vector {
        from_fn(|k| self.x[k] * x + self.y[k] * y + self.z[k] * z)
    }

    /// A point as these axes see it.
    pub fn local(&self, point: Vector) -> Vector {
        let from = sub(point, self.origin);
        [dot(from, self.x), dot(from, self.y), dot(from, self.z)]
    }
}

/// Counts what is computed for a file, so that no file takes for ever. It is
/// a number of steps and not a time, so every computer decides the same.
#[derive(Debug)]
pub(crate) struct Work {
    left: AtomicU64,
}

impl Work {
    pub fn new(steps: u64) -> Self {
        Self { left: AtomicU64::new(steps) }
    }

    pub fn spend(&self, steps: usize) -> Result<(), Diagnostic> {
        let left = self.left.load(Ordering::Relaxed).checked_sub(steps as u64);
        let left = left.ok_or_else(|| {
            let text = "the part needs more computation than is allowed";
            Diagnostic::error("step-limit", text)
                .help("leave out small details, or raise the limit `work`")
        })?;
        self.left.store(left, Ordering::Relaxed);
        Ok(())
    }
}

/// A count that can change behind a shared reference.
#[derive(Debug, Default)]
pub(crate) struct Count(AtomicU32);

impl Clone for Count {
    fn clone(&self) -> Self {
        Self(AtomicU32::new(self.get()))
    }
}

impl Count {
    pub fn get(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }

    pub fn add(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

/// A count of things as a number. No list here is so long that it changes.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn real(count: usize) -> f64 {
    count as f64
}

/// Numbers that a parameter can have.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Range {
    pub from: f64,
    pub to: f64,
    /// Whether everything repeats after this range.
    pub closed: bool,
}

impl Range {
    pub const ALL: Self = Self { from: f64::NEG_INFINITY, to: f64::INFINITY, closed: false };
    pub const TURN: Self = Self { from: 0.0, to: std::f64::consts::TAU, closed: true };

    pub fn period(&self) -> Option<f64> {
        self.closed.then_some(self.to - self.from)
    }

    /// The same place within the range.
    pub fn inside(&self, t: f64) -> f64 {
        if self.closed && !(self.from..=self.to).contains(&t) {
            let period = self.to - self.from;
            let turns = ((t - self.from) / period).floor();
            return (t - turns * period).clamp(self.from, self.to);
        }
        t.clamp(self.from, self.to)
    }
}

/// The number that differs by whole periods and is nearest to another one.
pub(crate) fn lifted(t: f64, near: f64, period: f64) -> f64 {
    t + ((near - t) / period).round() * period
}

/// The parameter where a curve comes nearest to a point. `eval` gives the
/// point and the derivative, `starts` where to begin.
pub(crate) fn nearest(
    target: Vector,
    range: Range,
    starts: &[f64],
    eval: impl Fn(f64) -> (Vector, Vector),
) -> f64 {
    let gap = |t: f64| distance(eval(t).0, target);
    let mut starts: Vec<(f64, f64)> = starts.iter().map(|t| (gap(*t), *t)).collect();
    starts.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut best = starts.first().copied().unwrap_or((f64::INFINITY, range.inside(0.0)));
    for (mut own, mut t) in starts.into_iter().take(3) {
        for _ in 0..30 {
            let (point, slope) = eval(t);
            let square = dot(slope, slope);
            if square <= 0.0 {
                break;
            }
            let mut step = dot(sub(target, point), slope) / square;
            // A shorter step if this one leads away.
            let mut next = None;
            for _ in 0..12 {
                let to = range.inside(t + step);
                let far = gap(to);
                if far < own {
                    next = Some((far, to));
                    break;
                }
                step /= 2.0;
            }
            let Some((far, to)) = next else { break };
            let still = (own - far) <= 1e-15 * (1.0 + own);
            (own, t) = (far, to);
            if still {
                break;
            }
        }
        if own < best.0 {
            best = (own, t);
        }
    }
    best.1
}
