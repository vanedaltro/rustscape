//! Tests of models, which stand in files beside them.

mod curve;
mod file;
mod report;
mod run;

pub use curve::Deviation;
pub use file::{ModelTest, ModelTests, TestCase, TestSettings, TestText, find_tests};
pub use report::{CheckKind, FileReport, TestCheck, TestReport, TestRun, TestStatus};
pub use run::{TestOptions, run_tests};
