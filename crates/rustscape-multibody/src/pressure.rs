//! The pressure of water on the real surface of a body, up to the surface of the
//! waves.
//!
//! The pressure is that of the undisturbed sea: the weight of the water above a
//! place, and what the waves add to it by linear theory. It is summed over
//! triangles, on each of which it changes evenly between the corners. Of a
//! triangle that is partly in the air, only the wet part counts, with the exact
//! integral. So the forces change without a jump and with an even slope while the
//! body dips in, and in water at rest they come from an energy.
//!
//! Linear theory ends at the plane `z = 0`. Above it, in a crest, the part of a
//! wave goes on with the slope that it has there. The surface of the water is where
//! the pressure is zero. It differs from the height of the waves by a part that
//! grows with the square of their height, as all that linear theory leaves out.

use std::array::from_fn;
use std::f64::consts::PI;

use rustscape_ir::Diagnostic;
use rustscape_waves::{Sea, wave_number};

use crate::float;
use crate::jet::Jet;
use crate::layout::Layout;
use crate::math::{Frame, Scalar, Spatial, Vector, add, cross, dot, scale, sub, times};
use crate::mechanism::{BodyId, Mechanism, Solid, invalid};
use crate::panels::Panels;
use crate::sea::{Felt, Parts, Seen, Swell, Waves};
use crate::water::{Water, Wet, seat_of};
use crate::world::{Moving, carrier};

/// How many triangles a surface has if nothing else is said.
const PANELS: usize = 200;

/// The fewest that still have a shape, and the most that a run can bear.
const RANGE: std::ops::RangeInclusive<usize> = 32..=5000;

/// The largest edge of a triangle, times the number of a typical wave. The
/// pressure of this wave then differs by at most 1.5 % from an even one.
const EDGE: f64 = 0.35;

/// By how much the sum of a few waves may differ from the whole sea, as a part of
/// its height.
const CLOSE: f64 = 0.002;

/// The shortest waves, up to this part of the energy of the sea, keep the linear
/// force that they have on a body at rest. The triangles are too large for them.
const SHORT: f64 = 0.02;

/// Where less than this is left of a wave, it does not count.
const FADED: f64 = 1e-3;

/// So little in m keeps a ratio of heights a number.
const LITTLE: f64 = 1e-12;

/// The pressure of the sea on the closed surface of a body, wherever the body and
/// the surface of the water are.
///
/// This is the buoyancy of the real shape, together with the force of the waves
/// as if the body did not disturb them, which has the name of Froude and Krylov.
/// Both are parts of the linear theory too, and must not count twice:
///
/// - A [`Buoyancy`](crate::Buoyancy) of the same body must have no lift and no
///   stiffness against heave, roll and pitch. It still says where the body rests.
/// - The forces of [`Waves`] on this body usually are whole. What the undisturbed
///   waves do to the body at rest is taken off them. If they are those of the
///   scattered waves alone, say so with [`Self::with_scattered_waves`].
///
/// As for all linear forces, the waves are those of the place where the body rests,
/// also when it has drifted away. The body counts with its real height and tilt.
///
/// What a body does to the water stays linear: the added mass, the
/// [`Memory`](crate::Memory) and the scattered waves belong to the shape under water at rest.
///
/// ```
/// use rustscape_multibody::{BodyId, Joint, MassProperties, Mechanism, Pressure, Shape};
///
/// let mut m = Mechanism::new("buoy");
/// // A ball with half the density of water, held with its centre at the surface.
/// let mass = 500.0 * 4.0 / 3.0 * std::f64::consts::PI;
/// let ball = m.body("ball", MassProperties::sphere(mass, 1.0));
/// m.joint("free", BodyId::GROUND, ball, Joint::free());
/// m.pressure("water", Pressure::new(ball, Shape::Sphere { radius: 1.0 }, 1000.0));
/// let own = m.assemble().map_err(|mut errors| errors.remove(0))?;
/// let changes = own.forward_dynamics(&own.start(), &[0.0; 6])?;
/// assert!(changes[2].abs() < 1e-3 * 9.80665);
/// # Ok::<(), rustscape_ir::Diagnostic>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct Pressure {
    pub(crate) seat: (BodyId, Frame),
    solid: Solid,
    density: f64,
    panels: usize,
    scattered: bool,
}

