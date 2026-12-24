//! Packages, their pages and diagrams on the command line. Everything is on this
//! computer.
#![allow(clippy::unwrap_used)]

mod common;

use common::Directory;

const VALVE: &str = "component valve
% Valve
% Lets a flow pass in proportion to its opening.
  inputs
    opening = 0;   % Opening from 0 to 1
  end
  outputs
    flow = {0, 'm^3/s'};   % Flow
  end
  parameters
    largest = {3, 'l/s'};   % Flow when open
  end
  equations
    flow == opening*largest;
  end
end
";

const BENCH: &str = "component bench
  components
    hand = foundation.signal.sources.constant(c = 0.5);
    valve = pumps.valve;
  end
  connections
    connect(hand.y, valve.opening);
  end
end
";

/// A project and next to it a package that it uses.
fn place() -> Directory {
    Directory::with(&[
        ("pumps/rustscape.toml", "[package]\nname = \"pumps\"\nversion = \"1.2.0\"\n"),
        ("pumps/models/pumps/valve.scape", VALVE),
        (
            "bench/rustscape.toml",
            "[package]\nname = \"lab\"\nversion = \"0.1.0\"\n[dependencies]\n\
             pumps = { version = \"1\", path = \"../pumps\" }\n",
        ),
        ("bench/models/lab/bench.scape", BENCH),
        ("bench/examples/trial.scape", &BENCH.replace("component bench", "component trial")),
    ])
}

#[test]
fn a_project_uses_its_packages() {
    let place = place();
    let before = place.run(&["run", "bench", "lab.bench"]).with(2);
    assert!(before.errors.contains("run `rustscape package install`"), "{before:?}");

    let done = place.run(&["package", "install", "--project", "bench"]).with(0);
    assert!(done.output.starts_with("pumps 1.2.0 (new) from "), "{done:?}");
    assert!(place.read("bench/rustscape.lock").contains("version = \"1.2.0\""));
    let again = place.run(&["package", "install", "--project", "bench", "--locked"]).with(0);
    assert!(again.output.contains("(unchanged)"), "{again:?}");
    let list = place.run(&["package", "list", "--project", "bench"]).with(0);
    assert!(list.output.starts_with("pumps 1.2.0 from "), "{list:?}");

    // The directory of the package stands for that of its models.
    let run = place.run(&["run", "bench", "lab.bench", "--stop", "1"]).with(0);
    assert!((run.last("valve.flow [m^3/s]") - 0.0015).abs() < 1e-12, "{run:?}");
    place.run(&["run", "bench/models", "lab.bench", "--stop", "1"]).with(0);
    place.run(&["run", "bench/examples/trial.scape", "--stop", "1"]).with(0);
    place.run(&["check", "bench", "--model", "lab.bench"]).with(0);

    // From inside, the project needs no name.
    let mut inside = place.command();
    inside.current_dir(place.0.join("bench/models")).args(["package", "list"]);
    assert!(inside.output().unwrap().status.success());
}

#[test]
fn changed_and_native_content_is_reported() {
    let place = place();
    place.write("pumps/lib/fast.so", "\x7fELF not really");
    let done = place.run(&["package", "install", "--project", "bench"]).with(0);
    assert!(done.errors.contains("native code, which was not loaded: lib/fast.so"), "{done:?}");

    place.write("pumps/models/pumps/valve.scape", VALVE.replace("3, 'l/s'", "4, 'l/s'"));
    let run = place.run(&["run", "bench", "lab.bench"]).with(2);
    assert!(run.errors.contains("pumps"), "{run:?}");
    let list = place.run(&["package", "list", "--project", "bench"]).with(1);
    assert!(list.errors.contains("changed-content"), "{list:?}");
}

#[test]
fn impossible_versions_are_explained() {
    let place = place();
    place.write(
        "seals/rustscape.toml",
        "[package]\nname = \"seals\"\nversion = \"1.0.0\"\n[dependencies]\n\
         pumps = { version = \"2\", path = \"../pumps\" }\n",
    );
    place
        .write("seals/models/seals/ring.scape", VALVE.replace("component valve", "component ring"));
    let text = place.read("bench/rustscape.toml");
    place
        .write("bench/rustscape.toml", text + "seals = { version = \"1\", path = \"../seals\" }\n");
    let done = place.run(&["package", "install", "--project", "bench"]).with(1);
    let chain = "lab 0.1.0 -> seals 1.0.0 needs pumps ^2";
    assert!(done.errors.contains("no-version") && done.errors.contains(chain), "{done:?}");
    assert!(!place.0.join("bench/rustscape.lock").exists());
}

