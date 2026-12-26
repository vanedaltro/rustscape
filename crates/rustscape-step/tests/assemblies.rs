//! Assemblies as mechanisms: what is written, which joints are proposed, and
//! what a changed file changes.

#[path = "common/built.rs"]
mod built;
mod common;
#[path = "common/drawing.rs"]
#[allow(dead_code)]
mod drawing;

use std::f64::consts::PI;

use built::{compile, mass, try_compile};
use common::{coded, near};
use drawing::{
    Block, Drawing, How, Place, four_bar, four_bar_with, hinge, hinge_with, nested, slider,
};
use rustscape_ir::Diagnostic;
use rustscape_multibody::{Frame, MassProperties};
use rustscape_step::{
    Assembly, Change, Chosen, Confidence, JointKind, Mass, Model, Part, Updated, Updating, Writing,
};

fn assembly(text: &str) -> Assembly {
    Assembly::new(Model::read("own.step", text.as_bytes()).unwrap()).unwrap()
}

fn part<'a>(own: &'a Assembly, name: &str) -> &'a Part {
    &own.model().parts()[own.model().find(Some(name)).unwrap()]
}

fn steel() -> Writing {
    Writing::new("own", "own.step", 7850.0)
}

fn written(own: &Assembly) -> String {
    own.write(&steel()).unwrap().text
}

fn codes(all: &[Diagnostic]) -> Vec<&str> {
    all.iter().map(|own| own.code.as_deref().unwrap_or_default()).collect()
}

#[track_caller]
fn same_mass(found: &MassProperties, expected: &MassProperties) {
    near(found.mass, expected.mass, 1e-9 * expected.mass);
    for k in 0..3 {
        near(found.centre[k], expected.centre[k], 1e-9);
        for i in 0..3 {
            near(found.inertia[k][i], expected.inertia[k][i], 1e-8 * expected.mass * 1e-2);
        }
    }
}

/// The file for the example in the documentation is what this writes. Set
/// `UPDATE_STEP` to write it anew.
#[test]
fn the_file_of_the_example_is_up_to_date() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/assemblies/hinge.step");
    let own = hinge().text();
    if std::env::var_os("UPDATE_STEP").is_some() {
        std::fs::write(path, &own).unwrap();
    }
    assert_eq!(std::fs::read_to_string(path).unwrap(), own);
}

#[test]
fn a_text_has_the_masses_of_the_parts() {
    let file = hinge().text();
    let own = assembly(&file);
    let found = own.write(&steel()).unwrap();
    assert_eq!(codes(&found.messages), ["no-joint"]);
    let built = compile("masses", &file, &found.text);
    // A plate with a hole in its middle, about its own centre.
    let plate = mass(&built, "frame");
    let (box_mass, hole) = (7850.0 * 0.04 * 0.04 * 0.01, 7850.0 * PI * 0.005_f64.powi(2) * 0.01);
    near(plate.mass, box_mass - hole, 1e-12);
    for (k, x) in [0.02, 0.02, 0.005].into_iter().enumerate() {
        near(plate.centre[k], x, 1e-12);
    }
    let across = box_mass * (0.04_f64.powi(2) + 0.01_f64.powi(2)) / 12.0
        - hole * (3.0 * 0.005_f64.powi(2) + 0.01_f64.powi(2)) / 12.0;
    let along = box_mass * 0.0032 / 12.0 - hole * 0.005_f64.powi(2) / 2.0;
    let i = plate.inertia;
    for (found, expected) in [(i[0][0], across), (i[1][1], across), (i[2][2], along)] {
        near(found, expected, 1e-15);
    }
    // The wing against the solid itself.
    let wing = part(&own, "wing").mass_properties(7850.0).unwrap();
    same_mass(&mass(&built, "wing"), &wing);
    let volume = 68e-3 * 16e-3 * 5e-3 + PI * (4.9e-3_f64.powi(2) * 10e-3 + 8e-3_f64.powi(2) * 3e-3);
    near(wing.mass, 7850.0 * volume, 1e-12);
}