impl Pressure {
    /// The pressure on a solid that is fixed to a body, with the density of the
    /// water in kg/m^3. A solid is a [`Shape`](crate::Shape), or one with a place
    /// on the body.
    #[must_use]
    pub fn new(body: BodyId, solid: impl Into<Solid>, density: f64) -> Self {
        let seat = (body, Frame::identity());
        Self { seat, solid: solid.into(), density, panels: PANELS, scattered: false }
    }

    /// Sets the largest number of flat triangles that stand for the surface, 200
    /// if not said. More are more exact and take more time.
    #[must_use]
    pub fn with_panels(mut self, most: usize) -> Self {
        self.panels = most;
        self
    }

    /// Says that the forces of [`Waves`] on this body are those of the scattered
    /// waves alone, without the part of Froude and Krylov.
    #[must_use]
    pub fn with_scattered_waves(mut self) -> Self {
        self.scattered = true;
        self
    }
}

/// One wave with a fixed length and a size that changes slowly, which stands for
/// many.
#[derive(Debug, Clone)]
struct Carrier {
    number: f64,
    /// Where it goes.
    way: [f64; 2],
    /// The size of its cosine and that of its sine, as sums of the waves of the
    /// sea.
    sizes: [Parts; 2],
}

/// Everything about a [`Pressure`] that does not change during a run.
#[derive(Debug, Clone)]
pub(crate) struct Pressing {
    /// The surface on its segment.
    surface: Panels,
    carriers: Vec<Carrier>,
    /// The place from which the phases of the carriers count.
    centre: Vector,
    depth: f64,
    /// The weight of the water in N/m^3.
    weight: f64,
    /// Where the segment rests, and how far it may rise from there.
    rest: Frame,
    room: f64,
    /// Which waves of the sea are too short to count here.
    short: Vec<bool>,
}

/// The pressure of a wave at a depth, as a part of that at the surface at rest.
/// Above that, it grows as much as it fades at the same distance below, so that its
/// slope has no jump.
fn part_at<T: Scalar>(number: f64, depth: f64, z: &T) -> T {
    let below = fading(number, depth, &-size(z));
    z.clone().if_positive_quietly(T::from(2.0) - below.clone(), below)
}

/// The same for places below the surface at rest only.
fn fading<T: Scalar>(number: f64, depth: f64, z: &T) -> T {
    let down = (T::from(number) * z.clone()).exp();
    // `exp` is zero for all depths that matter.
    let deep = libm::exp(-2.0 * number * depth);
    if deep < 1e-17 {
        return down;
    }
    let up = T::from(deep) * (T::from(-number) * z.clone()).exp();
    (down + up) * T::from(1.0 / (1.0 + deep))
}

/// A sum with a shallow tree, so that long ones do no harm.
fn total<T: Scalar>(list: &[T]) -> T {
    match list {
        [] => T::from(0.0),
        [only] => only.clone(),
        _ => {
            let (left, right) = list.split_at(list.len() / 2);
            total(left) + total(right)
        }
    }
}

/// The size of a number.
fn size<T: Scalar>(x: &T) -> T {
    x.clone().if_positive_quietly(x.clone(), -x.clone())
}

