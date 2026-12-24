//! Files that change while they are looked at: a workspace must always find
//! what a project finds that reads the same files afresh.

use std::collections::{BTreeMap, BTreeSet};

use proptest::prelude::*;
use rustscape_ir::Diagnostic;
use rustscape_lang::model::{Project, Shape, Workspace};

const GEAR: &[&str] = &[
    "component gear < base.shaft\n parameters\n ratio = {2, 'm'};\n end\n equations\n x == \
     ratio*tools.twice(1);\n end\nend\n",
    "component gear < base.shaft\n parameters\n ratio = {2, 's'};\n end\n equations\n x == \
     ratio*tools.twice(1);\n end\nend\n",
    "component gear\n variables\n x = 0;\n end\n equations\n x == other;\n end\nend\n",
    "component gear\n variables\n x = 0\n equations\n x == ;\nend\n",
    "component wheel\nend\n",
];
const SHAFT: &[&str] = &[
    "component shaft\n parameters\n n = 2;\n end\n variables\n x = {0, 'm'};\n end\nend\n",
    "\n\ncomponent shaft\n variables\n x = {0, 's'};\n end\n equations\n x == {1, 'V'};\n end\nend\n",
    "domain shaft\n variables\n x = {0, 's'};\n end\nend\n",
];
const TWICE: &[&str] = &[
    "function y = twice(x)\n definitions\n y = 2*x;\n end\nend\n",
    "function y = twice(x)\n definitions\n y = 2*x + unknown;\n end\nend\n",
    "function y = twice(x)\n definitions\n z = 2*x;\n end\nend\n",
    "function y = twice(x)\n definitions\n y = half(x);\n end\nend\nfunction y = half(x)\n \
     definitions\n y = x/2 + wrong;\n end\nend\n",
];
const BENCH: &[&str] = &[
    "import base.*;\ncomponent bench\n components\n a = gear;\n b = gear(ratio = {3, 'm'});\n \
     end\n variables\n s = 0;\n end\n equations\n s == tools.twice(2);\n end\nend\n",
    "import gear;\nimport tools.mode;\ncomponent bench\n parameters\n m = mode.fast;\n end\nend\n",
    "import tools.mode as speed;\ncomponent bench\n components\n a = gaer;\n end\n parameters\n m \
     = speed.fast;\n end\nend\n",
    "import tools.other;\ncomponent bench\n components\n a = other;\n end\nend\n",
];
const CALL: &[&str] = &[
    "component call\n parameters\n a = tools.twice(1, 2);\n end\nend\n",
    "component call\n parameters\n a = tools.twice(1);\n end\nend\n",
];
const MODE: &[&str] = &[
    "enumeration mode\n slow = 0\n fast = 1\nend\n",
    "enumeration mode\n slow = 0\n slow = 1\nend\n",
    "enumeration mode\n fast = 'x'\nend\n",
];
const OTHER: &[&str] = &[
    "import bench;\ncomponent other\n components\n a = bench;\n end\nend\n",
    "component other\n variables\n q = {0, 'A'};\n end\n equations\n q == {1, 'A'};\n end\nend\n",
];
/// The name `gear` in a namespace that `bench` imports.
const SECOND_GEAR: &[&str] =
    &["component gear\nend\n", "component gear\n nodes\n p = shaft;\n end\nend\n"];
const FUNCTION: &[&str] = &["function y = other(x)\ny = x;\nend\n"];

const FILES: &[(&str, &[&str])] = &[
    ("base/gear.scape", SECOND_GEAR),
    ("base/shaft.scape", SHAFT),
    ("bench.scape", BENCH),
    ("call.scape", CALL),
    ("gear.scape", GEAR),
    ("other.scape", OTHER),
    ("tools/mode.scape", MODE),
    ("tools/other.m", FUNCTION),
    ("tools/other.scape", OTHER),
    ("tools/twice.scape", TWICE),
];

fn settle(workspace: &mut Workspace) -> usize {
    let pending = workspace.pending();
    for file in &pending {
        let found = workspace.check(file).expect("a pending file").run();
        assert!(workspace.accept(found));
    }
    assert_eq!(workspace.pending(), Vec::<String>::new());
    pending.len()
}

fn afresh(texts: &BTreeMap<&str, &str>) -> Vec<Diagnostic> {
    let project = Project::new();
    texts.iter().fold(project, |project, (path, text)| project.source(*path, *text)).check()
}