#[test]
fn repeated_parts_are_declared_once() {
    let file = nested(false).text();
    let own = assembly(&file);
    let names: Vec<&str> = own.bodies().iter().map(|own| own.name.as_str()).collect();
    assert_eq!(names.len(), 7, "{names:?}");
    let text = written(&own);
    assert_eq!(text.matches("mesh('own.step#").count(), 3, "{text}");
    assert_eq!(text.matches("= copy(").count(), 4, "{text}");
    let built = compile("repeated", &file, &text);
    let feet: Vec<f64> = names
        .iter()
        .filter(|own| own.starts_with("foot"))
        .map(|own| mass(&built, own).mass)
        .collect();
    assert_eq!(feet.len(), 4, "{names:?}");
    for own in feet {
        near(own, 7850.0 * 0.75e-9, 1e-18);
    }
}

#[test]
fn a_file_in_inch_has_the_mass_of_inches() {
    let file = nested(true).text();
    let own = assembly(&file);
    let built = compile("inch", &file, &written(&own));
    let inch = 0.0254_f64;
    let top = &own.bodies()[0];
    near(mass(&built, &top.name).mass, 7850.0 * 60.0 * inch.powi(3), 1e-9);
    near(top.frame.position[2], inch, 1e-15);
}

#[test]
fn a_scaled_or_mirrored_use_is_refused_with_a_reason() {
    for (factor, mirrored, word) in [(2.0, false, "size"), (1.0, true, "mirrored")] {
        let mut own = Drawing::new(false);
        let part = own.part("arm", &Block::from_to([0.0, 0.0], [10.0, 5.0], 2.0));
        let how = How::Operator(Place::at(1.0, 2.0, 3.0), factor, mirrored);
        own.assembly("all", &[(part, "arm", how)]);
        let found = Model::read("own.step", own.text().as_bytes()).and_then(Assembly::new);
        let found = coded(found, "step-unsupported");
        assert!(found.message.contains(word), "{found}");
    }
    // One that only moves is as good as two axes.
    let mut own = Drawing::new(false);
    let part = own.part("arm", &Block::from_to([0.0, 0.0], [10.0, 5.0], 2.0));
    own.assembly(
        "all",
        &[(part, "arm", How::Operator(Place::turned(1.0, 2.0, 3.0, 0.4), 1.0, false))],
    );
    let own = assembly(&own.text());
    let expected = Frame::from_angles([1e-3, 2e-3, 3e-3], [0.0, 0.0, 0.4]);
    assert!(common::same(&own.bodies()[0].frame, &expected, 1e-12));
}

#[test]
fn a_mass_that_is_not_known_is_no_number() {
    // Without its last face, the solid is open.
    let file = hinge().text();
    let shell = file.lines().find(|own| own.contains("CLOSED_SHELL")).unwrap();
    let (head, last) = shell.rsplit_once(',').unwrap();
    assert!(last.ends_with("));"));
    let broken = file.replace(shell, &format!("{head}));"));
    let own = assembly(&broken);
    let errors = own.write(&steel()).unwrap_err();
    assert_eq!(errors.len(), 1, "{errors:?}");
    assert!(errors[0].message.contains("`frame`"), "{errors:?}");
    // With a mass by hand it can be written, without the file.
    let given =
        MassProperties::principal(2.0, [0.1, 0.2, 0.25]).placed(&Frame::at([0.1, 0.0, 0.0]));
    let text = own.write(&steel().mass("frame", Mass::Given(given))).unwrap().text;
    same_mass(&mass(&compile("given", &broken, &text), "frame"), &given);
    // The same part from the file is an error when the text is compiled.
    let file = "general(";
    let line = text.lines().find(|own| own.contains(file)).unwrap();
    let wrong = "    frame = mesh('own.step#frame', density = density);";
    assert!(try_compile("open", &broken, &text.replace(line, wrong)).is_err());
}