/// For heights `h` of water above the corners of a triangle with the area 1, the
/// integral of the height where it is above zero, times the share of each corner.
/// The first one is the sum of all three. `cuts[k]` is the part of the edge after
/// the corner `k` up to the surface.
fn wet<T: Scalar>(h: &[T; 3], cuts: &[T; 3], keep: &mut dyn FnMut(T) -> T) -> [T; 3] {
    let one = || T::from(1.0);
    let twelfth = T::from(1.0 / 12.0);
    let sum = keep(h[0].clone() + h[1].clone() + h[2].clone());
    let share = |k: usize| twelfth.clone() * (sum.clone() + h[k].clone());
    let full = [T::from(1.0 / 3.0) * sum.clone(), share(1), share(2)];
    // The same for the small triangle at a corner whose height has another sign
    // than those of the others.
    let alone: [[T; 3]; 3] = from_fn(|i| {
        let ahead = cuts[i].clone();
        let back = keep(one() - cuts[(i + 2) % 3].clone());
        let whole = twelfth.clone() * h[i].clone() * ahead.clone() * back.clone();
        let whole = keep(whole);
        let next = keep(whole.clone() * ahead);
        let last = keep(whole.clone() * back);
        let four = T::from(4.0) * whole;
        let own = four.clone() - next.clone() - last.clone();
        let mut shares = [own.clone(), own.clone(), own];
        shares[(i + 1) % 3] = next;
        shares[(i + 2) % 3] = last;
        let [_, second, third] = shares;
        [four, second, third]
    });
    from_fn(|part| {
        let zero = || T::from(0.0);
        let own = |k: usize| alone[k][part].clone();
        let all = &full[part];
        let but = |k: usize| all.clone() - own(k);
        let third = |yes: T, no: T| h[2].clone().if_positive_quietly(yes, no);
        let second = |yes: T, no: T| h[1].clone().if_positive_quietly(yes, no);
        let wet = second(third(all.clone(), but(2)), third(but(1), own(0)));
        let dry = second(third(but(0), own(1)), third(own(2), zero()));
        keep(h[0].clone().if_positive_quietly(wet, dry))
    })
}

impl Pressing {
    /// Prepares the surface and the waves for a body whose segment rests at a
    /// place.
    pub fn new(
        own: &Pressure,
        (frame, rest): (&Frame, &Frame),
        (sea, is_pushed): (Option<&Sea>, bool),
        gravity: f64,
    ) -> Result<Self, Diagnostic> {
        let waves = sea.filter(|own| !own.waves.is_empty());
        let longest = waves.map_or(f64::INFINITY, |sea| {
            let square = |own: f64| own * own;
            let (mut sum, mut all) = (0.0, 0.0);
            for wave in &sea.waves {
                let number = wave_number(wave.frequency, sea.depth, sea.gravity);
                sum += square(wave.amplitude * number);
                all += square(wave.amplitude);
            }
            if sum > 0.0 { EDGE / (sum / all).sqrt() } else { f64::INFINITY }
        });
        let solid = Solid { shape: own.solid.shape.clone(), frame: frame.then(&own.solid.frame) };
        let surface = Panels::of(&solid, own.panels, longest)?;
        let (middle, radius) = surface.extent();
        let centre = rest.point(&middle);
        let depth = sea.map_or(f64::INFINITY, |sea| sea.depth);
        // Without linear forces, they have to count here.
        let part = if is_pushed { SHORT } else { 0.0 };
        let short = waves.map_or(Vec::new(), |sea| short(sea, part));
        let carriers = waves.map_or(Vec::new(), |sea| carriers(sea, &short, &centre, radius));
        Ok(Self {
            surface,
            carriers,
            centre,
            depth,
            weight: own.density * gravity,
            rest: *rest,
            room: 0.5 * radius,
            short,
        })
    }

    /// The loads on the segment, as it sees them, for the heights of water above
    /// the corners.
    fn load<T: Scalar>(&self, heights: &[T], keep: &mut dyn FnMut(T) -> T) -> Spatial<T> {
        let mut cuts: std::collections::BTreeMap<[usize; 2], T> = std::collections::BTreeMap::new();
        let mut sums: [Vec<T>; 6] = Default::default();
        let sizes: Vec<T> = heights.iter().map(|own| keep(size(own))).collect();
        for triangle in &self.surface.triangles {
            let cut: [T; 3] = from_fn(|k| {
                let (from, to) = (triangle[k], triangle[(k + 1) % 3]);
                let (low, high) = (from.min(to), from.max(to));
                let part = cuts.entry([low, high]).or_insert_with(|| {
                    let both = sizes[low].clone() + sizes[high].clone() + T::from(LITTLE);
                    keep(sizes[low].clone() / both)
                });
                if from == low { part.clone() } else { keep(T::from(1.0) - part.clone()) }
            });
            let shares = wet(&triangle.map(|k| heights[k].clone()), &cut, keep);
            let [a, b, c] = triangle.map(|k| self.surface.corners[k]);
            let (ahead, back) = (sub(&b, &a), sub(&c, &a));
            // Inwards, with the size of the triangle.
            let push = scale(&cross(&back, &ahead), &(0.5 * self.weight));
            for (share, arm) in shares.iter().zip([a, ahead, back]) {
                for (axis, part) in cross(&arm, &push).into_iter().enumerate() {
                    if part != 0.0 {
                        sums[axis].push(T::from(part) * share.clone());
                    }
                }
            }
            for (axis, part) in push.into_iter().enumerate() {
                if part != 0.0 {
                    sums[axis + 3].push(T::from(part) * shares[0].clone());
                }
            }
        }
        let [roll, pitch, yaw, x, y, z] = sums.map(|own| keep(total(&own)));
        Spatial { angular: [roll, pitch, yaw], linear: [x, y, z] }
    }

