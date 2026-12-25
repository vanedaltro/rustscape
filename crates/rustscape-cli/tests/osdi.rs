//! Libraries of compiled compact models on the command line.
#![cfg(unix)]
#![allow(clippy::unwrap_used)]

mod common;
#[path = "../../rustscape-fmi/tests/unit/mod.rs"]
#[allow(dead_code)]
mod unit;

use common::Directory;

include!("../../rustscape-osdi/tests/library/build.rs");

const BENCH: &str = "component bench
  components
    s = foundation.electrical.sources.dc_voltage(v0 = {1, 'V'});
    x = talker(mode = 'ask');
    g = foundation.electrical.elements.reference;
  end
  connections
    connect(s.p, x.p);
    connect(x.n, s.n, g.V);
  end
end
";

fn models() -> Directory {
    let here = Directory::with(&[("bench.scape", BENCH)]);
    compile_models(4, &here.0.join("parts.osdi"), &here.0.join("loaded"));
    here
}

#[test]
fn a_library_is_loaded_only_when_it_is_named() {
    let here = models();
    let is_loaded = || here.0.join("loaded").exists();
    let checked = here.run(&["check", "."]);
    assert!(checked.output.contains("parts.osdi` are not loaded"), "{}", checked.output);
    let failed = here.run(&["run", "bench.scape", "--stop", "1"]);
    assert_eq!(failed.code, Some(1));
    assert!(failed.errors.contains("parts.osdi` are not loaded"), "{}", failed.errors);
    assert!(failed.errors.contains("--osdi") && !is_loaded());

    let options = ["--stop", "1", "--osdi", "parts.osdi", "--record", "s.i"];
    let run = |more: &[&str]| here.run(&[&["run", "bench.scape"][..], &options, more].concat());
    let failed = run(&[]);
    assert!(failed.code == Some(1) && failed.errors.contains("unknown $simparam gmin"));
    assert!(is_loaded());
    let done = run(&["--simulator-value", "gmin=0.25"]);
    assert_eq!(done.code, Some(0), "{}", done.errors);
    assert!((done.last("s.i [A]") + 0.25).abs() < 1e-9, "{}", done.output);
    let wrong = run(&["--simulator-value", "gmin=much"]);
    assert!(wrong.code == Some(2) && wrong.errors.contains("NAME=NUMBER"), "{}", wrong.errors);
}

/// Neither a package nor a pattern such as `*` names a library.
#[test]
fn packages_and_patterns_load_no_library() {
    let here = models();
    let manifest = "[package]\nname = \"bench\"\nversion = \"1.0.0\"\nmodels = \"parts.osdi\"\n";
    here.write("rustscape.toml", manifest);
    for command in [&["check", "."][..], &["run", ".", "bench", "--stop", "1"], &["doc", "."]] {
        let refused = here.run(command);
        assert!(refused.errors.contains("it is a file"), "{command:?}: {}", refused.errors);
    }
    std::fs::remove_file(here.0.join("rustscape.toml")).unwrap();
    for command in [
        &["check", "bench.scape", "parts.osdi"][..],
        &["fmt", "--check", "bench.scape", "parts.osdi"],
        &["run", "parts.osdi", "--stop", "1"],
    ] {
        let refused = here.run(command);
        assert_eq!(refused.code, Some(2), "{command:?}: {}", refused.errors);
        assert!(refused.errors.contains("--osdi parts.osdi"), "{}", refused.errors);
    }
    assert!(!here.0.join("loaded").exists());
}

#[test]
fn a_command_shows_the_models() {
    let here = models();
    let shown = here.run(&["osdi", "parts.osdi"]);
    assert_eq!(shown.code, Some(0));
    for expected in [
        "interface: OSDI 0.4\n",
        "component diode\n  terminals: a, c\n  unknowns inside: inner\n",
        "    m            1  (`$mfactor`) number of parallel devices\n",
        "    is           1e-14 A  saturation current\n",
        "    temperature  300.15 K  of the device\n",
        "    factors      [1 1 1]\n",
        "    mode         'plain'\n",
        "  results:\n    id           A  current\n",
    ] {
        assert!(shown.output.contains(expected), "{expected}\n{}", shown.output);
    }
    let missing = here.run(&["osdi", "other.osdi"]);
    assert!(missing.code == Some(2) && missing.errors.contains("other.osdi"));
    here.write("text.osdi", "hello");
    let wrong = here.run(&["osdi", "text.osdi"]);
    assert!(wrong.code == Some(1) && wrong.errors.contains("cannot be loaded"), "{}", wrong.errors);
}

/// Both bring functions and something that moves along with a run.
#[test]
fn a_simulation_unit_and_a_compiled_model_work_in_one_model() {
    let here = models();
    let root = common::repository();
    let source = root.join("crates/rustscape-fmi/tests/unit/library.rs");
    let place = std::path::Path::new(env!("CARGO_TARGET_TMPDIR"));
    let file = unit::archive(place, &source, &unit::description(unit::unit(3, "good")));
    std::fs::copy(&file.0, here.0.join("part.fmu")).unwrap();
    let text = BENCH.replace(
        "  end\n  connections\n",
        "    u = part;\n  end\n  inputs\n    w = 1.5;\n  end\n  connections\n    connect(w, u.u);\n",
    );
    here.write("bench.scape", text);
    for kind in ["me", "cs"] {
        let options = ["--unit", "part.fmu", "--unit-kind", kind, "--osdi", "parts.osdi"];
        let more = ["--stop", "1", "--simulator-value", "gmin=0.25"];
        let done = here.run(&[&["run", "bench.scape"][..], &options, &more].concat()).with(0);
        assert!((done.last("s.i [A]") + 0.25).abs() < 1e-9, "{}", done.output);
        let own = done.last("u.y [1]");
        assert!(own.is_finite() && own != 0.0, "{}", done.output);
    }
}
