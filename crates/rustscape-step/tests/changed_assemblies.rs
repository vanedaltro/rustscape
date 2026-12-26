//! Changed files, and joints for texts that someone changed by hand: what the
//! user wrote must stay, and no mass may become another one unsaid.

#[path = "common/built.rs"]
mod built;
#[path = "common/drawing.rs"]
#[allow(dead_code)]
mod drawing;

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use built::{compile, mass};
use drawing::{Block, Drawing, How, Id, Place, hinge};
use rustscape_multibody::MassProperties;
use rustscape_step::{Assembly, Change, Chosen, Mass, Model, Updated, Updating, Writing};

fn assembly(text: &str) -> Assembly {
    Assembly::new(Model::read("own.step", text.as_bytes()).unwrap()).unwrap()
}

fn steel() -> Writing {
    Writing::new("own", "own.step", 7850.0)
}

fn written(file: &str) -> String {
    assembly(file).write(&steel()).unwrap().text
}

#[track_caller]
fn updated(file: &str, text: &str) -> Updated {
    let own = assembly(file);
    let found = own.update(text, &Updating::default());
    let found = found.unwrap_or_else(|errors| panic!("{errors:?}\n{text}"));
    // A second time changes nothing.
    let again = own.update(&found.text, &Updating::default()).unwrap();
    assert_eq!((again.text.as_str(), again.changes.len()), (found.text.as_str(), 0));
    found
}

fn has(own: &Updated, code: &str) -> bool {
    own.messages.iter().any(|own| own.code.as_deref() == Some(code))
}

#[track_caller]
fn changed(text: &str, from: &str, to: &str) -> String {
    assert!(text.contains(from), "{from}\n{text}");
    text.replace(from, to)
}

/// A plate with some of the bolts `a`, `b` and `c`, which are cubes of 1 cm^3
/// if they are 10 mm long.
fn bolts(long: f64, names: &[&str]) -> String {
    let mut own = Drawing::new(false);
    let plate = own.part("plate", &Block::from_to([0.0, 0.0], [300.0, 60.0], 10.0));
    let bolt = own.part("bolt", &Block::from_to([0.0, 0.0], [long, 10.0], 10.0));
    let mut parts: Vec<(Id, &str, How)> = vec![(plate, "plate", Place::at(0.0, 0.0, 0.0).into())];
    for (name, x) in [("a", 0.0), ("b", 40.0), ("c", 80.0)] {
        if names.contains(&name) {
            parts.push((bolt, name, Place::at(x, 0.0, 10.0).into()));
        }
    }
    own.assembly("all", &parts);
    own.text()
}

#[track_caller]
fn weighs(file: &str, text: &str, expected: &[(&str, f64)]) {
    let built = compile("weighs", file, text);
    for (name, wanted) in expected {
        let found = mass(&built, name).mass;
        assert!((found - wanted).abs() < 1e-9 * wanted, "{name}: {found} for {wanted}\n{text}");
    }
}

const BOLT: &str = "mesh('own.step#bolt', density = density)";
const LIGHT: &str = "mesh('own.step#bolt', density = {2700, 'kg/m^3'})";

#[test]
fn a_copy_keeps_the_density_of_what_is_gone() {
    // The copy is of aluminium, and another bolt is of steel.
    let text = changed(&written(&bolts(10.0, &["a", "b", "c"])), BOLT, LIGHT);
    let text = changed(&text, "c = copy(a)", &format!("c = {BOLT}"));
    let file = bolts(10.0, &["b", "c"]);
    let found = updated(&file, &text);
    weighs(&file, &found.text, &[("b", 2.7e-3), ("c", 7.85e-3)]);
}

#[test]
fn a_copy_of_a_body_of_the_user_stays_one() {
    let text = written(&bolts(10.0, &["a", "b", "c"]));
    let mine = "mine = block({1, 'g'}, {[10 10 10], 'mm'});\n    b = copy(mine)";
    let text = changed(&text, "b = copy(a)", mine);
    let text = changed(&text, "  joints\n", "  joints\n    lies = fixed(ground, mine);\n");
    let file = bolts(20.0, &["a", "b", "c"]);
    let found = updated(&file, &text);
    weighs(&file, &found.text, &[("a", 15.7e-3), ("b", 1e-3), ("c", 15.7e-3)]);
    assert!(has(&found, "own-mass"), "{found:?}");
    // The shape is known from now on, so this is said only when it changes.
    let same = assembly(&file).update(&found.text, &Updating::default()).unwrap();
    assert!(!has(&same, "own-mass"), "{same:?}");
}

