//! Mooring lines that move: masses joined by elastic pieces, in moving water and
//! on the seabed.
//!
//! The model is that of M. Hall and A. Goupee, *Ocean Engineering* 104, 590
//! (2015): each mass has half of the pieces beside it, with their weight, their
//! lift, the water that they take along, and the drag along and across the line.
//! Pieces stretch and brake their stretching, but they do not bend. Here the
//! places and the velocities of all masses are states of the equations of the
//! whole mechanism, which an implicit method solves. So a stiff line does not ask
//! for steps as short as its fastest vibration.
//!
//! An energy belongs to all forces that do not brake. What is left of the work is
//! what the line loses: to stretching, drag, the seabed, and the water that turns
//! with it.

use std::array::from_fn;

use rustscape_ir::Diagnostic;
use rustscape_waves::Catenary;

use crate::assembled::Assembled;
use crate::joint::Joint;
use crate::kept::{HAS_ROOM, miss};
use crate::layout::Layout;
use crate::mass::MassProperties;
use crate::math::{Frame, Scalar, Vector, add, constant, dot, length, scale, sub, unit, zero};
use crate::mechanism::{BodyId, Mechanism, invalid};
use crate::sea::{Stream, Swell};
use crate::shape::{Ground, Hook, Strut, settle};
use crate::water::{AddedMass, Water, Wet, seat_of};
use crate::world::{Loads, Moving, carrier};

/// Below this speed in m/s, drag passes smoothly through zero.
const SLOW: f64 = 1e-6;

/// The speed in m/s at which friction on the seabed has most of its size.
const CREEP: f64 = 0.01;

/// How many pieces a line has if nothing is said.
const PIECES: usize = 20;

/// Most pieces of a line.
pub(crate) const MOST: usize = 500;

/// Of the damping with which a free piece just does not swing, the part that its
/// material has if nothing is said.
const DAMPED: f64 = 0.8;

/// What a line is made of: a chain, a rope or a wire.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rope {
    /// The mass of a metre in kg, outside of the water.
    pub mass: f64,
    /// The diameter in m of a round rope with the same volume. For a chain it is
    /// about 1.8 times that of its bars.
    pub diameter: f64,
    /// The tension in N at which it would have twice its length: Young's modulus
    /// times the cross section.
    pub stiffness: f64,
    /// The tension in N for a stretching of one per second. Without it, each piece
    /// has 80 % of the damping at which it just does not swing by itself.
    pub damping: Option<f64>,
    /// The coefficients of drag along the line, for its skin, and across it, for
    /// its diameter.
    pub drag: [f64; 2],
    /// The coefficients of added mass along the line and across it, for its volume.
    pub added: [f64; 2],
}

impl Rope {
    /// A smooth rope: a drag of 0.01 along it and 1.2 across it, and an added mass
    /// of 1 across it.
    #[must_use]
    pub fn new(mass: f64, diameter: f64, stiffness: f64) -> Self {
        let (drag, added) = ([0.01, 1.2], [0.0, 1.0]);
        Self { mass, diameter, stiffness, damping: None, drag, added }
    }

    fn area(&self) -> f64 {
        std::f64::consts::FRAC_PI_4 * self.diameter * self.diameter
    }

    fn numbers(&self) -> [f64; 8] {
        let ([a, b], [c, d]) = (self.drag, self.added);
        [self.mass, self.diameter, self.stiffness, self.damping.unwrap_or(0.0), a, b, c, d]
    }
}

/// A part of a line that is made of one material.
#[derive(Debug, Clone, PartialEq)]
struct Section {
    length: f64,
    rope: Rope,
    pieces: Option<usize>,
}

/// A weight or a float on a line.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Clump {
    mass: f64,
    volume: f64,
    area: f64,
}

/// The seabed under lines.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Bed {
    /// In N/m^3: the pressure for each metre by which a line sinks in.
    stiffness: f64,
    braking: f64,
    friction: f64,
}

impl Bed {
    /// Soft clay, into which a chain sinks by one or two centimetres. A harder one is not
    /// better known, and a run follows each touch of it with smaller steps.
    pub(crate) const USUAL: Self = Self { stiffness: 3e5, braking: 10.0, friction: 0.0 };
}

/// A mooring line that moves by itself in the water.
///
/// It goes from a point of one body to a point of another one; an end at the
/// ground is an anchor. Between them are one or more sections, and weights or
/// floats may hang where two sections meet. Where several lines meet, they end at
/// a [`knot`](Mechanism::knot).
///
/// The surface of the water at rest is the plane `z = 0`. The line feels the waves
/// and the current of the [`Waves`](crate::Waves) of its mechanism as they are
/// where it rests.
///
/// ```
/// use rustscape_multibody::{BodyId, Joint, MassProperties, Mechanism, MooringLine, Rope};
///
/// let mut m = Mechanism::new("buoy");
/// let float = m.body("float", MassProperties::sphere(5e3, 1.0));
/// m.joint("fixed", BodyId::GROUND, float, Joint::fixed());
/// let chain = Rope::new(20.0, 0.05, 8e7);
/// let line = MooringLine::new((BodyId::GROUND, [60.0, 0.0, -30.0]), (float, [0.0; 3]))
///     .section(80.0, chain)
///     .on_seabed(30.0);
/// m.mooring_line("line", line);
/// let own = m.assemble().map_err(|mut errors| errors.remove(0))?;
/// // It starts at rest: a part of it lies on the seabed, and sinks in a little.
/// let sunk = -30.0 - own.line_start("line")[1][2];
/// assert!(sunk > 0.0 && sunk < 0.02, "{sunk}");
/// # Ok::<(), rustscape_ir::Diagnostic>(())
/// ```
#[derive(Debug, Clone, PartialEq)]
pub struct MooringLine {
    pub(crate) ends: [(BodyId, Vector); 2],
    sections: Vec<Section>,
    /// What hangs at the end of each section but the last one.
    clumps: Vec<Clump>,
    density: f64,
    depth: Option<f64>,
    bed: Bed,
    calm: bool,
    pub(crate) accounted: bool,
    /// The parts of its mass that move with bodies.
    pub(crate) mass: AddedMass,
}

impl MooringLine {
    /// A line between points of two bodies, without any section yet.
    #[must_use]
    pub fn new(first: (BodyId, Vector), second: (BodyId, Vector)) -> Self {
        Self {
            ends: [first, second],
            sections: Vec::new(),
            clumps: Vec::new(),
            density: 1025.0,
            depth: None,
            bed: Bed::USUAL,
            calm: false,
            accounted: false,
            mass: AddedMass::new(&[], Vec::new()),
        }
    }

