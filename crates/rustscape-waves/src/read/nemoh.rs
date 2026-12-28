//! The results of NEMOH 2 and 3 as text.
//!
//! Its time runs the other way: forces are `Re(X*exp(-i*w*t))`, so angles
//! change their sign.

use rustscape_ir::Diagnostic;

use super::text::Lines;
use super::{LARGEST, too_large};
use crate::coefficients::{Body, Coefficients, Forces, damaged};
use crate::numbers::{Complex, Matrix};

/// The texts of the files that NEMOH leaves in its folder.
#[derive(Debug, Clone, Default)]
pub struct Nemoh {
    /// `Nemoh.cal`, which describes the bodies.
    pub description: String,
    /// `Results/RadiationCoefficients.tec`.
    pub radiation: String,
    /// `Results/ExcitationForce.tec`.
    pub excitation: String,
    /// `Results/FKForce.tec`, if it is there.
    pub froude_krylov: Option<String>,
    /// `Mesh/Hydrostatics.dat`, or `Mesh/Hydrostatics_0.dat` and so on for each
    /// body.
    pub hydrostatics: Vec<String>,
    /// `Mesh/KH.dat`, or `Mesh/KH_0.dat` and so on for each body.
    pub stiffness: Vec<String>,
}

/// The rows of all bodies, each with the place that it has here.
type Places = Vec<Vec<usize>>;

struct Description {
    density: f64,
    gravity: f64,
    depth: f64,
    bodies: Vec<Body>,
    motions: Places,
    forces: Places,
}

impl Nemoh {
    /// Reads the coefficients.
    ///
    /// # Errors
    /// Fails if a file is damaged or has something that is not supported, such
    /// as motions that are not those of a rigid body along the axes.
    pub fn read(&self) -> Result<Coefficients, Diagnostic> {
        let Description { density, gravity, depth, mut bodies, motions, forces } =
            describe(&self.description)?;
        let size = 6 * bodies.len();
        hydrostatics(&mut bodies, &self.hydrostatics, &self.stiffness)?;

        let table = Table::read("RadiationCoefficients.tec", &self.radiation)?;
        let columns = columns(&table, &forces)?;
        let order: Vec<usize> = motions.iter().flatten().copied().collect();
        if table.zones.len() != order.len() {
            return Err(damaged(format!(
                "RadiationCoefficients.tec has {} motions, but Nemoh.cal {}",
                table.zones.len(),
                order.len()
            )));
        }
        let frequencies = table.frequencies()?;
        if frequencies.len() * size * size > LARGEST {
            return Err(too_large());
        }
        let mut added_mass = vec![Matrix::zeros(size, size); frequencies.len()];
        let mut damping = added_mass.clone();
        for (zone, motion) in table.zones.iter().zip(&order) {
            for (index, row) in zone.rows.iter().enumerate() {
                for (pair, force) in row[1..].chunks(2).zip(&columns) {
                    added_mass[index][(*force, *motion)] = pair[0];
                    damping[index][(*force, *motion)] = pair[1];
                }
            }
        }
        let (directions, excitation) =
            waves("ExcitationForce.tec", &self.excitation, &forces, &frequencies, size)?;
        let froude_krylov = match &self.froude_krylov {
            None => None,
            Some(text) => {
                let (own, list) = waves("FKForce.tec", text, &forces, &frequencies, size)?;
                if own != directions {
                    return Err(damaged(
                        "FKForce.tec has other directions than ExcitationForce.tec",
                    ));
                }
                Some(list)
            }
        };
        Coefficients {
            source: "NEMOH".to_owned(),
            density,
            gravity,
            depth,
            bodies,
            frequencies,
            directions: directions.iter().map(|own| own.to_radians()).collect(),
            added_mass,
            damping,
            added_mass_infinite: None,
            added_mass_zero: None,
            excitation,
            froude_krylov,
        }
        .finish()
    }
}

