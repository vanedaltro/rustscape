//! Several parts with one name: a number behind the name says which is meant,
//! and may mean another part after the file has changed.

#[path = "common/built.rs"]
#[allow(dead_code)]
mod built;
#[path = "common/drawing.rs"]
#[allow(dead_code)]
mod drawing;

use built::try_warned;
use drawing::{arm, robot};
use rustscape_step::{Assembly, Model, SiteKind, Updating, Writing};

fn assembly(text: &str) -> Assembly {
    Assembly::new(Model::read("own.step", text.as_bytes()).unwrap()).unwrap()
}

/// The same files are for the scenario of all languages.
#[test]
fn the_scenario_has_these_files() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../bindings/scenario/robot");
    for (name, changed) in [("arm.step", false), ("arm_new.step", true)] {
        let found = std::fs::read_to_string(format!("{folder}/{name}")).unwrap();
        assert!(found == arm(changed).text(), "{name} is another one");
    }
}

/// The robot of the examples. With `WRITE_ROBOT` set, the file is written.
#[test]
fn the_example_has_this_robot() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/examples/robot/robot_arm.step");
    if std::env::var_os("WRITE_ROBOT").is_some() {
        std::fs::write(path, robot().text()).unwrap();
    }
    assert!(std::fs::read_to_string(path).unwrap() == robot().text(), "write it again");
}

#[test]
fn a_number_that_means_another_part_is_noticed() {
    let (old, new) = (arm(false).text(), arm(true).text());
    let text = assembly(&old).write(&Writing::new("own", "own.step", 7850.0)).unwrap().text;
    assert!(text.contains("'own.step#weight#2'"), "{text}");
    assert_eq!(try_warned("same", &old, &text, "other-part"), Vec::<String>::new());

    let found = try_warned("other", &new, &text, "other-part");
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].contains("`weight#1` has another shape"), "{found:?}");
    // The second weight is as before, but the first one now.
    assert!(found[1].contains("the old shape has `weight#1`"), "{found:?}");

    // The update finds each part by its place and its own name.
    let after = assembly(&new).update(&text, &Updating::default()).unwrap();
    assert_eq!(try_warned("after", &new, &after.text, "other-part"), Vec::<String>::new());
    let changes: Vec<String> = after.changes.iter().map(ToString::to_string).collect();
    assert!(changes.iter().any(|own| own.starts_with("`near` has another shape")), "{changes:?}");
    assert!(!changes.iter().any(|own| own.contains("`far`")), "{changes:?}");

    // Without its mark, nothing is known about the old shape.
    let bare: Vec<&str> =
        text.lines().map(|own| own.split("% @(in").next().unwrap_or_default()).collect();
    let found = try_warned("bare", &new, &bare.join("\n"), "other-part");
    assert_eq!(found, Vec::<String>::new());
}

#[test]
fn the_sites_of_a_part_do_not_depend_on_the_file() {
    let own = assembly(&arm(false).text());
    let part = own.model().find(Some("arm")).unwrap();
    let sites = own.model().parts()[part].sites().unwrap();
    let round: Vec<(SiteKind, f64, f64)> = sites
        .iter()
        .filter_map(|own| Some((own.kind, own.radius? * 1e3, own.length? * 1e3)))
        .map(|(kind, radius, length)| (kind, (radius * 1e6).round() / 1e6, length.round()))
        .collect();
    let (hole, pin) = (SiteKind::Hole, SiteKind::Pin);
    assert_eq!(round, [(hole, 3.0, 5.0), (hole, 3.0, 5.0), (pin, 8.0, 3.0), (pin, 4.95, 10.0)]);
    // The two large faces are 160 mm by 20 mm, less two holes, and above also
    // less the stud.
    let holes = 2.0 * 9.0 * std::f64::consts::PI;
    let stud = 4.95 * 4.95 * std::f64::consts::PI;
    let flat: Vec<f64> = sites.iter().filter_map(|own| Some(own.area? * 1e6)).collect();
    assert!((flat[0] - (3200.0 - holes)).abs() < 1e-6, "{flat:?}");
    assert!((flat[1] - (3200.0 - holes - stud)).abs() < 1e-6, "{flat:?}");
    assert_eq!(flat.len(), 8);
    // Each is found again by its feature.
    let own = &own.model().parts()[part];
    for site in &sites {
        let found = own.frame("again", &site.feature).unwrap();
        for (a, b) in found.position.iter().zip(site.frame.position) {
            assert!((a - b).abs() < 1e-9, "{site:?}\n{found:?}");
        }
    }
}

#[test]
fn only_joints_without_a_doubt_are_clear() {
    let own = assembly(&arm(false).text());
    let found = own.propose();
    let shown: Vec<([usize; 2], bool)> = found
        .proposals
        .iter()
        .map(|own| (own.sides.each_ref().map(|own| own.body), own.clear))
        .collect();
    assert_eq!(shown, [([0, 1], true), ([1, 2], true), ([1, 3], true)], "{found:?}");
    let text = own.write(&Writing::new("own", "own.step", 7850.0)).unwrap().text;
    assert_eq!(own.open(&text, &found.proposals), Ok(vec![0, 1, 2]));
    let chosen = rustscape_step::Chosen::new(&found.proposals[1]);
    let text = own.accept(&text, &[chosen], Some("arm")).unwrap().text;
    assert_eq!(own.open(&text, &found.proposals), Ok(vec![0, 2]));
}
