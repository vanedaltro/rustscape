//! Beams that stretch, bend and twist.
//!
//! A beam becomes a chain of rigid plates with elastic sections between them.
//! The plates carry the mass, and [`Elastic`] is what acts in a section.

use std::f64::consts::PI;

use crate::contact::Shape;
use crate::elastic::Elastic;
use crate::float;
use crate::mass::MassProperties;
use crate::math::{Frame, Vector, zero};
use crate::mechanism::Solid;

/// The most sections of one beam.
pub(crate) const MOST: usize = 100;

/// What a beam is made of.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    /// Young's modulus in Pa.
    pub young: f64,
    /// Shear modulus in Pa.
    pub shear: f64,
    /// Density in kg/m^3.
    pub density: f64,
    /// Damping in s: a strain that grows at a rate `r` adds the stress of the
    /// strain `damping * r`. A vibration with the angular frequency `w` then
    /// has the damping ratio `damping * w / 2`, as long as that is small.
    ///
    /// Without a value, bending, twist and stretch each get one that just
    /// suppresses waves as short as two sections, which a beam cannot represent
    /// well. The first bending vibration of a beam with ten sections that is
    /// held at one end then has a damping ratio of 0.4%, and a quarter of it
    /// with twice as many. The first ones of twist and stretch have 5%, and half
    /// of it with twice as many, so give a value where these matter. With
    /// `Some(0.0)` nothing is lost, and a run has to follow the fastest of all
    /// vibrations.
    pub damping: Option<f64>,
}

impl Material {
    /// A material whose shear modulus follows from the ratio of
    /// Poisson, as for metals.
    #[must_use]
    pub fn new(young: f64, poisson: f64, density: f64) -> Self {
        Self { young, shear: young / (2.0 * (1.0 + poisson)), density, damping: None }
    }

    /// Steel with common values: 210 `GPa`, a ratio of Poisson of 0.3 and
    /// 7850 kg/m^3.
    #[must_use]
    pub fn steel() -> Self {
        Self::new(210e9, 0.3, 7850.0)
    }

    /// Aluminium with common values: 70 `GPa`, a ratio of Poisson of 0.33 and
    /// 2700 kg/m^3.
    #[must_use]
    pub fn aluminium() -> Self {
        Self::new(70e9, 0.33, 2700.0)
    }

    /// The same with this damping in s.
    #[must_use]
    pub fn damped(self, damping: f64) -> Self {
        Self { damping: Some(damping), ..self }
    }
}

/// The cross-section of a beam that lies along x.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Profile {
    /// Area in m^2.
    pub area: f64,
    /// Second moments of area in m^4 for bending about y and about z.
    pub bending: [f64; 2],
    /// The constant for twisting in m^4. It is the polar moment of area for
    /// round profiles only and smaller for all others.
    pub torsion: f64,
    /// The areas in m^2 that resist shear along y and along z. Infinite ones
    /// leave shear out.
    pub shear: [f64; 2],
    /// The outline, for pictures.
    outline: Outline,
}

/// How a profile looks.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Outline {
    Round(f64),
    Block([f64; 2]),
}

/// The part of the area of a tube that resists shear, for a ratio of Poisson of
/// 0.3. `hollow` is the inner radius over the outer one.
fn round_shear(hollow: f64) -> f64 {
    let (nu, m) = (0.3, hollow * hollow);
    let square = (1.0 + m) * (1.0 + m);
    6.0 * (1.0 + nu) * square / ((7.0 + 6.0 * nu) * square + (20.0 + 12.0 * nu) * m)
}

impl Profile {
    /// A solid round bar.
    #[must_use]
    pub fn round(radius: f64) -> Self {
        Self::tube(0.0, radius)
    }

    /// A round tube with these radii.
    #[must_use]
    pub fn tube(inner: f64, outer: f64) -> Self {
        let (own, hole) = (outer * outer, inner * inner);
        // A hole that is too large, or a radius below zero, has no area.
        let good = inner >= 0.0 && outer > inner;
        let area = if good { PI * (own - hole) } else { f64::NAN };
        let second = 0.25 * area * (own + hole);
        Self {
            area,
            bending: [second; 2],
            torsion: 2.0 * second,
            shear: [round_shear(inner / outer) * area; 2],
            outline: Outline::Round(outer),
        }
    }

