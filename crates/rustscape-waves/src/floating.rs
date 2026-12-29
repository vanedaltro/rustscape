//! Writes bodies that float as a mechanism in text.

use std::fmt::Write as _;

use rustscape_ir::Diagnostic;

use crate::write::{extent, is_name, printable};
use crate::{Body, Coefficients, Harmonic, MOTIONS, Matrix, Memory, Motion, Sea, unusable};

/// How far the centres of mass and of buoyancy may be beside each other, as a
/// part of the edge of a cube with the volume of the body. Meshes are not
/// exactly even.
const BESIDE: f64 = 0.01;

/// What has to be known about a body beside the coefficients.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hull {
    /// The number of the body in the coefficients, from zero.
    pub body: usize,
    /// The mass in kg. Without it, the body has that of the water that it
    /// displaces, so that it floats at rest.
    pub mass: Option<f64>,
    /// The moments of inertia about the axes through the centre of mass in
    /// kg m^2. Only bodies that turn need them.
    pub inertia: Option<[f64; 3]>,
    /// The centre of mass at rest, with `z` up from the surface. Without it, the
    /// one that the file has.
    pub centre: Option<[f64; 3]>,
    /// The point at rest about which the coefficients take moments. Only for
    /// files that do not say it.
    pub reference: Option<[f64; 3]>,
    /// The closed surface of the body, with its origin in the centre of mass, as
    /// the text of a shape of a mechanism, such as
    /// `cylinder({10, 'm'}, {5, 'm'})`. Then the pressure of the sea acts on
    /// this surface, up to the surface of the waves, instead of the stiffness and
    /// the lift from the file.
    pub shape: Option<String>,
}

/// One or several bodies, with all that the water does to them: added mass,
/// buoyancy, memory and the forces of a sea, also from one body to another.
///
/// [`Self::text`] makes a mechanism. Its bodies move freely, or in the motions
/// that the memory has, and nothing holds them until joints, forces and ports
/// are added.
#[derive(Debug, Clone, Copy)]
pub struct Floating<'a> {
    /// The name of the mechanism.
    pub name: &'a str,
    /// The coefficients.
    pub coefficients: &'a Coefficients,
    /// The bodies.
    pub hulls: &'a [Hull],
    /// A memory for the same motions of each of these bodies, in their order.
    pub memory: &'a Memory,
    /// The sea. Without it, the water is at rest.
    pub sea: Option<&'a Sea>,
}

/// A body whose numbers are complete.
struct Whole {
    name: String,
    title: String,
    volume: f64,
    mass: f64,
    inertia: [f64; 3],
    /// Where it is at rest.
    centre: [f64; 3],
    /// From there to the point for moments.
    arm: [f64; 3],
    /// How far the point above or below the centre of mass is from it, at which
    /// the lift acts. It is as high as the point for moments.
    above: f64,
    /// What the water does alone about that point, without the weight.
    stiffness: Matrix,
    size: Option<f64>,
}

/// The motions that a joint leaves free.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    Heave,
    Plane,
    Free,
}

impl Way {
    fn of(motions: &[Motion]) -> Result<Self, Diagnostic> {
        use Motion::{Heave, Pitch, Surge};
        if motions == [Heave] {
            Ok(Self::Heave)
        } else if motions == [Surge, Heave, Pitch] {
            Ok(Self::Plane)
        } else if motions == MOTIONS {
            Ok(Self::Free)
        } else {
            Err(unusable("no joint has just these motions of the memory").help(
                "use heave alone, surge with heave and pitch, or all six motions, and add joints \
                 to the mechanism",
            ))
        }
    }

    fn motions(self) -> &'static [Motion] {
        match self {
            Self::Heave => &[Motion::Heave],
            Self::Plane => &[Motion::Surge, Motion::Heave, Motion::Pitch],
            Self::Free => &MOTIONS,
        }
    }
}

