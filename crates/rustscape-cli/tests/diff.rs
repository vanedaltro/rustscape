//! `rustscape diff`.

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use common::Directory;
use serde_json::{Value, json};

const FILTER: &str = "component filter
  components
    source = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
    R1 = foundation.electrical.elements.resistor(R = {1, 'kOhm'}); % at(1, 0)
    C1 = foundation.electrical.elements.capacitor;
  end
  connections
    connect(source.p, R1.p);
    connect(R1.n, C1.p);
    connect(source.n, C1.n, *);
  end
end
";

fn other(value: &str) -> String {
    FILTER.replace("{1, 'kOhm'}", value)
}

/// Runs Git without the settings of the user.
fn git(here: &Directory, arguments: &[&str]) -> String {
    let mut command = Command::new("git");
    for name in ["GIT_AUTHOR", "GIT_COMMITTER"] {
        command.env(format!("{name}_NAME"), "Test");
        command.env(format!("{name}_EMAIL"), "test@example.org");
        command.env(format!("{name}_DATE"), "2026-01-01T00:00:00Z");
    }
    for name in ["GIT_DIR", "GIT_INDEX_FILE", "GIT_WORK_TREE"] {
        command.env_remove(name);
    }
    let done = command
        .env("GIT_CONFIG_GLOBAL", here.0.join("no-config"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CEILING_DIRECTORIES", here.0.parent().unwrap())
        .current_dir(&here.0)
        .args(arguments)
        .output()
        .unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    String::from_utf8(done.stdout).unwrap().trim().to_owned()
}

fn commit(here: &Directory, name: &str) {
    git(here, &["add", "--all"]);
    git(here, &["commit", "--quiet", "--message", name]);
    git(here, &["tag", name]);
}

/// Every file below a directory with its content.
fn snapshot(directory: &Path, found: &mut BTreeMap<String, Vec<u8>>) {
    for entry in std::fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.insert(path.display().to_string(), Vec::new());
            snapshot(&path, found);
        } else {
            found.insert(path.display().to_string(), std::fs::read(&path).unwrap());
        }
    }
}

const ONE: &str = "filter: 1 difference\n\nparts\n  changed R1 (resistor) [line 4]\n    \
                   R: {1, 'kOhm'} -> {2, 'kOhm'}\n";

#[test]
fn two_files_are_compared_and_drawn() {
    let new = other("{2, 'kOhm'}");
    let here = Directory::with(&[("old/filter.scape", FILTER), ("filter.scape", &new)]);
    let files = ["diff", "old/filter.scape", "filter.scape"];
    let done = here.run(&files).with(0);
    assert_eq!((&*done.output, &*done.errors), (ONE, ""));

    let done = here.run(&[&files[..], &["-o", "changes.svg", "--format", "json"]].concat()).with(0);
    let found: Value = serde_json::from_str(&done.output).unwrap();
    let part = json!({
        "name": "R1", "old_name": null, "kind": "part", "changes": ["changed"],
        "component": "foundation.electrical.elements.resistor", "old_component": null,
        "values": [{ "name": "R", "old": "{1, 'kOhm'}", "new": "{2, 'kOhm'}" }],
        "definition": false, "old_position": null, "new_position": null,
        "old_line": 4, "new_line": 4,
    });
    let whole = json!({
        "version": 1, "same": false, "old": "filter", "new": "filter", "parts": [part],
        "connections": [], "others": [], "definitions": [], "unread": [],
    });
    assert_eq!(found, whole);
    let svg = here.read("changes.svg");
    assert!(svg.starts_with("<svg") && svg.contains("prefers-color-scheme:dark"), "{svg}");
    assert_eq!(here.run(&[&files[..], &["-o", "-"]].concat()).with(0).output, svg);

    // Files with other names have components with other names.
    here.write("next.scape", new.replace("component filter", "component next"));
    let done = here.run(&["diff", "old/filter.scape", "next.scape"]).with(0);
    assert_eq!(done.output, ONE.replace("filter:", "next:"));
}

#[test]
fn commits_are_compared_without_touching_anything() {
    let here = Directory::with(&[("models/a/filter.scape", FILTER), ("models/b.scape", "junk")]);
    git(&here, &["init", "--quiet", "--initial-branch=main"]);
    commit(&here, "one");
    here.write("models/a/filter.scape", other("{2, 'kOhm'}"));
    commit(&here, "two");
    here.write("models/a/filter.scape", other("{3, 'kOhm'}"));
    git(&here, &["add", "models"]);
    here.write("models/a/filter.scape", other("{4, 'kOhm'}"));
    let mut before = BTreeMap::new();
    snapshot(&here.0, &mut before);

    let file = "models/a/filter.scape";
    let done = here.run(&["diff", "--from", "one", "--to", "HEAD", file]).with(0);
    assert_eq!((&*done.output, &*done.errors), (ONE, ""));
    let done = here.run(&["diff", "--from", "HEAD", file]).with(0);
    assert!(done.output.contains("R: {2, 'kOhm'} -> {4, 'kOhm'}"), "{done:?}");
    // The whole directory gives the names of its files.
    let done = here.run(&["diff", "--from", "one", "--to", "two", "models", "a.filter"]).with(0);
    assert_eq!(done.output, ONE.replace("filter:", "a.filter:"));
    let done = here.run(&["diff", "--from", "main", "--to", "main~0", file]).with(0);
    assert_eq!(done.output, "filter: both versions are the same model\n");

    let mut after = BTreeMap::new();
    snapshot(&here.0, &mut after);
    assert!(before == after, "something in the repository changed");
}

