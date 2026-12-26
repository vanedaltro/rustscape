//! What acts in an elastic section between two rigid plates.
//!
//! The strains are measured from a frame in the middle between the plates, so
//! that they do not depend on how the section moves as a whole, nor on the side
//! from which it is seen. A section that is only bent and twisted follows a
//! helix without any stretch or shear. One whose ends are shifted against each
//! other bends like an S, and its stretch is that of this longer way; without
//! this, tension would push the ends aside instead of pulling them into line.
//! The forces are the exact slopes of the
//! strain energy, so a section without damping neither gains nor loses energy.
//! For small strains it is the exact solution of beam theory for loads at the
//! plates. The method is that of geometrically exact beams: J. C. Simo, Comput.
//! Methods Appl. Mech. Eng. 49, 55 (1985); the turns follow J. Argyris, ibid.
//! 32, 85 (1982).

use crate::math::{Scalar, Vector, add, cross, dot, from_quaternion, scale, sub, times};
use crate::math::{constant, times_transposed};

/// Stiffness and damping of a section.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Elastic {
    /// From the plate of the parent to that of the child along x, in m. Below
    /// zero if the parent is nearer to the end of the beam.
    pub length: f64,
    /// Along x, y and z in N/m.
    pub stretch: Vector,
    /// About x, y and z in N*m/rad.
    pub turn: Vector,
    /// For a shift `s` along y or z the way from end to end is longer than the
    /// section by this times `s^2 / length`.
    pub detour: [f64; 2],
    /// Of these strains and turns, in s.
    pub damping: [Vector; 2],
}

/// The place and turn of the child as the joint has them, with their rates.
pub(crate) struct Shifted<'a, T> {
    pub place: &'a Vector<T>,
    pub turn: &'a [T; 4],
    /// Along the axes of the parent.
    pub speed: &'a Vector<T>,
    /// Along the axes of the child.
    pub spin: &'a Vector<T>,
}

/// Coefficients of the series of `(1 - sin(u) / u) / (4 u^2)` in `4 u^2`, where
/// `u` is half the angle. It converges for all angles.
const CHORD: [f64; 8] = {
    let mut list = [1.0 / 24.0; 8];
    let mut k = 1;
    while k < 8 {
        #[allow(clippy::cast_precision_loss)]
        let n = (2 * k + 2) as f64;
        list[k] = -list[k - 1] / (4.0 * n * (n + 1.0));
        k += 1;
    }
    list
};

/// The turn up to which a series replaces the arcus tangent, as the square of
/// the tangent of half the angle.
const SMALL: f64 = 0.01;

/// `(1 - atan(t) / t) / t^2` from the square of `t`.
fn arc<T: Scalar>(square: &T) -> T {
    let mut series = T::from(0.0);
    for k in (0..8_u32).rev() {
        let own = 1.0 / f64::from(2 * k + 3);
        series = T::from(own) - square.clone() * series;
    }
    let beyond = square.clone() - T::from(SMALL);
    let large = beyond.clone().if_positive_quietly(square.clone(), T::from(SMALL));
    let root = large.clone().sqrt();
    let one = T::from(1.0);
    let closed = (one.clone() - root.clone().atan2(one) / root) / large;
    beyond.if_positive_quietly(closed, series)
}

/// The shape of a section.
struct Bent<T> {
    /// The axis of half the turn, times the tangent of a quarter of the angle.
    half: Vector<T>,
    /// The axes in the middle, seen from the parent.
    middle: crate::math::Matrix<T>,
    /// The turn as a vector along its axis whose length is the angle.
    turn: Vector<T>,
    /// The factor of the second product in the rate of the turn.
    curl: T,
    /// How much shorter the chord of an arc is than the arc, and the slope of
    /// this by the square of the angle.
    chord: [T; 2],
    /// The direction in which a chord differs from the arc.
    across: Vector<T>,
    /// From plate to plate, along the axes in the middle.
    way: Vector<T>,
    /// How far the end is from its place without load, in m.
    gap: Vector<T>,
    /// The stretch in m, and how it grows with the shifts along y and z.
    stretch: T,
    lean: [T; 2],
}

impl<T: Scalar> Bent<T> {
    /// The stretch and the two shifts, which hold energy.
    fn strains(&self) -> Vector<T> {
        [self.stretch.clone(), self.gap[1].clone(), self.gap[2].clone()]
    }
}

fn by<T: Scalar>(factors: &Vector, v: &Vector<T>) -> Vector<T> {
    std::array::from_fn(|k| T::from(factors[k]) * v[k].clone())
}

