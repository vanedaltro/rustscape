//! Tests of `rustscape radio`, `touchstone`, `line` and `periodic`.

mod common;

use std::path::Path;

use common::{Directory, repository};
use serde_json::Value;

const MATCHING: &str = "component matching
  parameters
    L = {137.83222, 'nH'};
  end
  components
    input = rf.port(port_number = 1);
    output = rf.port(port_number = 2, R = {200, 'Ohm'});
    coil = foundation.electrical.elements.inductor(l = L);
    capacitor = foundation.electrical.elements.capacitor(c = {13.783222, 'pF'});
  end
  connections
    connect(input.p, coil.p);
    connect(coil.n, capacitor.p, output.p);
    connect(input.n, capacitor.n, output.n, *);
  end
end
";

/// A part for a file, between two ports.
const HOLDER: &str = "component holder
  components
    input = rf.port(port_number = 1);
    filter = rf.two_port;
    output = rf.port(port_number = 2);
  end
  connections
    connect(input.p, filter.p1);
    connect(filter.p2, output.p);
    connect(input.n, filter.n, output.n, *);
  end
end
";

/// A folder with the package for radio circuits.
fn folder(files: &[(&str, &str)]) -> Directory {
    let here = Directory::with(files);
    copy(&repository().join("packs/rf/models"), &here.0.join("packs/rf/models"));
    here
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

fn json(text: &str) -> Value {
    serde_json::from_str(text).unwrap_or_else(|_| panic!("{text}"))
}

fn near(found: &Value, wanted: f64, error: f64) {
    let found = found.as_f64().unwrap_or_else(|| panic!("{found} is no number"));
    assert!((found - wanted).abs() <= error, "{found} is not {wanted}");
}

#[test]
fn the_matching_network_of_the_formulas() {
    let here = folder(&[("matching.scape", MATCHING)]);
    let base = ["radio", "matching.scape", "--library", "packs/rf/models"];
    let run = |more: &[&str]| here.run(&[&base[..], more].concat());
    let answer = json(&run(&["--at", "100 MHz", "--noise", "--format", "json"]).with(0).output);
    assert_eq!(answer["frequencies"][0], 1e8);
    assert_eq!(answer["references"][1][0], 200.0);
    for (name, size) in [("S11", 0.0), ("S21", 1.0), ("S12", 1.0), ("S22", 0.0)] {
        let own = &answer["elements"][name][0];
        let found = own[0].as_f64().unwrap().hypot(own[1].as_f64().unwrap());
        assert!((found - size).abs() < 1e-6, "{name}: {found}");
    }
    near(&answer["noise"]["noise_figure_db"][0], 0.0, 1e-9);

    // The matrix ABCD of a coil and a capacitor.
    let chain = run(&["--at", "50e6", "--parameter", "abcd", "--format", "json"]).with(0);
    let b = &json(&chain.output)["elements"]["B"][0];
    near(&b[1], std::f64::consts::TAU * 50e6 * 137.83222e-9, 1e-6);
    // People see the letters in their order, and also the 4.33 mS of the capacitor.
    let chain = run(&["--at", "50e6", "--parameter", "ABCD"]).with(0).output;
    let titles: Vec<&str> = chain.lines().nth(1).unwrap().split_whitespace().collect();
    let named = ["A.re", "A.im", "B.re", "B.im", "C.re", "C.im", "D.re", "D.im"];
    assert_eq!(titles[1..], named);
    let values: Vec<&str> = chain.lines().nth(2).unwrap().split_whitespace().collect();
    assert_eq!((values[4], values[6]), ("43.301", "0.0043301"));

    // An option that would do nothing is a mistake.
    let nothing = run(&["--at", "50e6", "--group-delay", "--parameter", "Z"]).with(2);
    assert!(nothing.errors.contains("--group-delay"), "{}", nothing.errors);
    // Other references leave only the slope for the delays, which a note says.
    let slope = ["--at", "50e6", "--at", "51e6", "--group-delay", "--reference", "75"];
    let slope = run(&slope).with(0);
    assert!(slope.errors.contains("neighbouring frequencies"), "{}", slope.errors);

    let table = run(&["--from", "1MHz", "--to", "100MHz", "--per-decade", "2", "--format", "csv"]);
    assert_eq!(table.with(0).output.lines().count(), 6);

    let wrong = run(&["--at", "0.1 V"]).with(2);
    assert!(wrong.errors.contains("--at"), "{}", wrong.errors);
    let nothing = run(&[]).with(2);
    assert!(nothing.errors.contains("--from"), "{}", nothing.errors);
}

#[test]
fn a_file_becomes_a_part_and_a_component() {
    let here = folder(&[("matching.scape", MATCHING), ("holder.scape", HOLDER)]);
    let library = ["--library", "packs/rf/models"];
    let run = |more: &[&str]| here.run(&[more, &library[..]].concat());
    let band = ["--from", "0 Hz", "--to", "200 MHz", "--points", "41"];
    let write = ["radio", "matching.scape", "--reference", "50", "--output", "own.s2p"];
    run(&[&write[..], &band[..]].concat()).with(0);
    assert!(here.read("own.s2p").contains("# "));

    let holder = ["radio", "holder.scape", "--file", "filter=own.s2p", "--format", "json"];
    let of_file = run(&[&holder[..], &["--at", "100e6"]].concat()).with(0);
    let shown = here.run(&["touchstone", "show", "own.s2p", "--format", "json"]).with(0);
    let (found, file) = (json(&of_file.output), json(&shown.output));
    for part in 0..2 {
        near(
            &found["elements"]["S21"][0][part],
            file["elements"]["S21"][20][part].as_f64().unwrap(),
            1e-12,
        );
    }
    // Between two frequencies with a warning, and beyond the last one only if asked for.
    let between = run(&[&holder[..], &["--at", "101e6"]].concat()).with(0);
    assert!(between.errors.contains("straight lines"), "{}", between.errors);
    let beyond = run(&[&holder[..], &["--at", "1e9"]].concat()).with(1);
    assert!(beyond.errors.contains("filter"), "{}", beyond.errors);
    let held = run(&[&holder[..], &["--at", "1e9", "--hold", "filter"]].concat()).with(0);
    assert!(held.errors.contains("nearest end"), "{}", held.errors);

    let model = ["touchstone", "model", "own.s2p", "--name", "own", "--output", "own.scape"];
    here.run(&model).with(0);
    assert!(here.read("own.scape").contains("component own"));
    here.run(&["check", "own.scape"]).with(0);
    let again = here.run(&model).with(2);
    assert!(again.errors.contains("--overwrite"), "{}", again.errors);

    let convert = ["touchstone", "convert", "own.s2p", "--output", "db.s2p", "--numbers", "db"];
    here.run(&[&convert[..], &["--frequency-unit", "MHz", "--digits", "6"]].concat()).with(0);
    assert!(here.read("db.s2p").contains("MHz S DB"), "{}", here.read("db.s2p"));
}

#[test]
fn a_strip_of_a_wanted_impedance() {
    let here = Directory::new();
    let board = ["--permittivity", "4.3", "--height", "1.6 mm", "--frequency", "2.4 GHz"];
    let line = |more: &[&str]| here.run(&[&["line", "microstrip"], &board[..], more].concat());
    let found = line(&["--impedance", "50", "--format", "json"]).with(0);
    let found = json(&found.output);
    near(&found["waves"][0]["impedance"], 50.0, 1e-6);
    let width = format!("{} m", found["width"]);
    let back = json(&line(&["--width", &width, "--format", "json"]).with(0).output);
    near(&back["waves"][0]["impedance"], 50.0, 1e-6);

    line(&["--impedance", "50", "--length", "30 mm", "--output", "strip.s2p", "--at", "1e9"])
        .with(0);
    assert!(here.read("strip.s2p").contains("# "));
    let component = ["--impedance", "50", "--length", "30 mm", "--component", "strip"];
    line(&[&component[..], &["--highest", "10 GHz", "--output", "strip.scape"]].concat()).with(0);
    here.run(&["check", "strip.scape"]).with(0);
    let other = [&component[..], &["--highest", "10 GHz", "--reference", "75"]].concat();
    assert!(line(&other).with(2).errors.contains("--reference"));
}

#[cfg(feature = "periodic")]
mod periodic {
    use super::*;
    use common::check_page;

    #[test]
    fn the_guide_shows_what_the_commands_print() {
        let here = folder(&[]);
        check_page("radio-design.md", 7, &here, &here.0);
    }

    /// The gain of `v == u + 0.1 u^3` for `0.5 + 0.2 cos` and for two waves.
    #[test]
    fn a_curve_of_third_order() {
        let curve = "component curve
  inputs
    u = {0, 'V'};
  end
  variables
    v = {0, 'V'};
    w = {0, 'V'};
  end
  equations
    v == u + {0.1, '1/V^2'}*u^3;
    der(w) == (u - w)/{1, 'ms'};
  end
end
";
        let here = Directory::with(&[("curve.scape", curve)]);
        let run = |more: &[&str]| {
            here.run(&[&["periodic", "curve.scape", "--format", "json"], more].concat())
        };
        let one = ["--tone", "50 Hz", "--drive", "u = 0.5 + 0.2 at 50 Hz", "--gain", "v@1 / u@1"];
        let answer = json(&run(&[&one[..], &["--follow", "3"]].concat()).with(0).output);
        // 1 + 3 a m^2 + 3/4 a A^2.
        near(&answer["gains"]["v@1 / u@1"][0], 1.0 + 0.1 * (0.75 + 0.03), 1e-9);
        near(&answer["followed"]["last"]["value"], 0.0, 1e-3);

        let two =
            ["--tone", "50", "--tone", "63", "--drive", "u=0.5 at 50", "--drive", "u=0.2 at 63"];
        let answer = json(&run(&[&two[..], &["--show", "v"]].concat()).with(0).output);
        let lines = answer["spectra"]["v"]["lines"].as_array().unwrap();
        let product = lines.iter().find(|own| own["product"] == serde_json::json!([2, -1]));
        near(&product.unwrap()["amplitude"][0], 0.75 * 0.1 * 0.25 * 0.2, 1e-9);

        // Volts times volts are no watts.
        let watts = run(&[&one[..], &["--power", "u,v"]].concat()).with(1);
        assert!(watts.errors.contains("unit-mismatch"), "{}", watts.errors);

        // What stays at zero has a table with its mean, not an empty one.
        let quiet = curve
            .replace("component curve", "component quiet")
            .replace("    u = {0, 'V'};\n", "    u = {0, 'V'};\n    k = {0, 'V'};\n")
            .replace("    v = {0, 'V'};\n", "    v = {0, 'V'};\n    q = {0, 'V'};\n")
            .replace("  equations\n", "  equations\n    q == 2*k;\n");
        let here = Directory::with(&[("quiet.scape", &quiet)]);
        let still = ["periodic", "quiet.scape", "--tone", "50", "--drive", "u=1 at 50"];
        let table = here.run(&[&still[..], &["--show", "q"]].concat()).with(0).output;
        let mut rows = table.lines().map(|own| own.split_whitespace().collect::<Vec<_>>());
        assert!(rows.any(|own| own == ["0", "0", "Hz", "0.000000e0"]), "{table}");

        run(&["--tone", "50", "--drive", "u=nothing"]).with(2);
        let lost = run(&["--tone", "50", "--drive", "u = 1 at 70 Hz"]).with(1);
        assert!(lost.errors.contains("error["), "{}", lost.errors);
        run(&[]).with(2);
    }
}

#[cfg(not(feature = "periodic"))]
#[test]
fn without_the_feature_the_command_says_so() {
    let here = Directory::with(&[("rc.scape", common::RC)]);
    let done = here.run(&["periodic", "rc.scape", "--tone", "1 kHz"]).with(1);
    assert!(done.errors.contains("not-in-this-build"), "{}", done.errors);
}