#[test]
fn masses_and_densities_of_single_parts() {
    let file = nested(false).text();
    let own = assembly(&file);
    let writing = steel().mass("foot", Mass::Total(0.5)).mass("end", Mass::Density(1000.0));
    let built = compile("single", &file, &own.write(&writing).unwrap().text);
    for (_, name, mass) in built.bodies() {
        if name.starts_with("foot") {
            near(mass.mass, 0.5, 1e-12);
        } else if name.starts_with("end") {
            near(mass.mass, 1000.0 * 8e-9, 1e-15);
        }
    }
    let wrong = |writing: Writing| codes(&own.write(&writing).unwrap_err()).join(" ");
    assert_eq!(wrong(steel().mass("feet", Mass::Total(1.0))), "unknown-part");
    assert_eq!(wrong(steel().mass("foot", Mass::Total(-1.0))), "invalid-argument");
    assert_eq!(wrong(Writing::new("own", "own.step", f64::NAN)), "invalid-argument");
    assert_eq!(wrong(Writing::new("end", "own.step", 1.0)), "invalid-argument");
    for file in ["/own.step", "../own.step", "a/../own.step", "own.stl", "C:/own.step", "a\\b.stp"]
    {
        assert_eq!(wrong(Writing::new("own", file, 1.0)), "invalid-argument", "{file}");
    }
}

#[test]
fn a_hinge_is_proposed_with_its_reason() {
    let own = assembly(&hinge().text());
    let found = own.propose();
    let [hinge] = found.proposals.as_slice() else { panic!("{found:?}") };
    assert_eq!((hinge.kind, hinge.confidence), (JointKind::Revolute, Confidence::High));
    assert_eq!(hinge.others, []);
    assert!(hinge.reason.contains("4.9 mm") && hinge.reason.contains("5 mm"), "{}", hinge.reason);
    // Both frames have one axis in the file.
    let axes = hinge.sides.each_ref().map(|side| {
        let own = own.bodies()[side.body].frame.then(&side.frame);
        (own.position, own.rotation.map(|row| row[2]))
    });
    for (place, z) in axes {
        near(place[0], 0.02, 1e-9);
        near(place[1], 0.02, 1e-9);
        near(z[2].abs(), 1.0, 1e-12);
    }
    assert!(found.notes.is_empty(), "{:?}", found.notes);
}

#[test]
fn a_slide_is_proposed_from_faces() {
    let own = assembly(&slider().text());
    let found = own.propose();
    let [slide] = found.proposals.as_slice() else { panic!("{found:?}") };
    assert_eq!((slide.kind, slide.confidence), (JointKind::Prismatic, Confidence::High));
    // It slides along x of the assembly, as the rail lies.
    let first = &slide.sides[0];
    let z = own.bodies()[first.body].frame.then(&first.frame).rotation.map(|row| row[2]);
    near(z[0].abs(), 1.0, 1e-9);
}

/// A pin in a hole with nothing at its ends.
#[test]
fn what_is_ambiguous_is_said() {
    let mut own = Drawing::new(false);
    let plate = Block::from_to([0.0, 0.0], [40.0, 40.0], 10.0).hole([20.0, 20.0], 5.0);
    let plate = own.part("plate", &plate);
    let base = Block::from_to([-9.0, -9.0], [9.0, 9.0], 2.0).stud([0.0, 0.0], &[(4.9, 40.0)]);
    let pin = own.part("pin", &base);
    let parts = [
        (plate, "plate", Place::at(0.0, 0.0, 0.0).into()),
        (pin, "pin", Place::at(20.0, 20.0, -20.0).into()),
    ];
    own.assembly("all", &parts);
    let found = assembly(&own.text()).propose();
    let [own] = found.proposals.as_slice() else { panic!("{found:?}") };
    assert_eq!(own.confidence, Confidence::Low);
    assert!(own.others.contains(&JointKind::Cylindrical), "{own:?}");
    assert!(own.reason.contains("may be"), "{}", own.reason);
}

#[test]
fn a_loose_pin_between_two_parts_is_said() {
    let mut own = Drawing::new(false);
    let plate = Block::from_to([0.0, 0.0], [40.0, 40.0], 10.0).hole([20.0, 20.0], 5.0);
    let plate = own.part("plate", &plate);
    let bolt = Block::from_to([-8.0, -8.0], [8.0, 8.0], 3.0);
    let bolt = own.part("bolt", &bolt.stud([0.0, 0.0], &[(4.9, 20.0), (8.0, 3.0)]));
    let parts = [
        (plate, "low", Place::at(0.0, 0.0, 0.0).into()),
        (plate, "high", Place::at(0.0, 0.0, 10.0).into()),
        (bolt, "bolt", Place::at(20.0, 20.0, -3.0).into()),
    ];
    own.assembly("all", &parts);
    let found = assembly(&own.text()).propose();
    assert!(codes(&found.notes).contains(&"ambiguous-joint"), "{found:?}");
}