/// The messages as text. A project reports a circle of definitions where it
/// enters it, a workspace in each file, so only their codes are compared.
fn shown(list: &[Diagnostic]) -> (Vec<String>, BTreeSet<&str>) {
    let circle = |message: &&Diagnostic| {
        message.code.as_deref().is_some_and(|code| {
            matches!(code, "cyclic-composition" | "cyclic-inheritance" | "recursion")
        })
    };
    let (circles, others): (Vec<_>, Vec<_>) = list.iter().partition(circle);
    let codes = circles.iter().filter_map(|message| message.code.as_deref()).collect();
    (others.iter().map(ToString::to_string).collect(), codes)
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 600,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn finds_after_any_changes_what_a_new_project_finds(
        steps in proptest::collection::vec((0..FILES.len(), 0..6_usize, 0..3_usize), 1..14),
    ) {
        let mut workspace = Workspace::new();
        let mut texts: BTreeMap<&str, &str> = BTreeMap::new();
        for (file, choice, late) in steps {
            // Looks that begin before the change and end after it.
            let begun = workspace.pending().into_iter().take(late);
            let begun: Vec<_> = begun.filter_map(|file| workspace.check(&file)).collect();
            let (path, variants) = FILES[file];
            if let Some(text) = variants.get(choice % (variants.len() + 1)) {
                prop_assert!(workspace.set(path, text));
                texts.insert(path, text);
            } else {
                workspace.remove(path);
                texts.remove(path);
            }
            for look in begun {
                workspace.accept(look.run());
            }
            if late > 0 {
                continue;
            }
            settle(&mut workspace);
            let (found, expected) = (workspace.messages(), afresh(&texts));
            prop_assert_eq!(shown(&found), shown(&expected));
        }
    }
}

#[test]
fn looks_only_at_what_depends_on_a_change() {
    let mut workspace = Workspace::new();
    for (path, variants) in FILES.iter().filter(|(path, _)| !path.contains(".m")) {
        workspace.set(path, variants[0]);
    }
    let all = settle(&mut workspace);
    assert_eq!(all, FILES.len() - 1);
    // Nothing uses `other`.
    workspace.set("other.scape", OTHER[1]);
    assert_eq!(workspace.pending(), ["other.scape"]);
    settle(&mut workspace);
    // `gear` extends it, and `bench` contains `gear`.
    workspace.set("base/shaft.scape", SHAFT[1]);
    let pending = workspace.pending();
    assert_eq!(pending[0], "base/shaft.scape");
    assert!(
        pending.iter().any(|p| p == "gear.scape") && !pending.iter().any(|p| p == "other.scape"),
        "{pending:?}"
    );
}

#[test]
fn refuses_results_that_are_out_of_date() {
    let mut workspace = Workspace::new();
    workspace.set("gear.scape", GEAR[2]);
    let old = workspace.check("gear.scape").unwrap().run();
    workspace.set("gear.scape", "component gear\nend\n");
    assert!(!workspace.accept(old));
    settle(&mut workspace);
    assert_eq!(workspace.messages(), []);
}

/// A look at a file that has never been looked at can end after another file
/// changed.
#[test]
fn refuses_first_results_from_before_a_change_elsewhere() {
    let mut workspace = Workspace::new();
    workspace.set("tools/twice.scape", TWICE[0]);
    workspace.set("call.scape", CALL[1]);
    let old = workspace.check("call.scape").unwrap().run();
    workspace
        .set("tools/twice.scape", "function y = twice(x, z)\n definitions\n y = x*z;\n end\nend\n");
    workspace.accept(old);
    settle(&mut workspace);
    let messages = workspace.messages();
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].code.as_deref(), Some("argument-count"));
}

#[test]
fn counts_equations_of_components_with_nodes() {
    let part = |equations: &str| {
        format!(
            "component part\n nodes\n p = foundation.electrical.electrical;\n n = \
             foundation.electrical.electrical;\n end\n variables\n v = {{0, 'V'}};\n i = {{0, \
             'A'}};\n end\n branches\n i : p.i -> n.i;\n end\n equations\n {equations}\n end\nend\n"
        )
    };
    // The unknowns of its own are `v` and `i`, so it needs two equations.
    for (equations, balance) in [
        ("v == p.v - n.v;\n v == i*{1, 'Ohm'};", 0),
        ("v == p.v - n.v;", -1),
        ("v == p.v - n.v;\n v == {1, 'V'};\n i == {1, 'A'};", 1),
    ] {
        let mut workspace = Workspace::new();
        workspace.set("part.scape", &part(equations));
        settle(&mut workspace);
        assert_eq!(workspace.messages(), []);
        let result = workspace.result("part.scape").unwrap();
        assert_eq!((result.shape(), result.balance()), (Shape::Open, Some(balance)));
    }
}

