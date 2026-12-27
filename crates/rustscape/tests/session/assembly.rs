//! Mechanisms from the assemblies of STEP files, and where texts find such files.

use std::path::{Path, PathBuf};

use rustscape::session::{Assembly, AssemblyOptions, JointChoice, Project};

use crate::{Directory, fails};

fn robot(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../bindings/scenario/robot").join(name)
}

fn written() -> String {
    let own = Assembly::open(robot("arm.step")).unwrap();
    own.write(&AssemblyOptions::with_density(2700.0)).unwrap().text
}

#[test]
fn texts_find_files_from_their_folder() {
    let here = Directory::new("assembly");
    let folder = here.0.canonicalize().unwrap();
    here.write("robots/arm.step", &std::fs::read_to_string(robot("arm.step")).unwrap());
    let text = written();
    let name = |own: &str| folder.join(own).to_string_lossy().into_owned();

    // A text of its own with the whole path that it would have.
    let alone = Project::from_text(&name("robots/arm.scape"), &text);
    assert_eq!(alone.model(None, &[]).unwrap().name(), "arm");
    // Beside the files of a directory, it is named like one of them.
    let mut project = Project::open(folder.join("robots")).unwrap();
    project.add_text(name("robots/arm.scape"), &text);
    assert_eq!(project.components(), ["arm"]);
    assert!(project.model(None, &[]).is_ok());
    let mut project = Project::open(&folder).unwrap();
    project.add_text(name("robots/arm.scape"), &text);
    assert_eq!(project.components(), ["robots.arm"]);
    assert!(project.model(None, &[]).is_ok());
    // From a file.
    here.write("robots/arm.scape", &text);
    let own = Project::open(folder.join("robots/arm.scape")).unwrap();
    assert!(own.model(None, &[]).is_ok());

    // Not beside it.
    let other = Project::from_text(&name("arm.scape"), &text);
    fails(other.model(None, &[]), "unreadable-file", "arm.step");
}

#[test]
fn mistakes_have_codes() {
    let here = Directory::new("assembly-mistakes");
    fails(Assembly::open(here.0.join("no.step")), "unreadable-file", "no.step");
    fails(Assembly::read("cube.step", b"solid cube"), "invalid-step", "cube.step");
    let own = Assembly::open(robot("arm.step")).unwrap();
    fails(own.features(Some("bolt")), "unknown-part", "bolt");
    fails(own.features(Some("weight")), "ambiguous-part", "`weight`");
    fails(own.features(None), "ambiguous-part", "");
    fails(own.write(&AssemblyOptions::default()), "unknown-density", "made of");
    let text = written();
    let named = AssemblyOptions { name: Some("x".into()), ..AssemblyOptions::default() };
    fails(own.update(&text, &named), "invalid-argument", "name");
    let twice = [JointChoice::new(0), JointChoice::new(0)];
    assert!(own.accept(&text, &twice, Some("stand")).is_err());
    fails(own.accept(&text, &[JointChoice::new(3)], None), "invalid-argument", "there are 3");
    fails(own.accept(&text, &[JointChoice::new(0)], Some("top")), "unknown-name", "top");
    let masses = [("arm", "1 kg"), ("#2", "2 kg")].map(|own| (own.0.into(), own.1.into())).into();
    let twice = AssemblyOptions { density: Some(1.0), masses, ..AssemblyOptions::default() };
    fails(own.parts(&twice), "invalid-argument", "two masses");
    fails(own.write(&twice), "invalid-argument", "two masses");
    fails(own.update(&text, &twice), "invalid-argument", "two masses");
}

#[test]
fn joints_of_another_file_are_noticed() {
    let text = written();
    let codes = |name: &str| {
        let own = Assembly::open(robot(name)).unwrap();
        let found = own.accept(&text, &[JointChoice::new(0)], Some("stand")).unwrap();
        found.messages.into_iter().filter_map(|own| own.code).collect::<Vec<_>>()
    };
    assert_eq!(codes("arm.step"), ["no-joint"]);
    assert_eq!(codes("arm_new.step"), ["no-joint", "other-file"]);
}

#[test]
fn a_directory_has_one_name_with_and_without_a_dot() {
    // Tests run in the folder of the crate.
    for (root, name) in [("./tests", "tests"), ("tests", "./tests"), ("./tests", "./tests")] {
        let mut project = Project::open(root).unwrap();
        project.add_text(format!("{name}/new_plate.scape"), "component new_plate\nend\n");
        let found = project.components();
        assert!(found.iter().any(|own| own == "new_plate"), "{root}, {name}: {found:?}");
    }
}

#[test]
fn texts_with_one_name_are_not_mixed_up() {
    // Outside the project only the file of a whole path is its name.
    let mut project = Project::from_text("/one/plate.scape", "component plate\nend\n");
    project.add_text("/two/plate.scape", "component plate\nend\n");
    assert!(project.model(Some("plate"), &[]).is_err());
}

#[test]
fn a_file_that_changed_without_its_text_is_noticed() {
    let here = Directory::new("assembly-changed");
    here.write("arm.scape", &written());
    let place = |name: &str| {
        here.write("arm.step", &std::fs::read_to_string(robot(name)).unwrap());
        let model = Project::open(here.0.join("arm.scape")).unwrap().model(None, &[]).unwrap();
        model.warnings()
    };
    assert_eq!(place("arm.step").len(), 0);
    // The numbers of the two weights have changed places.
    let found = place("arm_new.step");
    let codes: Vec<_> = found.iter().map(|own| own.code.as_deref()).collect();
    assert_eq!(codes, [Some("other-part"); 2]);
    assert!(found[0].message.contains("weight#1"), "{}", found[0].message);
}