    /// How high the water stands above each corner of a surface at a place, by its
    /// pressure. Below zero, the corner is in the air.
    fn heights<T: Scalar>(
        &self,
        pose: &Frame<T>,
        swell: Option<&Swell<T>>,
        keep: &mut dyn FnMut(T) -> T,
    ) -> Vec<T> {
        let sizes: Vec<[T; 2]> = swell.map_or(Vec::new(), |swell| {
            let one = |own: &Carrier| from_fn(|k| keep(swell.sum(&own.sizes[k])));
            self.carriers.iter().map(one).collect()
        });
        let one = |corner: &Vector| {
            let place = pose.point(&corner.map(T::from));
            let [x, y, z] = place.map(&mut *keep);
            // Beside the point that rests, not beside where that has drifted to.
            let [x, y] = [(x, 0), (y, 1)]
                .map(|(own, k)| own - pose.position[k].clone() + T::from(self.rest.position[k]));
            let below = keep(-size(&z));
            let rest = self.rest.point(corner)[2] + self.room;
            let mut parts = vec![-z.clone()];
            for (own, [cosine, sine]) in self.carriers.iter().zip(&sizes) {
                if fading(own.number, self.depth, &rest.min(0.0)) < FADED {
                    continue;
                }
                let [along, aside] = own.way.map(|way| T::from(own.number * way));
                let turn = along * (x.clone() - T::from(self.centre[0]))
                    + aside * (y.clone() - T::from(self.centre[1]));
                let turn = keep(turn);
                let sum = cosine.clone() * turn.clone().cos() + sine.clone() * turn.sin();
                let part = keep(fading(own.number, self.depth, &below));
                let part = z.clone().if_positive_quietly(T::from(2.0) - part.clone(), part);
                parts.push(part * sum);
            }
            keep(total(&parts))
        };
        self.surface.corners.iter().map(one).collect()
    }

    /// What the sea does to the surface.
    pub fn act<'a, T: Scalar>(
        &self,
        (own, layout, wet): (&Pressure, &Layout, &'a Wet),
        moving: &[Option<Moving<T>>],
        swell: Option<&Swell<T>>,
        keep: &mut dyn FnMut(T) -> T,
    ) -> Felt<'a, T> {
        let seat = seat_of(layout, &own.seat);
        let carrier = carrier(moving, &seat);
        let heights = self.heights(&carrier.pose, swell, keep);
        let load = self.load(&heights, keep);
        let force = times(&carrier.pose.rotation, &load.linear).map(&mut *keep);
        let moment = times(&carrier.pose.rotation, &load.angular).map(&mut *keep);
        let given = dot(&force, &carrier.speed.linear) + dot(&moment, &carrier.speed.angular);
        let mut seen: Vec<_> = ["fx", "fy", "fz"]
            .into_iter()
            .zip(force)
            .map(|(name, value)| (name.to_owned(), Seen::Force, value))
            .collect();
        seen.push(("power".to_owned(), Seen::Power, -given.clone()));
        let loads = seat.segment.map(|own| (own, load)).into_iter().collect();
        Felt { wet, loads, taken: -given, seen }
    }

    /// Leaves in the forces of a table what does not count here. This takes off
    /// those of small undisturbed waves on the surface at rest, if the table has them,
    /// about a point that rests at `about`, along the axes of the ground.
    fn split(
        &self,
        (sea, is_scattered): (&Sea, bool),
        rest: &Frame,
        about: &Vector,
        forces: &mut [Parts],
    ) {
        let places: Vec<Vector> = self.surface.corners.iter().map(|own| rest.point(own)).collect();
        for (k, wave) in sea.waves.iter().enumerate() {
            let sign = match (is_scattered, self.short[k]) {
                (false, false) => -1.0,
                (true, true) => 1.0,
                _ => continue,
            };
            let number = wave_number(wave.frequency, sea.depth, sea.gravity);
            let (sine, cosine) = libm::sincos(wave.direction);
            for part in 0..2 {
                let heights = places.iter().map(|[x, y, z]| {
                    let phase = wave.phase - number * (x * cosine + y * sine);
                    let (late, early) = libm::sincos(phase);
                    let wave = wave.amplitude * part_at(number, sea.depth, z);
                    Jet(-z, wave * if part == 0 { early } else { -late }, 0.0)
                });
                let load = self.load(&heights.collect::<Vec<_>>(), &mut |x| x);
                let [force, moment] =
                    [load.linear, load.angular].map(|own| times(&rest.rotation, &own.map(|x| x.1)));
                let arm = sub(&rest.position, about);
                let moment = add(&moment, &cross(&arm, &force));
                for (own, x) in forces.iter_mut().zip(force.into_iter().chain(moment)) {
                    own[part][k] += sign * x;
                }
            }
        }
    }
}

