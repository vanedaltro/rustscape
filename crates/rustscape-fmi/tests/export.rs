//! What is in an exported unit.
#![allow(clippy::unwrap_used)]

use std::io::{Cursor, Read};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use rustscape_compile::InputDerivative;
use rustscape_fmi::{Export, ExportOptions, Kinds, RUNTIME_MARK, export};
use rustscape_ir::{ComponentBuilder, Diagnostic, Expr, Library, Model, Operator, Priority};
use zip::ZipArchive;

fn q(value: f64, unit: &str) -> Expr {
    Expr::quantity(value, unit)
}

fn model(define: impl FnOnce(&mut ComponentBuilder) -> Result<(), Diagnostic>) -> Model {
    let mut library = Library::new();
    let mut builder = ComponentBuilder::new(&library, "a \"test\" & more");
    define(&mut builder).unwrap();
    let component = builder.finish().unwrap();
    let id = library.add(component);
    library.flatten(id).unwrap()
}

fn relax() -> Model {
    model(|c| {
        let u = c.input("u", "V", q(5.0, "V"))?;
        let r = c.parameter("R", 2.0, "kOhm")?;
        let v = c.variable("v", "mV")?;
        c.initial(&v, q(1.0, "V"), Priority::High)?;
        c.bounds(&v, 0.0, f64::INFINITY)?;
        let current = c.variable("i", "A")?;
        c.equation(&u - &v, r * &current)?;
        c.equation(current, q(1.0, "uF") * v.der())
    })
}

/// A file that looks like the runtime for Linux, removed at the end.
struct Runtime(PathBuf);

impl Runtime {
    fn new(processor: u8) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("rustscape-fmi-{}-{number}.so", std::process::id());
        let mut library = b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0\x03\0".to_vec();
        library.extend([processor, 0]);
        library.extend(RUNTIME_MARK.as_bytes());
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, library).unwrap();
        Self(path)
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn options(runtime: &Runtime) -> ExportOptions {
    ExportOptions { runtimes: vec![runtime.0.clone()], ..ExportOptions::default() }
}

fn file(unit: &Export, name: &str) -> String {
    let mut archive = ZipArchive::new(Cursor::new(&unit.archive)).unwrap();
    let mut text = String::new();
    archive.by_name(name).unwrap().read_to_string(&mut text).unwrap();
    text
}

/// The line of a variable.
fn line(unit: &Export, name: &str) -> String {
    let text = file(unit, "modelDescription.xml");
    let start = format!("<Float64 name=\"{name}\" ");
    text.lines().find(|line| line.contains(&start)).unwrap_or_else(|| panic!("{text}")).to_owned()
}

#[track_caller]
fn fails(model: &Model, options: &ExportOptions, code: &str, part: &str) {
    let errors = export(model, options).unwrap_err();
    assert_eq!(errors[0].code.as_deref(), Some(code), "{errors:?}");
    assert!(errors[0].message.contains(part), "{errors:?}");
}

#[test]
fn variables_have_units_and_roles() {
    let runtime = Runtime::new(62);
    let mut options = options(&runtime);
    options.compiler.adjustable = vec!["R".to_owned()];
    options.outputs = vec!["v".to_owned()];
    let unit = export(&relax(), &options).unwrap();
    assert_eq!(unit.name, "a__test____more");
    assert_eq!(unit.platforms, ["x86_64-linux"]);
    assert_eq!(unit.states, ["v"]);
    let volt = "unit=\"kg*m^2*s^-3*A^-1\"";
    for (name, parts) in [
        ("u", vec!["causality=\"input\"", volt, "displayUnit=\"V\"", "start=\"5.0\""]),
        ("v", vec!["causality=\"output\"", volt, "displayUnit=\"mV\"", "start=\"1.0\""]),
        ("R", vec!["variability=\"tunable\"", "displayUnit=\"kOhm\"", "start=\"2000.0\""]),
        ("der(v)", vec!["initial=\"calculated\"", "derivative="]),
        ("time", vec!["causality=\"independent\"", "unit=\"s\""]),
    ] {
        let line = line(&unit, name);
        assert!(parts.iter().all(|part| line.contains(part)), "{line}");
    }
    let text = file(&unit, "modelDescription.xml");
    assert!(text.contains("modelName=\"a &quot;test&quot; &amp; more\""), "{text}");
    assert!(text.contains("<DisplayUnit name=\"mV\" factor=\"1000.0\"/>"), "{text}");
}

