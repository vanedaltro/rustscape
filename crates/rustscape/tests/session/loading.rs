//! Projects, models and what is in them.

use rustscape::compiler::InputDerivative;
use rustscape::session::{
    CompileOptions, ExportOptions, Model, Options, Project, input_derivative, method, readable,
};
use rustscape::solver::Method;
use rustscape::{ComponentBuilder, Expr, Library, Priority};

use crate::{Directory, RELAX, close, fails, relax};

const PAIR: &str = "component pair
  components
    first = parts.relax;
    second = parts.relax(tau = {1, 's'});
  end
  equations
    first.u == {1, 'V'};
    second.u == first.x;
  end
end
";

#[test]
fn files_directories_libraries_and_texts_make_a_project() {
    let here = Directory::new("loading");
    here.write("models/pair.scape", PAIR);
    here.write("library/parts/relax.scape", RELAX);
    let mut project = Project::open(here.0.join("models")).unwrap();
    fails(project.model(None, &[]), "unknown-name", "parts");
    project.add_library(here.0.join("library")).unwrap();
    // The components of the library are not meant.
    assert_eq!(project.components(), ["pair"]);
    assert!(project.check().is_empty(), "{:?}", project.check());
    assert_eq!(project.model(None, &[]).unwrap().name(), "pair");

    project.add_text("other.scape", "component other\nend\n");
    let error = fails(project.model(None, &[]), "unknown-name", "several components");
    assert!(error.message().ends_with("\n  other\n  pair"), "{error}");
    let texts = Project::from_text("parts/relax.scape", RELAX);
    assert_eq!(texts.model(None, &[]).unwrap().name(), "parts.relax");
    fails(Project::new().model(None, &[]), "unknown-name", "no component in this project");

    fails(Project::open(here.0.join("nothing")), "unreadable", "cannot open");
    here.write("notes.txt", "");
    fails(Project::open(here.0.join("notes.txt")), "unreadable", "not a model file");
}

#[test]
fn errors_say_where_they_are() {
    let text = RELAX.replace("u - x;", "u - {1, 'A'};");
    let error = Project::from_text("relax.scape", &text).model(None, &[]).unwrap_err();
    assert_eq!(error.code(), "unit-mismatch");
    // The equation is in line 21 of the text above.
    assert_eq!((error.file(), error.line()), (Some("relax.scape"), Some(21)));
    let column = error.column().unwrap() as usize;
    assert!((5..=text.lines().nth(20).unwrap().len()).contains(&column), "{column}");
    assert_eq!(error.time(), None);
    assert!(error.cause().is_none());
    let shown = error.to_string();
    assert!(shown.starts_with("error[unit-mismatch]: ") && shown.contains("tau*der(x)"), "{shown}");
    assert_eq!(shown, error.messages().iter().map(readable).collect::<Vec<_>>().join("\n"));

    let project = Project::from_text("relax.scape", RELAX);
    let error = project.model(None, &[("tau", "2 V")]).unwrap_err();
    assert_eq!(error.code(), "unit-mismatch");
    // The place is the override, whose text is shown.
    assert_eq!(error.file(), Some("override of `tau`"));
    assert!(error.to_string().contains("| 2 V"), "{error}");
}

#[test]
fn overrides_are_texts_with_units() {
    let project = Project::from_text("relax.scape", RELAX);
    let model = project.model(None, &[("tau", "500 ms"), ("x", "20 mV")]).unwrap();
    let compiled = model.compile(&CompileOptions::adjustable(&["tau"])).unwrap();
    let mut run = compiled.simulate(&Options::default()).unwrap();
    close(run.value("tau", None).unwrap(), 0.5, 1e-15);
    run.start().unwrap();
    close(run.value("x", None).unwrap(), 0.02, 1e-12);
}

#[test]
fn a_compiled_model_lists_what_it_has() {
    let compiled = relax();
    let list = |channels: Vec<rustscape::session::Channel>| -> Vec<String> {
        channels.iter().map(|own| format!("{} {} {}", own.name, own.unit, own.si_unit)).collect()
    };
    assert_eq!(list(compiled.inputs()), ["u V V"]);
    let mut parameters = list(compiled.parameters());
    parameters.sort();
    assert_eq!(parameters, ["level V V", "tau s s"]);
    let variables = list(compiled.variables());
    // One volt is one kg m^2 s^-3 A^-1.
    let rate = "kg*m^2*s^-4*A^-1";
    for name in ["u V V", "x V V", &format!("der(x) {rate} {rate}")] {
        assert!(variables.iter().any(|own| own == name), "{variables:?}");
    }
    assert_eq!(compiled.functions(), [] as [rustscape::session::Signature; 0]);
    assert_eq!(compiled.check().unwrap(), [] as [rustscape::Diagnostic; 0]);
    close(compiled.to_si("tau", 3.0, "min").unwrap(), 180.0, 1e-12);
    close(compiled.from_si("x", 0.25, "mV").unwrap(), 250.0, 1e-12);
    let model = Project::from_text("relax.scape", RELAX).model(None, &[]).unwrap();
    let names: Vec<String> = model.parameters().into_iter().map(|own| own.name).collect();
    assert_eq!(names, ["tau", "level"]);
    let options = CompileOptions::adjustable(&["taw"]);
    assert!(model.compile(&options).unwrap_err().message().contains("taw"));
}

