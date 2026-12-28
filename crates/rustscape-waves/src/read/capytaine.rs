//! The `NetCDF` files of Capytaine.
//!
//! Its time runs the other way: forces are `Re(X*exp(-i*w*t))`, so imaginary
//! parts change their sign.

use rustscape_ir::Diagnostic;

use super::nemoh::{centres_of, stiffness_of};
use super::{Array, LARGEST, MOST_BODIES, Named, hdf5, netcdf, too_large};
use crate::coefficients::{Body, Coefficients, Forces, Motion, damaged};
use crate::numbers::{Complex, Matrix};

/// Reads the coefficients from a `NetCDF` file of Capytaine, in the classic
/// format or in version 4.
///
/// # Errors
/// Fails if the file is damaged or has something that is not supported, such
/// as motions that are not those of a rigid body.
pub fn read_capytaine(bytes: &[u8]) -> Result<Coefficients, Diagnostic> {
    if netcdf::File::is(bytes) {
        read(&netcdf::File::open(bytes)?)
    } else if hdf5::File::is(bytes) {
        read(&hdf5::File::open(bytes)?)
    } else {
        Err(damaged("this is not a NetCDF file"))
    }
}

/// An array whose dimensions have names.
struct Labelled {
    array: Array,
    names: Vec<String>,
}

impl Labelled {
    /// How far apart the values of a dimension are, and how many it has.
    fn step(&self, name: &str) -> Option<(usize, usize)> {
        let place = self.names.iter().position(|own| own == name)?;
        Some((self.array.shape[place + 1..].iter().product(), self.array.shape[place]))
    }
}

struct Reader<'a> {
    file: &'a dyn Named,
}

impl Reader<'_> {
    fn find(&self, name: &str) -> Result<Option<Labelled>, Diagnostic> {
        let Some(array) = self.file.numbers(name)? else { return Ok(None) };
        let names = if array.shape.is_empty() { Vec::new() } else { self.file.dimensions(name)? };
        if names.len() != array.shape.len() {
            return Err(damaged(format!("the dimensions of `{name}` have no names")));
        }
        Ok(Some(Labelled { array, names }))
    }

    fn need(&self, name: &str) -> Result<Labelled, Diagnostic> {
        let own = self.find(name)?;
        own.ok_or_else(|| damaged(format!("`{name}` is missing in the file of Capytaine")))
    }

    /// An array with these dimensions in this order. All others must have one
    /// value only.
    fn ordered(own: &Labelled, names: &[(&str, usize)]) -> Result<Vec<f64>, Diagnostic> {
        let mut steps = Vec::new();
        for (name, count) in names {
            match own.step(name) {
                Some((step, own)) if own == *count => steps.push(step),
                _ => return Err(damaged(format!("an array should have {count} times `{name}`"))),
            }
        }
        for (name, count) in own.names.iter().zip(&own.array.shape) {
            if *count != 1 && !names.iter().any(|own| own.0 == name) {
                return Err(damaged(format!("results for several `{name}` are not supported")));
            }
        }
        let all: usize = names.iter().map(|own| own.1).product();
        let value = |index: usize| {
            let (mut rest, mut place) = (index, 0);
            for ((_, count), step) in names.iter().zip(&steps).rev() {
                place += rest % count * step;
                rest /= count;
            }
            own.array.values[place]
        };
        Ok((0..all).map(value).collect())
    }

    fn single(&self, name: &str) -> Result<f64, Diagnostic> {
        match self.need(name)?.array.values[..] {
            [own] => Ok(own),
            _ => Err(damaged(format!("results for several `{name}` are not supported"))),
        }
    }

    /// The names of motions, such as `Heave` or `float__Heave`: the names of the
    /// bodies in the order in which they come, and the place of each motion.
    fn motions(&self, name: &str, bodies: &mut Vec<String>) -> Result<Vec<usize>, Diagnostic> {
        let texts = self.file.texts(name)?.filter(|own| own.shape.len() == 1);
        let texts = texts.ok_or_else(|| damaged(format!("`{name}` is missing in the file")))?;
        let mut own = Vec::new();
        for text in &texts.list {
            let (body, motion) = text.rsplit_once("__").unwrap_or(("", text));
            let motion = Motion::find(motion).ok_or_else(|| {
                damaged(format!("the motion `{text}` is none of a rigid body"))
                    .help("only surge, sway, heave, roll, pitch and yaw are supported")
            })?;
            let body = bodies.iter().position(|own| own == body).unwrap_or_else(|| {
                bodies.push(body.to_owned());
                bodies.len() - 1
            });
            if bodies.len() > MOST_BODIES {
                return Err(too_large());
            }
            let place = Coefficients::place(body, motion);
            if own.contains(&place) {
                return Err(damaged(format!("the motion `{text}` is there twice")));
            }
            own.push(place);
        }
        Ok(own)
    }

    /// Wave forces from one or more arrays, whose sum they are.
    fn forces(&self, names: &[&str], table: &Table) -> Result<Forces, Diagnostic> {
        let mut own = vec![vec![vec![Complex::ZERO; table.kept.len()]; table.size]; table.headings];
        let order = self.file.texts("complex")?.map_or_default(|own| own.list);
        let real = match order.iter().map(String::as_str).collect::<Vec<_>>()[..] {
            ["re", "im"] => 0,
            ["im", "re"] => 1,
            _ => return Err(damaged("`complex` should name `re` and `im`")),
        };
        let mut places = vec![None; table.steps];
        for (place, step) in table.kept.iter().enumerate() {
            places[*step] = Some(place);
        }
        for name in names {
            let list = Self::ordered(
                &self.need(name)?,
                &[
                    ("wave_direction", table.headings),
                    ("influenced_dof", table.forces.len()),
                    (&table.over, table.steps),
                    ("complex", 2),
                ],
            )?;
            for (index, pair) in list.chunks(2).enumerate() {
                let (rest, step) = (index / table.steps, index % table.steps);
                let (heading, row) = (rest / table.forces.len(), rest % table.forces.len());
                if let Some(step) = places[step] {
                    let value = &mut own[heading][table.forces[row]][step];
                    *value = *value + Complex::new(pair[real], -pair[1 - real]);
                }
            }
        }
        Ok(own)
    }
}