/// Accepts all proposals of an assembly from a base.
fn accepted(own: &Assembly, text: &str, base: &str) -> String {
    let found = own.propose();
    let chosen: Vec<Chosen> = found.proposals.iter().map(Chosen::new).collect();
    own.accept(text, &chosen, Some(base)).unwrap_or_else(|errors| panic!("{errors:?}")).text
}

#[test]
fn a_joint_takes_the_place_of_the_seat() {
    let file = hinge().text();
    let own = assembly(&file);
    let text = written(&own).replace("wing_place = ", "% why?\n    wing_place = ");
    let found = own.propose();
    let hinge = Chosen::new(&found.proposals[0]).named("hinge");
    // The base must be known, as both only have their places.
    let errors = own.accept(&text, std::slice::from_ref(&hinge), None).unwrap_err();
    assert_eq!(codes(&errors), ["ambiguous-joint"]);
    let new = own.accept(&text, std::slice::from_ref(&hinge), Some("frame")).unwrap().text;
    assert!(new.contains("% why?\n    hinge = revolute(frame, wing, [0 0 1]"), "{new}");
    assert!(new.contains("frame_place = fixed(ground, frame"), "{new}");
    assert!(!new.contains("wing_place"), "{new}");
    compile("accepted", &file, &new);
    // Not twice, not with a name that is used, and not without the body.
    let again = own.accept(&new, std::slice::from_ref(&hinge), None).unwrap_err();
    assert_eq!(codes(&again), ["not-changeable"]);
    let taken = own.accept(&text, &[hinge.clone().named("wing")], Some("frame")).unwrap_err();
    assert_eq!(codes(&taken), ["invalid-name"]);
    let gone = own.accept(&text.replace("in 'wing'", "in 'wind'"), &[hinge], Some("frame"));
    assert_eq!(codes(&gone.unwrap_err()), ["not-changeable"]);
}

#[test]
fn the_same_file_changes_nothing() {
    for file in [hinge(), slider(), four_bar(), nested(false), nested(true)] {
        let own = assembly(&file.text());
        let base = own.bodies()[0].name.clone();
        let text = written(&own);
        for text in [accepted(&own, &text, &base), text] {
            let found = own.update(&text, &Updating::default()).unwrap();
            assert_eq!(found.changes, []);
            assert_eq!(found.text, text);
        }
    }
}

#[track_caller]
fn updated(own: &Assembly, text: &str) -> Updated {
    own.update(text, &Updating::default()).unwrap_or_else(|errors| panic!("{errors:?}\n{text}"))
}

#[test]
fn a_changed_file_keeps_what_the_user_wrote() {
    let own = assembly(&hinge().text());
    let text = accepted(&own, &written(&own), "frame")
        .replace("[0 0 1], ...", "[0 0 1], damping = {0.1, 'N*m*s/rad'}, ...  % Oiled.")
        .replace("  bodies\n", "  bodies\n    % What the joiner makes.\n")
        .replace("frame", "post")
        .replace("own.step#post", "own.step#frame")
        .replace("in 'post'", "in 'frame'");
    assert!(text.contains("Oiled"), "{text}");
    // The hole and the wing move by 10 mm, and the plate gets wider.
    let file = hinge_with(30.0, [30.0, 20.0], 5.0).text();
    let new = assembly(&file);
    let found = updated(&new, &text);
    for own in
        ["% What the joiner makes.", "damping = {0.1, 'N*m*s/rad'}", "% Oiled.", "post = mesh("]
    {
        assert!(found.text.contains(own), "{own}\n{}", found.text);
    }
    let shown: Vec<String> = found.changes.iter().map(ToString::to_string).collect();
    assert_eq!(shown.len(), 2, "{shown:?}");
    assert!(shown.iter().any(|own| own == "`wing` moved by 10 mm"), "{shown:?}");
    assert!(shown.iter().any(|own| own.starts_with("`post` has another shape")), "{shown:?}");
    let built = compile("changed", &file, &found.text);
    let plate = part(&new, "frame").mass_properties(7850.0).unwrap();
    same_mass(&mass(&built, "post"), &plate);
    // The joint is on the new hole, and all is up to date now.
    assert!(found.text.contains("on_parent = {[30 20"), "{found:?}");
    assert!(codes(&found.messages).contains(&"moved-feature"), "{found:?}");
    let again = updated(&new, &found.text);
    assert_eq!((again.changes.as_slice(), &again.text), ([].as_slice(), &found.text));
}