/// Which waves are the shortest, with at most a part of the energy of the sea.
fn short(sea: &Sea, part: f64) -> Vec<bool> {
    let energy = |k: usize| sea.waves[k].amplitude * sea.waves[k].amplitude;
    let all: f64 = (0..sea.waves.len()).map(energy).sum();
    let mut order: Vec<usize> = (0..sea.waves.len()).collect();
    order.sort_by(|a, b| sea.waves[*b].frequency.total_cmp(&sea.waves[*a].frequency));
    let (mut found, mut sum) = (vec![false; order.len()], 0.0);
    for k in order {
        sum += energy(k);
        if sum > part * all {
            break;
        }
        found[k] = true;
    }
    found
}

/// A few waves that together are the same as all waves of a sea around a place.
///
/// The pressure of a wave is a smooth function of its number `k`: it goes with
/// `exp(k z - i k s)`. Between the smallest and the largest number of a sea, a
/// polynomial that is right at a few numbers is right everywhere, as long as the
/// distance `s` stays small. So each wave is a sum of waves with these few numbers,
/// and only their sizes depend on the time. Farther away, the waves are still as
/// high, but not the same.
fn carriers(sea: &Sea, short: &[bool], centre: &Vector, radius: f64) -> Vec<Carrier> {
    let mut groups: Vec<(f64, Vec<usize>)> = Vec::new();
    for (k, wave) in sea.waves.iter().enumerate().filter(|(k, _)| !short[*k]) {
        match groups.iter_mut().find(|own| own.0.total_cmp(&wave.direction).is_eq()) {
            Some(own) => own.1.push(k),
            None => groups.push((wave.direction, vec![k])),
        }
    }
    let count = sea.waves.len();
    let all: Vec<f64> =
        sea.waves.iter().map(|own| wave_number(own.frequency, sea.depth, sea.gravity)).collect();
    let mut found = Vec::new();
    for (direction, members) in groups {
        let (sine, cosine) = libm::sincos(direction);
        let numbers: Vec<f64> = members.iter().map(|k| all[*k]).collect();
        let heights: Vec<f64> = members.iter().map(|k| sea.waves[*k].amplitude).collect();
        let (nodes, weights) = few(&numbers, &heights, (centre[2], radius, sea.depth));
        for (number, weights) in nodes.into_iter().zip(weights) {
            let mut sizes = [(); 2].map(|()| [vec![0.0; count], vec![0.0; count]]);
            for (weight, k) in weights.into_iter().zip(&members) {
                let wave = &sea.waves[*k];
                let way = centre[0] * cosine + centre[1] * sine;
                let (late, early) = libm::sincos(wave.phase - all[*k] * way);
                let [early, late] = [early, late].map(|own| weight * wave.amplitude * own);
                // cos(w t + p - k s) = cos(k s) cos(w t + p) + sin(k s) sin(w t + p)
                (sizes[0][0][*k], sizes[0][1][*k]) = (early, -late);
                (sizes[1][0][*k], sizes[1][1][*k]) = (late, early);
            }
            found.push(Carrier { number, way: [cosine, sine], sizes });
        }
    }
    found
}