    /// A solid rectangle with these widths along y and z.
    #[must_use]
    pub fn rectangle(y: f64, z: f64) -> Self {
        let good = y > 0.0 && z > 0.0;
        let area = if good { y * z } else { f64::NAN };
        let (long, short) = (y.max(z), y.min(z));
        // The series of Saint-Venant, whose terms fall with the fifth power.
        let series: f64 = (0..40)
            .map(|k| f64::from(2 * k + 1))
            .map(|n| (0.5 * n * PI * long / short).tanh() / n.powi(5))
            .sum();
        let part = 1.0 / 3.0 - 64.0 / PI.powi(5) * short / long * series;
        // For a ratio of Poisson of 0.3.
        let shear = 13.0 / 15.3 * area;
        Self {
            area,
            bending: [area * z * z / 12.0, area * y * y / 12.0],
            torsion: part * long * short.powi(3),
            shear: [shear; 2],
            outline: Outline::Block([y, z]),
        }
    }

    /// Any profile with its area in m^2, its second moments of area for bending
    /// about y and z and its constant for twisting, all in m^4. The axes are
    /// principal ones, and shear is left out unless [`shear`](Self::shear) is
    /// set. Pictures show a rectangle with the same resistance to bending.
    ///
    /// ```
    /// use rustscape_multibody::Profile;
    ///
    /// // About the values of an IPE 100 that lies flat on y.
    /// let own = Profile::general(1.03e-3, [1.71e-6, 1.59e-7], 1.2e-8);
    /// assert_eq!(own.shear, [f64::INFINITY; 2]);
    /// ```
    #[must_use]
    pub fn general(area: f64, bending: [f64; 2], torsion: f64) -> Self {
        let [about_y, about_z] = bending.map(|own| (12.0 * own / area).sqrt());
        let outline = Outline::Block([about_z, about_y]);
        Self { area, bending, torsion, shear: [f64::INFINITY; 2], outline }
    }

    fn problem(&self) -> Option<&'static str> {
        let good = |x: &f64| *x > 0.0 && x.is_finite();
        let sizes = [self.area, self.bending[0], self.bending[1], self.torsion];
        if !sizes.iter().all(good) {
            return Some("its profile needs an area and moments above zero");
        }
        let flexible = self.shear.iter().all(|x| *x > 0.0);
        (!flexible).then_some("the areas for shear are above zero, or infinite")
    }
}

/// A straight beam, which begins at the origin of its axes and lies along x.
///
/// ```
/// use rustscape_multibody::{Beam, BodyId, Joint, Material, Mechanism, Profile};
///
/// let mut m = Mechanism::new("shelf");
/// let steel = Material::steel();
/// let beam = m.beam("beam", Beam::new(1.0, Profile::rectangle(0.04, 0.005), steel));
/// let (start, _) = m.on_beam(beam, [0.0; 3]);
/// m.joint("wall", BodyId::GROUND, start, Joint::fixed());
/// let (end, place) = m.on_beam(beam, [1.0, 0.0, 0.0]);
/// m.observe("tip", end, place);
/// let shelf = m.assemble().map_err(|mut errors| errors.remove(0))?;
/// assert_eq!(shelf.degrees_of_freedom(), 60);
/// # Ok::<(), rustscape_ir::Diagnostic>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Beam {
    /// Its length in m.
    pub length: f64,
    /// Its cross-section.
    pub profile: Profile,
    /// What it is made of.
    pub material: Material,
    /// Into how many equal sections it is divided, up to 100.
    pub sections: usize,
    /// Red, green, blue and opacity from 0 to 1, for pictures.
    pub color: [f64; 4],
}

impl Beam {
    /// A beam with ten sections.
    #[must_use]
    pub fn new(length: f64, profile: Profile, material: Material) -> Self {
        Self { length, profile, material, sections: 10, color: [0.6, 0.65, 0.7, 1.0] }
    }

    /// The same beam with another number of sections.
    #[must_use]
    pub fn divided(self, sections: usize) -> Self {
        Self { sections, ..self }
    }

    /// The number of sections that are built. A number that is not possible is
    /// reported later.
    pub(crate) fn count(&self) -> usize {
        self.sections.clamp(1, MOST)
    }

    /// The length of a section.
    pub(crate) fn section(&self) -> f64 {
        self.length / float(self.count())
    }