#[test]
fn a_model_can_be_built_in_rust() {
    let mut library = Library::new();
    let mut c = ComponentBuilder::new(&library, "Decay");
    let x = c.variable("x", "1").unwrap();
    c.initial(&x, 1.0, Priority::High).unwrap();
    c.equation(x.der() * Expr::quantity(1.0, "s"), -x).unwrap();
    let component = c.finish().unwrap();
    let id = library.add(component);
    let model = Model::from(library.flatten(id).unwrap());
    let compiled = model.compile(&CompileOptions::default()).unwrap();
    let mut run = compiled.simulate(&crate::precise(1.0)).unwrap();
    run.run().unwrap();
    close(run.value("x", None).unwrap(), (-1.0_f64).exp(), 1e-7);
}

#[test]
fn models_know_their_diagrams() {
    let mut project = Project::from_text("pair.scape", PAIR);
    project.add_text("parts/relax.scape", RELAX);
    let model = project.model(Some("pair"), &[("second.tau", "{3, 's'}")]).unwrap();
    let drawn = model.diagram(1).unwrap();
    assert_eq!(drawn, project.diagram(Some("pair"), &[], 1).unwrap());
    assert_eq!(drawn.blocks.len(), 2);
    let compiled = model.compile(&CompileOptions::default()).unwrap();
    assert_eq!(compiled.diagram(1).unwrap(), drawn);

    let mut library = Library::new();
    let mut inner = ComponentBuilder::new(&library, "inner");
    let x = inner.variable("x", "1").unwrap();
    inner.equation(x, Expr::quantity(1.0, "1")).unwrap();
    let inner = library.add(inner.finish().unwrap());
    let mut outer = ComponentBuilder::new(&library, "outer");
    outer.child("a", inner).unwrap();
    let outer = library.add(outer.finish().unwrap());
    let built = Model::built(&library, outer).unwrap().diagram(1).unwrap();
    assert_eq!((built.name.as_str(), built.blocks[0].name.as_str()), ("outer", "a"));
    let model = Model::from(library.flatten(outer).unwrap());
    fails(model.diagram(1), "not-drawable", "`outer` was not made from components");
}

#[test]
fn names_of_methods_and_derivatives_are_those_of_the_command_line() {
    assert_eq!(method("bdf").unwrap(), Method::Bdf { max_order: 5 });
    assert_eq!(method("bdf2").unwrap(), Method::Bdf { max_order: 2 });
    assert_eq!(method("trapezoidal").unwrap(), Method::Trapezoidal);
    assert_eq!(method("backward-euler").unwrap(), Method::BackwardEuler);
    fails(method("euler"), "invalid-setting", "no method `euler`");
    assert_eq!(input_derivative("zero").unwrap(), InputDerivative::Zero);
    assert_eq!(input_derivative("supplied").unwrap(), InputDerivative::Supplied);
    assert_eq!(input_derivative("10 s").unwrap(), InputDerivative::Filtered(10.0));
    fails(input_derivative("-1 s"), "invalid-setting", "-1 s");
}

#[test]
fn units_have_the_declared_outputs() {
    let text = "component gain
  inputs
    u = 0;
  end
  outputs
    y = 0;
  end
  equations
    y == 2*u;
  end
end
";
    let model = Project::from_text("gain.scape", text).model(None, &[]).unwrap();
    assert_eq!(model.outputs(), ["y"]);
    let here = crate::Directory::new("unit");
    here.write(
        "fmu.so",
        "\u{7f}ELF\u{2}\u{1}\u{1}\0\0\0\0\0\0\0\0\0\u{3}\0>\0rustscape-fmu-runtime-format-1;",
    );
    let options = ExportOptions { runtimes: vec![here.0.join("fmu.so")], ..Default::default() };
    let unit = model.export_unit(&options).unwrap();
    assert!(unit.co_simulation && unit.model_exchange && unit.states.is_empty());
    // Without a name, only an installed library would do. The tests of
    // `rustscape-fmu` leave one beside this program.
    let (before, after) = (std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    let library = format!("{before}rustscape_fmu{after}");
    if !std::env::current_exe().unwrap().with_file_name(library).exists() {
        fails(model.export_unit(&ExportOptions::default()), "no-runtime", "is not installed");
    }
}
