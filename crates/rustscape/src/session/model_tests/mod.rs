//! Tests of models, which stand in files beside them.

mod bench;
mod curve;
mod file;
mod report;
mod run;
mod shown;
mod source;

pub use bench::TestBench;
pub use curve::Deviation;
pub use file::{ModelTest, ModelTests, TestCase, TestSettings, TestText, find_tests};
pub use report::{CheckKind, FileReport, TestCheck, TestReport, TestRun, TestStatus};
pub use run::{TestOptions, run_tests};
pub use shown::{LimitAxis, StoredCurve, TestCurve};
pub use source::TestFiles;
