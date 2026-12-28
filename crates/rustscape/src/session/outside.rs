//! What a model contains from libraries of others: simulation units and
//! compiled compact models.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::foreign::{Foreign, foreign};
use crate::Diagnostic;
use crate::fmi::import::{self as fmi, Imported, Units};
use crate::osdi::{self, Devices, Parts};
use crate::solver::{HostFunctions, Simulator};

/// More entries of directories are not looked at for compiled models.
const MOST_ENTRIES: usize = 20_000;
const DEEPEST: usize = 32;

/// The units and devices in a model, if it has any.
#[derive(Debug, Clone, Default)]
pub struct Outside(Option<Found>);

#[derive(Debug, Clone)]
struct Found {
    units: Units,
    devices: Parts,
    proof: Foreign,
}

/// Those of one run.
#[derive(Debug, Clone)]
pub struct Attached {
    units: Option<fmi::Attached>,
    devices: Option<osdi::Attached>,
    proof: Foreign,
}

impl Outside {
    pub fn find(model: &mut crate::Model, units: &[Arc<Imported>], devices: &Devices) -> Self {
        let Ok(proof) = foreign() else { return Self::default() };
        let devices = Parts::find(model, devices);
        let units = Units::find(model, units);
        let is_empty = units.is_empty() && devices.is_empty();
        Self((!is_empty).then_some(Found { units, devices, proof }))
    }

    fn found(&self) -> Option<&Found> {
        self.0.as_ref().inspect(|own| own.proof.holds())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_none()
    }

    /// Whether a function of the model, by its position, is one of theirs.
    pub fn supplies(&self, host: usize) -> bool {
        self.found().is_some_and(|own| own.units.supplies(host) || own.devices.supplies(host))
    }

    /// Whether a unit reads this input or parameter itself.
    pub fn takes(&self, name: &str) -> bool {
        self.found().is_some_and(|own| own.units.takes(name))
    }

    /// The simulation units with their places in the model.
    pub fn members(&self) -> impl Iterator<Item = (&Imported, &str)> {
        self.found().into_iter().flat_map(|own| own.units.members())
    }

    /// Prepares a run that has not started, unless nothing is there to attach.
    pub fn attach(&self, run: &mut Simulator, others: Option<HostFunctions>) -> Option<Attached> {
        let own = self.found()?;
        let units = (!own.units.is_empty()).then(|| own.units.attach(run, others.clone()));
        let others = match &units {
            Some(units) => Some(units.functions(others)),
            None => others,
        };
        let devices = (!own.devices.is_empty()).then(|| own.devices.attach(run, others));
        Some(Attached { units, devices, proof: own.proof })
    }
}

impl Attached {
    /// All functions, with those that belong to neither.
    pub fn functions(&self, others: HostFunctions) -> HostFunctions {
        self.proof.holds();
        let units = self.units.as_ref().map(|own| own.functions(Some(others.clone())));
        let units = units.unwrap_or(others);
        match &self.devices {
            Some(devices) => devices.functions(Some(units)),
            None => units,
        }
    }
}

/// Whether a file is a library of compiled models by its name.
pub fn is_library(path: &Path) -> bool {
    path.extension().is_some_and(|own| own.eq_ignore_ascii_case("osdi"))
}

/// Notes about libraries of compiled models in some directories that nobody has
/// named. They are not even opened.
///
/// Below a directory, all are looked at. For a file, only those next to it are.
pub fn not_loaded<'a>(
    paths: impl Iterator<Item = &'a PathBuf>,
    loaded: &Devices,
) -> Vec<Diagnostic> {
    let mut left = MOST_ENTRIES;
    let mut found = Vec::new();
    for path in paths {
        if path.is_dir() {
            search(path, DEEPEST, &mut left, &mut found);
        } else if let Some(directory) = path.parent() {
            let here = directory.as_os_str().is_empty();
            let directory = if here { Path::new(".") } else { directory };
            search(directory, 0, &mut left, &mut found);
        }
    }
    found.sort();
    let real = |path: &Path| std::fs::canonicalize(path).ok();
    let mut known: Vec<Option<PathBuf>> =
        loaded.libraries().iter().map(|library| real(library.path())).collect();
    found.retain(|path| {
        let path = real(path);
        let is_new = !known.contains(&path);
        known.push(path);
        is_new
    });
    let note = |path: PathBuf| {
        let text = format!("the compiled models in `{}` are not loaded", path.display());
        Diagnostic::note("not-loaded", text).help(
            "a library is native code that can do anything this program can; if you trust it, name \
             the file itself, with `--osdi` or `add_compiled_models`",
        )
    };
    found.into_iter().map(note).collect()
}

/// Directories that are links are not followed, as they can lead anywhere.
fn search(directory: &Path, depth: usize, left: &mut usize, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(directory) else { return };
    for entry in entries.flatten() {
        if *left == 0 {
            return;
        }
        *left -= 1;
        let (path, kind) = (entry.path(), entry.file_type());
        let is_hidden = entry.file_name().to_string_lossy().starts_with('.');
        if kind.is_ok_and(|kind| kind.is_dir()) {
            if !is_hidden && depth > 0 {
                search(&path, depth - 1, left, found);
            }
        } else if is_library(&path) {
            found.push(path);
        }
    }
}