/// The numbers of a few waves, and for each of them its part in all others.
fn few(
    numbers: &[f64],
    heights: &[f64],
    (z, radius, depth): (f64, f64, f64),
) -> (Vec<f64>, Vec<Vec<f64>>) {
    let low = numbers.iter().copied().fold(f64::INFINITY, f64::min);
    let high = numbers.iter().copied().fold(0.0, f64::max);
    let square: f64 = heights.iter().map(|own| own * own).sum();
    // The body may move by half its radius.
    let sides = [0.25, 0.5, 0.75, 1.0, 1.25, 1.5].map(|own| own * radius);
    let deep = [z + radius, z, z - radius].map(|own| own.clamp(-depth, 0.0));
    let at = |number: f64, s: f64, z: f64| {
        let (sine, cosine) = libm::sincos(number * s);
        let part = fading(number, depth, &z);
        [part * cosine, part * sine]
    };
    for count in 1..numbers.len() {
        let node = |k: usize| {
            let turn = libm::cos(PI * (float(k) + 0.5) / float(count));
            f64::midpoint(low, high) + 0.5 * (high - low) * turn
        };
        let nodes: Vec<f64> = (0..count).map(node).collect();
        let part = |own: usize, number: f64| -> f64 {
            let others = (0..count).filter(|k| *k != own);
            others.map(|k| (number - nodes[k]) / (nodes[own] - nodes[k])).product()
        };
        let weights: Vec<Vec<f64>> =
            (0..count).map(|k| numbers.iter().map(|own| part(k, *own)).collect()).collect();
        let good = sides.iter().all(|s| {
            deep.iter().all(|z| {
                let few: Vec<[f64; 2]> = nodes.iter().map(|own| at(*own, *s, *z)).collect();
                let wrong = numbers.iter().zip(heights).enumerate().map(|(n, (number, height))| {
                    let mut left = at(*number, *s, *z);
                    for (own, weights) in few.iter().zip(&weights) {
                        (0..2).for_each(|k| left[k] -= weights[n] * own[k]);
                    }
                    height * height * (left[0] * left[0] + left[1] * left[1])
                });
                wrong.sum::<f64>() <= CLOSE * CLOSE * square
            })
        });
        if good {
            return (nodes, weights);
        }
    }
    let own = |k: usize| (0..numbers.len()).map(|n| f64::from(u8::from(n == k))).collect();
    (numbers.to_vec(), (0..numbers.len()).map(own).collect())
}

/// Which of the forces of the sea push a body. They can belong to another one that
/// is fixed to it.
pub(crate) fn pushed(layout: &Layout, waves: &Waves, body: BodyId) -> Option<usize> {
    let segment = |body: BodyId| layout.seats[body.0].segment;
    let same = waves.seats.iter().position(|seat| seat.0 == body);
    same.or_else(|| waves.seats.iter().position(|seat| segment(seat.0) == segment(body)))
}

/// The forces of the sea on bodies, without what counts in a [`Pressure`]. Each
/// comes with where its segment rests.
pub(crate) fn remaining(
    layout: &Layout,
    waves: &Waves,
    pressing: &[(&Pressure, Pressing, Frame)],
) -> Vec<Parts> {
    let mut forces = waves.forces.clone();
    for (own, pressing, rest) in pressing {
        let body = own.seat.0;
        let Some(k) = pushed(layout, waves, body) else { continue };
        let place = seat_of(layout, &waves.seats[k]).frame.position;
        let rows = &mut forces[6 * k..6 * k + 6];
        pressing.split((&waves.sea, own.scattered), rest, &rest.point(&place), rows);
    }
    forces
}