#[test]
fn masses_for_parts_that_are_not_new_are_not_lost_without_a_message() {
    let text = written(&bolts(10.0, &["a", "b"]));
    let same = assembly(&bolts(10.0, &["a", "b"]));
    let masses = BTreeMap::from([("bolt".to_owned(), Mass::Total(2.0))]);
    let more = Updating { masses, ..Updating::default() };
    let found = same.update(&text, &more).unwrap();
    assert_eq!(found.text, text);
    assert!(has(&found, "unused-mass"), "{found:?}");
    let more = Updating { density: Some(1.0), ..Updating::default() };
    assert!(has(&same.update(&text, &more).unwrap(), "unused-mass"));
    assert!(!has(&same.update(&text, &Updating::default()).unwrap(), "unused-mass"));

    // Another use of a part has the mass of the first one.
    let masses = BTreeMap::from([("bolt".to_owned(), Mass::Total(2.0))]);
    let more = Updating { masses, ..Updating::default() };
    let found = assembly(&bolts(10.0, &["a", "b", "c"])).update(&text, &more).unwrap();
    assert!(has(&found, "unused-mass"), "{found:?}");
}

#[test]
fn a_part_has_one_mass_whatever_it_is_called() {
    let own = assembly(&bolts(10.0, &["a"]));
    let place = own.model().find(Some("bolt")).unwrap();
    let number = format!("#{}", place + 1);
    assert_eq!(own.model().find(Some(&number)).ok(), Some(place));
    let twice = steel().mass("bolt", Mass::Total(1.0)).mass(&number, Mass::Total(2.0));
    let errors = own.write(&twice).unwrap_err();
    assert!(errors[0].message.contains("two masses"), "{errors:?}");
}

#[test]
fn a_mass_by_hand_goes_to_new_uses_and_to_copies_with_a_warning() {
    let given = MassProperties::principal(2.0, [0.1, 0.2, 0.25]);
    let own = assembly(&bolts(10.0, &["a", "b"]));
    let text = own.write(&steel().mass("bolt", Mass::Given(given))).unwrap().text;
    let file = bolts(10.0, &["a", "b", "c"]);
    weighs(&file, &updated(&file, &text).text, &[("a", 2.0), ("b", 2.0), ("c", 2.0)]);
    // What was declared is gone, and the copy has another shape.
    let file = bolts(20.0, &["b"]);
    let found = updated(&file, &text);
    weighs(&file, &found.text, &[("b", 2.0)]);
    assert!(has(&found, "own-mass"), "{found:?}");
}

#[test]
fn an_own_copy_of_a_body_that_is_gone() {
    let text = written(&bolts(10.0, &["a", "b"]));
    let text = changed(&text, "    b = copy(a)", "    spare = copy(a);\n    b = copy(a)");
    let text = changed(&text, "  joints\n", "  joints\n    lies = fixed(plate, spare);\n");
    let file = bolts(10.0, &["b"]);
    let found = updated(&file, &text);
    weighs(&file, &found.text, &[("b", 7.85e-3), ("spare", 7.85e-3)]);
    // Without any other one, it becomes a comment with its joint.
    let text = changed(&text, "copy(a);  % @(in 'b'", &format!("{BOLT};  % @(in 'b'"));
    let found = updated(&file, &text);
    let gone = |own: &Change| matches!(own, Change::Removed { silenced, .. } if *silenced == ["spare", "lies"]);
    assert!(found.changes.iter().any(gone), "{:?}", found.changes);
    compile("no-spare", &file, &found.text);
}