impl Elastic {
    fn bent<T: Scalar>(
        &self,
        place: &Vector<T>,
        [w, x, y, z]: &[T; 4],
        keep: &mut dyn FnMut(T) -> T,
    ) -> Bent<T> {
        let tangent = [x, y, z].map(|own| keep(own.clone() / w.clone()));
        let square = keep(dot(&tangent, &tangent));
        let one = || T::from(1.0);
        let less = keep(arc(&square));
        // The angle over twice the tangent of its half.
        let ratio = keep(one() - square.clone() * less.clone());
        let curl = keep(less / (T::from(4.0) * ratio.clone() * ratio.clone()));
        let turn = scale(&tangent, &(T::from(2.0) * ratio)).map(&mut *keep);
        let root = (one() + square).sqrt();
        let half = scale(&tangent, &keep(one() / (one() + root))).map(&mut *keep);
        let [first, second, third] = half.clone();
        let middle = from_quaternion(&[one(), first, second, third]).map(|row| row.map(&mut *keep));
        let angle = keep(dot(&turn, &turn));
        let mut chord = [T::from(0.0), T::from(0.0)];
        for (k, own) in CHORD.iter().enumerate().rev() {
            chord[0] = T::from(*own) + angle.clone() * chord[0].clone();
            if k > 0 {
                let own = own * crate::float(k);
                chord[1] = T::from(own) + angle.clone() * chord[1].clone();
            }
        }
        let chord = chord.map(&mut *keep);
        let mut across = scale(&turn, &turn[0]);
        across[0] = across[0].clone() - angle;
        let across = across.map(&mut *keep);
        let mut whole = place.clone();
        whole[0] = whole[0].clone() + T::from(self.length);
        let way = times_transposed(&middle, &whole).map(&mut *keep);
        let mut rest = scale(&across, &chord[0]);
        rest[0] = one() + rest[0].clone();
        let gap = sub(&way, &scale(&rest, &T::from(self.length))).map(&mut *keep);
        let [_, y, z] = &gap;
        let more = |shift: &T, detour: f64| T::from(2.0 * detour / self.length) * shift.clone();
        let lean = [more(y, self.detour[0]), more(z, self.detour[1])];
        let further = lean[0].clone() * y.clone() + lean[1].clone() * z.clone();
        let stretch = keep(gap[0].clone() + T::from(0.5) * further);
        Bent { half, middle, turn, curl, chord, across, way, gap, stretch, lean }
    }

    /// How fast the strains and the turn grow.
    fn rates<T: Scalar>(&self, own: &Bent<T>, now: &Shifted<T>) -> [Vector<T>; 2] {
        let half = T::from(0.5);
        let once = cross(&own.turn, now.spin);
        let twice = cross(&own.turn, &once);
        let turn = add(&add(now.spin, &scale(&once, &half)), &scale(&twice, &own.curl));
        // How fast the axes in the middle turn.
        let spin = scale(&add(now.spin, &cross(&own.half, now.spin)), &half);
        let way = sub(&times_transposed(&own.middle, now.speed), &cross(&spin, &own.way));
        let angle = T::from(2.0) * dot(&own.turn, &turn);
        let mut across = add(&scale(&turn, &own.turn[0]), &scale(&own.turn, &turn[0]));
        across[0] = across[0].clone() - angle.clone();
        let chord = add(
            &scale(&own.across, &(own.chord[1].clone() * angle)),
            &scale(&across, &own.chord[0]),
        );
        let mut gap = sub(&way, &scale(&chord, &T::from(self.length)));
        for (k, lean) in own.lean.iter().enumerate() {
            gap[0] = gap[0].clone() + lean.clone() * gap[k + 1].clone();
        }
        [gap, turn]
    }

