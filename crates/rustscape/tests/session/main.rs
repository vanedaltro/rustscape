//! The interface with few types: loading, running, going back, functions of the
//! program, and analyses.
#![allow(clippy::unwrap_used)]

mod analyses;
mod assembly;
mod compiled_models;
mod digital;
mod energy;
mod explain;
mod faults;
mod functions;
mod live;
mod loading;
mod model_tests;
mod optimise;
mod packages;
mod profiling;
mod running;
#[cfg(feature = "water")]
mod sea;
mod small_signals;
mod test_bench;
mod verilog;
mod view;
mod why;

use rustscape::session::{CompileOptions, CompiledModel, Error, Options, Project};

/// A voltage that follows an input, and a note that it passed a level.
const RELAX: &str = "component relax
  inputs
    u = {4, 'V'};
  end
  parameters
    tau = {2, 's'};
    level = {3, 'V'};
  end
  variables
    x = {value = {0, 'V'}, priority = priority.high};
  end
  variables (Event = true)
    high = 0;
  end
  events
    when edge(x > level)
      high = 1;
    end
  end
  equations
    tau*der(x) == u - x;
  end
end
";

fn relax() -> CompiledModel {
    let project = Project::from_text("relax.scape", RELAX);
    let model = project.model(None, &[]).unwrap();
    model.compile(&CompileOptions::adjustable(&["tau", "level"])).unwrap()
}

fn precise(stop: f64) -> Options {
    Options { rtol: 1e-9, atol: 1e-12, ..Options::until(stop) }
}

#[track_caller]
fn close(value: f64, expected: f64, tolerance: f64) {
    assert!((value - expected).abs() <= tolerance, "{value} is not {expected}");
}

#[track_caller]
fn fails<T: std::fmt::Debug>(result: Result<T, Error>, code: &str, part: &str) -> Error {
    let error = result.unwrap_err();
    assert!(error.code() == code && error.message().contains(part), "{error:?}");
    error
}

fn bits(values: &[f64]) -> Vec<u64> {
    values.iter().map(|value| value.to_bits()).collect()
}

/// A directory that is removed at the end of a test.
struct Directory(pub std::path::PathBuf);

impl Directory {
    pub fn new(name: &str) -> Self {
        let name = format!("rustscape-session-{name}-{}", std::process::id());
        let path = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    pub fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