    /// Goes on with a length in m of a material. The length is that without
    /// tension.
    #[must_use]
    pub fn section(mut self, length: f64, rope: Rope) -> Self {
        self.clumps.resize(self.sections.len(), Clump::default());
        self.sections.push(Section { length, rope, pieces: None });
        self
    }

    /// Divides the last section into this many pieces. Without it, the whole line
    /// has 20 pieces, shared by length.
    #[must_use]
    pub fn in_pieces(mut self, pieces: usize) -> Self {
        if let Some(own) = self.sections.last_mut() {
            own.pieces = Some(pieces);
        }
        self
    }

    /// Hangs something at the end of the last section, before the next one: its
    /// mass in kg, its volume in m^3, and its area in m^2 times its coefficient of
    /// drag. With much volume it is a float. It takes half of the water along that it
    /// displaces, as a ball does.
    #[must_use]
    pub fn carrying(mut self, mass: f64, volume: f64, area: f64) -> Self {
        self.clumps.resize(self.sections.len(), Clump::default());
        if let Some(own) = self.clumps.last_mut() {
            *own = Clump { mass, volume, area };
        }
        self
    }

    /// Sets the density of the water in kg/m^3; 1025 without this. With zero, the
    /// line hangs in the air.
    #[must_use]
    pub fn in_water(mut self, density: f64) -> Self {
        self.density = density;
        self
    }

    /// Puts a level seabed at this depth in m. Without this, there is one if the sea
    /// of the mechanism has a depth. All lines have the same seabed.
    #[must_use]
    pub fn on_seabed(mut self, depth: f64) -> Self {
        self.depth = Some(depth);
        self
    }

    /// Describes the seabed: how much pressure it has for each metre that a line
    /// sinks in, in N/m^3; how much it brakes, in s/m, where one over this number is
    /// the speed at which its force is lost when a line leaves it; and its friction, as
    /// a part of the force. Without this they are 3e5, 10 and zero.
    #[must_use]
    pub fn with_ground(mut self, stiffness: f64, braking: f64, friction: f64) -> Self {
        self.bed = Bed { stiffness, braking, friction };
        self
    }

    /// Leaves out the motion of the water in the waves. The current stays. A sea of
    /// hundreds of waves takes much time for each point of a line.
    #[must_use]
    pub fn in_calm_water(mut self) -> Self {
        self.calm = true;
        self
    }

    /// Records its `energy` and its `power`, which can double the time of a run. The
    /// account of energy of the mechanism has both in any case.
    #[must_use]
    pub fn with_energy(mut self) -> Self {
        self.accounted = true;
        self
    }

    /// The thickness of its thickest section.
    pub(crate) fn diameter(&self) -> f64 {
        self.sections.iter().map(|own| own.rope.diameter).fold(0.0, f64::max)
    }

    /// How many pieces each section has.
    fn pieces(&self) -> Vec<usize> {
        let whole: f64 = self.sections.iter().map(|own| own.length).sum();
        let one = |own: &Section| {
            own.pieces.unwrap_or_else(|| {
                let share = crate::float(PIECES) * own.length / whole;
                (1..=PIECES).find(|k| crate::float(*k) + 0.5 > share).unwrap_or(PIECES)
            })
        };
        self.sections.iter().map(one).collect()
    }

    fn problem(&self) -> Option<String> {
        if self.sections.is_empty() {
            return Some("needs a section with a length".into());
        }
        if self.clumps.len() >= self.sections.len() && !self.clumps.is_empty() {
            return Some(
                "has a weight or a float behind its last section; put a section there, \
                         or give the mass to the body at its end"
                    .into(),
            );
        }
        let positive = |x: f64| x > 0.0 && x.is_finite();
        let natural = |x: f64| x >= 0.0 && x.is_finite();
        for own in &self.sections {
            let Rope { mass, diameter, stiffness, .. } = own.rope;
            if ![own.length, mass, diameter, stiffness].into_iter().all(positive) {
                return Some(
                    "needs a length, a mass, a diameter and a stiffness above zero".into(),
                );
            }
            if !own.rope.numbers().into_iter().all(natural) {
                return Some("has a drag, an added mass or a damping below zero".into());
            }
            if own.pieces == Some(0) {
                return Some("has a section without pieces".into());
            }
        }
        if self
            .pieces()
            .into_iter()
            .try_fold(0_usize, usize::checked_add)
            .is_none_or(|own| own > MOST)
        {
            return Some(format!("has more than {MOST} pieces"));
        }
        let clumps = self.clumps.iter().flat_map(|own| [own.mass, own.volume, own.area]);
        let Bed { stiffness, braking, friction } = self.bed;
        if !clumps.chain([self.density, stiffness, braking, friction]).all(natural) {
            return Some("has a weight, a density or a number of the seabed below zero".into());
        }
        if self.depth.is_some_and(|own| !positive(own)) {
            return Some("needs a depth above zero".into());
        }
        let ends = self.ends.iter().flat_map(|(_, point)| point);
        (!ends.into_iter().all(|x| x.is_finite())).then(|| "has an end at no place".into())
    }

    /// The masses and pieces of the line. `gravity` is the size of that of the
    /// mechanism.
    fn divided(&self, gravity: f64) -> (Vec<Lump>, Vec<Piece>) {
        let mut masses = vec![Lump::default()];
        let mut pieces = Vec::new();
        for (number, (own, count)) in self.sections.iter().zip(self.pieces()).enumerate() {
            let Section { length, rope, .. } = own;
            let length = length / crate::float(count);
            // The mass that swings along a piece takes hardly any water along.
            let usual = DAMPED * length * (rope.stiffness * rope.mass).sqrt();
            let damping = rope.damping.unwrap_or(usual);
            let half = Lump::half(rope, length, (self.density, gravity), self.bed.stiffness);
            for _ in 0..count {
                pieces.push(Piece { length, stiffness: rope.stiffness, damping });
                if let Some(last) = masses.last_mut() {
                    last.join(&half);
                }
                masses.push(half);
            }
            if let (Some(clump), Some(last)) = (self.clumps.get(number), masses.last_mut()) {
                last.join(&Lump::clump(clump, (self.density, gravity), self.bed.stiffness));
            }
        }
        (masses, pieces)
    }