/// A joint of the user in place of `fixed`, with the mark still behind it.
#[test]
fn a_joint_of_the_user_is_not_replaced() {
    let file = hinge().text();
    let own = assembly(&file);
    let mine = "wing_place = revolute(ground, wing, [0 0 1], damping = {3, 'N*m*s/rad'},";
    let text = changed(&written(&file), "wing_place = fixed(ground, wing,", mine);
    let found = own.propose();
    let new = own.accept(&text, &[Chosen::new(&found.proposals[0])], Some("frame")).unwrap();
    assert!(new.text.contains(mine), "{}", new.text);
    // It has a joint, so no message says that it waits for one.
    let waits = new.messages.iter().any(|own| own.message.contains("`wing`"));
    assert!(!waits, "{:?}", new.messages);
}

#[test]
fn words_and_joints_of_the_user_stay_when_a_part_is_gone() {
    let text = written(&bolts(10.0, &["a", "b", "c"]));
    let file = bolts(10.0, &["a", "b"]);
    let line = text.lines().find(|own| own.contains("c_place")).unwrap();
    for mine in [
        line.replace("% @(", "% Glued by hand. @("),
        line.replace("fixed(ground", "fixed(plate"),
        line.replace("fixed(ground, c", "revolute(ground, c, [0 0 1]"),
        line.replace("[80 0 10]", "[80 0 12]"),
    ] {
        let found = updated(&file, &text.replace(line, &mine));
        assert!(found.text.contains(&format!("    % {}", mine.trim())), "{mine}\n{}", found.text);
        compile("words", &file, &found.text);
    }
    assert!(!updated(&file, &text).text.contains("c_place"));
}

/// Parts can have names that are also kinds of items or settings.
#[test]
fn a_name_that_is_a_word_too() {
    let make = |all: &[&str]| {
        let mut own = Drawing::new(false);
        let plate = own.part("plate", &Block::from_to([0.0, 0.0], [30.0, 60.0], 10.0));
        let heights = [0.0, 50.0, 90.0, 190.0];
        let parts: Vec<(Id, &str, How)> = all
            .iter()
            .zip(heights)
            .map(|(name, z)| (plate, *name, Place::at(0.0, 0.0, z).into()))
            .collect();
        own.assembly("all", &parts);
        own.text()
    };
    let text = written(&make(&["plate", "lid", "rod", "damping"]));
    let joint = "lid_place = revolute(ground, lid, [0 0 1], damping = {1, 'N*m*s/rad'}";
    let text = changed(&text, "lid_place = fixed(ground, lid", joint);
    let tie = "    tie = rod(plate, lid, {50, 'mm'});\n";
    let text = format!("{}  constraints\n{tie}  end\nend\n", text.strip_suffix("end\n").unwrap());
    let file = make(&["plate", "lid"]);
    let found = updated(&file, &text);
    assert!(found.text.contains(tie), "{}", found.text);
    assert!(found.text.contains(&format!("    {joint}")), "{}", found.text);
    compile("words-too", &file, &found.text);
}

/// Shapes for contact name parts too.
#[test]
fn all_references_follow_the_file() {
    let text = written(&bolts(10.0, &["a", "b"]));
    let touch = "    hit = touch(ground, a, first_shape = plane(), second_shape = \
                 mesh('own.step#bolt'));\n";
    let text = format!("{}  contacts\n{touch}  end\nend\n", text.strip_suffix("end\n").unwrap());
    let file = bolts(10.0, &["a", "b"]).replace("'bolt'", "'screw'");
    let found = updated(&file, &text);
    assert!(!found.text.contains("#bolt"), "{}", found.text);
    compile("references", &file, &found.text);
    let other = Updating { file: Some("cad/new.step".into()), ..Updating::default() };
    let found = assembly(&file).update(&found.text, &other).unwrap();
    assert!(!found.text.contains("own.step"), "{}", found.text);
    // What is not there any more is said.
    let text = changed(&text, "mesh('own.step#bolt'));", "mesh('own.step#nail'));");
    assert!(has(&updated(&file, &text), "unknown-part"));
}

