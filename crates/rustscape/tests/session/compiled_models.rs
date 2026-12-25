//! Compact models that another tool has compiled.
#![cfg(unix)]

use std::path::PathBuf;

use rustscape::Severity;
use rustscape::analysis::Design;
use rustscape::session::{CompileOptions, ExportOptions, Options, Project, SweepOptions};

include!("../../../rustscape-osdi/tests/library/build.rs");

const BENCH: &str = "component bench
  components
    s = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
    r = foundation.electrical.elements.resistor(R = {1, 'kOhm'});
    d = diode(is = {2e-15, 'A'}, results = 'id');
    g = foundation.electrical.elements.reference;
  end
  connections
    connect(s.p, r.p);
    connect(r.n, d.a);
    connect(d.c, s.n, g.V);
  end
end
";

/// A directory with a library and models, which disappears.
struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Self {
        let path = format!("compiled-{name}-{}", std::process::id());
        let place = Self(std::path::Path::new(env!("CARGO_TARGET_TMPDIR")).join(path));
        let _ = std::fs::remove_dir_all(&place.0);
        std::fs::create_dir_all(place.0.join("models/vendor")).unwrap();
        compile_models(5, &place.library(), &place.trace());
        std::fs::write(place.0.join("models/bench.scape"), BENCH).unwrap();
        place
    }

    fn library(&self) -> PathBuf {
        self.0.join("models/vendor/parts.osdi")
    }

    /// Exists after the library was loaded.
    fn trace(&self) -> PathBuf {
        self.0.join("loaded")
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The current through the diode and the resistance by its law.
fn expected(supply: f64) -> f64 {
    let law = |v: f64| 2e-15 * (v / (1.380_649e-23 * 300.15 / 1.602_176_634e-19)).exp_m1();
    let (mut low, mut high) = (0.0, supply);
    for _ in 0..100 {
        let middle = f64::midpoint(low, high);
        *(if middle + 1e3 * law(middle) > supply { &mut high } else { &mut low }) = middle;
    }
    law(low)
}

#[test]
fn a_library_that_nobody_names_is_never_loaded() {
    let place = Place::new("unnamed");
    // As a directory, as a file next to it, and as a directory of a library.
    let directory = Project::open(place.0.join("models")).unwrap();
    let file = Project::open(place.0.join("models/bench.scape")).unwrap();
    let mut library = Project::from_text("bench.scape", BENCH);
    library.add_library(place.0.join("models/vendor")).unwrap();
    for (project, is_near) in [(directory, true), (file, false), (library, true)] {
        let notes: Vec<_> = project
            .check()
            .into_iter()
            .filter(|own| own.code.as_deref() == Some("not-loaded"))
            .collect();
        assert_eq!(notes.len(), usize::from(is_near));
        assert!(notes.iter().all(|note| note.severity == Severity::Note));
        let error = project.model(Some("bench"), &[]).unwrap_err().to_string();
        assert!(error.contains("nothing is called `diode`"), "{error}");
        assert_eq!(error.contains("parts.osdi` are not loaded"), is_near, "{error}");
        assert!(!place.trace().exists());
    }
    // Another model of the directory works, and says so, too.
    std::fs::write(place.0.join("models/other.scape"), "component other\nend\n").unwrap();
    let project = Project::open(place.0.join("models")).unwrap();
    let warnings = project.model(Some("other"), &[]).unwrap().warnings();
    assert!(warnings[0].to_string().contains("parts.osdi` are not loaded"));
    assert!(!place.trace().exists());

    // A package cannot name a library as its models.
    let manifest = "[package]\nname = \"p\"\nversion = \"1.0.0\"\nmodels = \"vendor/parts.osdi\"\n";
    std::fs::write(place.0.join("models/rustscape.toml"), manifest).unwrap();
    let error = Project::open_package(place.0.join("models")).err().unwrap();
    assert_eq!(error.code(), "invalid-manifest");
    assert!(!place.trace().exists());
    std::fs::remove_file(place.0.join("models/rustscape.toml")).unwrap();

    // Only its own name does it.
    let mut project = Project::open(place.0.join("models")).unwrap();
    project.add_compiled_models(place.library()).unwrap();
    assert!(place.trace().exists());
    assert!(project.check().iter().all(|own| own.code.as_deref() != Some("not-loaded")));
}

#[test]
fn compiled_models_work_in_all_that_a_session_does() {
    let place = Place::new("session");
    let mut project = Project::open(place.0.join("models/bench.scape")).unwrap();
    project.add_path(place.library()).unwrap();
    let names: Vec<_> =
        project.compiled_models()[0].models().map(|own| own.name().to_owned()).collect();
    assert_eq!(names[..2], ["diode", "transistor"]);
    let model = project.model(None, &[]).unwrap();
    let compiled = model.compile(&CompileOptions::adjustable(&["s.v0"])).unwrap();
    assert_eq!(compiled.functions(), []);
    assert_eq!(compiled.check().unwrap(), []);
    let error = model.export_unit(&ExportOptions::default()).unwrap_err();
    assert!(error.code() == "not-exportable" && error.message().contains("compiled models"));
    let mut simulation = compiled.simulate(&Options::until(1.0)).unwrap();
    simulation.run().unwrap();
    let close = |found: f64, supply: f64| {
        assert!((found / expected(supply) - 1.0).abs() < 1e-6, "{found} for {supply} V");
    };
    close(simulation.value("d.id", None).unwrap(), 5.0);
    // Small changes, a jump of the supply, and runs in several threads.
    let linear = simulation.linearise(&["s.v0"], &["r.i"]).unwrap();
    let slope = (expected(5.0 + 1e-3) - expected(5.0 - 1e-3)) / 2e-3;
    assert!((linear.state_space().unwrap().d.get(0, 0).unwrap() / slope - 1.0).abs() < 1e-4);
    simulation.set("s.v0", 2.0, None).unwrap();
    simulation.advance_to(2.0).unwrap();
    close(simulation.value("d.id", None).unwrap(), 2.0);
    let before = simulation.snapshot();
    simulation.set("s.v0", 4.0, None).unwrap();
    simulation.advance_to(3.0).unwrap();
    close(simulation.value("d.id", None).unwrap(), 4.0);
    simulation.restore(&before).unwrap();
    close(simulation.value("d.id", None).unwrap(), 2.0);
    let supplies = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
    let design = Design::grid(&[("s.v0", &supplies)]);
    let options = SweepOptions { threads: 3, ..SweepOptions::default() };
    let samples = simulation.sweep(&design, &["d.id"], &options).unwrap();
    for (sample, supply) in samples.iter().zip(supplies) {
        close(sample.done().unwrap().outputs[0], supply);
    }
}

#[test]
fn mistakes_with_compiled_models_have_messages() {
    let place = Place::new("mistakes");
    let mut project = Project::new();
    project.add_compiled_models(place.library()).unwrap();
    let copy = place.0.join("copy.osdi");
    std::fs::copy(place.library(), &copy).unwrap();
    let error = project.add_compiled_models(copy).unwrap_err();
    assert_eq!(error.code(), "duplicate-name");
    let message = error.message();
    assert!(message.contains("parts.osdi") && message.contains("copy.osdi"), "{message}");
    let program = place.0.join("program.va");
    std::fs::write(&program, "module m; endmodule\n").unwrap();
    assert_eq!(project.add_path(&program).unwrap_err().code(), "invalid-request");
    let mut project = Project::open(&program).unwrap();
    assert_eq!(project.add_path(place.library()).unwrap_err().code(), "invalid-request");
    let text = "component bench\ncomponents\nx = talker(mode = 'ask');\nend\nend\n";
    let mut project = Project::from_text("bench.scape", text);
    project.add_compiled_models(place.library()).unwrap();
    let error = project.model(None, &[]).unwrap_err().to_string();
    assert!(error.contains("unknown $simparam gmin"), "{error}");
    project.set_simulator_value("gmin", 1e-12);
    assert!(project.model(None, &[]).is_ok());
}