#[test]
fn an_own_mass_stays_with_a_warning() {
    let own = assembly(&hinge().text());
    let text = own.write(&steel().mass("frame", Mass::Total(3.0))).unwrap().text;
    let file = hinge_with(30.0, [20.0, 20.0], 5.0).text();
    let found = updated(&assembly(&file), &text);
    assert!(codes(&found.messages).contains(&"own-mass"), "{found:?}");
    near(mass(&compile("own-mass", &file, &found.text), "frame").mass, 3.0, 1e-12);
}

#[test]
fn an_own_place_stays_with_a_warning() {
    let own = assembly(&hinge().text());
    let text = written(&own);
    let place = "on_parent = {[20 20 -5], 'mm'}";
    assert!(text.contains(place), "{text}");
    let text = text.replace(place, "on_parent = {[20 20 -7], 'mm'}");
    let found = updated(&assembly(&hinge_with(30.0, [30.0, 20.0], 5.0).text()), &text);
    assert!(found.text.contains("[20 20 -7]"), "{}", found.text);
    assert!(codes(&found.messages).contains(&"own-place"), "{found:?}");
}

#[test]
fn a_joint_whose_feature_is_gone_is_said() {
    let own = assembly(&hinge().text());
    let text = accepted(&own, &written(&own), "frame");
    // The hole and the pin are far larger now.
    let found = updated(&assembly(&hinge_with(20.0, [20.0, 20.0], 8.0).text()), &text);
    assert!(codes(&found.messages).contains(&"no-feature"), "{found:?}");
    let joint = |text: &str| {
        let at = text.find("revolute(").unwrap();
        text[at..].split_once(';').unwrap().0.to_owned()
    };
    assert_eq!(joint(&found.text), joint(&text));
}

/// The table with some of its parts.
fn table(legs: usize, more: bool) -> String {
    let mut own = Drawing::new(false);
    let top = own.part("top", &Block::from_to([0.0, 0.0], [100.0, 60.0], 10.0));
    let leg = own.part("leg", &Block::from_to([0.0, 0.0], [10.0, 10.0], 80.0));
    let names = ["left", "right", "back"];
    let mut parts = vec![(top, "top", Place::at(0.0, 0.0, 80.0).into())];
    let places = [0.0, 40.0, 90.0].map(|x| Place::at(x, 0.0, 0.0).into());
    parts.extend((3 - legs..3).map(|k| (leg, names[k], places[k])));
    if more {
        let lamp = own.part("lamp", &Block::from_to([0.0, 0.0], [5.0, 5.0], 30.0));
        parts.push((lamp, "lamp", Place::at(50.0, 30.0, 90.0).into()));
    }
    own.assembly("table", &parts);
    own.text()
}

#[test]
fn parts_that_are_new_or_gone() {
    let own = assembly(&table(3, false));
    let names: Vec<String> = own.bodies().iter().map(|own| own.name.clone()).collect();
    let text = written(&own);
    let first = &names[1];
    assert!(text.contains(&format!("{first} = mesh('own.step#leg'")), "{text}");
    let sensor = format!("  sensors\n    tip = point({first});  % Watch it.\n  end\nend\n");
    let text = format!("{}{sensor}", text.strip_suffix("end\n").unwrap());
    compile("before", &table(3, false), &text);
    // The leg that was declared goes, so the next one is now.
    let file = table(2, true);
    let found = updated(&assembly(&file), &text);
    assert!(found.changes.contains(&Change::Added { body: "lamp".into() }), "{found:?}");
    let gone = Change::Removed { body: first.clone(), silenced: vec!["tip".into()] };
    assert!(found.changes.contains(&gone), "{:?}", found.changes);
    assert!(found.text.contains(&format!("{} = mesh('own.step#leg'", names[2])), "{}", found.text);
    assert!(found.text.contains(&format!("{} = copy({})", names[3], names[2])), "{}", found.text);
    assert!(
        found.text.contains(&format!("% tip = point({first});  % Watch it.")),
        "{}",
        found.text
    );
    assert!(codes(&found.messages).contains(&"no-joint"));
    let built = compile("after", &file, &found.text);
    near(mass(&built, &names[3]).mass, 7850.0 * 8e-6, 1e-12);
    near(mass(&built, "lamp").mass, 7850.0 * 7.5e-7, 1e-12);
    let again = updated(&assembly(&file), &found.text);
    assert_eq!((again.changes.as_slice(), &again.text), ([].as_slice(), &found.text));
}

