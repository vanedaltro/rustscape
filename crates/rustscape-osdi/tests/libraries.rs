//! What a library says about itself, and libraries that say something wrong.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

mod common;

use common::{circuit, devices, good, library, path, project, scape, show};
use rustscape_analysis::{Analysis, noise, small_signal_point};
use rustscape_ir::{Constant, Guest};
use rustscape_osdi::{Description, Devices, ValueKind, Version};
use rustscape_solve::Start;

#[test]
fn a_library_describes_its_models() {
    for minor in [4, 5] {
        let library = library(minor);
        assert_eq!(library.version(), Version(0, minor));
        let names: Vec<&str> = library.models().map(Description::name).collect();
        let expected = ["diode", "transistor", "heater", "coil", "talker", "line"];
        assert_eq!(names, expected[..=minor as usize]);
        let diode = library.models().next().unwrap();
        let nodes = |list: &[rustscape_osdi::Node]| -> Vec<String> {
            list.iter().map(|node| format!("{} {}", node.name, node.unit)).collect()
        };
        assert_eq!(nodes(diode.terminals()), ["a V", "c V"]);
        assert_eq!(nodes(diode.internal()), ["inner V"]);
        assert_eq!(diode.parameters().len(), 7);
        assert_eq!(diode.results()[1].kind, ValueKind::Whole);
        assert!(diode.parameters()[0].of_instance && !diode.parameters()[1].of_instance);
        assert_eq!(diode.noise().collect::<Vec<_>>(), ["rs", "id", "flicker"]);
        let interface = library.interface("diode").unwrap();
        let ports: Vec<&str> = interface.ports.iter().map(|port| port.name.as_str()).collect();
        assert_eq!(ports, ["a", "c"]);
        // With the defaults that the setup of the model fills in.
        let parameters = interface.parameters.iter();
        let parameters: Vec<_> =
            parameters.map(|own| (own.name.as_str(), own.values[0].clone())).collect();
        let number = Constant::Number;
        let expected = [
            ("m", number(1.0)),
            ("is", number(1e-14)),
            ("n", number(1.0)),
            ("rs", number(0.0)),
            ("cj", number(0.0)),
            ("tt", number(0.0)),
            ("kf", number(0.0)),
            ("temperature", number(300.15)),
            ("terminals", number(2.0)),
            ("results", Constant::Text("".into())),
        ];
        assert_eq!(parameters, expected);
        assert!(library.interface("triode").is_none());
        assert!(show(library.notes()).contains("`$mfactor` of `diode` is named `m`"));
    }
}

fn problem(minor: u32, more: &[&str]) -> String {
    match Devices::load(path(minor, more)) {
        Ok(_) => panic!("{minor} {more:?} is accepted"),
        Err(error) => format!("{}: {error}", error.code.as_deref().unwrap_or_default()),
    }
}

#[test]
fn other_versions_are_refused_with_the_supported_ones() {
    for (major, minor) in [(0, 3), (0, 6), (1, 0), (1, 4), (0, 0)] {
        let error = problem(minor, &[&format!("-DMAJOR={major}")]);
        assert!(error.starts_with("unsupported-version: "), "{error}");
        let expected = format!("has version {major}.{minor} of the OSDI interface");
        assert!(error.contains(&expected) && error.contains("0.4 and 0.5"), "{error}");
    }
}

/// The first libraries in version 0.5 have shorter descriptions.
#[test]
fn a_shorter_description_of_version_0_5_is_known() {
    assert_eq!(Devices::load(path(5, &["-DEARLY"])).unwrap().models().count(), 6);
}

#[test]
fn libraries_that_make_no_sense_are_refused() {
    let cases = [
        (4, 5, "names node 7 of 3"),
        (4, 7, "have 200 bytes"),
        (4, 8, "no `OSDI_DESCRIPTOR_SIZE`"),
        (4, 9, "not within the 64 of a device"),
        (4, 10, "no function `eval`"),
        (4, 11, "9 of its 3 nodes are terminals"),
        (4, 12, "no valid address"),
        (4, 13, "1073741824 nodes"),
        (4, 14, "derivatives"),
        (4, 15, "two models with the name `transistor`"),
        (4, 16, "`diode`"),
        (5, 17, "flags 0x6"),
        (4, 18, "0 models"),
        (4, 19, "do not fit into the memory"),
    ];
    for (minor, flaw, expected) in cases {
        let error = problem(minor, &[&format!("-DFLAW={flaw}")]);
        assert!(error.starts_with("invalid-library: ") && error.contains(expected), "{error}");
    }
}