/// Another part beside the assembly gives all names in it one more in front.
#[test]
fn a_part_beside_the_assembly_changes_no_pairs() {
    let make = |x: f64, beside: bool| {
        let mut own = Drawing::new(false);
        if beside {
            own.part("tool", &Block::from_to([0.0, 0.0], [5.0, 5.0], 5.0));
        }
        let arm = own.part("arm", &Block::from_to([0.0, 0.0], [x, 10.0], 10.0));
        let foot = own.part("foot", &Block::from_to([0.0, 0.0], [90.0, 70.0], 10.0));
        let parts = [
            (foot, "foot", Place::at(0.0, 0.0, 1.0).into()),
            (arm, "arm", Place::at(x, 0.0, 11.0).into()),
        ];
        own.assembly("all", &parts);
        own.text()
    };
    let text = changed(&written(&make(20.0, false)), "#arm', density = density", "#arm', mass = 3");
    let text = changed(&text, "mass = 3", "mass = {3, 'kg'}");
    let file = make(30.0, true);
    let found = updated(&file, &text);
    weighs(&file, &found.text, &[("arm", 3.0)]);
    // And back again.
    let file = make(20.0, false);
    weighs(&file, &updated(&file, &found.text).text, &[("arm", 3.0)]);
}

#[test]
fn parts_of_two_files_are_not_mixed_up() {
    let text = written(&bolts(10.0, &["a", "b"]));
    let text = changed(&text, "own.step#plate", "other.step#plate");
    let errors = assembly(&bolts(10.0, &["a"])).update(&text, &Updating::default()).unwrap_err();
    assert_eq!(errors[0].code.as_deref(), Some("not-changeable"));
    assert!(errors[0].message.contains("other.step"), "{errors:?}");
}

/// A thousand parts with new names and places are not a matter of minutes.
#[test]
fn large_assemblies_are_updated_in_time() {
    let make = |letter: char, y: f64| {
        let mut own = Drawing::new(false);
        let bolt = own.part("bolt", &Block::from_to([0.0, 0.0], [3.0, 10.0], 10.0));
        let names: Vec<String> = (0..1000).map(|k| format!("{letter}{k}")).collect();
        let place = |k: usize| Place::at(4.0 * f64::from(u32::try_from(k).unwrap()), y, 0.0);
        let parts: Vec<(Id, &str, How)> = names
            .iter()
            .enumerate()
            .map(|(k, own)| (bolt, own.as_str(), place(k).into()))
            .collect();
        own.assembly("all", &parts);
        own.text()
    };
    let text = written(&make('n', 0.0));
    let start = Instant::now();
    let found = updated(&make('q', 7.0), &text);
    assert_eq!(found.changes.len(), 2000);
    assert!(start.elapsed() < Duration::from_secs(20), "{:?}", start.elapsed());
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

    fn number(&mut self, sides: usize) -> f64 {
        f64::from(u32::try_from(self.roll(sides)).unwrap())
    }
}

/// The density of each body, by its name: its mass, and the volume of the part
/// that the file has where the mark of the body says.
fn densities(file: &str, text: &str) -> BTreeMap<String, f64> {
    let own = assembly(file);
    let built = compile("densities", file, text);
    let mut found = BTreeMap::new();
    // Parts that nothing uses are at zero, perhaps several with one name.
    for body in own.bodies().iter().filter(|own| own.frame.position != [0.0; 3]) {
        let [x, y, z] = body.frame.position.map(|x| (x * 1e3).round() + 0.0);
        let mark = format!("@(in '{}' at [{x} {y} {z} ", body.path);
        // Bodies that were changed by hand and are gone stay as comments.
        let there = |own: &&str| own.contains(&mark) && !own.trim_start().starts_with('%');
        let mut lines = text.lines().filter(there);
        let line = lines.next().unwrap_or_else(|| panic!("{mark}\n{text}"));
        assert!(lines.next().is_none(), "{mark}\n{text}");
        let name = line.split_whitespace().next().unwrap();
        let volume = own.model().parts()[body.part].mass_properties(1.0).unwrap().mass;
        found.insert(name.to_owned(), mass(&built, name).mass / volume);
    }
    found
}

/// The part, the name and the place of a use.
type Use = (usize, usize, [f64; 3]);

