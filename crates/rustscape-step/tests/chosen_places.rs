//! What a program with a window needs: files in memory, what is at a place of
//! a part, and joints on places that somebody chose.

mod common;
#[path = "common/drawing.rs"]
#[allow(dead_code)]
mod drawing;

use std::sync::Arc;

use common::{all_near, coded, near};
use drawing::{clock, hinge, hinge_with};
use rustscape_ir::Diagnostic;
use rustscape_lang::model::Project;
use rustscape_multibody::Files;
use rustscape_step::{
    Assembly, Chosen, Feature, FeatureKind, JointKind, Model, Spot, Updating, Vocabulary, Writing,
};

fn assembly(text: &str) -> Assembly {
    Assembly::new(Model::read("own.step", text.as_bytes()).unwrap()).unwrap()
}

/// Compiles a text with files that only the memory has.
fn check(words: &Arc<Vocabulary>, path: &str, text: &str) -> Result<(), Vec<Diagnostic>> {
    let project = Project::new().mechanics(words.clone()).source(path, text);
    let name = path.trim_end_matches(".scape").replace('/', ".");
    project.model(&name, &[]).map(drop)
}

fn kinds(all: &[Spot]) -> Vec<FeatureKind> {
    all.iter().map(|own| own.feature.kind).collect()
}

fn of_kind(all: &[Spot], kind: FeatureKind) -> &Spot {
    all.iter().find(|own| own.feature.kind == kind).unwrap()
}

/// The checks of the model editor open these files. Set `UPDATE_STEP` to write
/// them anew.
#[test]
fn the_files_of_the_editor_are_up_to_date() {
    let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../editor/check/files");
    for (name, changed) in [("clock.step", false), ("clock_new.step", true)] {
        let (path, own) = (format!("{folder}/{name}"), clock(changed).text());
        if std::env::var_os("UPDATE_STEP").is_some() {
            std::fs::write(&path, &own).unwrap();
        }
        assert!(std::fs::read_to_string(path).unwrap() == own, "{name} is another one");
    }
}

#[test]
fn texts_name_files_in_memory() {
    let file = hinge().text();
    let text = assembly(&file).write(&Writing::new("own", "cad/own.step", 7850.0)).unwrap().text;
    let mut files = Files::new();
    let words = Arc::new(Vocabulary::with_files(files.clone()));
    let missing = check(&words, "own.scape", &text).unwrap_err();
    assert_eq!(missing[0].code.as_deref(), Some("unreadable-file"));
    assert!(missing[0].message.contains("no file `cad/own.step`"), "{}", missing[0]);

    files.insert("cad/own.step", file.into_bytes());
    words.set_files(files.clone());
    check(&words, "own.scape", &text).unwrap();
    // Paths begin in the folder of the text, as on a disk.
    assert!(check(&words, "robots/own.scape", &text).is_err());
    let content = files.read("cad/own.step".as_ref()).unwrap();
    files.insert("robots/cad/own.step", content);
    words.set_files(files);
    check(&words, "robots/own.scape", &text).unwrap();
}

/// The corner of a cube of 1 m with its data in another file.
#[test]
fn a_mesh_in_memory_can_have_parts() {
    let obj = "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nf 1 3 2\nf 1 2 4\nf 2 3 4\nf 1 4 3\n";
    let mut bytes = Vec::new();
    for x in [0.0_f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0] {
        bytes.extend(x.to_le_bytes());
    }
    bytes.extend([0, 2, 1, 0, 1, 3, 1, 2, 3, 0, 3, 2]);
    let gltf = r#"{"asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}, "indices": 1}]}],
        "buffers": [{"uri": "corner.bin", "byteLength": 60}],
        "bufferViews": [{"buffer": 0, "byteOffset": 0, "byteLength": 48},
            {"buffer": 0, "byteOffset": 48, "byteLength": 12}],
        "accessors": [
            {"bufferView": 0, "componentType": 5126, "count": 4, "type": "VEC3",
             "min": [0, 0, 0], "max": [1, 1, 1]},
            {"bufferView": 1, "componentType": 5121, "count": 12, "type": "SCALAR"}]}"#;
    let text = |file: &str| {
        format!(
            "mechanism own\nbodies\na = mesh('{file}', density = {{1, 'kg/m^3'}});\nend\njoints\n\
             j = revolute(ground, a, [0 0 1]);\nend\nend\n"
        )
    };
    let mut files = Files::new();
    files.insert("corner.obj", obj.as_bytes());
    files.insert("corner.gltf", gltf.as_bytes());
    let words = Arc::new(Vocabulary::with_files(files.clone()));
    check(&words, "own.scape", &text("corner.obj")).unwrap();
    let missing = check(&words, "own.scape", &text("corner.gltf")).unwrap_err();
    assert!(missing[0].message.contains("corner.bin"), "{}", missing[0]);
    files.insert("corner.bin", bytes);
    words.set_files(files);
    check(&words, "own.scape", &text("corner.gltf")).unwrap();
    // Nothing leads to the disk.
    let own = concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml");
    assert!(check(&words, "own.scape", &text(own)).is_err());
}

