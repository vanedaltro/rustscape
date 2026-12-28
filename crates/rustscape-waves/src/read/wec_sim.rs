//! The HDF5 files that the tool BEMIO of WEC-Sim writes.
//!
//! All of them have the numbers of WAMIT, whichever program computed them:
//! added mass divided by the density, damping by density and frequency, and
//! forces by density and gravity. Moments are about the centre of mass.

use rustscape_ir::Diagnostic;

use super::{Array, LARGEST, MOST_BODIES, Named, hdf5, too_large};
use crate::coefficients::{Body, Coefficients, Forces, damaged};
use crate::numbers::{Complex, Matrix};

struct Reader<'a> {
    file: hdf5::File<'a>,
}

impl Reader<'_> {
    fn array(&self, path: &str) -> Result<Array, Diagnostic> {
        let own = self.file.numbers(path)?;
        own.ok_or_else(|| damaged(format!("`{path}` is missing in the file of WEC-Sim")))
    }

    /// An array with a certain shape.
    fn shaped(&self, path: &str, shape: &[usize]) -> Result<Vec<f64>, Diagnostic> {
        let own = self.array(path)?;
        if own.shape != shape {
            return Err(damaged(format!("`{path}` has the shape {:?}, not {shape:?}", own.shape)));
        }
        Ok(own.values)
    }

    fn single(&self, path: &str) -> Result<f64, Diagnostic> {
        match self.array(path)?.values[..] {
            [own] => Ok(own),
            _ => Err(damaged(format!("`{path}` should have one number"))),
        }
    }

    fn point(&self, path: &str) -> Result<[f64; 3], Diagnostic> {
        let own = self.array(path)?.values;
        own.try_into().map_err(|_| damaged(format!("`{path}` should have three numbers")))
    }

    fn text(&self, path: &str) -> Option<String> {
        self.file.texts(path).ok().flatten()?.list.into_iter().next()
    }

    /// Wave forces of a body: for each row, for each direction, for each
    /// frequency. Nothing if they are not numbers, which stands for none.
    fn forces(&self, path: &str, shape: &[usize]) -> Result<Option<Vec<Complex>>, Diagnostic> {
        let parts = [format!("{path}/re"), format!("{path}/im")];
        let [real, imaginary] = parts.map(|own| self.shaped(&own, shape));
        let (real, imaginary) = (real?, imaginary?);
        if real.iter().all(|own| own.is_nan()) {
            return Ok(None);
        }
        Ok(Some(real.iter().zip(imaginary).map(|(re, im)| Complex::new(*re, im)).collect()))
    }
}