impl Floating<'_> {
    /// Whether enough is known about the bodies, before a memory is fitted for the
    /// rows that `places` names.
    ///
    /// # Errors
    /// Fails like [`Self::text`], with a message that names what is not known.
    pub fn check(
        coefficients: &Coefficients,
        hulls: &[Hull],
        places: &[usize],
    ) -> Result<(), Diagnostic> {
        complete(coefficients, hulls, places).map(|_| ())
    }

    /// The text of the mechanism.
    ///
    /// # Errors
    /// Fails if something about a body is not known, which the message names, if
    /// the memory belongs to other motions, or if the coefficients have no wave
    /// force for a wave of the sea.
    pub fn text(&self) -> Result<String, Diagnostic> {
        if !is_name(self.name) {
            return Err(unusable(format!("`{}` cannot be the name of a mechanism", self.name)));
        }
        let (way, bodies) = complete(self.coefficients, self.hulls, &self.memory.places)?;
        let mut forces = Vec::new();
        if let Some(sea) = self.sea {
            for hull in self.hulls {
                for motion in MOTIONS {
                    let place = Coefficients::place(hull.body, motion);
                    let free = way.motions().contains(&motion);
                    forces.push(free.then(|| sea.force(self.coefficients, place)).transpose()?);
                }
            }
        }
        let mut text = String::new();
        self.write(&mut text, way, &bodies, &forces)
            .map_err(|_| unusable("the text cannot be written"))?;
        Ok(text)
    }

    fn write(
        &self,
        text: &mut String,
        way: Way,
        bodies: &[Whole],
        forces: &[Option<Vec<Harmonic>>],
    ) -> std::fmt::Result {
        self.head(text, way, bodies, forces)?;
        writeln!(text, "contacts")?;
        let names: Vec<&str> = bodies.iter().map(|own| own.name.as_str()).collect();
        let list = format!("[{}]", names.join(" "));
        let arms: Vec<f64> = bodies.iter().flat_map(|own| own.arm).collect();
        let moved = arms.iter().any(|own| *own != 0.0);
        self.masses(text, &list, bodies.len())?;
        if moved {
            table(text, "at", &arms, "m")?;
        }
        writeln!(text, ");")?;
        for (own, hull) in bodies.iter().zip(self.hulls) {
            write!(text, "{0}_lift = buoyancy({0}", own.name)?;
            if hull.shape.is_none() {
                let part = |row, column| own.stiffness.block(row, column, 3, 3);
                table(text, "stiffness", part(0, 0).values(), "N/m")?;
                table(text, "coupling", part(0, 3).values(), "N/rad")?;
                table(text, "turning", part(3, 3).values(), "N*m/rad")?;
            }
            table(text, "at", &[0.0, 0.0, own.above], "m")?;
            let rest = [own.centre[0], own.centre[1], own.centre[2] + own.above];
            let all = self.coefficients;
            let force = own.volume * all.density * all.gravity;
            if hull.shape.is_none() {
                write!(text, ", ...\nlift = {{{force:?}, 'N'}}")?;
            }
            table(text, "rest", &rest, "m")?;
            if own.size.is_some() {
                write!(text, ", ...\nsize = {}_size", own.name)?;
            }
            writeln!(text, ");")?;
            if let Some(shape) = &hull.shape {
                writeln!(
                    text,
                    "{0}_hull = pressure({0}, {{{1:?}, 'kg/m^3'}}, ...\nshape = {shape});",
                    own.name, all.density
                )?;
            }
        }
        if self.memory.states() > 0 {
            self.wake(text, &list)?;
            if moved {
                table(text, "at", &arms, "m")?;
            }
            writeln!(text, ");")?;
        }
        if let Some(sea) = self.sea {
            waves(text, sea, &list, way)?;
            if moved {
                table(text, "at", &arms, "m")?;
            }
            writeln!(text, ");")?;
        }
        writeln!(text, "end\nend")
    }

    /// Everything before the water.
    fn head(
        &self,
        text: &mut String,
        way: Way,
        bodies: &[Whole],
        forces: &[Option<Vec<Harmonic>>],
    ) -> std::fmt::Result {
        let titles: Vec<String> = bodies.iter().map(|own| format!("`{}`", own.title)).collect();
        writeln!(
            text,
            "mechanism {}
    % Floating bodies, with the water around them
    % Made by rustscape from coefficients of {} for {}.
    %
    % Assumptions: linear theory, so the motions are small against the bodies.
    % The memory gives out no more energy than it got. Its damping differs from
    % that of the table by at most {:.2} % of the largest one.
    % The sizes are estimates: the height or the width, whichever is less, of a
    % round body with the same volume and the same buoyancy whose sides are
    % straight, half of it under water.
    % The origin of each body is its centre of mass, and its joint says how far
    % that is from its rest. Nothing holds the bodies: add joints, forces and
    % ports.",
            self.name,
            printable(&self.coefficients.source),
            titles.join(" and "),
            100.0 * self.memory.errors.damping,
        )?;
        writeln!(text, "parameters")?;
        for own in bodies {
            writeln!(
                text,
                "{}_mass = {{{:?}, 'kg'}};  % Mass of `{}`",
                own.name, own.mass, own.name
            )?;
            if let Some(size) = own.size {
                writeln!(
                    text,
                    "{}_size = {{{size:?}, 'm'}};  % Size of `{}` for the warning about large \
                     motions, an estimate",
                    own.name, own.name
                )?;
            }
        }
        if let Some(sea) = self.sea {
            numbers_of(text, sea, way, forces)?;
        }
        writeln!(text, "end\nbodies")?;
        writeln!(
            text,
            "ground = world(gravity = {{[0 0 {:?}], 'm/s^2'}});",
            -self.coefficients.gravity
        )?;
        for own in bodies {
            if way == Way::Heave && own.inertia == [0.0; 3] {
                writeln!(text, "{0} = point({0}_mass);", own.name)?;
            } else {
                let [x, y, z] = own.inertia;
                let name = &own.name;
                writeln!(
                    text,
                    "{name} = general({name}_mass, {{[{x:?} {y:?} {z:?}], 'kg*m^2'}});"
                )?;
            }
        }
        writeln!(text, "end\njoints")?;
        for own in bodies {
            let kind = match way {
                Way::Heave => "prismatic",
                Way::Plane => "planar",
                Way::Free => "free",
            };
            let axis = match way {
                Way::Heave => ", [0 0 1]",
                Way::Plane => ", [0 1 0]",
                Way::Free => "",
            };
            let [x, y, z] = own.centre.map(|own| own + 0.0);
            writeln!(
                text,
                "{0}_joint = {kind}(ground, {0}{axis}, on_parent = {{[{x:?} {y:?} {z:?}], 'm'}});",
                own.name
            )?;
        }
        writeln!(text, "end")
    }

    /// The added mass, without the end of the line.
    fn masses(&self, text: &mut String, list: &str, count: usize) -> std::fmt::Result {
        let whole = self.spread(&self.memory.added_mass_infinite.symmetric(), count);
        write!(text, "added = added_mass({list}")?;
        table(text, "mass", &pairs(&whole, count, 0, 0), "kg")?;
        table(text, "coupling", &pairs(&whole, count, 0, 3), "kg*m")?;
        table(text, "inertia", &pairs(&whole, count, 3, 3), "kg*m^2")
    }

    /// The memory, without the end of the line.
    fn wake(&self, text: &mut String, list: &str) -> std::fmt::Result {
        let memory = self.memory;
        let (states, rows) = (memory.states(), memory.input.columns());
        // The states of the memory are roots of energies. As forces that act by
        // themselves, times a power of two, they need no rounding.
        let largest = memory.input.values().iter().fold(0.0_f64, |most, own| most.max(own.abs()));
        let scale = if largest > 0.0 { libm::exp2(libm::round(libm::log2(largest))) } else { 1.0 };
        let input = |first: usize, scale: f64| -> Vec<f64> {
            let mut found = Vec::new();
            for hull in self.hulls {
                for state in 0..states {
                    for motion in &MOTIONS[first..first + 3] {
                        let wanted = Coefficients::place(hull.body, *motion);
                        let place = memory.places.iter().position(|own| *own == wanted);
                        debug_assert!(place.is_none_or(|own| own < rows));
                        found.push(place.map_or(0.0, |own| memory.input[(state, own)] * scale));
                    }
                }
            }
            found
        };
        write!(text, "wake = memory({list}, ...\nrates = {{[")?;
        numbers(text, memory.state.values(), states)?;
        write!(text, "], '1/s'}}")?;
        table(text, "from_v", &input(0, scale), "N/m")?;
        table(text, "from_w", &input(3, scale), "N/rad")?;
        table(text, "force", &input(0, 1.0 / scale), "1")?;
        table(text, "moment", &input(3, 1.0 / scale), "m")
    }

    /// A matrix for the motions of the memory, with zeros for all others.
    fn spread(&self, own: &Matrix, count: usize) -> Matrix {
        let mut whole = Matrix::zeros(6 * count, 6 * count);
        let place = |place: usize| {
            let body = self.hulls.iter().position(|own| own.body == place / 6);
            6 * body.unwrap_or(0) + place % 6
        };
        for (row, to) in self.memory.places.iter().enumerate() {
            for (column, from) in self.memory.places.iter().enumerate() {
                whole[(place(*to), place(*from))] = own[(row, column)];
            }
        }
        whole
    }
}

