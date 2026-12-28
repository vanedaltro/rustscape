//! What a mechanism in water stores and loses.
//!
//! An account of energy finds this from the equations of most components, but
//! not from those of a mechanism whose water has a memory. So a mechanism with
//! water says it itself, and every account compares this with its equations.

use crate::assembled::Assembled;
use crate::dynamics::{Naming, ball_spring};
use crate::joint::Motion;
use crate::math::{Frame, Scalar, Spatial};
use crate::water::height;

/// The energy that is stored, and the power that is lost.
#[derive(Debug, Clone)]
pub(crate) struct Balance<T> {
    pub stored: T,
    pub lost: T,
}

impl Assembled {
    /// The energy of motion, of gravity and of the springs in joints, and what
    /// everything else in joints takes. Stops and beams give back later what
    /// they take, but count as a loss until then.
    #[inline(never)]
    pub(crate) fn balance<T: Scalar>(
        &self,
        frames: &[Frame<T>],
        (positions, rates): (&[T], &[T]),
        speeds: &[Spatial<T>],
        efforts: &[T],
        naming: &mut impl Naming<T>,
    ) -> Balance<T> {
        let layout = &self.layout;
        let half = || T::from(0.5);
        let mut stored = T::from(0.0);
        let mut poses: Vec<Frame<T>> = Vec::with_capacity(frames.len());
        for (index, (segment, frame)) in layout.segments.iter().zip(frames).enumerate() {
            let pose = segment.parent.map_or_else(|| frame.clone(), |k| poses[k].then(frame));
            let pose = Frame {
                position: pose.position.map(|x| naming.keep(x)),
                rotation: pose.rotation.map(|row| row.map(|x| naming.keep(x))),
            };
            let momentum = layout.momentum(index, speeds);
            stored = stored + half() * speeds[index].power(&momentum);
            let weight = segment.mass.mass;
            if weight > 0.0 {
                let height = height(&pose, &segment.mass.centre, &self.mechanism.gravity);
                stored = stored - T::from(weight) * height;
            }
            poses.push(pose);
        }
        let pairs = efforts.iter().zip(rates);
        let mut lost = pairs.fold(T::from(0.0), |sum, (f, v)| sum - f.clone() * v.clone());
        for segment in layout.segments.iter().filter(|own| own.law.stiffness > 0.0) {
            let stiffness = T::from(segment.law.stiffness);
            if segment.motion == Motion::Ball {
                let q: [T; 4] = std::array::from_fn(|k| positions[segment.position + k].clone());
                let square = |x: &T| x.clone() * x.clone();
                let turned = square(&q[1]) + square(&q[2]) + square(&q[3]);
                let whole = square(&q[0]) + turned.clone();
                stored = stored + T::from(2.0) * stiffness * turned / whole;
                let pull = ball_spring(&q, segment.law.stiffness);
                for (pull, rate) in pull.into_iter().zip(&rates[segment.velocities()]) {
                    lost = lost + pull * rate.clone();
                }
            } else if segment.motion != Motion::Still {
                let away = positions[segment.position].clone() - T::from(segment.law.rest);
                let force = stiffness * away.clone();
                stored = stored + half() * force.clone() * away;
                lost = lost - force * rates[segment.velocity].clone();
            }
        }
        Balance { stored, lost }
    }

    /// Whether the mechanism says what it stores and loses. Without a port there
    /// is nothing to compare that with, and mechanisms without water keep the
    /// accounts that they had.
    pub(crate) fn is_balanced(&self) -> bool {
        !self.mechanism.waters.is_empty() && !self.mechanism.ports.is_empty()
    }
}