#[test]
fn a_missing_network_is_no_surprise() {
    let place = place();
    place.write(
        "bench/rustscape.toml",
        "[package]\nname = \"lab\"\nversion = \"0.1.0\"\n[dependencies]\n\
         far = { version = \"1\", git = \"https://example.invalid/far.git\" }\n",
    );
    let done = place.run(&["package", "install", "--project", "bench", "--offline"]).with(1);
    assert!(done.errors.contains("needs-network"), "{done:?}");
}

#[test]
fn wrong_arguments_are_refused() {
    let place = place();
    for (arguments, reason) in [
        (&["package"][..], "say what to do"),
        (&["package", "remove", "--project", "bench"], "there is no `remove`"),
        (&["package", "list", "pumps", "--project", "bench"], "takes no names"),
        (&["package", "list", "--locked", "--project", "bench"], "only with `install`"),
        (&["package", "list"], "there is no `rustscape.toml` here or above"),
        (&["diagram"], "name a model file"),
        (&["diagram", "pumps", "pumps.valve", "--levels", "none"], "a whole number above zero"),
        (&["doc", "a", "b"], "too many arguments"),
        (&["doc", "nowhere"], "rustscape.toml"),
    ] {
        let done = place.run(arguments);
        assert_ne!(done.code, Some(0), "{arguments:?}");
        assert!(done.errors.contains(reason), "{arguments:?}: {done:?}");
    }
}

#[test]
fn pages_follow_the_source() {
    let place = place();
    let done = place.run(&["doc", "pumps"]).with(0);
    assert!(done.output.contains("changed"), "{done:?}");
    let page = place.read("pumps/reference/pumps.md");
    assert!(page.contains("| `largest` | `3` | `l/s` | Flow when open |"), "{page}");
    place.run(&["doc", "pumps", "--check"]).with(0);

    place.write("pumps/models/pumps/valve.scape", VALVE.replace("3, 'l/s'", "4, 'm^3/hr'"));
    let stale = place.run(&["doc", "pumps", "--check"]).with(1);
    assert!(stale.output.contains("pumps.md"), "{stale:?}");
    place.run(&["doc", "pumps"]).with(0);
    let page = place.read("pumps/reference/pumps.md");
    assert!(
        page.contains("| `largest` | `4` | `m^3/hr` | Flow when open |") && !page.contains("l/s"),
        "{page}"
    );

    // A page about something that is gone is not up to date.
    place.write(
        "pumps/models/pumps/old/ring.scape",
        VALVE.replace("component valve", "component ring"),
    );
    place.run(&["doc", "pumps"]).with(0);
    std::fs::remove_dir_all(place.0.join("pumps/models/pumps/old")).unwrap();
    let left = place.run(&["doc", "pumps"]).with(0);
    assert!(left.errors.contains("pumps.old.md"), "{left:?}");
    let stale = place.run(&["doc", "pumps", "--check"]).with(1);
    assert!(stale.output.trim_end().ends_with("pumps.old.md"), "{stale:?}");
    std::fs::remove_file(place.0.join("pumps/reference/pumps.old.md")).unwrap();
    place.run(&["doc", "pumps", "--check"]).with(0);

    // A broken link is an error, and the pages stay as they are.
    let broken = VALVE.replace("% Lets a flow", "% See [more](missing.md). Lets a flow");
    place.write("pumps/models/pumps/valve.scape", broken);
    let done = place.run(&["doc", "pumps"]).with(1);
    assert!(done.errors.contains("broken-link"), "{done:?}");
    assert_eq!(place.read("pumps/reference/pumps.md"), page);
}

#[test]
fn a_diagram_shows_parts_of_packages() {
    let place = place();
    place.run(&["package", "install", "--project", "bench"]).with(0);
    let done = place.run(&["diagram", "bench", "lab.bench"]).with(0);
    assert!(done.output.starts_with("<svg") && done.output.contains(">valve<"), "{done:?}");
    place.run(&["diagram", "bench", "lab.bench", "-o", "bench.svg"]).with(0);
    assert_eq!(place.read("bench.svg"), done.output);
    place.run(&["diagram", "bench", "lab.missing"]).with(1);
}