    /// What moves with the bodies at its ends.
    fn ended(&self) -> AddedMass {
        if self.problem().is_some() {
            return AddedMass::new(&[], Vec::new());
        }
        let (masses, _) = self.divided(1.0);
        let sides = self.ends.iter().zip([masses.first(), masses.last()]);
        let sides = sides.filter(|((body, _), _)| *body != BodyId::GROUND);
        let sides = sides.map(|((body, point), mass)| {
            ((*body, Frame::at(*point)), mass.map_or(0.0, |own| own.mass + own.added[1]))
        });
        let (seats, masses): (Vec<_>, Vec<f64>) = sides.unzip();
        let size = 6 * seats.len();
        let entry = |i: usize, k: usize| if i == k && i % 6 < 3 { masses[i / 6] } else { 0.0 };
        let matrix = (0..size).map(|i| (0..size).map(|k| entry(i, k)).collect()).collect();
        AddedMass::new(&seats, matrix)
    }
}

/// What is known of one mass of a line, or of a knot.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Lump {
    /// In kg, without water.
    mass: f64,
    /// The mass of the water that it displaces, and that it takes along with motions
    /// along the line and across it.
    displaced: f64,
    added: [f64; 2],
    /// The weight outside of the water and the lift in it, in N.
    weight: f64,
    /// The weight that the body of a knot has already.
    borne: f64,
    lift: f64,
    /// Half of the height over which the lift is lost at the surface.
    half: f64,
    /// Drag along the line and across it, and that which is the same in all
    /// directions, in N for 1 m/s.
    drag: [f64; 2],
    round: f64,
    /// The stiffness of the seabed under it in N/m.
    ground: f64,
}

impl Lump {
    /// Half of a piece.
    fn half(rope: &Rope, length: f64, (density, gravity): (f64, f64), bed: f64) -> Self {
        let length = 0.5 * length;
        let water = density * rope.area() * length;
        let skin = 0.5 * density * rope.diameter * length;
        Self {
            mass: rope.mass * length,
            displaced: water,
            added: rope.added.map(|own| own * water),
            weight: rope.mass * length * gravity,
            lift: water * gravity,
            half: length.max(0.5 * rope.diameter),
            drag: [skin * std::f64::consts::PI * rope.drag[0], skin * rope.drag[1]],
            round: 0.0,
            borne: 0.0,
            ground: bed * rope.diameter * length,
        }
    }

    fn clump(own: &Clump, (density, gravity): (f64, f64), bed: f64) -> Self {
        let water = density * own.volume;
        // The seabed carries it on the side of a cube; without a volume it is of steel.
        let volume = own.volume.max(own.mass / 7850.0);
        Self {
            mass: own.mass,
            displaced: water,
            added: [0.5 * water; 2],
            weight: own.mass * gravity,
            lift: water * gravity,
            half: 0.5 * libm::cbrt(volume),
            round: 0.5 * density * own.area,
            ground: bed * libm::pow(volume, 2.0 / 3.0),
            ..Self::default()
        }
    }

    fn join(&mut self, other: &Self) {
        self.mass += other.mass;
        self.displaced += other.displaced;
        self.added = from_fn(|k| self.added[k] + other.added[k]);
        self.weight += other.weight;
        self.lift += other.lift;
        self.half = self.half.max(other.half);
        self.drag = from_fn(|k| self.drag[k] + other.drag[k]);
        self.round += other.round;
        self.ground += other.ground;
    }

    /// The way in m over which the seabed becomes stiff: about that by which this mass
    /// sinks in at rest. A sudden contact would cost a run many small steps.
    fn sink(&self) -> f64 {
        ((self.weight + self.borne - self.lift) / self.ground.max(f64::MIN_POSITIVE)).max(1e-4)
    }

    /// The part of it that is under water in a sea at rest.
    fn part_below(&self, height: f64) -> f64 {
        if self.half > 0.0 {
            ((self.half - height) / (2.0 * self.half)).clamp(0.0, 1.0)
        } else {
            f64::from(u8::from(height < 0.0))
        }
    }

    /// The sum of its weight and its lift.
    fn size(&self) -> f64 {
        self.weight + self.borne + self.lift
    }

    /// Whether the water does anything here. A weight without a volume can have drag.
    fn feels_water(&self) -> bool {
        self.displaced > 0.0 || self.round > 0.0
    }

    /// Whether the direction of the line matters.
    fn has_sides(&self) -> bool {
        self.drag != [0.0; 2] || self.added[0] != self.added[1]
    }

    /// The drag of water that passes with this velocity, all of it under water.
    fn dragged(&self, along: &Vector, passing: &Vector) -> Vector {
        let forward = scale(along, &dot(along, passing));
        let aside = sub(passing, &forward);
        let part = |v: &Vector, by: f64| scale(v, &(by * length(v)));
        let sides = add(&part(&forward, self.drag[0]), &part(&aside, self.drag[1]));
        add(&sides, &part(passing, self.round))
    }

    /// Everything but tension that acts at a place.
    fn around<T: Scalar>(
        &self,
        (place, speed): (&Vector<T>, &Vector<T>),
        along: Option<&Vector<T>>,
        (stream, swell): (&Stream, Option<&Swell<T>>),
        floor: Option<&Floor>,
        keep: &mut dyn FnMut(T) -> T,
    ) -> Around<T> {
        let number = |x: f64| T::from(x);
        let height = place[2].clone();
        let mut own = Around {
            force: [number(0.0), number(0.0), number(-self.weight)],
            energy: number(self.weight) * height.clone(),
            taken: number(0.0),
        };
        if self.feels_water() {
            self.wetted((place, speed), along, (stream, swell), &mut own, keep);
        }
        if let Some(floor) = floor.filter(|_| self.ground > 0.0) {
            let deep = number(floor.height) - height;
            let deep = keep(deep.clone().if_positive_quietly(deep, number(0.0)));
            // Its stiffness grows from zero over the first bit of the way.
            let soft = self.sink();
            let over = deep.clone() - number(soft);
            let over = keep(over.clone().if_positive_quietly(over, number(0.0)));
            let squares = [&deep, &over].map(|own| own.clone() * own.clone());
            let up = keep(
                number(self.ground / (2.0 * soft)) * (squares[0].clone() - squares[1].clone()),
            );
            let [deep, over] = [deep * squares[0].clone(), over * squares[1].clone()];
            own.energy = own.energy + number(self.ground / (6.0 * soft)) * (deep - over);
            let factor = number(1.0) - number(floor.bed.braking) * speed[2].clone();
            let factor = factor.clone().if_positive_quietly(factor, number(0.0));
            let push = keep(up.clone() * factor);
            own.taken = own.taken - (push.clone() - up) * speed[2].clone();
            own.force[2] = own.force[2].clone() + push.clone();
            if floor.bed.friction > 0.0 {
                let square =
                    speed[0].clone() * speed[0].clone() + speed[1].clone() * speed[1].clone();
                let size = (square.clone() + number(CREEP * CREEP)).sqrt();
                let rub = keep(number(floor.bed.friction) * push / size);
                own.taken = own.taken + rub.clone() * square;
                for axis in 0..2 {
                    own.force[axis] = own.force[axis].clone() - rub.clone() * speed[axis].clone();
                }
            }
        }
        own.force = own.force.map(&mut *keep);
        own
    }