    /// The force and the torque in the middle of the section, along the axes
    /// there: what the side of the end of the beam exerts on that of its start.
    /// `name` can give them names.
    ///
    /// Returns the force on the child along the axes of the parent, and the
    /// torque along those of the child about its plate.
    pub fn act<T: Scalar>(
        &self,
        now: &Shifted<T>,
        keep: &mut dyn FnMut(T) -> T,
        name: &mut dyn FnMut(&'static str, T) -> T,
    ) -> [Vector<T>; 2] {
        let own = self.bent(now.place, now.turn, keep);
        let mut force = by(&self.stretch, &own.strains());
        let mut torque = by(&self.turn, &own.turn);
        if self.damping.iter().flatten().any(|own| *own > 0.0) {
            let [gap, turn] = self.rates(&own, now);
            let part = |k: &Vector, d: &Vector| std::array::from_fn(|i| k[i] * d[i]);
            let [along, about] = &self.damping;
            force = add(&force, &by(&part(&self.stretch, along), &gap.map(&mut *keep)));
            torque = add(&torque, &by(&part(&self.turn, about), &turn.map(&mut *keep)));
        }
        // The pull along the way has a part across the plates.
        for (k, lean) in own.lean.iter().enumerate() {
            force[k + 1] = force[k + 1].clone() + lean.clone() * force[0].clone();
        }
        // Seen from the other side, all strains have the other sign.
        let side = T::from(self.length.signum());
        let mut named = |names: [&'static str; 3], list: Vector<T>| -> Vector<T> {
            let mut names = names.into_iter();
            list.map(|x| name(names.next().unwrap_or(""), side.clone() * x) * side.clone())
        };
        let force = named(["fx", "fy", "fz"], force);
        let torque = named(["tx", "ty", "tz"], torque);
        // What the chord of the arc adds to the torque.
        let two = T::from(2.0);
        let along = keep(dot(&force, &own.turn));
        let bent = two.clone() * own.chord[1].clone() * dot(&force, &own.across);
        let bent = bent - two * own.chord[0].clone() * force[0].clone();
        let mut extra = add(
            &scale(&own.turn, &bent),
            &scale(&force, &(own.chord[0].clone() * own.turn[0].clone())),
        );
        extra[0] = extra[0].clone() + own.chord[0].clone() * along;
        let whole = sub(&torque, &scale(&extra, &T::from(self.length))).map(&mut *keep);
        let half = T::from(0.5);
        let once = cross(&own.turn, &whole).map(&mut *keep);
        let twice = cross(&own.turn, &once);
        let whole = add(&sub(&whole, &scale(&once, &half)), &scale(&twice, &own.curl));
        let lever = cross(&force, &own.way).map(&mut *keep);
        let lever = scale(&sub(&lever, &cross(&own.half, &lever)), &half);
        [times(&own.middle, &force).map(|x| -x), add(&whole, &lever).map(|x| -x)]
    }

    /// The energy in J that the strains hold.
    pub fn energy(&self, place: &Vector, turn: &[f64; 4]) -> f64 {
        let own = self.bent(&constant(*place), turn, &mut |x| x);
        let part = |k: &Vector, x: &Vector| 0.5 * dot(&by(k, x), x);
        part(&self.stretch, &own.strains()) + part(&self.turn, &own.turn)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::{Frame, length, quaternion_product, rotation_vector};

    const OWN: Elastic = Elastic {
        length: 0.3,
        stretch: [900.0, 210.0, 340.0],
        turn: [5.0, 8.0, 3.0],
        detour: [0.6, 0.35],
        damping: [[0.0; 3]; 2],
    };

    fn turned(q: &[f64; 4], step: &Vector) -> [f64; 4] {
        let angle = length(step);
        let factor = if angle > 0.0 { (0.5 * angle).sin() / angle } else { 0.5 };
        let [x, y, z] = step.map(|x| x * factor);
        quaternion_product(q, &[(0.5 * angle).cos(), x, y, z])
    }

    fn act(own: &Elastic, place: &Vector, turn: &[f64; 4], rates: [Vector; 2]) -> [Vector; 2] {
        let now = Shifted { place, turn, speed: &rates[0], spin: &rates[1] };
        own.act(&now, &mut |x| x, &mut |_, x| x)
    }

    /// Turns from nothing over the end of the series to a sharp bend.
    fn cases() -> impl Iterator<Item = (Vector, [f64; 4])> {
        let angles = [0.0, 1e-9, 1e-3, 0.1, 0.1992, 0.1994, 0.7, 2.0, 2.9];
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.48, -0.64, 0.6]];
        angles.into_iter().flat_map(move |angle| {
            axes.map(|axis: Vector| {
                let q = turned(&[1.0, 0.0, 0.0, 0.0], &axis.map(|x| x * angle));
                ([0.02, -0.05, 0.03], q)
            })
        })
    }

    /// The slopes of the energy by differences are the forces.
    #[test]
    fn forces_are_the_slopes_of_the_energy() {
        const STEP: f64 = 1e-4;
        for (place, turn) in cases() {
            let [force, torque] = act(&OWN, &place, &turn, [[0.0; 3]; 2]);
            for k in 0..3 {
                let unit = |size: f64| std::array::from_fn(|i| if i == k { size } else { 0.0 });
                let slope = |at: &dyn Fn(f64) -> f64| {
                    let wide = at(2.0 * STEP) - at(-2.0 * STEP);
                    (8.0 * (at(STEP) - at(-STEP)) - wide) / (12.0 * STEP)
                };
                let shift = slope(&|x| OWN.energy(&add(&place, &unit(x)), &turn));
                let twist = slope(&|x| OWN.energy(&place, &turned(&turn, &unit(x))));
                assert!((shift + force[k]).abs() < 1e-7, "{turn:?}: {shift} {force:?}");
                assert!((twist + torque[k]).abs() < 1e-7, "{turn:?}: {twist} {torque:?}");
            }
        }
    }

