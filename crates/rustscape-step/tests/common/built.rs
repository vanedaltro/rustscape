//! Compiles texts of mechanisms, and shows what came of them.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use rustscape_ir::{Assembly, Description, Diagnostic, Mechanics, Severity, Word};
use rustscape_lang::model::Project;
use rustscape_multibody::{MassProperties, Mechanism};
use rustscape_step::Vocabulary;

/// The usual words, which keep the last mechanism.
#[derive(Debug, Default)]
struct Watch {
    own: Vocabulary,
    last: Mutex<Option<Mechanism>>,
}

impl Mechanics for Watch {
    fn words(&self) -> &[Word] {
        self.own.words()
    }

    fn assemble(&self, description: &Description) -> Result<Box<dyn Assembly>, Vec<Diagnostic>> {
        *self.last.lock().unwrap() = Some(Mechanism::described_with(description, &self.own)?);
        self.own.assemble(description)
    }
}

/// An empty folder of a test.
pub fn folder(name: &str) -> PathBuf {
    let own = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&own);
    std::fs::create_dir_all(&own).unwrap();
    own
}

/// Compiles the text of the mechanism `own` beside a STEP file.
pub fn try_compile(folder: &str, step: &str, text: &str) -> Result<Mechanism, Vec<Diagnostic>> {
    let folder = self::folder(folder);
    std::fs::write(folder.join("own.step"), step).unwrap();
    std::fs::write(folder.join("own.scape"), text).unwrap();
    let watch = Arc::new(Watch::default());
    let project = Project::new().mechanics(watch.clone()).root(&folder);
    project.model("own", &[])?;
    let mut found = project.check();
    // Closed loops of hinges in a plane have more conditions than they need.
    found.retain(|own| own.severity != Severity::Note);
    assert!(found.is_empty(), "{found:?}\n{text}");
    let last = watch.last.lock().unwrap().take();
    Ok(last.unwrap())
}

#[track_caller]
pub fn compile(folder: &str, step: &str, text: &str) -> Mechanism {
    try_compile(folder, step, text).unwrap_or_else(|errors| panic!("{errors:?}\n{text}"))
}

/// The mass of a body.
pub fn mass(own: &Mechanism, name: &str) -> MassProperties {
    *own.bodies().find(|own| own.1 == name).unwrap_or_else(|| panic!("no {name}")).2
}