/// How the arrays are ordered.
struct Table {
    size: usize,
    headings: usize,
    /// The dimension of the frequencies and its length.
    over: String,
    steps: usize,
    /// The frequencies that are neither zero nor infinite.
    kept: Vec<usize>,
    forces: Vec<usize>,
    motions: Vec<usize>,
}

fn read(file: &dyn Named) -> Result<Coefficients, Diagnostic> {
    let own = Reader { file };
    let omega = own.need("omega")?;
    let [over] = &omega.names[..] else {
        return Err(damaged("the frequencies `omega` should have one dimension"));
    };
    let all = &omega.array.values;
    if all.is_empty() {
        return Err(damaged("the file has no frequencies"));
    }
    let split = ["Froude_Krylov_force", "diffraction_force"];
    let whole = own.find("excitation_force")?.is_some();
    // Results may have no waves, only what the motions cause.
    let waves = whole || own.find(split[0])?.is_some() || own.find(split[1])?.is_some();
    let directions = if waves { own.need("wave_direction")?.array.values } else { Vec::new() };
    let mut bodies = Vec::new();
    let forces = own.motions("influenced_dof", &mut bodies)?;
    let motions = own.motions("radiating_dof", &mut bodies)?;
    let size = 6 * bodies.len();
    let most = (all.len() * size * size).max(directions.len().saturating_mul(size * all.len()));
    if most > LARGEST {
        return Err(too_large());
    }
    let kept = (0..all.len()).filter(|k| all[*k] != 0.0 && all[*k] != f64::INFINITY).collect();
    let table = Table {
        size,
        headings: directions.len(),
        over: over.clone(),
        steps: all.len(),
        kept,
        forces,
        motions,
    };
    let speed = own.find("forward_speed")?;
    if speed.is_some_and(|own| own.array.values.iter().any(|own| *own != 0.0)) {
        return Err(damaged("bodies that travel (`forward_speed`) are not supported"));
    }
    let matrices = |name: &str| -> Result<Vec<Matrix>, Diagnostic> {
        let (rows, columns) = (table.forces.len(), table.motions.len());
        let names = [(&**over, table.steps), ("influenced_dof", rows), ("radiating_dof", columns)];
        let list = Reader::ordered(&own.need(name)?, &names)?;
        let mut all = vec![Matrix::zeros(size, size); table.steps];
        for (index, value) in list.into_iter().enumerate() {
            let (rest, column) = (index / columns, index % columns);
            all[rest / rows][(table.forces[rest % rows], table.motions[column])] = value;
        }
        Ok(all)
    };
    let (added, damping) = (matrices("added_mass")?, matrices("radiation_damping")?);
    let finite = |own: &Matrix| own.values().iter().all(|own| own.is_finite());
    let limit = |frequency: f64| {
        let place = all.iter().position(|own| *own == frequency)?;
        Some(added[place].clone()).filter(finite)
    };
    let pick = |list: &[Matrix]| table.kept.iter().map(|k| list[*k].clone()).collect();
    let excitation = match (waves, whole) {
        (false, _) => Vec::new(),
        (_, true) => own.forces(&["excitation_force"], &table)?,
        (_, false) => own.forces(&split, &table)?,
    };
    let froude = own.find("Froude_Krylov_force")?;
    let froude = froude.map(|_| own.forces(&["Froude_Krylov_force"], &table)).transpose()?;
    Coefficients {
        source: "Capytaine".to_owned(),
        density: own.single("rho")?,
        gravity: own.single("g")?,
        depth: own.single("water_depth")?,
        bodies: describe(&own, bodies, &table)?,
        frequencies: table.kept.iter().map(|k| all[*k]).collect(),
        directions,
        added_mass_infinite: limit(f64::INFINITY),
        added_mass_zero: limit(0.0),
        added_mass: pick(&added),
        damping: pick(&damping),
        excitation,
        froude_krylov: froude,
    }
    .finish()
}