/// While the file changes at random and the user gives bodies densities of
/// their own, no body that is still there gets another density.
/// `RUSTSCAPE_ROUNDS` asks for more rounds.
#[test]
fn no_body_changes_its_density() {
    let rounds = std::env::var("RUSTSCAPE_ROUNDS").ok().and_then(|own| own.parse().ok());
    let rounds: usize = rounds.unwrap_or(40);
    let seed = std::env::var("RUSTSCAPE_SEED").ok().and_then(|own| own.parse().ok());
    let mut dice = Dice(seed.unwrap_or(0x1d87_2b41_9c6e_f035));
    let read = |sizes: &[[f64; 3]], uses: &[Use]| {
        let mut own = Drawing::new(false);
        let ids: Vec<Id> = sizes
            .iter()
            .zip(["box", "beam", "box"])
            .map(|([a, b, c], name)| own.part(name, &Block::from_to([0.0, 0.0], [*a, *b], *c)))
            .collect();
        let parts: Vec<(Id, &str, How)> = uses
            .iter()
            .map(|(part, name, [x, y, z])| {
                (ids[*part], ["left", "right", "top"][*name], Place::at(*x, *y, *z).into())
            })
            .collect();
        own.assembly("all", &parts);
        own.text()
    };
    for _ in 0..rounds {
        let place = |dice: &mut Dice| std::array::from_fn(|_| 1.0 + dice.number(1000));
        let new = |dice: &mut Dice| (dice.roll(3), dice.roll(3), place(dice));
        let size = |dice: &mut Dice| std::array::from_fn(|_| 1.0 + dice.number(30));
        let mut sizes: Vec<[f64; 3]> = (0..3).map(|_| size(&mut dice)).collect();
        // Two at least, since the only use of a part is no assembly.
        let mut uses: Vec<Use> = (0..2 + dice.roll(6)).map(|_| new(&mut dice)).collect();
        let mut file = read(&sizes, &uses);
        let mut text = written(&file);
        for _ in 0..4 {
            // A body with a density of its own.
            let is_body = |own: &&str| own.contains("@(in ") && !own.trim_start().starts_with('%');
            let lines: Vec<&str> = text.lines().filter(is_body).collect();
            let line = lines[dice.roll(lines.len())];
            let (head, tail) = line.split_once(';').unwrap();
            let (name, value) = head.split_once(" = ").unwrap();
            let source = value.strip_prefix("copy(").map(|own| own.trim_end_matches(')'));
            let value = source.map_or(value, |source| {
                let start = format!("    {source} = ");
                let own = lines.iter().find_map(|own| own.strip_prefix(start.as_str())).unwrap();
                own.split_once(';').unwrap().0
            });
            let (mesh, _) = value.split_once(", density").unwrap();
            let own = 1000.0 + dice.number(9000);
            let new_line = format!("{name} = {mesh}, density = {{{own}, 'kg/m^3'}});{tail}");
            text = text.replace(line, &new_line);

            let before = densities(&file, &text);
            for _ in 0..=dice.roll(3) {
                let at = dice.roll(uses.len());
                match dice.roll(6) {
                    0 => uses.push(new(&mut dice)),
                    1 if uses.len() > 2 => drop(uses.remove(at)),
                    2 => uses[at].2 = place(&mut dice),
                    3 => uses[at].1 = dice.roll(3),
                    4 => uses[at].0 = dice.roll(3),
                    _ => sizes[dice.roll(3)] = size(&mut dice),
                }
            }
            file = read(&sizes, &uses);
            let found = updated(&file, &text);
            let now = densities(&file, &found.text);
            assert_eq!(now.len(), uses.len());
            let new: Vec<&String> = found
                .changes
                .iter()
                .filter_map(|own| if let Change::Added { body } = own { Some(body) } else { None })
                .collect();
            for (name, density) in &now {
                if new.contains(&name) {
                    continue;
                }
                let old = before[name];
                assert!(
                    (density - old).abs() < 1e-6 * old,
                    "{name}: {density} for {old}\n--- from\n{text}\n--- to\n{}",
                    found.text
                );
            }
            text = found.text;
        }
    }
}