#[test]
fn a_model_can_be_new_or_gone() {
    let here = Directory::with(&[("other.scape", "component other\nend\n")]);
    git(&here, &["init", "--quiet", "--initial-branch=main"]);
    commit(&here, "one");
    here.write("models/filter.scape", FILTER);
    let done = here.run(&["diff", "--from", "HEAD", "models/filter.scape"]).with(0);
    assert!(done.output.starts_with("filter: only the new version has this component\n"));
    commit(&here, "two");
    std::fs::remove_dir_all(here.0.join("models")).unwrap();
    let done = here.run(&["diff", "--from", "HEAD", "models/filter.scape"]).with(0);
    assert!(done.output.starts_with("filter: only the old version has this component\n"));
    let done = here.run(&["diff", "--from", "HEAD", "models/none.scape"]).with(2);
    assert!(done.errors.contains("neither version has a model at `models/none.scape`"));
}

#[test]
fn revisions_and_paths_are_never_options() {
    let here = Directory::with(&[("filter.scape", FILTER), ("--output=x.scape", FILTER)]);
    git(&here, &["init", "--quiet", "--initial-branch=main"]);
    commit(&here, "one");
    for revision in
        ["--output=stolen", "--help", "-h", "", "none", "HEAD\n--all", "one:filter.scape"]
    {
        for option in ["--from", "--to"] {
            let mut arguments = vec!["diff".to_owned(), format!("{option}={revision}")];
            if option == "--to" {
                arguments.push("--from=HEAD".to_owned());
            }
            arguments.push("filter.scape".to_owned());
            let done = here.run(&arguments).with(2);
            assert!(done.errors.contains("there is no commit"), "{done:?}");
        }
    }
    assert!(!here.0.join("stolen").exists());
    // A file can have such a name.
    let done = here.run(&["diff", "--from", "HEAD", "--", "--output=x.scape"]);
    assert_eq!(done.code, Some(1), "{done:?}");
    assert!(done.errors.contains("in the old version, "), "{done:?}");
    assert!(!here.0.join("x.scape").exists());

    let outside = here.run(&["diff", "--from", "HEAD", "/"]).with(2);
    assert!(outside.errors.contains("cannot read the repository"), "{outside:?}");
}

#[test]
fn mistakes_say_in_which_version_they_are() {
    let broken = FILTER.replace("R = {1, 'kOhm'}", "R = {1, 'kg'}");
    let here = Directory::with(&[("old/filter.scape", &broken), ("filter.scape", FILTER)]);
    let done = here.run(&["diff", "old/filter.scape", "filter.scape"]).with(1);
    assert!(done.errors.contains("in the old version, "), "{done:?}");
    assert!(done.errors.contains("filter.scape:4"), "{done:?}");
    let done = here.run(&["diff", "filter.scape", "old/filter.scape"]).with(1);
    assert!(done.errors.contains("in the new version, "), "{done:?}");
    for wrong in [
        &["diff"][..],
        &["diff", "filter.scape"],
        &["diff", "filter.scape", "none.scape"],
        &["diff", "--to", "HEAD", "filter.scape"],
        &["diff", "--from", "HEAD"],
        &["diff", "--from", "HEAD", "a", "b", "c"],
        &["diff", "a", "b", "c", "d"],
        &["diff", "filter.scape", "filter.scape", "--format", "xml"],
        &["diff", "filter.scape", "filter.scape", "-o", "-", "--format", "json"],
        &["diff", "filter.scape", "filter.scape", "-o", "no/such/folder.svg"],
    ] {
        here.run(wrong).with(2);
    }
}

#[test]
fn a_model_of_a_package_uses_the_package_of_the_same_commit() {
    let part = |ohm: &str| {
        format!(
            "component part\n  % A resistor\n  nodes\n    \
             p = foundation.electrical.electrical; % +\n    \
             n = foundation.electrical.electrical; % -\n  end\n  components\n    \
             R = foundation.electrical.elements.resistor(R = {{{ohm}, 'Ohm'}});\n  end\n  \
             connections\n    connect(p, R.p);\n    connect(n, R.n);\n  end\nend\n"
        )
    };
    let bench = "component bench\n  components\n    a = part;\n  end\n  connections\n    \
                 connect(a.p, a.n, *);\n  end\nend\n";
    let here = Directory::with(&[
        ("rustscape.toml", "[package]\nname = \"parts\"\nversion = \"1.0.0\"\n"),
        ("examples/bench.scape", bench),
    ]);
    here.write("models/part.scape", part("1"));
    git(&here, &["init", "--quiet", "--initial-branch=main"]);
    commit(&here, "one");
    here.write("models/part.scape", part("2"));
    let done = here.run(&["diff", "--from", "HEAD", "examples/bench.scape"]).with(0);
    assert!(done.output.contains("its definition has changed"), "{done:?}");
    let done = here.run(&["diff", "--from", "HEAD", ".", "part"]).with(0);
    assert!(done.output.contains("R: {1, 'Ohm'} -> {2, 'Ohm'}"), "{done:?}");
}