    /// The plate nearest to a place, and its distance from the start.
    pub(crate) fn nearest(&self, x: f64) -> (usize, f64) {
        let at = |k: usize| self.section() * float(k);
        let far = |k: &usize| (at(*k) - x).abs();
        let best = (0..=self.count()).min_by(|a, b| far(a).total_cmp(&far(b)));
        best.map_or((0, 0.0), |k| (k, at(k)))
    }

    pub(crate) fn problem(&self) -> Option<String> {
        if !(1..=MOST).contains(&self.sections) {
            return Some(format!("it has 1 to {MOST} sections, not {}", self.sections));
        }
        if !(self.length > 0.0 && self.length.is_finite()) {
            return Some("its length must be above zero".into());
        }
        if let Some(problem) = self.profile.problem() {
            return Some(problem.into());
        }
        let Material { young, shear, density, .. } = self.material;
        let damping = self.damping();
        if ![young, shear, density].iter().all(|x| *x > 0.0 && x.is_finite()) {
            return Some("its material needs moduli and a density above zero".into());
        }
        if !damping.iter().flatten().all(|own| *own >= 0.0 && own.is_finite()) {
            return Some("the damping of its material must be zero or above, and finite".into());
        }
        // The products can still leave the range of numbers.
        let elastic = self.elastic(1.0);
        let stiffness = elastic.stretch.iter().chain(&elastic.turn);
        let mass = self.plate(0);
        let sizes = [mass.mass, mass.inertia[0][0], mass.inertia[1][1], mass.inertia[2][2]];
        let usable = stiffness.chain(&sizes).all(|x| x.is_normal() && x.recip().is_normal());
        (!usable).then(|| "its stiffness or its mass is too large or too small".into())
    }

    /// What acts in a section whose child is on the side `side` of its parent.
    pub(crate) fn elastic(&self, side: f64) -> Elastic {
        let Material { young, shear, .. } = self.material;
        let Profile { area, bending: [about_y, about_z], torsion, shear: areas, .. } = self.profile;
        let h = self.section();
        // The stiffness with which a section resists a shift of its ends
        // against each other gives the exact shape for loads at the ends.
        let across = |second: f64, sheared: f64| {
            1.0 / (h.powi(3) / (12.0 * young * second) + h / (shear * sheared))
        };
        let shifts = [across(about_z, areas[0]), across(about_y, areas[1])];
        // The part `b` of a shift `s` that is not shear is bending like an S,
        // with the slope `6 b s / h (x - x^2)` to the plates. The way along the
        // axis is then longer than from plate to plate by `b (1 - 0.4 b) s^2 / h`.
        let detour = |shift: f64, second: f64| {
            let bent = shift * h.powi(3) / (12.0 * young * second);
            bent * (1.0 - 0.4 * bent)
        };
        Elastic {
            length: side * h,
            stretch: [young * area / h, shifts[0], shifts[1]],
            turn: [shear * torsion / h, young * about_y / h, young * about_z / h],
            detour: [detour(shifts[0], about_z), detour(shifts[1], about_y)],
            damping: self.damping(),
        }
    }

    /// The damping of each stretch and shear, and of each turn, in s.
    fn damping(&self) -> [Vector; 2] {
        let Material { young, shear, density, damping } = self.material;
        if let Some(own) = damping {
            return [[own; 3]; 2];
        }
        let Profile { area, bending: [a, b], torsion, .. } = self.profile;
        // A wave with the number k has the frequency k^2 (E I / (rho A))^0.5.
        // The damping ratio is one for half a wave on each section.
        let speed = (young / density * a.max(b) / area).sqrt();
        let bent = 2.0 * (self.section() / PI).powi(2) / speed;
        // Waves of stretch and twist have the frequency k c, so the same value
        // would suppress even the longest ones of a slender beam.
        let plain = |modulus: f64| 2.0 * self.section() / PI * (density / modulus).sqrt();
        let along = bent.min(plain(young));
        let twist = bent.min(plain(shear * torsion / (a + b)));
        [[along, bent, bent], [twist, bent, bent]]
    }