fn describe(own: &Reader, names: Vec<String>, table: &Table) -> Result<Vec<Body>, Diagnostic> {
    let single = names.len() == 1;
    // Files with several bodies name them in `body`, and have such values for
    // each.
    let all = own.file.texts("body").ok().flatten().map_or_default(|own| own.list);
    let values = |name: &str, body: &str, count: usize| -> Result<Option<Vec<f64>>, Diagnostic> {
        let Some(own) = own.find(name)? else { return Ok(None) };
        let list = &own.array.values;
        let part = match own.names.first().map(String::as_str) {
            Some("body") if list.len() == count * all.len() => {
                let place = all.iter().position(|own| own == body).or(single.then_some(0));
                place.and_then(|place| list.get(count * place..count * (place + 1)))
            }
            _ => (single && list.len() == count).then_some(&list[..]),
        };
        Ok(part.filter(|own| own.iter().all(|own| own.is_finite())).map(<[f64]>::to_vec))
    };
    let point = |name: &str, body: &str| -> Result<Option<[f64; 3]>, Diagnostic> {
        Ok(values(name, body, 3)?.and_then(|own| own.try_into().ok()))
    };
    let density = own.single("rho")?;
    let stiffness = own.find("hydrostatic_stiffness")?;
    let whole = match &stiffness {
        None => None,
        Some(list) => {
            let (rows, columns) = (table.forces.len(), table.motions.len());
            Some(Reader::ordered(list, &[("influenced_dof", rows), ("radiating_dof", columns)])?)
        }
    };
    let title = |name: &str| -> Result<Option<String>, Diagnostic> {
        Ok(own.file.texts(name).ok().flatten().and_then(|own| own.list.into_iter().next()))
    };
    let known = title("body_name")?.or(title("body")?);
    let mut bodies = Vec::new();
    for (index, name) in names.into_iter().enumerate() {
        let key = name.clone();
        let name = if name.is_empty() { known.clone().unwrap_or_default() } else { name };
        let mut body = Body::new(if name.is_empty() { format!("body{}", index + 1) } else { name });
        body.motions = std::array::from_fn(|row| {
            let place = 6 * index + row;
            table.forces.contains(&place) && table.motions.contains(&place)
        });
        body.centre_of_gravity = point("center_of_mass", &key)?;
        body.centre_of_buoyancy = point("center_of_buoyancy", &key)?;
        body.reference = point("rotation_center", &key)?.or(body.centre_of_gravity);
        body.volume = values("disp_mass", &key, 1)?.map(|own| own[0] / density);
        if let Some(whole) = &whole {
            let mut stiffness = Matrix::zeros(6, 6);
            for (row, force) in table.forces.iter().enumerate() {
                for (column, motion) in table.motions.iter().enumerate() {
                    if force / 6 == index && motion / 6 == index {
                        stiffness[(force % 6, motion % 6)] =
                            whole[row * table.motions.len() + column];
                    }
                }
            }
            body.stiffness = Some(stiffness);
        }
        bodies.push(body);
    }
    Ok(bodies)
}

/// Adds the volumes, centres and stiffnesses of the files that lie beside
/// one. Capytaine writes them in the form of NEMOH.
pub(super) fn beside(
    own: &mut Coefficients,
    centres: &[String],
    stiffness: &[String],
) -> Result<(), Diagnostic> {
    if centres.len() == own.bodies.len() {
        for (body, text) in own.bodies.iter_mut().zip(centres) {
            let (volume, buoyancy, gravity) = centres_of(text)?;
            body.volume = body.volume.or(Some(volume));
            body.centre_of_buoyancy = body.centre_of_buoyancy.or(Some(buoyancy));
            body.centre_of_gravity = body.centre_of_gravity.or(Some(gravity));
            body.reference = body.reference.or(body.centre_of_gravity);
        }
    }
    if stiffness.len() == own.bodies.len() {
        for (body, text) in own.bodies.iter_mut().zip(stiffness) {
            if body.stiffness.is_none() {
                body.stiffness = Some(stiffness_of(text)?);
            }
        }
    }
    Ok(())
}
