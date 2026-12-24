//! Exports models as units, imports them again and compares runs.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use rustscape::analysis::Design;
use rustscape::session::{
    CompileOptions, ExportOptions, Isolation, Options, Project, Simulation, SweepOptions, UnitKind,
    UnitOptions,
};
use zip::write::SimpleFileOptions;

/// An input, parameters with other units than SI, and a temperature.
const RC: &str = "component rc
  inputs
    u = {5, 'V'};
  end
  outputs
    y = {0, 'mV'};
    T = {25, 'degC'};
  end
  parameters
    R = {1, 'kOhm'};
    C = {1, 'mF'};
  end
  variables
    v = {value = {1, 'V'}, priority = priority.high};
    i = {0, 'mA'};
  end
  equations
    u - v == R*i;
    C*der(v) == i;
    y == v;
    T == {300, 'K'};
  end
end";

/// Events that make states jump, and a count that changes only then.
const BALL: &str = "component ball
  outputs
    h = {0, 'm'};
    n = 0;
  end
  variables
    height = {value = {1, 'm'}, priority = priority.high};
    speed = {value = {0, 'm/s'}, priority = priority.high};
  end
  variables (Event = true)
    leaving = {0, 'm/s'};
    hits = 0;
  end
  modecharts
    contact = modechart
      modes
        mode flight
          equations
            der(speed) == {-10, 'm/s^2'};
          end
        end
        mode impact
          entry
            leaving = -0.5*speed;
            hits = hits + 1;
          end
          equations
            speed == leaving;
          end
        end
      end
      transitions
        flight -> impact -> flight : height < {0, 'm'} && speed < {0, 'm/s'};
      end
    end
  end
  equations
    der(height) == speed;
    h == height;
    n == hits;
  end
end";

/// Two inertias that stick together after half a second. There is one state
/// less then.
const CLUTCH: &str = "component clutch
  inputs
    drive = {0, 'N*m'};
  end
  outputs
    a = {value = {100, 'rad/s'}, priority = priority.high};
    b = {value = {-20, 'rad/s'}, priority = priority.high};
  end
  variables
    torque = {0, 'N*m'};
  end
  modecharts
    plates = modechart
      modes
        mode slip
          equations
            torque == {1, 'N*m'};
          end
        end
        mode lock
          equations
            a == b;
          end
        end
      end
      transitions
        slip -> lock : time > {0.5, 's'};
      end
    end
  end
  equations
    {2, 'kg*m^2'}*der(a) == drive - torque;
    {3, 'kg*m^2'}*der(b) == torque;
  end
end";