#[test]
fn a_density_is_never_guessed() {
    let text = written(&assembly(&table(3, false)));
    let text = text.replace("@(density)", "");
    let new = assembly(&table(3, true));
    let errors = new.update(&text, &Updating::default()).unwrap_err();
    assert_eq!(codes(&errors), ["unknown-density"]);
    let given = Updating { density: Some(500.0), ..Updating::default() };
    let found = new.update(&text, &given).unwrap();
    assert!(found.text.contains("lamp = mesh('own.step#lamp', density = {500, 'kg/m^3'})"));
}

#[test]
fn another_name_of_a_part_or_a_file() {
    let own = assembly(&hinge().text());
    let text = accepted(&own, &written(&own), "frame");
    let file = hinge().text().replace("'wing'", "'leaf'");
    let new = assembly(&file);
    let found = updated(&new, &text);
    let paths = ["wing".to_owned(), "leaf".to_owned()];
    assert_eq!(found.changes, [Change::Renamed { body: "wing".into(), paths }]);
    assert!(found.text.contains("wing = mesh('own.step#leaf'"), "{}", found.text);
    compile("renamed", &file, &found.text);
    let other = Updating { file: Some("cad/new.stp".into()), ..Updating::default() };
    let found = new.update(&found.text, &other).unwrap();
    assert!(found.text.contains("wing = mesh('cad/new.stp#leaf'"), "{}", found.text);
    assert!(!found.text.contains("own.step"), "{}", found.text);
}

/// Something that was between two others is gone, and what hung on it falls
/// back to its place in the file.
#[test]
fn what_hung_on_a_part_that_is_gone_keeps_its_place() {
    let own = assembly(&four_bar().text());
    let text = accepted(&own, &written(&own), "base");
    let file = four_bar_with(false).text();
    let new = assembly(&file);
    assert_eq!(new.bodies().len(), 3);
    let found = updated(&new, &text);
    assert!(
        found
            .changes
            .iter()
            .any(|own| matches!(own, Change::Removed { body, .. } if body == "crank")),
        "{found:?}"
    );
    compile("fallen", &file, &found.text);
    let again = updated(&new, &found.text);
    assert_eq!((again.changes.as_slice(), &again.text), ([].as_slice(), &found.text));
}

/// Numbers from a generator of the kind xorshift.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % u64::try_from(sides).unwrap()).unwrap()
    }
}

