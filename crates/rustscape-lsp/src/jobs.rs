//! Work that takes longer than an editor should wait.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};

use rustscape::language::model::{Check, Checked};
use rustscape::session::{CompileOptions, Model};
use rustscape::{Diagnostic, Guest, Severity};

use crate::snapshot::Snapshot;
use crate::verilog::Verilog;

/// Components with more unknowns than this are not solved for their start while
/// somebody writes.
pub const MOST_UNKNOWNS: usize = 5_000;

/// Components that contain more than this, as the engine counts parts and
/// operations, are not even built. They need seconds and much memory.
pub const LARGEST: usize = 1_000_000;

/// What the name of a failed job of [`Job::Whole`] begins with.
pub const WHOLE: &str = "model ";

type Build = Box<dyn Fn() -> Result<rustscape::Model, Vec<Diagnostic>> + Send>;

/// Something to do on another thread.
pub enum Job {
    /// Look for mistakes in a file in Scape.
    File(String, Check),
    /// Read a program in Verilog-A.
    Program(Box<Reading>),
    /// Solve a complete component for its start: its path, the number of the
    /// result for its file, and how to build it.
    Whole(String, u64, Build),
}

/// A program that has to be read.
pub struct Reading {
    /// Its key in [`Snapshot::programs`].
    pub key: String,
    /// How the job is called if it fails.
    pub name: String,
    /// The number of the change that asks for it.
    pub revision: u64,
    /// The files.
    pub files: Vec<String>,
    /// Where the others come from.
    pub snapshot: Snapshot,
    /// Whether components in Scape use the modules.
    pub is_joined: bool,
}

/// A program that was read.
#[derive(Debug)]
pub struct Read {
    /// Its key.
    pub key: String,
    /// The number of the change that asked for it.
    pub revision: u64,
    /// Its names.
    pub names: Arc<Verilog>,
    /// Its mistakes. Those of modules for Scape come from the workspace.
    pub messages: Vec<Diagnostic>,
    /// The modules for Scape.
    pub modules: Option<Arc<dyn Guest>>,
}

/// What came of a job.
#[derive(Debug)]
pub enum Done {
    /// The mistakes in a file in Scape.
    File(String, Checked),
    /// A program.
    Program(Box<Read>),
    /// The mistakes that show only in a complete model.
    Whole(String, u64, Vec<Diagnostic>),
    /// The job had a mistake itself, which is reported in words. It must not be
    /// repeated.
    Failed(String),
}

impl Reading {
    /// Does the work.
    #[must_use]
    pub fn run(&self) -> Read {
        let program = self.snapshot.project(&self.files).parse();
        let names = Arc::new(Verilog::new(&program));
        let modules: Option<Arc<dyn Guest>> = self.is_joined.then(|| {
            let modules = self.snapshot.modules(&self.files);
            // It remembers what this takes long to find.
            drop(modules.interfaces());
            Arc::new(modules) as Arc<dyn Guest>
        });
        let messages = if self.is_joined { Vec::new() } else { program.check() };
        let (key, revision) = (self.key.clone(), self.revision);
        Read { key, revision, names, messages, modules }
    }
}

impl Job {
    fn name(&self) -> String {
        match self {
            Self::File(path, _) => path.clone(),
            Self::Whole(path, ..) => format!("{WHOLE}{path}"),
            Self::Program(reading) => reading.name.clone(),
        }
    }

    fn run(self) -> Done {
        match self {
            Self::File(path, check) => Done::File(path, check.run()),
            Self::Program(reading) => Done::Program(Box::new(reading.run())),
            Self::Whole(path, revision, build) => Done::Whole(path, revision, whole(&*build)),
        }
    }
}

/// What is wrong with a component as a complete model.
pub fn whole(build: &dyn Fn() -> Result<rustscape::Model, Vec<Diagnostic>>) -> Vec<Diagnostic> {
    let is_error = |message: &Diagnostic| message.severity == Severity::Error;
    let model = match build() {
        Ok(model) => model,
        Err(messages) if messages.iter().any(|m| m.code.as_deref() == Some("too-large")) => {
            return Vec::new();
        }
        Err(messages) => return messages.into_iter().filter(is_error).collect(),
    };
    if model.variables.len() > MOST_UNKNOWNS {
        return Vec::new();
    }
    // Units and compiled models would run code, which only a simulation may do.
    let is_closed = !model.hosts.is_empty();
    let compiled = Model::from(model).compile(&CompileOptions::default());
    match compiled.and_then(|own| if is_closed { Ok(Vec::new()) } else { own.check() }) {
        Ok(warnings) => warnings,
        Err(error) => error.messages().to_vec(),
    }
}

/// A thread that does one job after the other.
#[derive(Debug)]
pub struct Worker {
    jobs: Sender<Job>,
    /// Whether it has a job now.
    pub is_busy: bool,
    /// How often the project had been read when it got this job.
    pub loads: u64,
}

impl Worker {
    /// Starts a thread that sends its results to `done`. It ends with the
    /// worker.
    ///
    /// # Errors
    ///
    /// Fails if the system has no thread to give.
    pub fn new<T: Send + 'static>(
        done: Sender<T>,
        wrap: impl Fn(Done) -> T + Send + 'static,
    ) -> std::io::Result<Self> {
        let (jobs, work): (Sender<Job>, Receiver<Job>) = channel();
        std::thread::Builder::new().name("analysis".to_owned()).spawn(move || {
            for job in work {
                let name = job.name();
                // A mistake in the engine must not end the editor's support.
                let result = catch_unwind(AssertUnwindSafe(|| job.run()));
                let result = result.unwrap_or(Done::Failed(name));
                if done.send(wrap(result)).is_err() {
                    break;
                }
            }
        })?;
        Ok(Self { jobs, is_busy: false, loads: 0 })
    }

    /// Gives it a job.
    pub fn start(&mut self, job: Job, loads: u64) {
        self.loads = loads;
        self.is_busy = self.jobs.send(job).is_ok();
    }
}