/// Reads `Nemoh.cal`, whose lines have a fixed order.
fn describe(text: &str) -> Result<Description, Diagnostic> {
    let mut lines = Lines::new("Nemoh.cal", text);
    let mut next = move || -> Result<(Vec<f64>, &str, Diagnostic), Diagnostic> {
        loop {
            let line = lines.line()?;
            if !line.trim_start().starts_with("---") {
                let list = lines.numbers_of(line, 0)?;
                return Ok((list, line, lines.wrong("this line is not as NEMOH writes it")));
            }
        }
    };
    let mut first = || next().and_then(|(list, _, wrong)| list.first().copied().ok_or(wrong));
    let (density, gravity, depth) = (first()?, first()?, first()?);
    let (origin, _, wrong) = next()?;
    if origin.len() < 2 {
        return Err(wrong);
    }
    if origin[..2] != [0.0, 0.0] {
        return Err(damaged("the wave is measured away from the origin, which is not supported")
            .help("set XEFF and YEFF in Nemoh.cal to zero and run NEMOH again"));
    }
    let (count, _, wrong) = next()?;
    let count = count.first().copied().and_then(super::text::whole).ok_or(wrong)?;
    if !(1..=super::MOST_BODIES).contains(&count) {
        return Err(too_large());
    }
    let (mut bodies, mut motions, mut forces) = (Vec::new(), Vec::new(), Vec::new());
    for body in 0..count {
        let (_, mesh, _) = next()?;
        let mesh = mesh.split('!').next().unwrap_or_default().trim();
        let file = mesh.rsplit(['/', '\\']).next().unwrap_or_default();
        let name = file.rsplit_once('.').map_or(file, |(name, _)| name);
        let mut own =
            Body::new(if name.is_empty() { format!("body{}", body + 1) } else { name.into() });
        next()?;
        let mut points = Vec::new();
        for list in [&mut motions, &mut forces] {
            let (count, _, wrong) = next()?;
            let count = count.first().copied().and_then(super::text::whole).ok_or(wrong)?;
            let mut places = Vec::new();
            for _ in 0..count.min(7) {
                let (line, _, wrong) = next()?;
                let (place, point) = degree(&line).ok_or_else(|| {
                    wrong
                        .help("only motions of a rigid body along and about the axes are supported")
                })?;
                if places.contains(&(6 * body + place)) || count > 6 {
                    return Err(damaged(format!("body {} has a motion twice", body + 1)));
                }
                places.push(6 * body + place);
                points.extend(point);
            }
            list.push(places);
        }
        if points.windows(2).any(|pair| pair[0] != pair[1]) {
            return Err(damaged(format!("the turns of body {} have several centres", body + 1)));
        }
        own.reference = points.first().copied();
        let has = |list: &Places, place| list[body].contains(&(6 * body + place));
        own.motions = std::array::from_fn(|place| has(&motions, place) && has(&forces, place));
        bodies.push(own);
        let (more, _, wrong) = next()?;
        let more = more.first().copied().and_then(super::text::whole).ok_or(wrong)?;
        for _ in 0..more {
            next()?;
        }
    }
    let depth = if depth == 0.0 { f64::INFINITY } else { depth };
    Ok(Description { density, gravity, depth, bodies, motions, forces })
}

/// The motion of a line such as `2 0. 1. 0. 0. 0. -2.`, and the centre of a
/// turn.
fn degree(line: &[f64]) -> Option<(usize, Option<[f64; 3]>)> {
    let [kind, axis @ .., x, y, z] = line.get(..7)? else { return None };
    let axis = axis
        .iter()
        .position(|own| *own == 1.0)
        .filter(|_| axis.iter().filter(|own| **own == 0.0).count() == 2)?;
    match *kind {
        1.0 => Some((axis, None)),
        2.0 => Some((axis + 3, Some([*x, *y, *z]))),
        _ => None,
    }
}

/// Puts volumes, centres and stiffnesses into the bodies.
fn hydrostatics(
    bodies: &mut [Body],
    centres: &[String],
    stiffness: &[String],
) -> Result<(), Diagnostic> {
    for list in [centres, stiffness] {
        if !list.is_empty() && list.len() != bodies.len() {
            return Err(damaged(format!(
                "there are files about buoyancy for {} bodies, but Nemoh.cal has {}",
                list.len(),
                bodies.len()
            )));
        }
    }
    for (body, text) in bodies.iter_mut().zip(centres) {
        let (volume, buoyancy, gravity) = centres_of(text)?;
        body.volume = Some(volume);
        body.centre_of_buoyancy = Some(buoyancy);
        body.centre_of_gravity = Some(gravity);
    }
    for (body, text) in bodies.iter_mut().zip(stiffness) {
        body.stiffness = Some(stiffness_of(text)?);
    }
    Ok(())
}

/// Reads `Hydrostatics.dat`: the volume, its centre and the centre of mass.
pub(super) fn centres_of(text: &str) -> Result<(f64, [f64; 3], [f64; 3]), Diagnostic> {
    let mut lines = Lines::new("Hydrostatics.dat", text);
    let (mut buoyancy, mut gravity) = ([0.0; 3], [0.0; 3]);
    for axis in 0..3 {
        // ` XF =   0.000 - XG =   0.000`
        let line = lines.line()?;
        let mut parts = line.split('=').skip(1);
        for own in [&mut buoyancy, &mut gravity] {
            own[axis] = lines.numbers_of(parts.next().unwrap_or_default(), 1)?[0];
        }
    }
    let line = lines.find("Displacement")?;
    let volume = lines.numbers_of(line.split('=').nth(1).unwrap_or_default(), 1)?[0];
    Ok((volume, buoyancy, gravity))
}

/// Reads `KH.dat`.
pub(super) fn stiffness_of(text: &str) -> Result<Matrix, Diagnostic> {
    let mut lines = Lines::new("KH.dat", text);
    let mut own = Matrix::zeros(6, 6);
    for row in 0..6 {
        for (column, value) in lines.numbers(6)?.into_iter().take(6).enumerate() {
            own[(row, column)] = value;
        }
    }
    Ok(own)
}

