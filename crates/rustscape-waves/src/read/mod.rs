//! Reads the files of the programs that compute coefficients.
//!
//! Files may come from anywhere. Reading one ends with coefficients or an
//! error, never with a crash. No size in a file decides how much memory is
//! used, only the file itself does, up to limits.

mod aqwa;
mod bytes;
mod capytaine;
mod hdf5;
mod nemoh;
mod netcdf;
mod text;
mod wamit;
mod wec_sim;

use std::fs;
use std::io::Read as _;
use std::path::{Path, PathBuf};

use rustscape_ir::Diagnostic;

use crate::coefficients::{Coefficients, damaged};

pub use aqwa::read_aqwa;
pub use capytaine::read_capytaine;
pub use nemoh::Nemoh;
pub use wamit::read_wamit;
pub use wec_sim::read_wec_sim;

/// The most bodies of a file.
const MOST_BODIES: usize = 10;
/// The most values of a list, such as that of the added mass.
const LARGEST: usize = 4_000_000;
/// The largest file in bytes.
const MOST_BYTES: u64 = 256 << 20;

fn too_large() -> Diagnostic {
    damaged(format!(
        "the file is too large: at most {MOST_BODIES} bodies and {LARGEST} values of the added \
         mass or of the wave forces are supported"
    ))
}

/// What some files do not say.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReadOptions {
    /// The density of the water in kg/m^3. Results of WAMIT need it, and all
    /// other files have it.
    pub density: Option<f64>,
}

/// An array of numbers from a binary file. The last dimension runs first.
struct Array {
    shape: Vec<usize>,
    values: Vec<f64>,
}

struct Texts {
    shape: Vec<usize>,
    list: Vec<String>,
}

/// A binary file with named arrays.
trait Named {
    fn numbers(&self, name: &str) -> Result<Option<Array>, Diagnostic>;
    fn texts(&self, name: &str) -> Result<Option<Texts>, Diagnostic>;
    /// The names of the dimensions of an array.
    fn dimensions(&self, name: &str) -> Result<Vec<String>, Diagnostic>;
    /// The names at the top level.
    fn list(&self) -> Result<Vec<String>, Diagnostic>;
}

/// Reads coefficients from a file, or from the folder of NEMOH.
///
/// The end of the name says which program wrote it: `.h5` WEC-Sim, `.nc`
/// Capytaine, `.out` WAMIT, `.AH1` Aqwa. A folder, or its file `Nemoh.cal`,
/// belongs to NEMOH. If the files `Hydrostatics.dat` and `KH.dat` lie beside
/// one of Capytaine, they add what it lacks.
///
/// # Errors
/// Fails if the file cannot be read, is damaged, or has something that is not
/// supported.
pub fn open(path: &Path, options: &ReadOptions) -> Result<Coefficients, Diagnostic> {
    let named = |name: &str| path.file_name().is_some_and(|own| own.eq_ignore_ascii_case(name));
    if path.is_dir() {
        return folder(path)?.read();
    }
    if named("Nemoh.cal") {
        return folder(path.parent().unwrap_or(Path::new("")))?.read();
    }
    let end = path.extension().map(|own| own.to_string_lossy().to_lowercase());
    match end.as_deref() {
        Some("h5" | "hdf5") => read_wec_sim(&content(path)?),
        Some("nc") => {
            let mut own = read_capytaine(&content(path)?)?;
            if let Some(folder) = path.parent() {
                capytaine::beside(&mut own, &buoyancy(folder)?, &stiffness(folder)?)?;
            }
            Ok(own)
        }
        Some("out") => read_wamit(&text(path)?, options),
        Some("ah1") => read_aqwa(&text(path)?),
        _ => Err(Diagnostic::error(
            "unreadable-file",
            format!("cannot tell which program wrote `{}`", path.display()),
        )
        .help(
            "name a file that ends in .h5 (WEC-Sim), .nc (Capytaine), .out (WAMIT) or .AH1 \
             (Aqwa), or the folder with Nemoh.cal",
        )),
    }
}

fn content(path: &Path) -> Result<Vec<u8>, Diagnostic> {
    let fail = |why: String| {
        let text = format!("cannot open `{}`: {why}", path.display());
        Diagnostic::error("unreadable-file", text)
    };
    let file = fs::File::open(path).map_err(|error| fail(error.to_string()))?;
    let mut own = Vec::new();
    file.take(MOST_BYTES + 1).read_to_end(&mut own).map_err(|error| fail(error.to_string()))?;
    if own.len() as u64 > MOST_BYTES {
        return Err(fail(format!("it has more than {} MiB", MOST_BYTES >> 20)));
    }
    Ok(own)
}

fn text(path: &Path) -> Result<String, Diagnostic> {
    // Names of people and places in remarks may have any encoding.
    Ok(String::from_utf8_lossy(&content(path)?).into_owned())
}

/// The entry of a folder with a name, whose letters may be small or large.
fn entry(folder: &Path, name: &str) -> Option<PathBuf> {
    let folder = if folder.as_os_str().is_empty() { Path::new(".") } else { folder };
    let mut fitting: Vec<PathBuf> = fs::read_dir(folder)
        .ok()?
        .filter_map(|own| Some(own.ok()?.path()))
        .filter(|own| own.file_name().is_some_and(|own| own.eq_ignore_ascii_case(name)))
        .collect();
    fitting.sort();
    fitting.into_iter().next()
}

/// The texts of a file, or of those with the numbers of bodies in their names.
fn numbered(folder: &Path, name: &str) -> Result<Vec<String>, Diagnostic> {
    let several: Vec<PathBuf> =
        (0..MOST_BODIES).map_while(|k| entry(folder, &format!("{name}_{k}.dat"))).collect();
    let all = if several.is_empty() {
        entry(folder, &format!("{name}.dat")).into_iter().collect()
    } else {
        several
    };
    all.iter().map(|path| text(path)).collect()
}

fn buoyancy(folder: &Path) -> Result<Vec<String>, Diagnostic> {
    numbered(folder, "Hydrostatics")
}

fn stiffness(folder: &Path) -> Result<Vec<String>, Diagnostic> {
    numbered(folder, "KH")
}

/// Collects the files of NEMOH.
fn folder(path: &Path) -> Result<Nemoh, Diagnostic> {
    let below = |folder: &str| entry(path, folder).unwrap_or_else(|| path.to_owned());
    let (results, mesh) = (below("Results"), below("Mesh"));
    let need = |folder: &Path, name: &str| {
        let missing = || {
            let text = format!("there is no `{name}` in `{}`", folder.display());
            Diagnostic::error("unreadable-file", text)
        };
        text(&entry(folder, name).ok_or_else(missing)?)
    };
    Ok(Nemoh {
        description: need(path, "Nemoh.cal")?,
        radiation: need(&results, "RadiationCoefficients.tec")?,
        excitation: need(&results, "ExcitationForce.tec")?,
        froude_krylov: entry(&results, "FKForce.tec").map(|own| text(&own)).transpose()?,
        hydrostatics: buoyancy(&mesh)?,
        stiffness: stiffness(&mesh)?,
    })
}
