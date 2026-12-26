//! Frames on features stay where they are when a part is exported again.

mod common;

use std::fmt::Write as _;

use common::{all_near, changed, coded, model, near, only, solid, text};
use rustscape_multibody::Frame;
use rustscape_step::{Feature, Model, Solid};

fn z(own: &Frame) -> [f64; 3] {
    own.rotation.map(|row| row[2])
}

#[track_caller]
fn placed(own: &Solid, feature: &Feature, origin: [f64; 3], along: [f64; 3]) -> Frame {
    let frame = own.frame("here", feature).unwrap();
    all_near(frame.position, origin, 1e-9);
    all_near(z(&frame), along, 1e-9);
    frame
}

const UP: [f64; 3] = [0.0, 0.0, 1.0];

#[test]
fn all_kinds_of_features_have_frames() {
    let model = model("pins");
    let plate = &model.parts()[0].solids()[0];
    // A place on the axis or on the face of the bore.
    for near in [[0.05, 0.01, 0.006], [0.053, 0.01, 0.002]] {
        placed(plate, &Feature::axis(near), [0.05, 0.01, 0.003], UP);
    }
    let side = Feature::face([0.0, 0.012, 0.003]);
    placed(plate, &side, [0.0, 0.01, 0.003], [-1.0, 0.0, 0.0]);
    // Between the holes. Their centres count for the whole face.
    placed(plate, &Feature::face([0.03, 0.01, 0.006]), [0.03, 0.01, 0.006], UP);
    let rim = placed(plate, &Feature::circle([0.01, 0.013, 0.006]), [0.01, 0.01, 0.006], UP);
    near(rim.position[2], 0.006, 1e-12);
    let edge = Feature::edge([0.06, 0.004, 0.0]);
    placed(plate, &edge, [0.06, 0.01, 0.0], [0.0, 1.0, 0.0]);
    let corner = plate.frame("tip", &Feature::corner([0.06, 0.02, 0.006])).unwrap();
    assert_eq!(corner.rotation, Frame::<f64>::identity().rotation);
    all_near(corner.position, [0.06, 0.02, 0.006], 1e-12);
}

/// Where all meridians meet, the direction out of the solid is still known.
#[test]
fn a_ball_has_frames_at_its_poles() {
    let ball = solid("ball");
    for side in [1.0, -1.0] {
        let pole = [0.1, -0.2, 0.3 + side * 0.05];
        placed(&ball, &Feature::face(pole), pole, [0.0, 0.0, side]);
    }
    let side = [0.05, -0.2, 0.3];
    placed(&ball, &Feature::face(side), side, [-1.0, 0.0, 0.0]);
}

/// Other programs write a cylinder as a line that turns around an axis.
#[test]
fn a_revolved_line_is_a_cylinder() {
    let surface = "#950=CARTESIAN_POINT('',(0.,-20.,7.));\n#951=DIRECTION('',(0.,0.,1.));\n\
                   #952=VECTOR('',#951,1.);\n#953=LINE('',#950,#952);\n\
                   #954=CARTESIAN_POINT('',(0.,0.,0.));\n#955=AXIS1_PLACEMENT('',#954,#951);";
    let text = changed(
        "cylinder",
        "CYLINDRICAL_SURFACE('',#17,20.);",
        &format!("SURFACE_OF_REVOLUTION('',#953,#955);\n{surface}"),
    );
    let own = only(&Model::read("revolved", text.as_bytes()).unwrap());
    let axis = Feature::axis([0.0, 0.0, 0.01]).radius(0.02);
    let [new, old] = [&own, &solid("cylinder")].map(|own| own.frame("pin", &axis).unwrap());
    assert!(common::same(&new, &old, 1e-9), "{new:?} {old:?}");
}

#[test]
fn a_radius_chooses_among_features() {
    let cylinder = solid("cylinder");
    let axis = Feature::axis([0.0, 0.0, 0.01]);
    placed(&cylinder, &axis.clone().radius(0.02), [0.0, 0.0, 0.025], UP);
    let own = coded(cylinder.frame("pin", &axis.radius(0.019)), "no-feature");
    assert!(own.help.unwrap().contains("radius 20 mm"));
}

/// Records in another order with other numbers.
fn renumbered(text: &str) -> String {
    let (head, rest) = text.split_once("DATA;\n").unwrap();
    let (data, tail) = rest.split_once("ENDSEC;").unwrap();
    let mut lines: Vec<String> = Vec::new();
    for line in data.lines() {
        let mut parts = line.split('#');
        let mut own = parts.next().unwrap().to_owned();
        for part in parts {
            let end = part.find(|own: char| !own.is_ascii_digit()).unwrap_or(part.len());
            let number: usize = part[..end].parse().unwrap();
            let _ = write!(own, "#{}{}", 90_000 - 7 * number, &part[end..]);
        }
        lines.push(own);
    }
    lines.reverse();
    format!("{head}DATA;\n{}\nENDSEC;{tail}", lines.join("\n"))
}

#[test]
fn a_new_export_keeps_frames() {
    let old = solid("cylinder");
    let again = Model::read("again", renumbered(text("cylinder")).as_bytes()).unwrap();
    // Another program made two halves, in m, with the axis the other way.
    for new in [only(&again), solid("cylinder-again")] {
        let features = [
            Feature::axis([0.0, 0.0, 0.01]),
            Feature::axis([0.0, 0.02, 0.04]).radius(0.02),
            Feature::face([0.001, 0.002, 0.05]),
            Feature::face([0.0, 0.01, 0.0]),
            Feature::face([0.0, 0.02, 0.01]),
            Feature::face([0.012, -0.016, 0.04]).radius(0.02),
            Feature::circle([0.0, 0.0, 0.05]),
            Feature::circle([0.0, -0.02, 0.0]),
        ];
        for feature in features {
            let [a, b] = [&old, &new].map(|own| own.frame("mount", &feature).unwrap());
            all_near(a.position, b.position, 1e-9);
            for (a, b) in a.rotation.iter().zip(b.rotation) {
                all_near(*a, b, 1e-9);
            }
        }
    }
}

#[test]
fn a_feature_that_is_gone_is_an_error() {
    let model = model("pins");
    let plate = &model.parts()[0].solids()[0];
    let own = coded(plate.frame("third hinge", &Feature::axis([0.03, 0.01, 0.0])), "no-feature");
    assert!(own.message.contains("`third hinge`") && own.message.contains("`plate`"), "{own:?}");
    let help = own.help.unwrap();
    assert!(help.contains("(10, 10, 3) mm") && help.contains("(50, 10, 3) mm"), "{help}");
    // Farther is possible if one says so, but both are as near.
    let far = Feature::axis([0.03, 0.01, 0.0]).within(0.05);
    coded(plate.frame("third hinge", &far), "ambiguous-feature");
    let own = coded(solid("block").frame("hinge", &Feature::axis([0.0; 3])), "no-feature");
    assert!(own.help.unwrap().contains("nothing of this kind"));
    coded(plate.frame("hinge", &Feature::axis([f64::NAN; 3])), "invalid-argument");
}