/// The library of this crate. `cargo test` puts it beside this program, or since
/// Cargo 1.101 into a directory of its own among those of this package.
fn library() -> Vec<u8> {
    let (before, after) = (std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    let name = format!("{before}rustscape_fmu{after}");
    let own = std::env::current_exe().unwrap();
    let beside = own.ancestors().skip(1).take(2).map(|own| own.join(&name));
    let path = beside.clone().find(|path| path.is_file()).or_else(|| {
        let others = std::fs::read_dir(own.ancestors().nth(3)?).ok()?;
        let others = others.filter_map(|entry| Some(entry.ok()?.path().join("out").join(&name)));
        // Older builds can still be there.
        others
            .filter(|path| path.is_file())
            .max_by_key(|path| path.metadata().and_then(|own| own.modified()).ok())
    });
    std::fs::read(path.expect("the library was built")).unwrap()
}

/// A file that is removed at the end of a test.
struct File(PathBuf);

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// A small file that the export takes for the library of another system.
fn stand_in(name: &str) -> File {
    let place = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let small = File(place.join(format!("{}-{name}.so", std::process::id())));
    let mut contents = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0\x3e\0".to_vec();
    contents.extend(rustscape_fmi::RUNTIME_MARK.as_bytes());
    std::fs::write(&small.0, contents).unwrap();
    small
}

/// Exports a model. The export refuses libraries that were built like this one,
/// because they contain the paths of the build. So the unit gets a small stand-in
/// first, whose place the real one takes.
fn export(name: &str, text: &str, tunable: &[&str]) -> File {
    let place = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let file = |end: &str| File(place.join(format!("{}-{name}{end}", std::process::id())));
    let small = stand_in(name);
    let model = Project::from_text(&format!("{name}.scape"), text).model(None, &[]).unwrap();
    let options = ExportOptions {
        run: Options { rtol: 1e-9, atol: 1e-11, conserve_impulses: true, ..Options::default() },
        compile: CompileOptions {
            adjustable: tunable.iter().map(|name| (*name).to_owned()).collect(),
            ..CompileOptions::default()
        },
        runtimes: vec![small.0.clone()],
        ..ExportOptions::default()
    };
    let unit = model.export_unit(&options).unwrap();
    assert!(unit.model_exchange && unit.co_simulation);
    let mut from = zip::ZipArchive::new(std::io::Cursor::new(unit.archive)).unwrap();
    let result = file(".fmu");
    let mut to = zip::ZipWriter::new(std::fs::File::create(&result.0).unwrap());
    let system = if cfg!(target_os = "macos") { "darwin" } else { std::env::consts::OS };
    let platform = format!("{}-{system}", std::env::consts::ARCH);
    for k in 0..from.len() {
        let mut own = from.by_index(k).unwrap();
        let name = own.name().unwrap().into_owned();
        if name.ends_with('/') {
            continue;
        }
        let mut contents = Vec::new();
        own.read_to_end(&mut contents).unwrap();
        let name = if name.starts_with("binaries/") {
            contents = library();
            let name = name.replace("x86_64-linux", &platform);
            name.replace(".so", std::env::consts::DLL_SUFFIX)
        } else {
            name
        };
        to.start_file(name, SimpleFileOptions::default()).unwrap();
        to.write_all(&contents).unwrap();
    }
    to.finish().unwrap();
    result
}

fn options() -> Options {
    Options { rtol: 1e-9, atol: 1e-11, conserve_impulses: true, ..Options::default() }
}

fn original(text: &str) -> Simulation {
    let name = text["component ".len()..].lines().next().unwrap();
    let model = Project::from_text(&format!("{name}.scape"), text);
    let compiled = model.model(None, &[]).unwrap().compile(&CompileOptions::default()).unwrap();
    compiled.simulate(&options()).unwrap()
}

fn imported(file: &File, kind: UnitKind, step: f64) -> Simulation {
    let mut project = Project::new();
    let own = UnitOptions { kind: Some(kind), step: Some(step), ..UnitOptions::default() };
    let unit = project.add_unit(&file.0, Some("part"), own).unwrap();
    assert!(unit.can_return());
    let model = project.model(None, &[]).unwrap();
    let names: Vec<String> = unit.parameters().into_iter().map(|own| own.name).collect();
    let adjustable = CompileOptions { adjustable: names, ..CompileOptions::default() };
    model.compile(&adjustable).unwrap().simulate(&options()).unwrap()
}

fn close(one: &Simulation, other: &Simulation, names: &[&str], tolerance: f64) {
    for name in names {
        let (a, b) = (one.value(name, None).unwrap(), other.value(name, None).unwrap());
        let time = one.time();
        assert!((a - b).abs() <= tolerance, "`{name}` at {time} s: {a} instead of {b}");
    }
}

#[test]
fn a_unit_follows_its_inputs_and_parameters() {
    let file = export("rc", RC, &["R"]);
    for kind in [UnitKind::ModelExchange, UnitKind::CoSimulation] {
        let mut run = imported(&file, kind, 0.125);
        // The time constant is 1 s.
        run.advance_to(1.0).unwrap();
        let mut level = 5.0 - 4.0 * (-1.0_f64).exp();
        let near = |run: &Simulation, name, unit, expected: f64| {
            let found = run.value(name, Some(unit)).unwrap();
            assert!((found - expected).abs() < 1e-6 * expected.abs(), "{found} for {expected}");
        };
        near(&run, "y", "mV", 1000.0 * level);
        near(&run, "T", "degC", 26.85);
        run.set("u", -2000.0, Some("mV")).unwrap();
        run.set("R", 0.5, Some("kOhm")).unwrap();
        run.advance_to(2.0).unwrap();
        level = -2.0 + (level + 2.0) * (-2.0_f64).exp();
        near(&run, "y", "V", level);
    }
}

#[test]
fn jumps_of_states_are_those_of_the_model() {
    let file = export("ball", BALL, &[]);
    for kind in [UnitKind::ModelExchange, UnitKind::CoSimulation] {
        let (mut run, mut own) = (imported(&file, kind, 0.0625), original(BALL));
        for time in [0.25, 0.5, 0.75, 1.0, 1.125, 1.25] {
            run.advance_to(time).unwrap();
            own.advance_to(time).unwrap();
            close(&run, &own, &["h", "n"], 1e-6);
        }
        // Again from the middle.
        let state = run.snapshot();
        run.advance_to(1.3125).unwrap();
        let end = run.value("h", None).unwrap();
        run.restore(&state).unwrap();
        close(&run, &own, &["h", "n"], 1e-6);
        run.advance_to(1.3125).unwrap();
        assert_eq!(run.value("h", None).unwrap().to_bits(), end.to_bits());
    }
}

#[test]
fn the_number_of_states_can_change() {
    let file = export("clutch", CLUTCH, &[]);
    for kind in [UnitKind::ModelExchange, UnitKind::CoSimulation] {
        let (mut run, mut own) = (imported(&file, kind, 0.125), original(CLUTCH));
        for time in [0.25, 0.75, 1.0] {
            run.advance_to(time).unwrap();
            own.advance_to(time).unwrap();
            close(&run, &own, &["a", "b"], 1e-6);
            if time > 0.5 {
                // The momentum 2 (-0.25) + 200 and 3 (1/6) - 60 is shared.
                assert!((run.value("a", None).unwrap() - 28.0).abs() < 1e-6);
            }
        }
    }
}

#[test]
fn a_missing_program_for_isolation_is_an_error() {
    let file = export("alone", &RC.replacen("rc", "alone", 1), &[]);
    let mut project = Project::new();
    let isolation = Isolation { program: Some("absent-program".into()), ..Isolation::default() };
    let own = UnitOptions { isolation: Some(isolation), ..UnitOptions::default() };
    project.add_unit(&file.0, None, own).unwrap();
    let compiled = project.model(None, &[]).unwrap().compile(&CompileOptions::default()).unwrap();
    let error = compiled.simulate(&options()).unwrap().run().unwrap_err();
    assert_eq!(error.code(), "unit-failed");
    assert!(error.message().contains("`absent-program`"), "{error}");
}

#[test]
fn units_take_part_in_studies() {
    let file = export("relax", &RC.replacen("rc", "relax", 1), &["R"]);
    let name = file.0.file_stem().unwrap().to_str().unwrap().replace('-', "_");
    let place = file.0.with_file_name(format!("{name}.fmu"));
    std::fs::copy(&file.0, &place).unwrap();
    let place = File(place);
    let mut project = Project::new();
    // Bindings use this way.
    project.add_path(&place.0).unwrap();
    // Names cannot begin with a digit.
    assert_eq!(project.only_component().unwrap(), format!("v_{name}"));
    assert_eq!(project.check(), []);
    let model = project.model(None, &[]).unwrap();
    // With a library, so that only the unit inside can be the reason.
    let small = stand_in("again");
    let again = ExportOptions { runtimes: vec![small.0.clone()], ..ExportOptions::default() };
    assert_eq!(model.export_unit(&again).unwrap_err().code(), "not-exportable");
    let adjustable = CompileOptions { adjustable: vec!["R".into()], ..CompileOptions::default() };
    let compiled = model.compile(&adjustable).unwrap();
    let mut run = compiled.simulate(&Options { stop: 1.0, ..options() }).unwrap();
    // y(1) = 5 - 4 exp(-1/(R C)).
    let sizes = [250.0, 500.0, 1000.0, 2000.0];
    let end = |size: f64| 5.0 - 4.0 * (-1000.0 / size).exp();
    let sweep = SweepOptions { threads: 3, ..SweepOptions::default() };
    let samples = run.sweep(&Design::grid(&[("R", &sizes)]), &["y"], &sweep).unwrap();
    for (sample, size) in samples.iter().zip(sizes) {
        let found = sample.done().expect("the run succeeds").outputs[0];
        assert!((found - end(size)).abs() < 1e-6, "{found} for {}", end(size));
    }
    let slopes = run.sensitivities(&["y"], &["R"], &[1.0]).unwrap();
    let expected = -4.0 * (-1.0_f64).exp() / 1000.0;
    let found = slopes.slopes[0].get(0, 0).unwrap();
    assert!((found - expected).abs() < 1e-5 * expected.abs(), "{found} for {expected}");
    // The input is one of a linear model, and the parameter cannot be.
    run.advance_to(1.0).unwrap();
    assert_eq!(run.linearise(&["R"], &["y"]).unwrap_err().code(), "no-linear-equivalent");
    let linear = run.linearise(&["u"], &["y"]).unwrap();
    assert_eq!(linear.warnings(), []);
    let poles = linear.poles().unwrap();
    assert!(poles.len() == 1 && (poles[0].0 + 1.0).abs() < 1e-6, "{poles:?}");
}

const CONTROLLER: &str = "component controller
  inputs
    wanted = 1;
    level = 0;
  end
  outputs
    drive = 0;
  end
  variables
    sum = {value = 0, priority = priority.high};
  end
  equations
    der(sum) == (wanted - level)*{1, '1/s'};
    drive == 2*(wanted - level) + sum;
  end
end";

const PLANT: &str = "component tank
  inputs
    flow = 0;
  end
  outputs
    level = {value = 0, priority = priority.high};
  end
  equations
    der(level) == flow*{1, '1/s'};
  end
end";

const LOOP: &str = "component plant
  components
    controller = regulator;
    store = tank;
  end
  connections
    connect(controller.drive, store.flow);
    connect(store.level, controller.level);
  end
end";

#[test]
fn a_controller_and_a_plant_run_together() {
    let file = export("controller", CONTROLLER, &[]);
    // The level follows 1 with (2 s + 1)/(s + 1)^2, so it is
    // 1 - e^-t + t e^-t. An exchange every h causes an error near h.
    let level = |time: f64| 1.0 + (time - 1.0) * (-time).exp();
    for (kind, step, tolerance) in [
        (UnitKind::ModelExchange, 1.0, 1e-6),
        (UnitKind::CoSimulation, 1.0 / 128.0, 1e-2),
        (UnitKind::CoSimulation, 1.0 / 1024.0, 1.25e-3),
    ] {
        let mut project = Project::from_text("tank.scape", PLANT);
        project.add_text("plant.scape", LOOP);
        let own = UnitOptions { kind: Some(kind), step: Some(step), ..UnitOptions::default() };
        project.add_unit(&file.0, Some("regulator"), own).unwrap();
        let compiled =
            project.model(Some("plant"), &[]).unwrap().compile(&CompileOptions::default()).unwrap();
        let mut run = compiled.simulate(&options()).unwrap();
        for time in [0.5, 1.0, 3.0] {
            run.advance_to(time).unwrap();
            let found = run.value("store.level", None).unwrap();
            let wrong = (found - level(time)).abs();
            assert!(wrong < tolerance, "{found} for {} at {time} s", level(time));
        }
    }
}