/// The joint and the bodies, or what is not known about them.
fn complete(
    all: &Coefficients,
    hulls: &[Hull],
    places: &[usize],
) -> Result<(Way, Vec<Whole>), Diagnostic> {
    if hulls.is_empty() {
        return Err(unusable("a mechanism needs a body"));
    }
    let each = places.len() / hulls.len();
    let motions: Vec<Motion> = places.iter().take(each).map(|place| MOTIONS[place % 6]).collect();
    let way = Way::of(&motions)?;
    let wanted = hulls
        .iter()
        .flat_map(|own| motions.iter().map(|motion| Coefficients::place(own.body, *motion)));
    if !wanted.eq(places.iter().copied()) {
        return Err(unusable("the memory must have the same motions of each of the bodies"));
    }
    let mut bodies: Vec<Whole> = Vec::new();
    for hull in hulls {
        let own = whole(all, hull, way)?;
        if bodies.iter().any(|other| other.name == own.name) {
            return Err(unusable(format!("two bodies have the name `{}`", own.name)));
        }
        bodies.push(own);
    }
    Ok((way, bodies))
}

/// Completes a body, or says what is not known.
fn whole(all: &Coefficients, hull: &Hull, way: Way) -> Result<Whole, Diagnostic> {
    let own = all.bodies.get(hull.body).ok_or_else(|| unusable("there is no such body"))?;
    let title = printable(&own.name);
    let lacks = |what: &str| format!("the file does not have {what} of `{title}`");
    if let Some(motion) = way.motions().iter().find(|motion| !own.motions[motion.index()]) {
        return Err(unusable(lacks(&format!("the {motion}"))));
    }
    if hull.shape.as_ref().is_some_and(|own| own.chars().any(char::is_control)) {
        return Err(unusable(format!("the text for the shape of `{title}` must be one line")));
    }
    let volume = own.volume.ok_or_else(|| unusable(lacks("the volume")))?;
    let mass = hull.mass.unwrap_or(volume * all.density);
    if !(volume > 0.0 && volume.is_finite() && mass > 0.0 && mass.is_finite()) {
        return Err(unusable(format!("volume and mass of `{title}` must be above zero")));
    }
    let turns = way != Way::Heave;
    let inertia = match hull.inertia {
        Some(inertia) => inertia,
        None if turns => {
            return Err(unusable(lacks("the moments of inertia"))
                .help("give those about the axes through its centre of mass"));
        }
        // It never turns.
        None => [0.0; 3],
    };
    let [x, y, z] = inertia;
    if !(inertia.iter().all(|own| *own >= 0.0 && own.is_finite())
        && (x + y >= z && y + z >= x && z + x >= y))
    {
        return Err(unusable(format!("no body can have the moments of inertia of `{title}`")));
    }
    let centre = hull.centre.or(own.centre_of_gravity).ok_or_else(|| {
        unusable(lacks("the centre of mass")).help("give the place of it at rest")
    })?;
    let reference = match (own.reference, hull.reference) {
        (Some(known), Some(given)) if known != given => {
            return Err(unusable(format!(
                "the file takes the moments of `{title}` about {known:?} m, not {given:?} m"
            )));
        }
        (known, given) => known.or(given).ok_or_else(|| {
            unusable(lacks("the point for the moments")).help("give its place at rest")
        })?,
    };
    if !centre.iter().chain(&reference).all(|own| own.is_finite()) {
        return Err(unusable(format!("a place of `{title}` is not a number")));
    }
    let stiffness =
        own.stiffness.as_ref().ok_or_else(|| unusable(lacks("the hydrostatic stiffness")))?;
    if !stiffness.values().iter().all(|own| own.is_finite()) {
        return Err(unusable(format!("the stiffness of `{title}` is not a number")));
    }
    let mut stiffness = stiffness.symmetric();
    if turns {
        let assumed = own.centre_of_gravity.unwrap_or(centre);
        level(own, &title, centre, volume)?;
        if all.source.starts_with("NEMOH") && assumed != reference {
            return Err(unusable(format!(
                "NEMOH takes the stiffness of `{title}` about its centre of mass, but the \
                 moments about another point"
            ))
            .help("let NEMOH turn the body about its centre of mass"));
        }
        // The lift acts on the line through the centre of mass, or the body would
        // turn. A turn about a point there also moves the point of the file.
        let mut way = Matrix::zeros(6, 6);
        (0..6).for_each(|k| way[(k, k)] = 1.0);
        (way[(2, 3)], way[(2, 4)]) = (reference[1] - centre[1], centre[0] - reference[0]);
        stiffness = way.transposed().product(&stiffness).product(&way).symmetric();
        // The file has taken off the moment of the weight about its point. Here
        // the weight pulls by itself.
        let weight = volume * all.density * all.gravity * (assumed[2] - reference[2]);
        stiffness[(3, 3)] += weight;
        stiffness[(4, 4)] += weight;
    }
    // What cannot move needs no number.
    let free = |place: usize| way.motions().contains(&MOTIONS[place]);
    for row in 0..6 {
        for column in 0..6 {
            if !(free(row) && free(column)) {
                stiffness[(row, column)] = 0.0;
            }
        }
    }
    let area = stiffness[(2, 2)] / (all.density * all.gravity);
    Ok(Whole {
        name: named(&own.name, hull.body),
        size: extent(volume, area),
        title,
        volume,
        mass,
        inertia,
        centre,
        arm: std::array::from_fn(|k| reference[k] - centre[k]),
        above: reference[2] - centre[2],
        stiffness,
    })
}