#[test]
fn a_place_has_features_that_are_found_again() {
    let own = assembly(&hinge().text());
    let frame = &own.model().parts()[own.bodies()[0].part];
    // On the wall of the hole of 10 mm, in the middle of its height.
    let wall = frame.spots([0.025, 0.02, 0.005], 0.001).unwrap();
    assert_eq!(kinds(&wall), [FeatureKind::Axis, FeatureKind::Face], "{wall:?}");
    let axis = of_kind(&wall, FeatureKind::Axis);
    all_near(axis.frame.position, [0.02, 0.02, 0.005], 1e-12);
    near(axis.feature.radius.unwrap(), 0.005, 1e-12);
    // On its upper edge there is also the circle, and on a corner of the plate
    // all of its edges are equally near.
    let edge = frame.spots([0.025, 0.02, 0.01], 0.001).unwrap();
    all_near(of_kind(&edge, FeatureKind::Circle).frame.position, [0.02, 0.02, 0.01], 1e-12);
    let corner = frame.spots([0.0, 0.0, 0.01], 0.001).unwrap();
    assert_eq!(kinds(&corner), [FeatureKind::Corner]);
    let side = frame.spots([0.01, 0.0, 0.01], 0.0005).unwrap();
    all_near(of_kind(&side, FeatureKind::Edge).frame.position, [0.02, 0.0, 0.01], 1e-12);
    // The centre of the upper face is in the hole, and the face is found.
    let top = frame.spots([0.03, 0.03, 0.01], 0.001).unwrap();
    let top = of_kind(&top, FeatureKind::Face);
    all_near(top.frame.position, [0.02, 0.02, 0.01], 1e-12);
    for own in wall.iter().chain(&edge).chain(&corner).chain(&side) {
        assert_eq!(frame.frame("again", &own.feature).unwrap(), own.frame);
    }
    assert_eq!(frame.spots([0.5, 0.5, 0.5], 0.001).unwrap(), []);
    assert!(frame.spots([f64::NAN, 0.0, 0.0], 0.001).is_err());
}

#[test]
fn faces_have_triangles_of_their_own() {
    let own = assembly(&hinge().text());
    let frame = &own.model().parts()[own.bodies()[0].part];
    let patches = frame.patches().unwrap();
    // Six sides and the wall of the hole.
    assert_eq!(patches.len(), 7);
    let count: usize = patches.iter().map(|own| own.triangles.len()).sum();
    assert_eq!(count, frame.mesh(None).unwrap().triangles().len());
    let walls: Vec<_> =
        patches.iter().filter(|own| own.normals.iter().any(|own| own[0] * own[1] != 0.0)).collect();
    let [wall] = walls.as_slice() else { panic!("{}", walls.len()) };
    for (point, normal) in wall.points.iter().zip(&wall.normals) {
        // It looks from the wall to the axis.
        let [x, y] = [(0.02 - point[0]) / 0.005, (0.02 - point[1]) / 0.005];
        assert!(normal[0] * x + normal[1] * y > 0.98 && normal[2].abs() < 0.1, "{normal:?}");
    }
}

#[test]
fn a_joint_on_chosen_places_is_one_like_others() {
    let own = assembly(&hinge().text());
    let text = own.write(&Writing::new("own", "own.step", 7850.0)).unwrap().text;
    let hole = Feature::circle([0.02, 0.02, 0.01]).radius(0.005);
    let pin = Feature::axis([0.0, 0.0, 0.01]).radius(0.0049);
    let sides = [(0, hole.clone()), (1, pin)];
    let joint = own.between(JointKind::Revolute, sides).unwrap();
    let chosen = Chosen::new(&joint).named("own_hinge");
    let text = own.accept(&text, &[chosen], Some("frame")).unwrap().text;
    assert!(text.contains("own_hinge = revolute(frame, wing"), "{text}");
    assert!(text.contains("@(parent circle [20 20 10 5] child axis "), "{text}");
    let words = Arc::new(Vocabulary::default());
    let mut files = Files::new();
    files.insert("own.step", hinge().text().into_bytes());
    words.set_files(files);
    check(&words, "own.scape", &text).unwrap();

    // It follows the file, and nothing is wrong with that.
    let new = assembly(&hinge_with(20.0, [20.3, 20.0], 5.0).text());
    let updated = new.update(&text, &Updating::default()).unwrap();
    assert!(updated.text.contains("circle [20.3 20 10 5]"), "{}", updated.text);
    let codes = updated.messages.iter().map(|own| own.code.as_deref());
    assert!(codes.eq([Some("no-joint")]), "{:?}", updated.messages);

    // What does not fit is refused with the reason.
    let side = Feature::face([0.0, 0.01, 0.005]);
    let wing = Feature::axis([0.0, 0.0, 0.01]).radius(0.0049);
    let turned = own.between(JointKind::Revolute, [(0, side.clone()), (1, wing.clone())]);
    assert!(coded(turned, "apart").message.contains("90 degrees"));
    own.between(JointKind::Fixed, [(0, side), (1, wing)]).unwrap();
    let edge = Feature::edge([0.0, 0.0, 0.005]);
    let far = Feature::axis([0.0, 0.0, 0.01]).radius(0.0049);
    let off = own.between(JointKind::Revolute, [(0, edge.clone()), (1, far.clone())]);
    assert!(coded(off, "apart").message.contains("28.284 mm"));
    own.between(JointKind::Prismatic, [(0, edge), (1, far)]).unwrap();
    coded(
        own.between(JointKind::Fixed, [(0, hole.clone()), (0, hole.clone())]),
        "invalid-argument",
    );
    coded(own.between(JointKind::Fixed, [(0, hole.clone()), (7, hole)]), "invalid-argument");
}
