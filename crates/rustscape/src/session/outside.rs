//! What a model contains from libraries of others: simulation units and
//! compiled compact models.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::Diagnostic;
use crate::fmi::import::{self as fmi, Imported, Units};
use crate::osdi::{self, Devices, Parts};
use crate::solver::{HostFunctions, Simulator};

/// More entries of directories are not looked at for compiled models.
const MOST_ENTRIES: usize = 20_000;
const DEEPEST: usize = 32;

/// The units and devices in a model.
#[derive(Debug, Clone, Default)]
pub struct Outside {
    units: Units,
    devices: Parts,
}

/// Those of one run.
#[derive(Debug, Clone)]
pub struct Attached {
    units: Option<fmi::Attached>,
    devices: Option<osdi::Attached>,
}

impl Outside {
    pub fn find(model: &mut crate::Model, units: &[Arc<Imported>], devices: &Devices) -> Self {
        let devices = Parts::find(model, devices);
        Self { units: Units::find(model, units), devices }
    }

    pub fn is_empty(&self) -> bool {
        self.units.is_empty() && self.devices.is_empty()
    }

    /// Whether a function of the model, by its position, is one of theirs.
    pub fn supplies(&self, host: usize) -> bool {
        self.units.supplies(host) || self.devices.supplies(host)
    }

    /// Whether a unit reads this input or parameter itself.
    pub fn takes(&self, name: &str) -> bool {
        self.units.takes(name)
    }

    /// The simulation units with their places in the model.
    pub fn members(&self) -> impl Iterator<Item = (&Imported, &str)> {
        self.units.members()
    }

    /// Prepares a run that has not started.
    pub fn attach(&self, run: &mut Simulator, others: Option<HostFunctions>) -> Attached {
        let units = (!self.units.is_empty()).then(|| self.units.attach(run, others.clone()));
        let others = match &units {
            Some(units) => Some(units.functions(others)),
            None => others,
        };
        let devices = (!self.devices.is_empty()).then(|| self.devices.attach(run, others));
        Attached { units, devices }
    }
}

impl Attached {
    /// All functions, with those that belong to neither.
    pub fn functions(&self, others: HostFunctions) -> HostFunctions {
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