/// Fails if a body does not float level when nothing else holds it.
fn level(own: &Body, title: &str, centre: [f64; 3], volume: f64) -> Result<(), Diagnostic> {
    let Some(lift) = own.centre_of_buoyancy else { return Ok(()) };
    let beside = libm::hypot(lift[0] - centre[0], lift[1] - centre[1]);
    if beside <= BESIDE * libm::cbrt(volume) {
        return Ok(());
    }
    Err(unusable(format!(
        "`{title}` does not float level: its centre of mass is {beside:.3} m beside the centre of \
         the water that it displaces"
    ))
    .help("both must lie above each other; give another centre of mass"))
}

/// The name of a body in the text.
fn named(own: &str, index: usize) -> String {
    /// Words that mean something else there.
    const TAKEN: &str = " added and annotations assert bodies branches break case catch classdef component \
        components connections constraints contacts continue delays der directions domain edge \
        else elseif elsewhen end equations events for forces frequencies function global \
        ground heights if in inputs intermediates joints let mechanism moment_delays moments \
        nodes otherwise outputs parameters parfor persistent phases pi ports return sea setup \
        soft_start spmd switch time try variables wake when while ";
    /// What the text puts behind the name of a body.
    const ENDINGS: [&str; 5] = ["_mass", "_size", "_joint", "_lift", "_hull"];
    let taken = TAKEN.contains(&format!(" {own} ")) || ENDINGS.iter().any(|end| own.ends_with(end));
    if is_name(own) && !taken { own.to_owned() } else { format!("body{}", index + 1) }
}