/// Every component of the library that others can use has as many equations as
/// unknowns.
#[test]
fn library_components_do_their_part() {
    let mut workspace = Workspace::new();
    let library: Vec<(String, String)> = workspace
        .files()
        .filter(|file| file.is_builtin())
        .map(|file| (file.path().replace("foundation/", "copy/"), file.parse().tree().to_string()))
        .collect();
    assert!(library.len() > 50);
    for (path, text) in &library {
        workspace.set(path, &text.replace("foundation.", "copy."));
    }
    settle(&mut workspace);
    let mut open = 0;
    for (path, _) in &library {
        let result = workspace.result(path).unwrap();
        if result.shape() == Shape::Open && !workspace.is_extended(path) {
            assert_eq!(result.balance(), Some(0), "{path}");
            open += 1;
        }
    }
    assert!(open > 40, "{open}");
}

#[test]
fn knows_units_and_values() {
    let mut workspace = Workspace::new();
    let text = "component pipe\n parameters\n d = {20, 'mm'};\n area = pi*d^2/4;\n names = \
                'ab';\n list = {[1 2; 3 4], 's'};\n end\n variables\n q = {0, 'l/s'};\n end\n \
                equations\n let\n speed = q/area;\n in\n speed == {1, 'm/s'};\n q == wrong;\n \
                end\n end\nend\n";
    workspace.set("pipe.scape", text);
    let facts = workspace.facts("pipe.scape");
    let units = rustscape_units::Registry::standard();
    let area = facts.member("area").unwrap();
    assert!(area.unit.as_ref().unwrap().is_commensurate(&units.parse("m^2").unwrap()));
    assert_eq!(facts.member("d").unwrap().value.as_deref(), Some("{20, 'mm'}"));
    assert_eq!(facts.member("names").unwrap().value.as_deref(), Some("'ab'"));
    assert_eq!(facts.member("list").unwrap().value.as_deref(), Some("{[1, 2; 3, 4], 's'}"));
    assert_eq!(facts.member("list").unwrap().size, [2, 2]);
    assert_eq!(facts.member("q").unwrap().unit.as_ref().unwrap().to_string(), "l/s");
    assert_eq!(facts.member("q").unwrap().value, None);
    let start = text.find("speed").unwrap();
    let speed = facts.name(rustscape_lang::syntax::Span::new(start, start + 5)).unwrap();
    assert!(speed.unit.as_ref().unwrap().is_commensurate(&units.parse("m/s").unwrap()));
}

#[test]
fn names_files_by_their_place() {
    let directory =
        std::env::temp_dir().join(format!("rustscape-workspace-{}", std::process::id()));
    let inner = directory.join("+pumps");
    std::fs::create_dir_all(&inner).unwrap();
    let gear = inner.join("gear.scape");
    std::fs::write(&gear, "component gear\nend\n").unwrap();
    std::fs::write(directory.join("bad.scape"), [0xff]).unwrap();
    let mut workspace = Workspace::open(std::slice::from_ref(&directory));
    let gear = gear.to_str().unwrap();
    assert_eq!(workspace.file(gear).unwrap().name(), "pumps.gear");
    settle(&mut workspace);
    assert_eq!(workspace.messages().len(), 1);
    assert_eq!(workspace.messages()[0].code.as_deref(), Some("invalid-encoding"));
    let bad = directory.join("bad.scape");
    assert!(workspace.set(bad.to_str().unwrap(), "component bad\nend\n"));
    let new = inner.join("new.ssc");
    assert!(workspace.set(new.to_str().unwrap(), "component new\nend\n"));
    assert_eq!(workspace.file(new.to_str().unwrap()).unwrap().name(), "pumps.new");
    assert!(!workspace.set(directory.join(".hidden/a.scape").to_str().unwrap(), ""));
    let elsewhere = std::env::temp_dir().join("elsewhere").join("alone.scape");
    assert!(workspace.set(elsewhere.to_str().unwrap(), "component alone\nend\n"));
    assert_eq!(workspace.file(elsewhere.to_str().unwrap()).unwrap().name(), "alone");
    assert!(!workspace.set("notes.txt", ""));
    settle(&mut workspace);
    assert_eq!(workspace.messages(), []);
    std::fs::remove_dir_all(&directory).unwrap();
}