#[test]
fn units_are_the_same_again_and_tell_nothing_about_their_author() {
    let (one, two) = (Runtime::new(62), Runtime::new(183));
    let mut options = options(&one);
    options.runtimes.push(two.0.clone());
    let unit = export(&relax(), &options).unwrap();
    assert_eq!(unit, export(&relax(), &options).unwrap());
    let names: Vec<String> = ZipArchive::new(Cursor::new(&unit.archive))
        .unwrap()
        .file_names()
        .map(|name| name.unwrap().into_owned())
        .collect();
    let expected = [
        "modelDescription.xml",
        "binaries/aarch64-linux/a__test____more.so",
        "binaries/x86_64-linux/a__test____more.so",
        "documentation/licenses/license.txt",
        "resources/model.json",
    ];
    assert_eq!(names, expected);
    // What a library contains comes with it.
    let licences = one.0.with_extension("licences.txt");
    std::fs::write(&licences, "terms").unwrap();
    let with_licences = export(&relax(), &options).unwrap();
    std::fs::remove_file(&licences).unwrap();
    assert_eq!(file(&with_licences, "documentation/licenses/x86_64-linux.txt"), "terms");
    // This file is the source of the model.
    let stored = file(&unit, "resources/model.json");
    assert!(stored.contains("\"file\":\"export.rs\""), "{stored}");
    let directory = std::path::Path::new(file!()).parent().unwrap().to_str().unwrap();
    assert!(!stored.contains(directory), "{stored}");
    // Another start is another unit.
    options.stop = 3.0;
    let other = export(&relax(), &options).unwrap();
    assert_ne!(file(&unit, expected[0]), file(&other, expected[0]));
}

#[test]
fn what_needs_the_solver_is_only_for_co_simulation() {
    let late = model(|c| {
        let (x, y) = (c.variable("x", "1")?, c.variable("y", "1")?);
        c.equation(&x, Expr::time() / q(1.0, "s"))?;
        let delay = Operator::Delay {
            input: x,
            delay: q(0.1, "s"),
            maximum: None,
            history: Some(0.0.into()),
        };
        c.operator_for(&y, &delay)
    });
    let runtime = Runtime::new(62);
    let mut options = options(&runtime);
    let unit = export(&late, &options).unwrap();
    assert!(unit.co_simulation && !unit.model_exchange);
    assert!(unit.notes[0].message.contains("not for Model Exchange"), "{:?}", unit.notes);
    assert!(!file(&unit, "modelDescription.xml").contains("ModelExchange"));
    for kinds in [Kinds::ModelExchange, Kinds::Both] {
        options.kinds = kinds;
        fails(&late, &options, "not-exchangeable", "`y`");
    }
    options.kinds = Kinds::ModelExchange;
    let unit = export(&relax(), &options).unwrap();
    assert!(!unit.co_simulation && unit.model_exchange);
}

/// A second derivative of the drive is not needed, but the first is.
#[test]
fn rates_of_inputs_are_inputs() {
    let driven = model(|c| {
        let u = c.input("u", "m", q(0.0, "m"))?;
        let (x, v) = (c.variable("x", "m")?, c.variable("v", "m/s")?);
        c.equation(&x, u)?;
        c.equation(v, x.der())
    });
    let runtime = Runtime::new(62);
    let mut options = options(&runtime);
    fails(&driven, &options, "no-derivative", "`u`");
    options.compiler.input_derivatives =
        [("u".to_owned(), InputDerivative::Supplied)].into_iter().collect();
    let unit = export(&driven, &options).unwrap();
    let line = line(&unit, "der(u)");
    assert!(line.contains("causality=\"input\"") && line.contains("m*s^-1"), "{line}");
}

#[test]
fn wrong_options_are_refused() {
    let runtime = Runtime::new(62);
    let good = options(&runtime);
    let model = relax();
    let with = |change: &dyn Fn(&mut ExportOptions)| {
        let mut options = good.clone();
        change(&mut options);
        options
    };
    fails(&model, &with(&|o| o.runtimes.clear()), "no-runtime", "each platform");
    fails(&model, &with(&|o| o.runtimes.push(runtime.0.clone())), "unsuitable-runtime", "two");
    fails(&model, &with(&|o| o.runtimes = vec!["absent.so".into()]), "unreadable", "absent.so");
    fails(&model, &with(&|o| o.name = Some("a-b".to_owned())), "invalid-setting", "`a-b`");
    fails(&model, &with(&|o| o.stop = f64::NAN), "invalid-setting", "NaN");
    fails(&model, &with(&|o| o.outputs = vec!["z".to_owned()]), "unknown-name", "`z`");
    fails(&model, &with(&|o| o.compiler.adjustable = vec!["z".to_owned()]), "unknown-name", "`z`");
    fails(&model, &with(&|o| o.settings.relative_tolerance = -1.0), "invalid-setting", "");
}

#[test]
fn an_output_that_alternates_has_two_parts() {
    let wave = model(|c| {
        let v = c.variable("v", "V")?;
        let angle = q(100.0 * std::f64::consts::PI, "1/s") * Expr::time();
        c.equation(&v, q(3.0, "V") * angle.apply(rustscape_ir::UnaryOp::Sin))
    });
    let runtime = Runtime::new(62);
    let mut options = options(&runtime);
    options.outputs = vec!["v".to_owned()];
    options.compiler.phasor = Some(rustscape_compile::Phasor::new(50.0));
    let unit = export(&wave, &options).unwrap();
    for name in ["v.re", "v.im"] {
        assert!(line(&unit, name).contains("causality=\"output\""));
    }
    // The library in the unit compiles the model again with these options.
    let package = file(&unit, "resources/model.json");
    assert!(package.contains("\"phasor\":{\"frequency\":50.0,\"rotating\":[]}"), "{package}");
    options.compiler.phasor = Some(rustscape_compile::Phasor::new(60.0));
    fails(&wave, &options, "phasor-frequency", "50 Hz");
}