/// The parts of a matrix for each pair of bodies, three rows each.
fn pairs(whole: &Matrix, count: usize, row: usize, column: usize) -> Vec<f64> {
    let mut found = Vec::new();
    for to in 0..count {
        for from in 0..count {
            found.extend_from_slice(whole.block(6 * to + row, 6 * from + column, 3, 3).values());
        }
    }
    found
}

/// The numbers of the sea as parameters, so that another sea can take the place of
/// this one.
fn numbers_of(
    text: &mut String,
    sea: &Sea,
    way: Way,
    forces: &[Option<Vec<Harmonic>>],
) -> std::fmt::Result {
    let mut row = |name: &str, values: Vec<f64>, unit: &str| {
        write!(text, "{name} = {{[")?;
        numbers(text, &values, usize::MAX)?;
        writeln!(text, "], '{unit}'}};")
    };
    let part = |pick: fn(&crate::Wave) -> f64| sea.waves.iter().map(pick).collect::<Vec<_>>();
    row("frequencies", part(|own| own.frequency), "rad/s")?;
    row("heights", part(|own| own.amplitude), "m")?;
    row("phases", part(|own| own.phase), "rad")?;
    row("directions", part(|own| own.direction), "rad")?;
    let mut rows = |name: &str, first: usize, pick: fn(&Harmonic) -> f64, unit: &str| {
        write!(text, "{name} = {{[")?;
        rows_of_three(text, &gather(forces, sea.waves.len(), first, pick))?;
        writeln!(text, "], '{unit}'}};")
    };
    rows("forces", 0, |own| own.amplitude, "N")?;
    rows("delays", 0, |own| own.phase, "rad")?;
    if way != Way::Heave {
        rows("moments", 3, |own| own.amplitude, "N*m")?;
        rows("moment_delays", 3, |own| own.phase, "rad")?;
    }
    if sea.soft_start > 0.0 {
        let time = sea.soft_start;
        writeln!(text, "soft_start = {{{time:?}, 's'}};  % Time over which the waves grow")?;
    }
    Ok(())
}