#[test]
fn files_that_are_no_libraries_are_refused() {
    let cases = [
        (common::source("models.c"), "invalid-library"),
        (common::source("missing.osdi"), "unreadable"),
        (common::source(""), "unreadable"),
        // A name without a directory is not looked for elsewhere.
        ("libz.so.1".into(), "unreadable"),
        ("libSystem.B.dylib".into(), "unreadable"),
    ];
    for (file, expected) in cases {
        let error = Devices::load(&file).err().unwrap();
        assert_eq!(error.code.as_deref(), Some(expected), "{error}");
    }
    // The reason comes from the system, which names the file.
    let error = Devices::load(common::source("models.c")).err().unwrap().message;
    let (_, reason) = error.split_once("cannot be loaded: ").unwrap();
    assert!(reason.contains("models.c"), "{error}");
    let other = common::compiled("other", "other.c", &[]);
    let error = Devices::load(other).err().unwrap().to_string();
    assert!(error.contains("no library of compiled models"), "{error}");
}

/// A model can want a value for a parameter by a default that it refuses.
#[test]
fn a_refused_default_does_not_hide_the_others() {
    let library = Devices::load(path(4, &["-DFLAW=20"])).unwrap();
    let interface = library.interface("diode").unwrap();
    let value = |name: &str| {
        let own = interface.parameters.iter().find(|own| own.name == name).unwrap();
        own.values[0].clone()
    };
    assert_eq!([value("n"), value("m")], [Constant::Number(20.0), Constant::Number(1.0)]);
}

/// Flaws that show only when a device is made.
#[test]
fn devices_that_make_no_sense_are_refused() {
    let text =
        scape("s = source(1); d = diode(is = 1e-15); g = ground", "s.p, d.a; d.c, g.V; s.n, g.V");
    let made = |flaw: &str| {
        let devices = Devices::new(vec![Devices::load(path(4, &[flaw])).unwrap()]);
        project(&devices, &text).model("bench", &[])
    };
    let refused = |flaw: &str| show(&made(flaw).err().unwrap());
    let error = refused("-DFLAW=2");
    assert!(error.contains("no valid place for the parameter `is`"), "{error}");
    let error = refused("-DFLAW=6");
    assert!(error.contains("memory that is not its own"), "{error}");
    // It works, but the model takes its default.
    let warnings = show(&good(made("-DFLAW=3")).warnings);
    assert!(warnings.contains("does not notice that `is` is given"), "{warnings}");
}

/// Noise from a table cannot be read, but the model can be used without it.
#[test]
fn noise_from_a_table_is_an_error_when_it_is_wanted() {
    let devices = Devices::new(vec![Devices::load(path(4, &["-DFLAW=4"])).unwrap()]);
    let text = scape(
        "s = source(5); r = resistor(1000); d = diode(kf = 1); g = ground",
        "s.p, r.p; r.n, d.a; d.c, g.V; s.n, g.V",
    );
    let circuit = circuit(&devices, &text, &[]);
    let experiment = circuit.experiment().from_start(Start::Steady);
    let run = good(small_signal_point(&experiment, Analysis::Noise)).run;
    let error = show(&noise(&run, "r.v", None, &[1.0]).err().unwrap());
    assert!(error.contains("noise `flicker` of `d` is a table"), "{error}");
}

#[test]
fn a_name_in_two_libraries_is_an_error() {
    let both = Devices::new(vec![library(4), library(5)]);
    let errors = show(&both.interfaces().err().unwrap());
    assert!(errors.contains("two libraries have a model `diode`"), "{errors}");
    assert!(devices(4).interfaces().is_ok());
}
