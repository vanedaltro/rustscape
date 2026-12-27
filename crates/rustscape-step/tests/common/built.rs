//! Compiles texts of mechanisms, and shows what came of them.

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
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

/// An empty folder that no other test has, also of another process.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let own = format!("{name}-{}-{count}", std::process::id());
        let own = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(own);
        let _ = std::fs::remove_dir_all(&own);
        std::fs::create_dir_all(&own).unwrap();
        Self(own)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Compiles the text of the mechanism `own` beside a STEP file.
pub fn try_compile(folder: &str, step: &str, text: &str) -> Result<Mechanism, Vec<Diagnostic>> {
    let folder = Folder::new(folder);
    let folder = &folder.0;
    std::fs::write(folder.join("own.step"), step).unwrap();
    std::fs::write(folder.join("own.scape"), text).unwrap();
    let watch = Arc::new(Watch::default());
    let project = Project::new().mechanics(watch.clone()).root(folder);
    project.model("own", &[])?;
    let mut found = project.check();
    // Closed loops of hinges in a plane have more conditions than they need.
    found.retain(|own| own.severity != Severity::Note);
    assert!(found.is_empty(), "{found:?}\n{text}");
    let last = watch.last.lock().unwrap().take();
    Ok(last.unwrap())
}

/// The messages with a code, and their advice, for a text that compiles.
#[track_caller]
#[allow(dead_code)]
pub fn try_warned(folder: &str, step: &str, text: &str, code: &str) -> Vec<String> {
    let folder = Folder::new(folder);
    let folder = &folder.0;
    std::fs::write(folder.join("own.step"), step).unwrap();
    std::fs::write(folder.join("own.scape"), text).unwrap();
    let project = Project::new().mechanics(Arc::new(Vocabulary::default())).root(folder);
    project.model("own", &[]).unwrap_or_else(|errors| panic!("{errors:?}\n{text}"));
    let found = project.check().into_iter().filter(|own| own.code.as_deref() == Some(code));
    found.map(|own| format!("{}; {}", own.message, own.help.unwrap_or_default())).collect()
}

#[track_caller]
pub fn compile(folder: &str, step: &str, text: &str) -> Mechanism {
    try_compile(folder, step, text).unwrap_or_else(|errors| panic!("{errors:?}\n{text}"))
}

/// The mass of a body.
pub fn mass(own: &Mechanism, name: &str) -> MassProperties {
    *own.bodies().find(|own| own.1 == name).unwrap_or_else(|| panic!("no {name}")).2
}