/// Reads the coefficients from an HDF5 file of WEC-Sim.
///
/// # Errors
/// Fails if the file is damaged or has something that is not supported.
pub fn read_wec_sim(bytes: &[u8]) -> Result<Coefficients, Diagnostic> {
    let own = Reader { file: hdf5::File::open(bytes)? };
    let setting = |name: &str| format!("/simulation_parameters/{name}");
    if own.file.numbers(&setting("scaled"))?.is_some_and(|own| own.values != [0.0]) {
        return Err(damaged("only files with `scaled` equal to 0 are supported"));
    }
    let (density, gravity) = (own.single(&setting("rho"))?, own.single(&setting("g"))?);
    let depth = match own.text(&setting("water_depth")) {
        Some(text) if text == "infinite" => f64::INFINITY,
        Some(text) => return Err(damaged(format!("the depth `{text}` is not known"))),
        None => own.single(&setting("water_depth"))?,
    };
    let frequencies = own.array(&setting("w"))?.values;
    let headings = own.array(&setting("wave_dir"))?.values;
    if frequencies.is_empty() {
        return Err(damaged("the file has no frequencies"));
    }
    let members = own.file.list()?;
    let count = (1..=members.len()).take_while(|k| members.contains(&format!("body{k}"))).count();
    let size = 6 * count;
    let most = (frequencies.len().saturating_mul(size * size))
        .max(headings.len().saturating_mul(size).saturating_mul(frequencies.len()));
    if count > MOST_BODIES || most > LARGEST {
        return Err(too_large());
    }
    let steps = frequencies.len();
    let mut bodies = Vec::new();
    let mut infinite = Matrix::zeros(size, size);
    let mut added_mass = vec![Matrix::zeros(size, size); steps];
    let mut damping = added_mass.clone();
    let mut excitation = vec![vec![Vec::new(); size]; headings.len()];
    let mut froude = Some(excitation.clone());
    let weight = density * gravity;
    for index in 0..count {
        let path = |name: &str| format!("/body{}/{name}", index + 1);
        if own.single(&path("properties/dof"))? != 6.0 {
            return Err(damaged("bodies with more than six motions are not supported"));
        }
        bodies.push(body(&own, index, weight)?);
        let limit = own.shaped(&path("hydro_coeffs/added_mass/inf_freq"), &[6, size])?;
        let shape = [6, size, steps];
        let mass = own.shaped(&path("hydro_coeffs/added_mass/all"), &shape)?;
        let loss = own.shaped(&path("hydro_coeffs/radiation_damping/all"), &shape)?;
        for row in 0..6 {
            let place = 6 * index + row;
            for column in 0..size {
                infinite[(place, column)] = limit[row * size + column] * density;
                let from = (row * size + column) * steps;
                for step in 0..steps {
                    added_mass[step][(place, column)] = mass[from + step] * density;
                    damping[step][(place, column)] =
                        loss[from + step] * density * frequencies[step];
                }
            }
        }
        let shape = [6, headings.len(), steps];
        let wave = own.forces(&path("hydro_coeffs/excitation"), &shape)?;
        let wave = wave.ok_or_else(|| damaged("the file has no wave forces"))?;
        spread(&mut excitation, &wave, index, weight);
        match own.forces(&path("hydro_coeffs/excitation/froude-krylov"), &shape) {
            Ok(Some(list)) => {
                if let Some(all) = &mut froude {
                    spread(all, &list, index, weight);
                }
            }
            _ => froude = None,
        }
    }
    let program = own.text("/bem_data/code").unwrap_or_else(|| "a program".to_owned());
    Coefficients {
        source: format!("{program}, by WEC-Sim"),
        density,
        gravity,
        depth,
        bodies,
        frequencies,
        directions: headings.iter().map(|own| own.to_radians()).collect(),
        added_mass,
        damping,
        added_mass_infinite: Some(infinite),
        added_mass_zero: None,
        excitation,
        froude_krylov: froude,
    }
    .finish()
}

fn body(own: &Reader, index: usize, weight: f64) -> Result<Body, Diagnostic> {
    let path = |name: &str| format!("/body{}/{name}", index + 1);
    let name = own.text(&path("properties/name")).filter(|own| !own.is_empty());
    let mut body = Body::new(name.unwrap_or_else(|| format!("body{}", index + 1)));
    let centre = own.point(&path("properties/cg"))?;
    body.reference = Some(centre);
    body.centre_of_gravity = Some(centre);
    body.centre_of_buoyancy = Some(own.point(&path("properties/cb"))?);
    body.volume = Some(own.single(&path("properties/disp_vol"))?);
    let list = own.shaped(&path("hydro_coeffs/linear_restoring_stiffness"), &[6, 6])?;
    let mut stiffness = Matrix::zeros(6, 6);
    for (to, from) in stiffness.values_mut().iter_mut().zip(list) {
        *to = from * weight;
    }
    body.stiffness = Some(stiffness);
    Ok(body)
}

fn spread(all: &mut Forces, list: &[Complex], body: usize, weight: f64) {
    let steps = list.len() / (6 * all.len()).max(1);
    for (index, part) in list.chunks(steps.max(1)).enumerate() {
        let (row, heading) = (index / all.len(), index % all.len());
        all[heading][6 * body + row] = part.iter().map(|own| own.times(weight)).collect();
    }
}
