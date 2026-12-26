//! Parts from several CAD programs, which are fetched only by a command:
//!
//! ```text
//! sh crates/rustscape-step/tests/files/fetch.sh DIRECTORY
//! RUSTSCAPE_PARTS=DIRECTORY cargo test -p rustscape-step --test public_parts -- --ignored
//! ```

#[path = "common/built.rs"]
#[allow(dead_code)]
mod built;
mod common;

use std::path::PathBuf;

use common::{all_near, near};
use rustscape_multibody::{Frame, MassProperties};
use rustscape_step::{Assembly, Chosen, Feature, Model, Updating, Writing};

/// File, solids with all copies, volume in m^3 and its centre in m.
type Expected = (&'static str, usize, f64, [f64; 3]);

/// The numbers come from the geometry kernel Open CASCADE 8.0.1, which reads
/// the same files. The files come from the programs I-DEAS, Open CASCADE,
/// `CoCreate` Modeling, CATIA V5 (`sg1` to `TAIL`), Onshape (`abc`), and those
/// that NIST used, which the files do not name.
const PARTS: [Expected; 18] = [
    ("dm1-id-214.stp", 7, 1.091_599e-4, [3.326_277e-2, 1.694_913e-2, 5.000_000e-2]),
    ("as1-oc-214.stp", 18, 7.645_180e-4, [9.000_000e-2, 7.500_000e-2, 1.885_947e-2]),
    ("io1-cm-214.stp", 1, 7.823_442e-5, [1.273_347e-2, 0.0, 0.0]),
    ("sg1-c5-214.stp", 1, 3.558_779e-4, [0.0, 0.0, -1.516_847e-2]),
    ("FOOT_BACK_000.stp", 1, 2.403_676e-6, [-1.952_403e-2, 0.0, -7.319_241e-2]),
    ("HEAD_FRONT.stp", 1, 2.224_457e-5, [2.797_514e-1, 0.0, 0.0]),
    ("MAINBODY_BACK.stp", 1, 7.280_903e-5, [-8.873_632e-2, 1.801_256e-7, 7.831_301e-7]),
    ("TAIL_TURBINE.stp", 1, 8.245_238e-5, [-1.712_041e-1, 8.064_559e-2, -1.489_344e-8]),
    ("abc-0000.step", 6, 3.166_280e-3, [4.414_709e-3, 3.415_830e-3, 2.020_550e-1]),
    ("abc-0006.step", 1, 2.309_573e-8, [0.0, 0.0, 7.875_435e-4]),
    ("abc-0035.step", 1, 4.686_296, [8.552_804e-5, -7.620_193e-1, 4.586_382e-1]),
    ("nist_ctc_01_asme1_rd.stp", 1, 1.464_282e-2, [-2.347_624e-3, -1.353_684e-3, -3.229_853e-2]),
    ("nist_ctc_02_asme1_rc.stp", 1, 4.710_061e-2, [-2.232_514e-7, 3.586_369e-1, -1.781_696e-1]),
    (
        "nist_ctc_03_asme1_ap242-e2.stp",
        1,
        3.321_229e-4,
        [-1.183_297e-1, 2.428_642e-1, 6.931_686e-2],
    ),
    ("nist_ctc_05_asme1_rd.stp", 1, 1.269_492e-2, [-4.407_829e-6, -1.010_601e-3, 9.972_354e-2]),
    (
        "nist_ftc_07_asme1_ap242-e2.stp",
        1,
        1.726_244e-3,
        [7.675_815e-4, -6.455_662e-2, 3.506_282e-5],
    ),
    ("nist_ftc_11_asme1_rb.stp", 1, 5.129_387e-6, [-1.649_667e-6, -3.211_363e-7, -3.512_609e-4]),
    ("nist_stc_10_asme1_ap242-e2.stp", 1, 1.883_128e-4, [8.400_767e-2, 1.460_875e-2, 3.749_901e-2]),
];

/// All solids of a part and its children, in their places.
fn collect(model: &Model, part: usize, place: &Frame, found: &mut Vec<MassProperties>) {
    let part = &model.parts()[part];
    for solid in part.solids() {
        assert!(solid.mesh(None).unwrap().is_closed());
        found.push(solid.mass_properties(1.0).unwrap().placed(place));
    }
    for child in part.children() {
        collect(model, child.part, &place.then(&child.frame), found);
    }
}

#[test]
#[ignore = "needs parts from fetch.sh"]
fn volumes_are_those_of_another_program() {
    let place = std::env::var_os("RUSTSCAPE_PARTS").map(PathBuf::from);
    let place = place.expect("RUSTSCAPE_PARTS names the directory given to fetch.sh");
    for (name, count, volume, centre) in PARTS {
        let model = Model::open(place.join(name)).unwrap();
        let mut found = Vec::new();
        for root in model.roots() {
            collect(&model, root, &Frame::identity(), &mut found);
        }
        let own = found.iter().fold(MassProperties::NONE, |sum, own| sum.joined(own));
        println!(
            "{name}: {} solids, {:e} m^3, {:e}",
            found.len(),
            own.mass,
            own.mass / volume - 1.0
        );
        assert_eq!(found.len(), count, "{name}");
        // 0.1 percent are promised.
        near(own.mass, volume, 1e-4 * volume);
        all_near(own.centre, centre, 1e-4 * volume.cbrt());
    }
}

/// The same parts from two programs, as AP242 and as AP203, with other records,
/// faces in another order and other splits of round faces. Some fillets have
/// other sizes, so not all features are the same.
#[test]
#[ignore = "needs parts from fetch.sh"]
fn frames_stay_in_another_export() {
    let place = std::env::var_os("RUSTSCAPE_PARTS").map(PathBuf::from).unwrap();
    for name in ["nist_ctc_02_asme1", "nist_ctc_03_asme1"] {
        let [old, new] = ["ap242-e2", "rc"].map(|kind| {
            let model = Model::open(place.join(format!("{name}_{kind}.stp"))).unwrap();
            let mut solids = model.parts().iter().flat_map(rustscape_step::Part::solids);
            solids.next().unwrap().clone()
        });
        let (mut count, mut missing) = (0, 0);
        for face in old.faces().unwrap().iter().step_by(3) {
            let round = face.kind == "a cylinder";
            let feature =
                if round { Feature::axis(face.centre) } else { Feature::face(face.centre) };
            let Ok(before) = old.frame("here", &feature) else { continue };
            count += 1;
            match new.frame("here", &feature) {
                Ok(after) if common::same(&before, &after, 1e-5 * old.size()) => {}
                other => {
                    missing += 1;
                    println!("{name} {feature:?}\n  {before:?}\n  {other:?}");
                }
            }
        }
        println!("{name}: {count} frames, {missing} differ");
        assert!(count > 30 && 5 * missing < count, "{name}");
    }
}

/// The files as mechanisms: the masses in their places are those of the whole,
/// the proposed joints can be accepted, and the same file changes nothing.
#[test]
#[ignore = "needs parts from fetch.sh"]
fn files_are_mechanisms() {
    let place = std::env::var_os("RUSTSCAPE_PARTS").map(PathBuf::from).unwrap();
    for (name, _, volume, centre) in PARTS {
        let file = std::fs::read_to_string(place.join(name)).unwrap();
        let own = Assembly::new(Model::open(place.join(name)).unwrap()).unwrap();
        let text = own.write(&Writing::new("own", "own.step", 1000.0)).unwrap().text;
        let built = built::compile("public", &file, &text);
        let all = own.bodies().iter().fold(MassProperties::NONE, |sum, body| {
            sum.joined(&built::mass(&built, &body.name).placed(&body.frame))
        });
        near(all.mass, 1000.0 * volume, 0.1 * volume);
        all_near(all.centre, centre, 1e-4 * volume.cbrt());
        let found = own.propose();
        println!("{name}: {} bodies", own.bodies().len());
        for one in &found.proposals {
            let [a, b] = one.sides.each_ref().map(|side| own.bodies()[side.body].name.as_str());
            println!("  {} {}: {a} {b}: {}", one.confidence, one.kind.word(), one.reason);
        }
        for note in &found.notes {
            println!("  {note}");
        }
        let mut now = text.clone();
        let base = &own.bodies()[0].name;
        // As many as can be reached from the first body.
        loop {
            let before = now.clone();
            for one in &found.proposals {
                if let Ok(new) = own.accept(&now, &[Chosen::new(one)], Some(base)) {
                    now = new.text;
                }
            }
            if now == before {
                break;
            }
        }
        println!(
            "  {} joints",
            now.matches("revolute(").count() + now.matches("prismatic(").count()
        );
        for text in [text, now] {
            let again = own.update(&text, &Updating::default()).unwrap();
            assert_eq!((again.changes.len(), &again.text), (0, &text), "{name}");
        }
    }
}