/// Texts that someone damaged end with an answer or an error. What comes out
/// is a text again, and a second time changes nothing. `RUSTSCAPE_ROUNDS` asks
/// for more rounds.
#[test]
fn damaged_texts_do_no_harm() {
    let rounds = std::env::var("RUSTSCAPE_ROUNDS").ok().and_then(|own| own.parse().ok());
    let rounds = rounds.unwrap_or(400);
    let seed = std::env::var("RUSTSCAPE_SEED").ok().and_then(|own| own.parse().ok());
    let mut dice = Dice(seed.unwrap_or(0x9e37_79b9_7f4a_7c15));
    let all = [hinge(), four_bar(), nested(false)].map(|own| assembly(&own.text()));
    let news = [hinge_with(30.0, [30.0, 20.0], 5.0), four_bar(), nested(true)];
    let news = news.map(|own| assembly(&own.text()));
    let texts: Vec<String> = all
        .iter()
        .flat_map(|own| {
            let text = written(own);
            [accepted(own, &text, &own.bodies()[0].name), text]
        })
        .collect();
    let mut good = 0;
    for _ in 0..rounds {
        let which = dice.roll(texts.len());
        let mut text = texts[which].clone();
        for _ in 0..=dice.roll(3) {
            let lines: Vec<&str> = text.split_inclusive('\n').collect();
            let (a, b) = (dice.roll(lines.len()), dice.roll(lines.len()));
            let mut lines: Vec<String> = lines.into_iter().map(str::to_owned).collect();
            match dice.roll(7) {
                0 => drop(lines.remove(a)),
                1 => lines.insert(b, lines[a].clone()),
                2 => lines.swap(a, b),
                3 => {
                    let at = dice.roll(lines[a].len());
                    let more = [" ", "'", "(", ")", "[", "0", "-", "%", "@(", ",", ";", "\r", "é"];
                    lines[a].insert_str(at, more[dice.roll(more.len())]);
                }
                4 => {
                    let at = dice.roll(lines[a].len());
                    if lines[a].is_char_boundary(at) && lines[a].is_char_boundary(at + 1) {
                        lines[a].remove(at);
                    }
                }
                5 => lines[a] = lines[a].replace(['1', '5'], "2"),
                _ => {
                    let words = ["wing", "frame", "crank", "base", "copy", "fixed", "ground"];
                    let [from, to] = [0; 2].map(|_: i32| words[dice.roll(words.len())]);
                    lines[a] = lines[a].replace(from, to);
                }
            }
            text = lines.concat();
        }
        for own in [&all[which / 2], &news[which / 2]] {
            let proposals = own.propose().proposals;
            if let Some(first) = proposals.first() {
                let base = own.bodies()[first.sides[0].body].name.clone();
                let _ = own.accept(&text, &[Chosen::new(first)], Some(&base));
                let _ = own.accept(&text, &[Chosen::new(first)], None);
            }
            let Ok(found) = own.update(&text, &Updating::default()) else { continue };
            good += 1;
            let again = own.update(&found.text, &Updating::default());
            let again = again.unwrap_or_else(|errors| {
                panic!("{errors:?}\n--- from\n{text}\n--- to\n{}", found.text)
            });
            assert_eq!(again.text, found.text, "--- from\n{text}");
            assert_eq!(again.changes, [], "--- from\n{text}\n--- to\n{}", found.text);
        }
    }
    assert!(good > rounds / 4, "{good} of {rounds}");
}

/// A damaged STEP file gives an error or a text that compiles with masses
/// above zero.
#[test]
fn damaged_files_give_no_wrong_text() {
    let rounds = std::env::var("RUSTSCAPE_ROUNDS").ok().and_then(|own| own.parse().ok());
    let rounds: usize = rounds.unwrap_or(150);
    let seed = std::env::var("RUSTSCAPE_SEED").ok().and_then(|own| own.parse().ok());
    let mut dice = Dice(seed.unwrap_or(0x2545_f491_4f6c_dd1d));
    let files = [hinge(), slider(), four_bar(), nested(false)].map(|own| own.text());
    let texts = files.each_ref().map(|own| written(&assembly(own)));
    let mut good = 0;
    for _ in 0..rounds {
        let which = dice.roll(files.len());
        let mut file = files[which].clone();
        for _ in 0..=dice.roll(2) {
            let digits: Vec<usize> =
                file.match_indices(|c: char| c.is_ascii_digit()).map(|own| own.0).collect();
            let at = digits[dice.roll(digits.len())];
            let new = ["0", "1", "3", "7", "9", "", "00", "E5", "-", ".", "'"][dice.roll(11)];
            file.replace_range(at..=at, new);
        }
        let Ok(own) = Model::read("own.step", file.as_bytes()).and_then(Assembly::new) else {
            continue;
        };
        drop(own.propose());
        drop(own.update(&texts[which], &Updating::default()));
        let Ok(found) = own.write(&steel()) else { continue };
        good += 1;
        let built = try_compile("damaged", &file, &found.text);
        let built = built.unwrap_or_else(|errors| panic!("{errors:?}\n{}\n{file}", found.text));
        for body in own.bodies() {
            let mass = mass(&built, &body.name);
            let part = own.model().parts()[body.part].mass_properties(7850.0).unwrap();
            same_mass(&mass, &part);
            assert!(mass.mass > 0.0);
        }
        assert_eq!(updated(&own, &found.text).text, found.text);
    }
    assert!(good > rounds / 20, "{good} of {rounds}");
}