    /// The mass of a plate.
    ///
    /// A plate has the mass of half a section on each side, but the inertia of
    /// the profile alone: this is what makes frequencies accurate with few
    /// sections. The mass of the plates at the ends sits a little inside, such
    /// that a rigid beam has exactly its mass, its centre and its inertia.
    pub(crate) fn plate(&self, index: usize) -> MassProperties {
        let n = float(self.count());
        let (first, last) = (index == 0, index == self.count());
        let part = if first || last { 0.5 } else { 1.0 };
        let slice = part * self.material.density * self.section();
        let inside = 0.5 * self.length * (1.0 - (1.0 - 2.0 / (3.0 * n)).sqrt());
        let place = if first { inside } else { -inside };
        let [y, z] = self.profile.bending.map(|own| slice * own);
        let mut own = MassProperties::principal(slice * self.profile.area, [y + z, y, z]);
        own.centre[0] = if first || last { place } else { 0.0 };
        own
    }

    /// What a plate looks like: the halves of the sections beside it.
    pub(crate) fn look(&self, index: usize) -> Vec<Solid> {
        let h = self.section();
        let (first, last) = (index == 0, index == self.count());
        let from = if first { 0.0 } else { -0.5 * h };
        let to = if last { 0.0 } else { 0.5 * h };
        let place = |x: f64| -> Vector { [x, 0.0, 0.0] };
        let middle = place(f64::midpoint(from, to));
        match self.profile.outline {
            Outline::Round(radius) => {
                let rotation = Frame::along([1.0, 0.0, 0.0]);
                let frame = Frame { position: middle, rotation };
                let mut found = vec![Shape::Cylinder { radius, height: to - from }.at(frame)];
                // Balls fill the gaps that open where the beam bends.
                if !last {
                    found.push(Shape::Sphere { radius }.at(Frame::at(place(to))));
                }
                found
            }
            Outline::Block([y, z]) => {
                vec![Shape::Block { size: [to - from, y, z] }.at(Frame::at(middle))]
            }
        }
    }

    /// Where the joint of a section is on the parent, for a side.
    pub(crate) fn step(&self, side: f64) -> Frame {
        let mut position = zero();
        position[0] = side * self.section();
        Frame::at(position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(actual: f64, expected: f64, relative: f64) {
        assert!((actual / expected - 1.0).abs() < relative, "{actual} is not {expected}");
    }

    /// Published factors: S. Timoshenko and J. N. Goodier, *Theory of
    /// Elasticity*, chapter on torsion: 0.1406, 0.229 and 0.312 for sides of
    /// the ratio 1, 2 and 10.
    #[test]
    fn rectangles_twist_as_tables_say() {
        for (ratio, factor) in [(1.0, 0.1406), (2.0, 0.229), (10.0, 0.312)] {
            for own in [Profile::rectangle(ratio, 1.0), Profile::rectangle(1.0, ratio)] {
                near(own.torsion, factor * ratio, 2e-3);
            }
        }
    }

    /// Factors of G. R. Cowper, J. Appl. Mech. 33, 335 (1966), for a ratio of
    /// Poisson of 0.3: 0.886 for a round bar, 0.531 for a thin tube and 0.850
    /// for a rectangle.
    #[test]
    fn areas_for_shear_are_those_of_cowper() {
        let part = |own: Profile| own.shear[0] / own.area;
        near(part(Profile::round(0.3)), 0.886, 1e-3);
        near(part(Profile::tube(0.9999, 1.0)), 0.531, 2e-3);
        near(part(Profile::rectangle(2.0, 1.0)), 0.850, 1e-3);
    }

    #[test]
    fn plates_have_the_mass_of_a_rigid_beam() {
        let profile = Profile::rectangle(0.03, 0.02);
        for sections in [1, 2, 3, 10, 57] {
            let beam = Beam::new(0.8, profile, Material::aluminium()).divided(sections);
            let whole = (0..=sections).fold(MassProperties::NONE, |sum, k| {
                let place = Frame::at([0.8 * float(k) / float(sections), 0.0, 0.0]);
                sum.joined(&beam.plate(k).placed(&place))
            });
            let mass = 0.8 * 0.03 * 0.02 * 2700.0;
            let block = MassProperties::block(mass, [0.8, 0.03, 0.02]);
            near(whole.mass, mass, 1e-13);
            near(whole.centre[0], 0.4, 1e-13);
            for k in 0..3 {
                near(whole.inertia[k][k], block.inertia[k][k], 1e-12);
            }
        }
    }
}