    /// Adds what the water does.
    fn wetted<T: Scalar>(
        &self,
        (place, speed): (&Vector<T>, &Vector<T>),
        along: Option<&Vector<T>>,
        (stream, swell): (&Stream, Option<&Swell<T>>),
        own: &mut Around<T>,
        keep: &mut dyn FnMut(T) -> T,
    ) {
        let number = |x: f64| T::from(x);
        let height = place[2].clone();
        // The part that is under water: one below, zero above the surface.
        let part = (number(self.half) - height.clone()) / number(2.0 * self.half);
        let part = part.clone().if_positive_quietly(part, number(0.0));
        let part = keep(part);
        let part =
            keep((part.clone() - number(1.0)).if_positive_quietly(number(1.0), part.clone()));
        let below = keep(-height - number(self.half));
        let below = below.clone().if_positive_quietly(below, number(0.0));
        let risen = number(self.half) * part.clone() * part.clone() + below;
        own.energy = own.energy.clone() + number(self.lift) * risen;
        own.force[2] = own.force[2].clone() + number(self.lift) * part.clone();
        let (flow, change) = stream.water(swell, keep);
        let passing = sub(&flow, speed).map(&mut *keep);
        let mut push = zero();
        let mut split = |v: &Vector<T>| match along {
            Some(along) => {
                let forward = keep(dot(along, v));
                let forward = scale(along, &forward);
                let aside = sub(v, &forward).map(&mut *keep);
                [forward.map(&mut *keep), aside]
            }
            None => [zero(), v.clone()],
        };
        let sides = split(&passing);
        let changes = change.map(|own| split(&own));
        for (side, drag) in
            sides.iter().chain([&passing]).zip([self.drag[0], self.drag[1], self.round])
        {
            if drag > 0.0 {
                let size = (dot(side, side) + number(SLOW * SLOW)).sqrt();
                push = add(&push, &scale(side, &keep(number(drag) * size)));
            }
        }
        if let Some(changes) = changes {
            for (side, added) in changes.iter().zip(self.added) {
                push = add(&push, &scale(side, &number(self.displaced + added)));
            }
        }
        let push = push.map(|own| keep(own * part.clone()));
        own.taken = own.taken.clone() - dot(&push, speed);
        own.force = add(&own.force, &push);
    }
}