/// Boxes that change at random: sizes, places, names, and which of them are
/// used. After each update, the text has the bodies of the file with its
/// masses.
#[test]
fn many_changes_in_a_row_keep_the_masses_right() {
    #[derive(Clone)]
    struct Use {
        shape: usize,
        name: usize,
        place: [f64; 4],
    }
    let rounds = std::env::var("RUSTSCAPE_ROUNDS").ok().and_then(|own| own.parse().ok());
    let rounds: usize = rounds.unwrap_or(40);
    let seed = std::env::var("RUSTSCAPE_SEED").ok().and_then(|own| own.parse().ok());
    let mut dice = Dice(seed.unwrap_or(0x5851_f42d_4c95_7f2d));
    let number =
        |dice: &mut Dice, sides: usize| f64::from(u32::try_from(dice.roll(sides)).unwrap());
    let read = |shapes: &[[f64; 3]], uses: &[Use]| {
        let mut own = Drawing::new(false);
        let ids: Vec<_> = shapes
            .iter()
            .enumerate()
            // Two of the parts have one name.
            .map(|(k, [a, b, c])| {
                let shape = Block::from_to([0.0, 0.0], [*a, *b], *c);
                own.part(["box", "beam", "box"][k], &shape)
            })
            .collect();
        let parts: Vec<_> = uses
            .iter()
            .map(|own| {
                let [x, y, z, turn] = own.place;
                let name = ["left", "right", "top", "low"][own.name];
                (ids[own.shape], name, How::from(Place::turned(x, y, z, turn)))
            })
            .collect();
        own.assembly("all", &parts);
        own.text()
    };
    for _ in 0..rounds {
        let new = |dice: &mut Dice| Use {
            shape: dice.roll(3),
            name: dice.roll(4),
            place: std::array::from_fn(|_| number(dice, 100)),
        };
        let size = |dice: &mut Dice| std::array::from_fn(|_| 1.0 + number(dice, 30));
        let mut shapes: Vec<[f64; 3]> = (0..3).map(|_| size(&mut dice)).collect();
        let mut uses: Vec<Use> = (0..=dice.roll(6)).map(|_| new(&mut dice)).collect();
        let mut text = written(&assembly(&read(&shapes, &uses)));
        for _ in 0..4 {
            for _ in 0..=dice.roll(3) {
                let at = dice.roll(uses.len());
                match dice.roll(6) {
                    0 => uses.push(new(&mut dice)),
                    1 if uses.len() > 1 => drop(uses.remove(at)),
                    2 => uses[at].place = new(&mut dice).place,
                    3 => uses[at].name = dice.roll(4),
                    4 => uses[at].shape = dice.roll(3),
                    _ => shapes[dice.roll(3)] = size(&mut dice),
                }
            }
            let file = read(&shapes, &uses);
            let own = assembly(&file);
            let found = updated(&own, &text);
            let built = compile("changes", &file, &found.text);
            let sorted = |own: &mut dyn Iterator<Item = f64>| {
                let mut own: Vec<f64> = own.filter(|x| *x > 0.0).collect();
                own.sort_by(f64::total_cmp);
                own
            };
            let has = sorted(&mut built.bodies().map(|own| own.2.mass));
            let parts = own.model().parts();
            let wanted = sorted(
                &mut own
                    .bodies()
                    .iter()
                    .map(|own| parts[own.part].mass_properties(7850.0).unwrap().mass),
            );
            assert_eq!(has.len(), wanted.len(), "{}\n{}", text, found.text);
            for (a, b) in has.iter().zip(&wanted) {
                near(*a, *b, 1e-9 * b);
            }
            // Each body is at its place in the file.
            for body in own.bodies() {
                let [x, y, z] = body.frame.position.map(|x| (x * 1e3).round() + 0.0);
                assert!(found.text.contains(&format!(" at [{x} {y} {z} ")), "{}", found.text);
            }
            assert_eq!(updated(&own, &found.text).text, found.text);
            text = found.text;
        }
    }
}