impl Mechanism {
    /// Lets the pressure of the water act on the real surface of a body, in water
    /// at rest and in the waves of [`Self::waves`]. The surface at rest is the plane
    /// `z = 0` of the ground. The force is in the results as `<name>.fx`,
    /// `<name>.fy` and `<name>.fz`, and the power that it takes from the body as
    /// `<name>.power`.
    #[track_caller]
    pub fn pressure(&mut self, name: &str, pressure: Pressure) {
        let origin = self.here();
        self.waters.push(Wet {
            name: name.into(),
            water: Water::Pressure(Box::new(pressure)),
            origin,
        });
    }

    /// What is wrong with a pressure.
    pub(crate) fn check_pressure(&self, own: &Pressure, wet: &Wet, found: &mut Vec<Diagnostic>) {
        let Wet { name, origin, .. } = wet;
        if !(own.density > 0.0 && own.density.is_finite()) {
            found.push(invalid(&format!("the density of `{name}` is not above zero"), origin));
        }
        if !RANGE.contains(&own.panels) {
            let text = format!(
                "`{name}` can have {} to {} panels, not {}",
                RANGE.start(),
                RANGE.end(),
                own.panels
            );
            found.push(invalid(&text, origin));
        }
        if !own.solid.frame.is_finite() {
            found.push(invalid(&format!("the shape of `{name}` has no finite place"), origin));
        } else if let Some(problem) = own.solid.shape.problem() {
            found.push(invalid(&format!("the shape of `{name}`: {problem}"), origin));
        }
        if !self.is_upright(&Frame::identity()) {
            let text = format!("the water of `{name}` is level, so gravity must be along -z");
            found.push(invalid(&text, origin));
        }
        for other in &self.waters {
            let Water::Buoyancy(linear) = &other.water else { continue };
            if linear.seat.0 == own.seat.0 && linear.floats() {
                let text = format!(
                    "the buoyancy of `{}` counts twice, in `{name}` and in `{}`",
                    self.bodies.get(own.seat.0.0).map_or("", |own| own.name.as_str()),
                    other.name
                );
                let help = "take the lift and the stiffness against heave, roll and pitch out of \
                    the second one, and keep its position of rest and its size";
                found.push(
                    invalid(&text, origin)
                        .at(&other.origin, "has a lift or a stiffness")
                        .help(help),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Shape;
    use rustscape_waves::Wave;

    /// Many waves become a few, which have the same pressure around the body.
    #[test]
    fn a_few_waves_stand_for_many() {
        for (depth, directions) in [(f64::INFINITY, [0.0, 0.0]), (25.0, [0.4, 2.0])] {
            let wave = |k: u32| {
                let x = f64::from(k);
                Wave {
                    frequency: 0.4 + 0.01 * x,
                    amplitude: 0.1 * libm::exp(-0.02 * x),
                    phase: 2.4 * x * x,
                    direction: directions[(k % 2) as usize],
                }
            };
            let sea = Sea::of((0..200).map(wave).collect(), depth, 9.8);
            let own = Pressure::new(BodyId(1), Shape::Sphere { radius: 5.0 }, 1000.0);
            let rest = Frame::at([30.0, -20.0, -2.0]);
            let made =
                Pressing::new(&own, (&Frame::identity(), &rest), (Some(&sea), false), 9.8).unwrap();
            println!("{} waves, {} triangles", made.carriers.len(), made.surface.triangles.len());
            assert!(made.carriers.len() <= 24);
            for time in [0.0, 7.0, 300.0] {
                let swell = Swell::new(&sea, &time, &mut |x| x);
                let pose = Frame::at([34.0, -22.0, -3.0]);
                let heights = made.heights(&pose, Some(&swell), &mut |x| x);
                for (corner, found) in made.surface.corners.iter().zip(heights) {
                    // A body that has drifted away stays in the waves of its rest.
                    let [x, y, _] = rest.point(corner);
                    let z = pose.point(corner)[2];
                    let one = |own: &Wave| {
                        let number = wave_number(own.frequency, depth, 9.8);
                        let (sine, cosine) = libm::sincos(own.direction);
                        let turn =
                            own.frequency * time + own.phase - number * (x * cosine + y * sine);
                        own.amplitude * part_at(number, depth, &z) * libm::cos(turn)
                    };
                    let known = sea.waves.iter().map(one).sum::<f64>() - z;
                    assert!((found - known).abs() < 0.01, "{found} {known}");
                }
            }
        }
    }
}