/// What acts at a place without the tension of lines.
struct Around<T> {
    force: Vector<T>,
    energy: T,
    taken: T,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Piece {
    length: f64,
    stiffness: f64,
    damping: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Floor {
    height: f64,
    bed: Bed,
}

/// A place where lines meet, or something that hangs from one.
///
/// It is a body that moves freely and does not turn. The seabed holds it as it does
/// the first line that ends here, on the side of a cube with its volume. See
/// [`Mechanism::knot`].
#[derive(Debug, Clone, PartialEq)]
pub struct Knot {
    pub(crate) mass: f64,
    volume: f64,
    area: f64,
    density: f64,
    start: Option<Vector>,
}

impl Knot {
    /// A knot with a mass in kg above zero.
    #[must_use]
    pub fn new(mass: f64) -> Self {
        Self { mass, volume: 0.0, area: 0.0, density: 1025.0, start: None }
    }

    /// Sets its volume in m^3, which lifts it, and its area in m^2 times its
    /// coefficient of drag. It takes half of the water along that it displaces.
    #[must_use]
    pub fn with_volume(mut self, volume: f64, area: f64) -> Self {
        (self.volume, self.area) = (volume, area);
        self
    }

    /// Sets the density of the water in kg/m^3; 1025 without this.
    #[must_use]
    pub fn in_water(mut self, density: f64) -> Self {
        self.density = density;
        self
    }

    /// Sets where it starts. Without this, it starts where all lines are at rest
    /// while the other bodies are held at their places.
    #[must_use]
    pub fn starting_at(mut self, place: Vector) -> Self {
        self.start = Some(place);
        self
    }

    fn clump(&self) -> Clump {
        Clump { mass: self.mass, volume: self.volume, area: self.area }
    }
}

/// A [`Knot`] with its body, in the water.
#[derive(Debug, Clone)]
pub(crate) struct Tied {
    pub seat: (BodyId, Frame),
    joint: usize,
    knot: Knot,
    /// The water that it takes along.
    pub mass: AddedMass,
}

impl Tied {
    fn mass_in(&self, gravity: f64, bed: &Bed) -> Lump {
        let own = Lump::clump(&self.knot.clump(), (self.knot.density, gravity), bed.stiffness);
        Lump { weight: 0.0, borne: own.weight, ..own }
    }
}

/// What is known of a line or of a knot before a run.
#[derive(Debug, Clone)]
pub(crate) struct Hung {
    masses: Vec<Lump>,
    pieces: Vec<Piece>,
    floor: Option<Floor>,
    /// Where all masses are at the start, and how the water moves there.
    places: Vec<Vector>,
    streams: Vec<Stream>,
}

/// What a line or a knot does at a moment.
pub(crate) struct Hanging<T> {
    pub loads: Loads<T>,
    /// How fast the states change: three velocities and three accelerations for each
    /// mass that is not at an end.
    pub changes: Vec<T>,
    pub energy: T,
    /// The power that is lost, less what the water gives.
    pub taken: T,
    /// The size of the force on the line at both ends.
    pub tensions: Vec<T>,
}

impl Hung {
    /// The states at the start: places, then velocities, for each inner mass.
    pub fn start(&self) -> Vec<f64> {
        let inner = self.places.len().saturating_sub(1).max(1);
        let one = |own: &Vector| [own[0], own[1], own[2], 0.0, 0.0, 0.0];
        self.places[1..inner].iter().flat_map(one).collect()
    }

    /// What the line does for the states of its masses.
    #[expect(clippy::too_many_lines, reason = "one step after the other for each mass")]
    #[inline(never)]
    fn act<T: Scalar>(
        &self,
        (layout, seats): (&Layout, &[(BodyId, Vector)]),
        moving: &[Option<Moving<T>>],
        states: &[T],
        swell: Option<&Swell<T>>,
        keep: &mut dyn FnMut(T) -> T,
    ) -> Hanging<T> {
        let number = |x: f64| T::from(x);
        let ends: Vec<_> = seats
            .iter()
            .map(|(body, point)| {
                let seat = seat_of(layout, &(*body, Frame::at(*point)));
                let own = carrier(moving, &seat);
                let place = own.pose.point(&constant(seat.frame.position)).map(&mut *keep);
                let speed = own.at(&place).map(&mut *keep);
                (seat.segment, own, place, speed)
            })
            .collect();
        let inner = states
            .as_chunks::<6>()
            .0
            .iter()
            .map(|own| (from_fn(|k| own[k].clone()), from_fn(|k| own[3 + k].clone())));
        let last = self.masses.len() - 1;
        let mut all: Vec<(Vector<T>, Vector<T>)> = Vec::with_capacity(self.masses.len());
        all.extend(ends.first().map(|(.., place, speed)| (place.clone(), speed.clone())));
        all.extend(inner);
        all.extend(ends.get(1).map(|(.., place, speed)| (place.clone(), speed.clone())));
        let (mut energy, mut taken) = (number(0.0), number(0.0));
        let mut ways = Vec::with_capacity(self.pieces.len());
        for (own, sides) in self.pieces.iter().zip(all.windows(2)) {
            let way = sub(&sides[1].0, &sides[0].0).map(&mut *keep);
            let far = keep((dot(&way, &way) + number(1e-24)).sqrt());
            let way = way.map(|x| keep(x / far.clone()));
            let rate = keep(dot(&way, &sub(&sides[1].1, &sides[0].1)));
            let more = keep(far - number(own.length));
            let stretched = keep(more.clone().if_positive_quietly(more.clone(), number(0.0)));
            let elastic = number(own.stiffness / own.length) * stretched.clone();
            energy = energy + number(0.5) * elastic.clone() * stretched;
            // It never pushes, whatever its damping says.
            let whole = number(own.stiffness / own.length) * more
                + number(own.damping / own.length) * rate.clone();
            let whole = keep(whole);
            let tension = keep(whole.clone().if_positive_quietly(whole, number(0.0)));
            taken = taken + (tension.clone() - elastic) * rate;
            let pull = way.each_ref().map(|x| keep(x.clone() * tension.clone()));
            ways.push((way, pull));
        }
        let mut found = Hanging {
            loads: Vec::new(),
            changes: Vec::with_capacity(states.len()),
            energy,
            taken,
            tensions: Vec::new(),
        };
        for (k, (mass, stream)) in self.masses.iter().zip(&self.streams).enumerate() {
            let (place, speed) = &all[k];
            let is_end = k == 0 || k == last;
            let mut turning = None;
            let along = if !mass.has_sides() {
                None
            } else if is_end {
                ways.get(k.min(last.saturating_sub(1))).map(|own| own.0.clone())
            } else {
                let way = sub(&all[k + 1].0, &all[k - 1].0).map(&mut *keep);
                let far = keep((dot(&way, &way) + number(1e-24)).sqrt());
                let along = way.map(|x| keep(x / far.clone()));
                let rate = scale(&sub(&all[k + 1].1, &all[k - 1].1), &(number(1.0) / far));
                turning = Some(rate.map(&mut *keep));
                Some(along)
            };
            let around = mass.around(
                (place, speed),
                along.as_ref(),
                (stream, swell),
                self.floor.as_ref(),
                keep,
            );
            found.energy = found.energy + around.energy;
            found.taken = found.taken + around.taken;
            let mut force = around.force;
            if let Some((_, pull)) = ways.get(k) {
                force = add(&force, pull);
            }
            if let Some((_, pull)) = k.checked_sub(1).and_then(|k| ways.get(k)) {
                force = sub(&force, pull);
            }
            let force = force.map(&mut *keep);
            if is_end {
                let end = &ends[usize::from(k > 0)];
                if let Some(segment) = end.0 {
                    found.loads.push((segment, end.1.load(place, &force)));
                }
                found.tensions.push((dot(&force, &force) + number(1e-6)).sqrt());
                continue;
            }
            let heavy = mass.mass + mass.added[1];
            let more = mass.added[0] - mass.added[1];
            let mut pushed = force;
            let square = dot(speed, speed);
            found.energy = found.energy + number(0.5 * heavy) * square;
            if let (Some(along), Some(turning)) = (&along, turning)
                && more != 0.0
            {
                // The mass along the line differs from that across it.
                let forward = keep(dot(along, &pushed));
                pushed = sub(&pushed, &scale(along, &(number(more / (heavy + more)) * forward)));
                let ahead = keep(dot(along, speed));
                found.energy = found.energy + number(0.5 * more) * ahead.clone() * ahead.clone();
                let aside = dot(&turning, speed) - dot(&turning, along) * ahead.clone();
                found.taken = found.taken - number(more) * ahead * aside;
            }
            found.changes.extend(speed.clone());
            found.changes.extend(pushed.map(|own| own * number(1.0 / heavy)));
        }
        found
    }
}

/// All lines and knots, with what is known of them.
fn all(own: &Assembled) -> impl Iterator<Item = (&Wet, &Hung, Vec<(BodyId, Vector)>)> {
    own.mechanism.waters.iter().zip(&own.streams).filter_map(|(wet, stream)| {
        let seats = match &wet.water {
            Water::Line(own) => own.ends.to_vec(),
            Water::Knot(own) => vec![(own.seat.0, [0.0; 3])],
            _ => return None,
        };
        Some((wet, stream.hung.as_deref()?, seats))
    })
}

/// What all lines and knots do, each with its item. `states` gives those of one
/// line.
#[inline(never)]
pub(crate) fn hanging<'a, T: Scalar>(
    own: &'a Assembled,
    moving: &[Option<Moving<T>>],
    time: &T,
    states: &mut dyn FnMut(&Wet, &Hung) -> Vec<T>,
    keep: &mut dyn FnMut(T) -> T,
) -> Vec<(&'a Wet, Hanging<T>)> {
    if !HAS_ROOM {
        return Vec::new();
    }
    let mut swell = None;
    let mut found = Vec::new();
    for (wet, hung, seats) in all(own) {
        if swell.is_none() {
            swell = own.mechanism.sea().map(|(_, waves)| Swell::new(&waves.sea, time, keep));
        }
        let states = states(wet, hung);
        let acts = hung.act((&own.layout, &seats), moving, &states, swell.as_ref(), keep);
        found.push((wet, acts));
    }
    found
}

/// The loads of all lines at the shape in which they start.
#[inline(never)]
pub(crate) fn hanging_at_start(
    own: &Assembled,
    moving: &[Option<Moving<f64>>],
    time: f64,
) -> Vec<(String, Hanging<f64>)> {
    let found = hanging(own, moving, &time, &mut |_, hung| hung.start(), &mut |x| x);
    found.into_iter().map(|(wet, own)| (wet.name.clone(), own)).collect()
}

/// Finds the shape of all lines at rest, and puts knots without a start there.
/// Gives what is known of each item of the water that is a line or a knot, and a
/// warning for lines that find no rest.
#[expect(clippy::too_many_lines, reason = "the lists it makes refer to each other")]
#[inline(never)]
pub(crate) fn hang(
    mechanism: &Mechanism,
    layout: &Layout,
    poses: &[Frame],
    positions: &mut [f64],
) -> (Vec<Option<Hung>>, Vec<Diagnostic>) {
    if !HAS_ROOM {
        return (Vec::new(), Vec::new());
    }
    let gravity = length(&mechanism.gravity);
    let depth = mechanism.floor();
    let mut found: Vec<Option<Hung>> = Vec::new();
    let mut hooks: Vec<Hook> = Vec::new();
    let mut struts: Vec<Strut> = Vec::new();
    // For each item the places of its masses in the list of hooks.
    let mut members: Vec<Vec<usize>> = vec![Vec::new(); mechanism.waters.len()];
    // First those that move between known places, then the knots, so that few
    // numbers depend on each other.
    let place_of = |(body, point): &(BodyId, Vector)| {
        let seat = seat_of(layout, &(*body, Frame::at(*point)));
        seat.segment.map_or(seat.frame.position, |own| poses[own].point(&seat.frame.position))
    };
    let knots: Vec<(usize, &Tied)> = mechanism
        .waters
        .iter()
        .enumerate()
        .filter_map(
            |(k, wet)| if let Water::Knot(own) = &wet.water { Some((k, &**own)) } else { None },
        )
        .collect();
    let loose = |body: BodyId| {
        knots.iter().position(|(_, own)| own.seat.0 == body && own.knot.start.is_none())
    };
    let guesses: Vec<Vector> = knots
        .iter()
        .map(|(_, own)| guess(mechanism, own, &place_of, &|body| loose(body).is_some()))
        .collect();
    let end = |own: &(BodyId, Vector)| loose(own.0).map_or_else(|| place_of(own), |k| guesses[k]);
    let mut ties: Vec<(usize, usize)> = Vec::new();
    for (index, wet) in mechanism.waters.iter().enumerate() {
        let own = match &wet.water {
            Water::Line(own) => own,
            Water::Knot(own) => {
                // It lies on the same seabed as the first line that ends here.
                let mut lines = mechanism.waters.iter().filter_map(|wet| match &wet.water {
                    Water::Line(line) => Some(line),
                    _ => None,
                });
                let line = lines.find(|line| line.ends.iter().any(|(body, _)| *body == own.seat.0));
                let bed = line.map_or(Bed::USUAL, |line| line.bed);
                let floor = depth.map(|height| Floor { height, bed });
                found.push(Some(Hung {
                    masses: vec![own.mass_in(gravity, &bed)],
                    pieces: Vec::new(),
                    floor,
                    places: Vec::new(),
                    streams: Vec::new(),
                }));
                continue;
            }
            _ => {
                found.push(None);
                continue;
            }
        };
        let (masses, pieces) = own.divided(gravity);
        let floor = depth.map(|height| Floor { height, bed: own.bed });
        let places = drawn(own, (&masses, &pieces), own.ends.each_ref().map(end), depth);
        let first = hooks.len();
        members[index] = (first..first + masses.len()).collect();
        for (k, (mass, place)) in masses.iter().zip(places).enumerate() {
            let is_end = k == 0 || k + 1 == masses.len();
            hooks.push(hook(mass, place, is_end, floor.as_ref()));
        }
        for (k, own) in pieces.iter().enumerate() {
            let Piece { length, stiffness, .. } = *own;
            struts.push(Strut { ends: [first + k, first + k + 1], length, stiffness });
        }
        for (side, k) in [(0, first), (1, first + masses.len() - 1)] {
            ties.extend(loose(own.ends[side].0).map(|knot| (k, knot)));
        }
        found.push(Some(Hung { masses, pieces, floor, places: Vec::new(), streams: Vec::new() }));
    }
    for (number, (index, own)) in knots.iter().enumerate() {
        let k = hooks.len();
        members[*index] = vec![k];
        let is_free = loose(own.seat.0).is_some();
        let place = if is_free { guesses[number] } else { place_of(&(own.seat.0, [0.0; 3])) };
        let Some(Some(hung)) = found.get(*index) else { continue };
        let mut new = hook(&hung.masses[0], place, !is_free, hung.floor.as_ref());
        new.force[2] -= own.knot.mass * gravity;
        // The ends of lines are a part of the knot.
        for (end, _) in ties.iter().filter(|(_, own)| *own == number) {
            let other = hooks[*end].clone();
            new.force = add(&new.force, &other.force);
            new.lifts.extend(other.lifts);
            new.floors.extend(other.floors);
            for own in &mut struts {
                own.ends = own.ends.map(|own| if own == *end { k } else { own });
            }
            for own in members.iter_mut().flatten().filter(|own| **own == *end) {
                *own = k;
            }
        }
        hooks.push(new);
    }
    let (left, streams) = rest(mechanism, &found, &members, (&mut hooks, &struts));
    for ((own, places), streams) in found.iter_mut().zip(&members).zip(streams) {
        if let Some(own) = own {
            own.places = places.iter().map(|k| hooks[*k].place).collect();
            own.streams = streams;
        }
    }
    for (index, own) in knots.iter().filter(|(_, own)| own.knot.start.is_none()) {
        let first = layout.segments[layout.joints[own.joint].start].position;
        positions[first..first + 3].copy_from_slice(&hooks[members[*index][0]].place);
    }
    let mut notes = Vec::new();
    if left > 1e-5
        && let Some(wet) = mechanism.waters.iter().find(|own| matches!(own.water, Water::Line(_)))
    {
        let text = "the lines found no position of rest, so they start with a motion";
        let help = "check that their weights, lengths and floats can be at rest";
        let error = Diagnostic::warning("no-rest", text).at(&wet.origin, "is the first line");
        notes.push(error.help(help));
    }
    (found, notes)
}

fn hook(mass: &Lump, place: Vector, fixed: bool, floor: Option<&Floor>) -> Hook {
    Hook {
        place,
        fixed,
        force: [0.0, 0.0, -mass.weight],
        lifts: vec![(mass.lift, mass.half)],
        floors: floor
            .filter(|_| mass.ground > 0.0)
            .map(|own| Ground { stiffness: mass.ground, height: own.height, soft: mass.sink() })
            .into_iter()
            .collect(),
    }
}

/// Where a knot could be: between the known ends of its lines.
fn guess(
    mechanism: &Mechanism,
    own: &Tied,
    place: &dyn Fn(&(BodyId, Vector)) -> Vector,
    is_loose: &dyn Fn(BodyId) -> bool,
) -> Vector {
    let lines = || {
        mechanism.waters.iter().filter_map(|wet| match &wet.water {
            Water::Line(own) => Some(&own.ends),
            _ => None,
        })
    };
    let mean = |places: Vec<Vector>| {
        let count = crate::float(places.len());
        let sum = places.iter().fold([0.0; 3], |sum, own| add(&sum, own));
        (!places.is_empty()).then(|| scale(&sum, &(1.0 / count)))
    };
    let known = |ends: &(BodyId, Vector)| (!is_loose(ends.0)).then(|| place(ends));
    let beside = lines().filter_map(|[a, b]| {
        if a.0 == own.seat.0 {
            known(b)
        } else if b.0 == own.seat.0 {
            known(a)
        } else {
            None
        }
    });
    let near = mean(beside.collect());
    near.or_else(|| mean(lines().flatten().filter_map(known).collect())).unwrap_or_default()
}

/// The places of the masses of a line that is uniform and hangs in still water.
fn drawn(
    own: &MooringLine,
    (masses, pieces): (&[Lump], &[Piece]),
    [first, second]: [Vector; 2],
    floor: Option<f64>,
) -> Vec<Vector> {
    let whole: f64 = pieces.iter().map(|own| own.length).sum();
    let weight: f64 = masses.iter().map(|own| own.weight - own.lift).sum();
    let give: f64 = pieces.iter().map(|own| own.length / own.stiffness).sum();
    // It is drawn from its lower end.
    let turned = second[2] < first[2];
    let (low, high) = if turned { (second, first) } else { (first, second) };
    let way = sub(&high, &low);
    let far = libm::hypot(way[0], way[1]);
    let lies = floor.is_some_and(|floor| low[2] - floor < 0.05 * whole);
    let line = Catenary::new(whole, weight / whole, whole / give);
    let hanging = line.hang(far, way[2], lies).ok();
    let mut along = 0.0;
    let mut places = Vec::with_capacity(masses.len());
    for k in 0..masses.len() {
        let from_low = if turned { whole - along } else { along };
        let straight = from_low / whole;
        let place = match &hanging {
            Some(own) => {
                let [level, up] = own.at(from_low);
                let part = if far > 0.0 { level / far } else { 0.0 };
                [low[0] + part * way[0], low[1] + part * way[1], low[2] + up]
            }
            None => add(&low, &scale(&way, &straight)),
        };
        // No two masses may be at the same place.
        let aside = 1e-6 * own.sections[0].rope.diameter * crate::float(k % 7);
        places.push(add(&place, &[aside, 0.5 * aside, 0.0]));
        along += pieces.get(k).map_or(0.0, |own| own.length);
    }
    if let [start, .., end] = &mut places[..] {
        (*start, *end) = (first, second);
    }
    places
}

/// Lets all lines come to rest in the current, and gives the motion of the water
/// there.
fn rest(
    mechanism: &Mechanism,
    found: &[Option<Hung>],
    members: &[Vec<usize>],
    (hooks, struts): (&mut [Hook], &[Strut]),
) -> (f64, Vec<Vec<Stream>>) {
    let sea = mechanism.sea().map(|(_, waves)| waves);
    let streams = |hooks: &[Hook]| -> Vec<Vec<Stream>> {
        let one = |((wet, own), places): ((&Wet, &Option<Hung>), &Vec<usize>)| {
            let calm = matches!(&wet.water, Water::Line(own) if own.calm);
            let Some(own) = own else { return Vec::new() };
            let stream = |(k, mass): (&usize, &Lump)| match sea {
                Some(waves) if mass.feels_water() => waves.passing(hooks[*k].place, calm),
                _ => Stream::default(),
            };
            places.iter().zip(&own.masses).map(stream).collect()
        };
        mechanism.waters.iter().zip(found).zip(members).map(one).collect()
    };
    if hooks.is_empty() {
        return (0.0, streams(hooks));
    }
    let weights: Vec<Vector> = hooks.iter().map(|own| own.force).collect();
    let mut left = settle(hooks, struts);
    if sea.is_some_and(crate::sea::Waves::flows) {
        // Drag changes little when the line moves on by a little.
        let size: f64 = found.iter().flatten().flat_map(|own| &own.masses).map(Lump::size).sum();
        let (mut before, mut step): (Option<Vec<Vector>>, f64) = (None, 1.0);
        for _ in 0..60 {
            let all = streams(hooks);
            let mut forces = weights.clone();
            for ((own, places), streams) in found.iter().zip(members).zip(&all) {
                let Some(own) = own else { continue };
                for (n, (k, mass)) in places.iter().zip(&own.masses).enumerate() {
                    let before = places[n.saturating_sub(1)];
                    let after = places[(n + 1).min(places.len() - 1)];
                    let way = sub(&hooks[after].place, &hooks[before].place);
                    let along = unit(&way).unwrap_or([0.0, 0.0, 1.0]);
                    let push = mass.dragged(&along, &streams[n].current());
                    let part = mass.part_below(hooks[*k].place[2]);
                    forces[*k] = add(&forces[*k], &scale(&push, &part));
                }
            }
            let missing: Vec<Vector> =
                hooks.iter().zip(&forces).map(|(own, force)| sub(force, &own.force)).collect();
            let change = missing.iter().map(length).fold(0.0, f64::max);
            let change = change / size.max(f64::MIN_POSITIVE);
            // Drag that turns a light line can swing between two shapes. The step that
            // would have been best the last time ends this.
            if let Some(before) = before {
                let sums = before.iter().zip(&missing).fold([0.0; 2], |[up, down], (old, new)| {
                    let turned = sub(new, old);
                    [up + dot(old, &turned), down + dot(&turned, &turned)]
                });
                if sums[1] > 0.0 {
                    step = (-step * sums[0] / sums[1]).clamp(0.05, 1.5);
                }
            }
            for (own, missing) in hooks.iter_mut().zip(&missing) {
                own.force = add(&own.force, &scale(missing, &step));
            }
            before = Some(missing);
            left = settle(hooks, struts);
            if change < 1e-9 {
                break;
            }
            // If it never ends, that is no position of rest.
            left = left.max(change);
        }
    }
    (left, streams(hooks))
}

impl Assembled {
    /// Where the points of a mooring line are at the start, from its first end to
    /// its second one. The list is empty if there is no such line.
    #[must_use]
    pub fn line_start(&self, name: &str) -> Vec<Vector> {
        let own =
            all(self).find(|(wet, ..)| wet.name == name && matches!(wet.water, Water::Line(_)));
        own.map_or_else(Vec::new, |(_, hung, _)| hung.places.clone())
    }
}

impl Mechanism {
    /// Adds a line that moves by itself. Its points between both ends are in the
    /// results as `<name>.x1`, `<name>.y1`, `<name>.z1` and so on, the sizes of the
    /// forces at its ends as `<name>.tension1` and `<name>.tension2`, what it stores
    /// as `<name>.energy`, and what it loses, less what the water gives, as
    /// `<name>.power`.
    ///
    /// It starts at rest, in the shape that it takes between its ends in the current
    /// without waves.
    #[track_caller]
    pub fn mooring_line(&mut self, name: &str, mut line: MooringLine) {
        let origin = self.here();
        if !HAS_ROOM {
            miss(&mut self.waters);
            return;
        }
        line.mass = line.ended();
        self.waters.push(Wet { name: name.into(), water: Water::Line(Box::new(line)), origin });
    }

