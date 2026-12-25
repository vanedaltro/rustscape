//! Designs in digital Verilog.

use std::path::PathBuf;
use std::sync::Arc;

use super::{DigitalOptions, DigitalSimulation, Error, Outcome, Project};
use crate::Diagnostic;
use crate::digital::{Engine, Settings};
use crate::verilog;

/// A design in digital Verilog with everything it contains.
///
/// [`simulate`](Self::simulate) gives a run that is as easy to use as one of a
/// model with equations. [`engine`](Self::engine) gives the engine itself.
///
/// ```
/// # let directory = std::env::temp_dir().join(format!("scape-{}", std::process::id()));
/// # std::fs::create_dir_all(&directory).unwrap();
/// # let path = directory.join("blink.v");
/// # std::fs::write(&path, "module blink; reg led = 0; always #5 led = ~led; endmodule").unwrap();
/// use rustscape::digital::{Bits, Value};
/// use rustscape::session::Project;
///
/// // module blink; reg led = 0; always #5 led = ~led; endmodule
/// let model = Project::open(&path)?.digital(None, &[])?;
/// let mut engine = model.engine()?;
/// engine.advance(7).map_err(|error| model.explain(error))?;
/// let led = engine.find("blink.led").unwrap();
/// assert_eq!(engine.value(led), Some(Value::Bits(Bits::from_u64(1, 1))));
/// # std::fs::remove_dir_all(&directory).unwrap();
/// # Ok::<(), rustscape::session::Error>(())
/// ```
#[derive(Debug, Clone)]
pub struct DigitalModel {
    design: Arc<verilog::DigitalDesign>,
    program: Arc<verilog::Program>,
    /// Where the design looks for the contents of memories.
    directories: Vec<PathBuf>,
}

impl Project {
    /// Builds a design in digital Verilog.
    ///
    /// Without a name, all modules that no other one uses are its uppermost
    /// ones, as other simulators do it. `overrides` changes parameters: each has
    /// a name such as `WIDTH` or, below the uppermost module, `stage.WIDTH`,
    /// and a value as in the language, such as `8`, `4'b0101` or `"text"`.
    ///
    /// # Errors
    ///
    /// Fails if there is no such module, it has mistakes, or a value does not
    /// fit, and if the project is not in digital Verilog.
    pub fn digital(
        &self,
        module: Option<&str>,
        overrides: &[(&str, &str)],
    ) -> Outcome<DigitalModel> {
        let Some(program) = self.program().filter(|_| self.is_digital()) else {
            let text = "the project is not in digital Verilog, whose files end in `.v`";
            return Err(Diagnostic::error("invalid-request", text).into());
        };
        let tops: Vec<&str> = module.into_iter().collect();
        let design = program.digital(&tops, overrides).map_err(Error::from)?;
        let design = Arc::new(design);
        Ok(DigitalModel { design, program: Arc::clone(program), directories: self.directories() })
    }
}

impl DigitalModel {
    pub(super) fn from_parts(
        design: verilog::DigitalDesign,
        program: Arc<verilog::Program>,
        directories: Vec<PathBuf>,
    ) -> Self {
        Self { design: Arc::new(design), program, directories }
    }

    /// What the engine runs, with the names of all nets and variables.
    #[must_use]
    pub fn program(&self) -> &crate::digital::Program {
        &self.design.program
    }

    /// What is probably wrong but does not prevent using the design.
    #[must_use]
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.design.warnings
    }

    /// Whether two models come from the same call of [`Project::digital`].
    pub(super) fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.design, &other.design)
    }

    /// Prepares a run at the time zero.
    ///
    /// # Errors
    ///
    /// Fails if the design cannot be run, the stop time is not valid, or a
    /// pattern in `record` matches nothing.
    pub fn simulate(&self, options: &DigitalOptions) -> Outcome<DigitalSimulation> {
        DigitalSimulation::new(self, options)
    }

    /// An engine for one run. It reads the contents of memories from the
    /// current directory, that of the program, and the libraries.
    ///
    /// # Errors
    ///
    /// Fails if the design cannot be run.
    pub fn engine(&self) -> Outcome<Engine> {
        let settings = Settings { directories: self.directories.clone(), ..Settings::default() };
        Engine::new(self.design.program.clone(), settings).map_err(|error| self.explain(error))
    }

    pub(super) fn explain_all(&self, errors: Error) -> Error {
        errors.explained(|message| self.program.with_line(message))
    }

    /// Adds the source line to an error of the engine.
    #[must_use]
    pub fn explain(&self, error: Diagnostic) -> Error {
        self.program.with_line(error).into()
    }
}