    /// The rates of the strains by differences, which give the loss.
    #[test]
    fn damping_takes_what_the_rates_of_the_strains_say() {
        const STEP: f64 = 1e-4;
        const LOSS: [Vector; 2] = [[0.4, 0.1, 0.7], [0.2, 0.9, 0.3]];
        let damped = Elastic { damping: LOSS, ..OWN };
        let (speed, spin) = ([0.3, -0.8, 0.5], [0.9, 0.4, -0.7]);
        for (place, turn) in cases() {
            let at = |time: f64| {
                let place = add(&place, &scale(&speed, &time));
                let own = OWN.bent(&place, &turned(&turn, &scale(&spin, &time)), &mut |x| x);
                [own.strains(), own.turn]
            };
            let (a, b, c, d) = (at(-2.0 * STEP), at(-STEP), at(STEP), at(2.0 * STEP));
            let mut loss = 0.0;
            for (part, stiffness) in [OWN.stretch, OWN.turn].iter().enumerate() {
                for k in 0..3 {
                    let wide = d[part][k] - a[part][k];
                    let rate = (8.0 * (c[part][k] - b[part][k]) - wide) / (12.0 * STEP);
                    loss += LOSS[part][k] * stiffness[k] * rate * rate;
                }
            }
            let power = |own: [Vector; 2]| dot(&own[0], &speed) + dot(&own[1], &spin);
            let rates = [speed, spin];
            let own =
                power(act(&OWN, &place, &turn, rates)) - power(act(&damped, &place, &turn, rates));
            assert!((own / loss - 1.0).abs() < 1e-7, "{turn:?}: {own} is not {loss}");
        }
    }

    /// An arc of a circle and a helix have only the torque that belongs to them.
    #[test]
    fn arcs_have_no_stretch() {
        // Followed in many small steps, which is independent of the formulas.
        let twist = [0.5, 0.7, -0.4];
        let steps = 4000;
        let mut frame = Frame::identity();
        for _ in 0..steps {
            let small = twist.map(|x| x / f64::from(steps));
            let angle = length(&small);
            let ahead = [0.5 * 0.3 / f64::from(steps), 0.0, 0.0];
            frame = frame.turned(small, 0.5 * angle).moved(ahead).moved(ahead);
            frame = frame.turned(small, 0.5 * angle);
        }
        let mut place = frame.position;
        place[0] -= 0.3;
        let own = OWN.bent(&place, &frame.quaternion(), &mut |x| x);
        assert!(length(&own.gap) < 1e-8, "{:?}", own.gap);
        assert!(length(&sub(&own.turn, &twist)) < 1e-12, "{:?}", own.turn);
        assert!(length(&sub(&own.turn, &rotation_vector(&frame.rotation))) < 1e-12);
    }

    /// Neither the sign of the quaternion nor the side matters.
    #[test]
    fn a_section_is_the_same_from_both_sides() {
        let other = Elastic { length: -OWN.length, damping: [[0.3; 3]; 2], ..OWN };
        let own = Elastic { damping: [[0.3; 3]; 2], ..OWN };
        for (place, turn) in cases() {
            let mut whole = Frame { position: place, rotation: from_quaternion(&turn) };
            let same = OWN.energy(&place, &turn.map(|x| -3.0 * x));
            let energy = OWN.energy(&place, &turn);
            assert!((same - energy).abs() < 1e-11 * (1.0 + energy));
            whole.position[0] += OWN.length;
            let back = whole.inverse();
            let mut there = back.position;
            there[0] += OWN.length;
            assert!((other.energy(&there, &back.quaternion()) - energy).abs() < 1e-10);
            // The same forces in the middle, by their names.
            let (speed, spin) = ([0.1, 0.2, -0.3], [0.5, -0.1, 0.2]);
            // How the parent moves as the child sees it.
            let carried = cross(&spin, &back.position.map(|x| -x));
            let rates =
                [sub(&carried, &back.direction(&speed)), whole.direction(&spin).map(|x| -x)];
            let mut lists = [Vec::new(), Vec::new()];
            let from = Shifted { place: &place, turn: &turn, speed: &speed, spin: &spin };
            own.act(&from, &mut |x| x, &mut |_, x| {
                lists[0].push(x);
                x
            });
            let quaternion = back.quaternion();
            let from =
                Shifted { place: &there, turn: &quaternion, speed: &rates[0], spin: &rates[1] };
            other.act(&from, &mut |x| x, &mut |_, x| {
                lists[1].push(x);
                x
            });
            for (a, b) in lists[0].iter().zip(&lists[1]) {
                assert!((a - b).abs() < 1e-9, "{lists:?}");
            }
        }
    }
}