    /// Adds a body that moves freely without turning, at which lines can end: a ring
    /// where several of them meet, a weight or a float. This adds the joint
    /// `<name>_joint`, whose positions are the place of the knot, and the item
    /// `<name>_water` for what the water and the seabed do.
    #[track_caller]
    pub fn knot(&mut self, name: &str, knot: Knot) -> BodyId {
        let origin = self.here();
        let outer = self.place.replace(origin.clone());
        let body = self.body(name, MassProperties::point(knot.mass, [0.0; 3]));
        let joint = Joint::shifts().starting_at(&knot.start.unwrap_or_default());
        let joint = self.joint(&format!("{name}_joint"), BodyId::GROUND, body, joint);
        self.place = outer;
        if !HAS_ROOM {
            miss(&mut self.waters);
            return body;
        }
        let seat = (body, Frame::identity());
        let added = Lump::clump(&knot.clump(), (knot.density, 1.0), 0.0).added[1];
        let entry = |i: usize, k: usize| if i == k && i < 3 { added } else { 0.0 };
        let matrix = (0..6).map(|i| (0..6).map(|k| entry(i, k)).collect()).collect();
        let mass = AddedMass::new(&[seat], matrix);
        let water = Water::Knot(Box::new(Tied { seat, joint: joint.0, knot, mass }));
        self.waters.push(Wet { name: format!("{name}_water"), water, origin });
        body
    }

