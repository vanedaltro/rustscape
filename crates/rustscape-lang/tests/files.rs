//! Files, names, imports and what they lead to.

mod support;

use std::path::PathBuf;

use rustscape_ir::Severity;
use rustscape_lang::model::Project;
use support::models::{
    brief, close, component, error_of, errors_of, model_of, project, text, values,
};

/// A component whose variable `y` has a value.
fn constant(name: &str, value: f64) -> String {
    format!(
        "component {name}\n variables\n  y = 0;\n end\n equations\n  y == {value};\n end\nend\n"
    )
}

/// A component that contains one other.
fn user(imports: &str, part: &str) -> String {
    format!("{imports}\ncomponent user\n components\n  part = {part};\n end\nend\n")
}

fn part_value(files: &[(&str, &str)]) -> f64 {
    values(&model_of(files, "user", &[]), 0.0, &["part.y"])[0]
}

/// A directory of its own for a test, empty at the start.
fn directory(name: &str) -> PathBuf {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn directories_become_namespaces() {
    let root = directory("namespaces");
    let write = |path: &str, text: &str| {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("+plant/+pumps/gear.ssc", &constant("gear", 3.0));
    write("plant/valves/ball.scape", &constant("ball", 4.0));
    write("plant/notes.txt", "not a model");
    write(".hidden/ball.scape", "neither is this");
    write("user.scape", &user("import plant.pumps.gear;", "gear"));
    write("other.scape", &constant("other", 5.0));
    let project = Project::new().root(&root);
    let messages = project.check();
    assert!(messages.is_empty(), "{}", text(&messages));
    assert_eq!(project.components(), ["other", "plant.pumps.gear", "plant.valves.ball", "user"]);
    let model = project.model("user", &[]).unwrap();
    close(values(&model, 0.0, &["part.y"])[0], 3.0, 0.0);
    // A single file has no namespace.
    let single = Project::new().root(root.join("plant/valves/ball.scape"));
    assert_eq!(single.components(), ["ball"]);
    let missing = Project::new().root(root.join("nowhere"));
    assert_eq!(missing.check().len(), 1);
    assert!(brief(&missing.check()[0]).starts_with("unreadable: "));
}

#[test]
fn names_can_be_qualified_imported_or_renamed() {
    let gear = constant("gear", 3.0);
    let ways = [
        ("", "plant.pumps.gear"),
        ("import plant.pumps.gear;", "gear"),
        ("import plant.pumps.*;", "gear"),
        ("import plant.*;", "pumps.gear"),
        ("import plant.pumps;", "pumps.gear"),
        ("import plant.pumps.gear as wheel;", "wheel"),
    ];
    for (imports, name) in ways {
        let user = user(imports, name);
        let files = [("+plant/pumps/gear.ssc", gear.as_str()), ("user.scape", &user)];
        close(part_value(&files), 3.0, 0.0);
    }
}

#[test]
fn ambiguous_names_matter_only_when_used() {
    let (a, b) = (constant("gear", 1.0), constant("gear", 2.0));
    let imports = "import left.*;\nimport right.*;";
    let (vague, exact) = (user(imports, "gear"), user(imports, "right.gear"));
    let files = |user| {
        [("left/gear.scape", a.as_str()), ("right/gear.scape", b.as_str()), ("user.scape", user)]
    };
    close(part_value(&files(&exact)), 2.0, 0.0);
    let message = error_of("ambiguous-name", &files(&vague), "user", &[]);
    assert!(
        message.contains("may be `left.gear`") && message.contains("may be `right.gear`"),
        "{message}"
    );
    assert!(message.contains("user.scape:1:") && message.contains("user.scape:2:"), "{message}");
    // One thing imported twice is not ambiguous.
    let twice = user("import left.*;\nimport left.gear;", "gear");
    close(part_value(&files(&twice)), 1.0, 0.0);
}

#[test]
fn a_wildcard_does_not_replace_a_name_at_the_root() {
    let (own, library) = (constant("gear", 1.0), constant("gear", 2.0));
    let clash = user("import plant.*;", "gear");
    let files =
        |user| [("gear.scape", own.as_str()), ("plant/gear.scape", &library), ("user.scape", user)];
    let message = error_of("ambiguous-name", &files(&clash), "user", &[]);
    assert!(message.contains("may be `plant.gear`") && message.contains("root"), "{message}");
    // Each of these says which one is meant.
    let ways = [
        ("import plant.gear;", "gear", 2.0),
        ("import plant.*;", "plant.gear", 2.0),
        ("", "gear", 1.0),
    ];
    for (import, name, value) in ways {
        let user = user(import, name);
        let files =
            [("gear.scape", own.as_str()), ("plant/gear.scape", &library), ("user.scape", &user)];
        close(part_value(&files), value, 0.0);
    }
    // The library supplies a diode; one of the user must not vanish behind it.
    let own = constant("diode", 1.0);
    let user = user("import foundation.electrical.elements.*;", "diode");
    let files = [("diode.scape", own.as_str()), ("user.scape", &user)];
    error_of("ambiguous-name", &files, "user", &[]);
    // A file can bear the name of what it is made of.
    let wrapper = "import plant.*;\ncomponent gear\n components\n  part = gear;\n end\nend";
    let files = [("gear.scape", wrapper), ("plant/gear.scape", &library)];
    project(&files).model("gear", &[]).unwrap();
}

#[test]
fn definitions_of_one_name_in_several_files_clash() {
    let (a, b) = (constant("gear", 1.0), constant("gear", 2.0));
    let user = user("", "gear");
    let files = [("gear.scape", a.as_str()), ("gear.ssc", &b), ("user.scape", &user)];
    let message = error_of("ambiguous-name", &files, "user", &[]);
    assert!(message.contains("gear.scape:1:") && message.contains("gear.ssc:1:"), "{message}");
    assert_eq!(
        errors_of(&files, "gear", &[]),
        ["ambiguous-name: `gear` is defined in several files"]
    );
}

#[test]
fn a_file_has_the_name_of_its_definition() {
    let wheel = constant("wheel", 1.0);
    let message = error_of("file-name", &[("gear.scape", &wheel)], "gear", &[]);
    assert!(message.contains("rename the file or the definition to `gear`"), "{message}");
}

#[test]
fn unknown_names_come_with_suggestions() {
    let gear = constant("gear", 3.0);
    let check = |user: &str, code: &str, parts: &[&str]| {
        let files = [("plant/gear.scape", gear.as_str()), ("user.scape", user)];
        let message = error_of(code, &files, "user", &[]);
        for part in parts {
            assert!(message.contains(part), "no `{part}` in\n{message}");
        }
    };
    check(&user("", "plant.geer"), "unknown-name", &["user.scape:4:16", "did you mean `gear`?"]);
    check(&user("import plant.gear;", "geat"), "unknown-name", &["did you mean `gear`?"]);
    check(&user("import plant.grea;", "plant.gear"), "unknown-name", &["user.scape:1:14"]);
    check(&user("", "plant"), "type-mismatch", &["namespace"]);
    let files = [("plant/gear.scape", gear.as_str())];
    let message = error_of("unknown-name", &files, "plant.gera", &[]);
    assert!(message.contains("did you mean `plant.gear`?"), "{message}");
}

#[test]
fn missing_library_items_are_named() {
    let user = user("", "foundation.electrical.elements.memristor");
    let message = error_of("not-available", &[("user.ssc", &user)], "user", &[]);
    assert!(
        message.contains("`foundation.electrical.elements.memristor` is not available yet")
            && message.contains("user.ssc:4:"),
        "{message}"
    );
    let import = self::user("import foundation.plasma.plasma;", "foundation.electrical.electrical");
    let import = import.replace("components", "nodes");
    let message = error_of("not-available", &[("user.ssc", &import)], "user", &[]);
    assert!(message.contains("`foundation.plasma` is not available yet"), "{message}");

    let user = self::user("import foundation.electrical.elements.*;", "memristor");
    let message = error_of("unknown-name", &[("user.ssc", &user)], "user", &[]);
    assert!(
        message.contains("`foundation.electrical.elements.memristor`")
            && message.contains("not available yet"),
        "{message}"
    );
}

#[test]
fn circles_are_reported_with_all_their_parts() {
    let extends = [
        ("a.scape", "component a < b\nend"),
        ("b.scape", "component b < c\nend"),
        ("c.scape", "component c < a\nend"),
    ];
    let message = error_of("cyclic-inheritance", &extends, "a", &[]);
    assert!(message.contains("`a` -> `b` -> `c` -> `a`"), "{message}");
    let contains = [
        ("a.scape", "component a\ncomponents\n x = b;\nend\nend"),
        ("b.scape", "component b\ncomponents\n y = a;\nend\nend"),
    ];
    let message = error_of("cyclic-composition", &contains, "a", &[]);
    assert!(message.contains("`a` -> `b` -> `a`"), "{message}");
    let domains = [
        ("a.scape", "domain a\nnodes\n x = b;\nend\nend"),
        ("b.scape", "domain b\nnodes\n y = a;\nend\nend"),
    ];
    let messages = project(&domains).check();
    assert!(
        messages.iter().any(|m| m.code.as_deref() == Some("cyclic-composition")),
        "{}",
        text(&messages)
    );
}

#[test]
fn files_may_import_each_other() {
    let one = "import two;\ncomponent one\ncomponents\n  t = two;\nend\nend";
    let two =
        "import one;\ncomponent two\nvariables\n  y = 0;\nend\nequations\n  y == 1;\nend\nend";
    let files = [("one.scape", one), ("two.scape", two)];
    model_of(&files, "one", &[]);
    let messages = project(&files).check();
    assert_eq!(messages.len(), 1, "{}", text(&messages));
    assert_eq!(messages[0].severity, Severity::Note);
    assert_eq!(
        brief(&messages[0]),
        "cyclic-import: these files import each other: `one` -> `two` -> `one`"
    );
}

#[test]
fn compatible_files_cannot_use_native_syntax() {
    let gear = constant("gear", 3.0);
    let user = user("import plant.gear as wheel;", "wheel");
    let files = [("plant/gear.ssc", gear.as_str()), ("user.ssc", &user)];
    let errors = project(&files).model("user", &[]).unwrap_err();
    let first = errors[0].to_string();
    assert!(first.contains("user.ssc:1:") && first.contains(".scape"), "{first}");
}

#[test]
fn everything_about_a_place_is_in_the_message() {
    let text = component(
        "parameters
           R = {1, 'Ohn'};
         end
         variables
           x = {0, 'V'};
         end
         equations
           x == voltage;
           x == {1, 'A'};
         end",
    );
    let errors = project(&[("m.scape", &text)]).model("m", &[]).unwrap_err();
    let found: Vec<String> = errors.iter().map(brief).collect();
    assert_eq!(errors.len(), 3, "{found:#?}");
    let places = ["m.scape:3:", "m.scape:9:", "m.scape:10:"];
    let excerpts = ["R = {1, 'Ohn'};", "x == voltage;", "x == {1, 'A'};"];
    for ((error, place), excerpt) in errors.iter().zip(places).zip(excerpts) {
        assert!(error.code.is_some());
        assert!(error.to_string().contains(place), "{error}");
        assert_eq!(error.excerpt.as_deref().map(str::trim), Some(excerpt), "{error}");
    }
}

#[test]
fn check_finds_independent_errors_in_all_files() {
    let files = [
        ("a.scape", "component a\nequations\n  1 == nothing;\nend\nend"),
        ("b.scape", "component b\nvariables\n  x = {1, 'V';\nend\nend"),
        ("sub/c.scape", "domain c\nvariables\n  v = {0, 'volts'};\nend\nend"),
        ("d.scape", "component d\ncomponents\n  y = a;\n end\nend"),
    ];
    let messages = project(&files).check();
    let files: Vec<String> = messages.iter().map(std::string::ToString::to_string).collect();
    assert_eq!(messages.len(), 3, "{files:#?}");
    assert!(files[0].contains("a.scape:3:8") && files[1].contains("b.scape:3:"), "{files:#?}");
    assert!(files[2].contains("sub/c.scape:3:"), "{files:#?}");
}

#[test]
fn setup_is_obsolete_with_advice() {
    let with = |body: &str| {
        let text = component(&format!(
            "parameters\n R = 1;\n end\n variables\n x = 0;\n end\n function setup\n {body}\n end"
        ));
        error_of("obsolete", &[("m.ssc", &text)], "m", &[])
    };
    assert!(with("if R < 0, error('no'); end").contains("assert"));
    assert!(with("x = 3;").contains("initial targets"));
    assert!(with("R = 2;").contains("function"));

    // At the start of a line, a function usually begins a new definition.
    let text = "component m\nparameters\n R = 1;\nend\nfunction setup\n R = 2;\nend\nend\n";
    let message = error_of("obsolete", &[("m.ssc", text)], "m", &[]);
    assert!(message.contains("m.ssc:5:"), "{message}");
}

#[test]
fn files_of_other_tools_are_named_also_in_namespaces() {
    let function = "function y = pump(x)\ny = x;\nend";
    for (file, content) in
        [("drives/pump.slx", ""), ("drives/motors/pump.sscp", ""), ("drives/pump.m", function)]
    {
        let (name, _) = file.rsplit_once('.').unwrap();
        let text = user("", &name.replace('/', "."));
        let message =
            error_of("unknown-name", &[("user.ssc", &text), (file, content)], "user", &[]);
        assert!(message.contains(file) && message.contains("docs/compatibility.md"), "{message}");
    }
    // Imports of such files say so too, and say nothing misleading.
    for import in ["drives.*", "drives.pump"] {
        let user = format!("import {import};\n{}", user("", "pump"));
        let files = [("user.ssc", &*user), ("drives/pump.sscp", "")];
        let project =
            files.iter().fold(Project::new(), |all, (path, text)| all.source(*path, *text));
        let message = text(&project.model("user", &[]).unwrap_err());
        assert!(message.contains("drives/pump.sscp"), "{message}");
        assert!(!message.contains("is a namespace"), "{message}");
    }
    // The same holds for files on a disk.
    let root = directory("foreign");
    std::fs::create_dir_all(root.join("+drives")).unwrap();
    std::fs::write(root.join("+drives/pump.slx"), "").unwrap();
    std::fs::write(root.join("user.ssc"), user("", "drives.pump")).unwrap();
    let message = text(&Project::new().root(root).model("user", &[]).unwrap_err());
    assert!(message.contains("pump.slx") && message.contains("docs/compatibility.md"), "{message}");
}

#[test]
fn a_file_below_several_roots_defines_its_name_once() {
    let root = directory("overlapping");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("gear.scape"), constant("gear", 3.0)).unwrap();
    std::fs::write(root.join("user.scape"), user("", "gear")).unwrap();
    let project = Project::new()
        .root(root.join("user.scape"))
        .root(root.join("gear.scape"))
        .root(&root)
        .root(root.join("sub/.."));
    assert!(project.check().is_empty(), "{}", text(&project.check()));
    let model = project.model("user", &[]).unwrap();
    close(values(&model, 0.0, &["part.y"])[0], 3.0, 0.0);
    // Two files with one name still clash, even if they are the same inside.
    std::fs::write(root.join("sub/gear.scape"), constant("gear", 3.0)).unwrap();
    let project = Project::new().root(&root).root(root.join("sub"));
    let errors = project.model("user", &[]).unwrap_err();
    assert!(brief(&errors[0]).starts_with("ambiguous-name: "), "{}", text(&errors));
}

#[test]
fn many_notes_do_not_hide_an_error() {
    let mut files: Vec<(String, String)> = (0..600)
        .map(|k| {
            let text =
                format!("component c{k}\n parameters (Size = variable)\n  a = 1;\n end\nend");
            (format!("c{k}.scape"), text)
        })
        .collect();
    let wrong = "component wrong\n parameters\n  a = {1, 'V'} + {1, 'A'};\n end\nend";
    files.push(("wrong.scape".to_owned(), wrong.to_owned()));
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let found = project(&files).check();
    let errors = found.iter().filter(|message| message.severity == Severity::Error);
    assert_eq!(errors.map(brief).collect::<Vec<_>>(), ["unit-mismatch: cannot add `V` and `A`"]);
    let rest: Vec<String> = found.iter().map(brief).filter(|m| m.contains("are shown")).collect();
    assert_eq!(rest, ["more-messages: only 500 of 600 warnings and notes are shown"]);
}

#[test]
fn declared_outputs_have_names() {
    let base = "component base\n  outputs\n    late = 0;\n  end\nend\n";
    let text = "component top < base
  outputs
    y = {0, 'V'};
  end
  inputs
    u = {0, 'V'};
  end
  equations
    y == u;
    late == 1;
  end
end
";
    let project = Project::new().source("base.scape", base).source("top.scape", text);
    assert!(project.model("top", &[]).is_ok());
    assert_eq!(project.outputs("top", &[]), ["late", "y"]);
    assert_eq!(project.outputs("absent", &[]).len(), 0);
}