/// Three numbers for each body and wave, from the motion `first` on.
fn gather(
    forces: &[Option<Vec<Harmonic>>],
    waves: usize,
    first: usize,
    pick: fn(&Harmonic) -> f64,
) -> Vec<f64> {
    let mut found = Vec::new();
    for body in forces.chunks(6) {
        for wave in 0..waves {
            let value = |own: &Option<Vec<Harmonic>>| own.as_ref().map(|own| pick(&own[wave]));
            found.extend(body[first..first + 3].iter().map(|own| value(own).unwrap_or(0.0)));
        }
    }
    found
}

/// The sea, without the end of the line.
fn waves(text: &mut String, sea: &Sea, list: &str, way: Way) -> std::fmt::Result {
    write!(
        text,
        "sea = waves({list}, frequencies = frequencies, amplitudes = heights, ...
phases = phases, directions = directions"
    )?;
    if sea.depth.is_finite() {
        write!(text, ", ...\ndepth = {{{:?}, 'm'}}", sea.depth)?;
    }
    if sea.soft_start > 0.0 {
        write!(text, ", soft_start = soft_start")?;
    }
    write!(text, ", ...\nforce = forces, force_phase = delays")?;
    if way != Way::Heave {
        write!(text, ", moment = moments, moment_phase = moment_delays")?;
    }
    Ok(())
}

/// A setting with rows of three numbers, unless all of them are zero.
fn table(text: &mut String, name: &str, values: &[f64], unit: &str) -> std::fmt::Result {
    if values.iter().all(|own| *own == 0.0) {
        return Ok(());
    }
    write!(text, ", ...\n{name} = {{[")?;
    rows_of_three(text, values)?;
    write!(text, "], '{unit}'}}")
}

pub(crate) fn rows_of_three(text: &mut String, values: &[f64]) -> std::fmt::Result {
    for (row, part) in values.chunks(3).enumerate() {
        if row > 0 {
            writeln!(text, "; ...")?;
        }
        numbers(text, part, 3)?;
    }
    Ok(())
}

/// Numbers of one row, on several lines if there are many.
pub(crate) fn numbers(text: &mut String, values: &[f64], columns: usize) -> std::fmt::Result {
    let line = columns.clamp(1, 4);
    for (k, own) in values.iter().enumerate() {
        match k {
            0 => {}
            k if k % line == 0 => writeln!(text, " ...")?,
            _ => write!(text, " ")?,
        }
        // Not `-0.0`.
        write!(text, "{:?}", own + 0.0)?;
    }
    Ok(())
}