/// A file with a header and zones with a table each.
struct Table {
    file: &'static str,
    /// The body and the row of each pair of columns, from one.
    header: Vec<(usize, usize)>,
    zones: Vec<Zone>,
}

struct Zone {
    title: String,
    rows: Vec<Vec<f64>>,
}

impl Table {
    fn read(file: &'static str, text: &str) -> Result<Self, Diagnostic> {
        let mut lines = Lines::new(file, text);
        if !lines.line()?.contains("w (rad/s)") {
            return Err(lines.wrong("the table should be over `w (rad/s)`"));
        }
        let mut own = Self { file, header: Vec::new(), zones: Vec::new() };
        while let Some(line) = lines.next() {
            if line.trim().is_empty() {
                continue;
            }
            if line.trim_start().to_lowercase().starts_with("zone") {
                let title = line.split('"').nth(1).unwrap_or_default().to_owned();
                own.zones.push(Zone { title, rows: Vec::new() });
            } else if let Some(zone) = own.zones.last_mut() {
                let row = lines.numbers_of(line, 1 + 2 * own.header.len())?;
                zone.rows.push(row[..=2 * own.header.len()].to_vec());
            } else {
                // `"A   1   3" "B   1   3"` or `"abs(F   1   3)" "angle(F   1   3)"`
                let digits: Vec<usize> = line
                    .split(|own: char| !own.is_ascii_digit())
                    .filter_map(|own| own.parse().ok())
                    .collect();
                let [body, row, again, too] = digits[..] else {
                    return Err(lines.wrong("a pair of columns should be here"));
                };
                if (body, row) != (again, too) {
                    return Err(lines.wrong("the two columns should belong together"));
                }
                own.header.push((body, row));
            }
        }
        if own.header.is_empty() || own.zones.is_empty() {
            return Err(damaged(format!("{file} has no table")));
        }
        Ok(own)
    }

    /// The frequencies, which all zones must share.
    fn frequencies(&self) -> Result<Vec<f64>, Diagnostic> {
        let list = |zone: &Zone| -> Vec<f64> { zone.rows.iter().map(|row| row[0]).collect() };
        let first = self.zones.first().map_or_default(list);
        if self.zones.iter().any(|zone| list(zone) != first) {
            return Err(damaged(format!(
                "the tables in {} do not have the same frequencies",
                self.file
            )));
        }
        Ok(first)
    }
}

/// The place of each pair of columns.
fn columns(table: &Table, forces: &Places) -> Result<Vec<usize>, Diagnostic> {
    let place = |(body, row): &(usize, usize)| -> Option<usize> {
        let (index, row) = (body.checked_sub(1)?, row.checked_sub(1)?);
        let own = forces.get(index)?;
        // `FKForce.tec` goes on counting from body to body. The numbers of all rows
        // of a body together say which way it is.
        let most = table.header.iter().filter(|own| own.0 == *body).map(|own| own.1).max()?;
        let before: usize = forces[..index].iter().map(Vec::len).sum();
        let before = if most > own.len() { before } else { 0 };
        own.get(row.checked_sub(before)?).copied()
    };
    if table.header.len() > 6 * super::MOST_BODIES {
        return Err(damaged(format!("{} has too many forces", table.file)));
    }
    let list = table.header.iter().map(place).collect::<Option<Vec<_>>>().ok_or_else(|| {
        damaged(format!("{} has a force that Nemoh.cal does not have", table.file))
    })?;
    if (1..list.len()).any(|k| list[..k].contains(&list[k])) {
        return Err(damaged(format!("{} has a force twice", table.file)));
    }
    Ok(list)
}

/// Reads the forces of waves, and the directions in degrees.
fn waves(
    file: &'static str,
    text: &str,
    forces: &Places,
    frequencies: &[f64],
    size: usize,
) -> Result<(Vec<f64>, Forces), Diagnostic> {
    let table = Table::read(file, text)?;
    let columns = columns(&table, forces)?;
    if table.frequencies()? != frequencies {
        return Err(damaged(format!("{file} has other frequencies than the other files")));
    }
    if table.zones.len() * size * frequencies.len() > LARGEST {
        return Err(too_large());
    }
    let mut directions = Vec::new();
    let mut all = Vec::new();
    for zone in &table.zones {
        // `Diffraction force - beta =   0.000 deg`
        let angle = zone.title.split('=').nth(1).and_then(|own| own.split_whitespace().next());
        let angle = angle.and_then(super::text::number);
        directions.push(angle.ok_or_else(|| {
            damaged(format!("{file}: `{}` should name the direction", zone.title))
        })?);
        let mut own = vec![vec![Complex::ZERO; frequencies.len()]; size];
        for (index, row) in zone.rows.iter().enumerate() {
            for (pair, place) in row[1..].chunks(2).zip(&columns) {
                own[*place][index] = Complex::polar(pair[0], -pair[1]);
            }
        }
        all.push(own);
    }
    Ok((directions, all))
}