    /// The height of the seabed, if there is one.
    fn floor(&self) -> Option<f64> {
        let sea = self.sea().map(|(_, own)| own.sea.depth).filter(|own| own.is_finite());
        let given = || {
            self.waters.iter().find_map(|own| match &own.water {
                Water::Line(own) => own.depth,
                _ => None,
            })
        };
        sea.or_else(given).map(|own| -own)
    }

    /// What is wrong with a line or a knot.
    pub(crate) fn check_line(&self, wet: &Wet, found: &mut Vec<Diagnostic>) {
        let Wet { name, origin, .. } = wet;
        let mut wrong = |text: String| found.push(invalid(&format!("`{name}` {text}"), origin));
        match &wet.water {
            Water::Line(own) => {
                if let Some(text) = own.problem() {
                    wrong(text);
                    return;
                }
                let floor = self.floor();
                if let (Some(depth), Some(floor)) = (own.depth, floor)
                    && (depth + floor).abs() > 1e-9 * depth
                {
                    let other = crate::short(-floor);
                    wrong(format!(
                        "has the depth {} m, but the water is {other} m deep",
                        crate::short(depth)
                    ));
                }
                for (body, point) in &own.ends {
                    let height = point[2];
                    if let Some(floor) = floor.filter(|_| *body == BodyId::GROUND)
                        && height < floor - 1e-6 * (1.0 + floor.abs())
                    {
                        let [height, floor] = [height, floor].map(crate::short);
                        wrong(format!(
                            "has an anchor at the height {height} m, below the seabed at {floor} m"
                        ));
                    }
                }
                if own.ends[0] == own.ends[1] {
                    wrong("has both ends at the same place".into());
                }
            }
            Water::Knot(own) => {
                let Knot { mass, volume, area, density, start } = &own.knot;
                let start = start.unwrap_or_default();
                let numbers = [volume, area, density];
                if !(*mass > 0.0 && mass.is_finite()) {
                    wrong("belongs to a knot that needs a mass above zero".into());
                } else if !(numbers.into_iter().all(|x| *x >= 0.0 && x.is_finite())
                    && start.iter().all(|x| x.is_finite()))
                {
                    wrong("belongs to a knot with a number that no knot can have".into());
                }
            }
            _ => return,
        }
        if !self.is_upright(&Frame::identity()) {
            wrong("needs gravity along -z, because the water is level".into());
        }
    }
}
