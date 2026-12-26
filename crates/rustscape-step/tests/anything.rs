//! Damaged and hostile files. Reading ends with an answer or an error within
//! the limits; nothing panics.

mod common;

use common::{FILES, coded, only, text};
use rustscape_step::{Feature, Limits, Model};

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

/// Where a number or what follows `#` ends.
fn end(text: &[u8], from: usize) -> usize {
    let digits = text[from..].iter().take_while(|own| own.is_ascii_digit() || **own == b'.');
    from + digits.count()
}

fn damaged(text: &str, dice: &mut Dice) -> Vec<u8> {
    const NUMBERS: [&str; 12] = [
        "0.",
        "1.",
        "-1.",
        "1E300",
        "1E-300",
        "1E-9",
        "1000.",
        "3.",
        "0.5",
        "7",
        "1E7",
        "999999999",
    ];
    let mut own = text.as_bytes().to_vec();
    for _ in 0..=dice.roll(2) {
        let at = dice.roll(own.len());
        match dice.roll(12) {
            0 => own[at] = b"0123456789.,()$*#'E-+AB;/ \n"[dice.roll(27)],
            1 => drop(own.drain(at..(at + 1 + dice.roll(30)).min(own.len()))),
            2 => own.truncate(at + 1),
            3 => {
                let copy = own[at..(at + 200).min(own.len())].to_vec();
                own.splice(at..at, copy);
            }
            4..=8 => {
                // A coordinate, a radius, or a weight.
                let points: Vec<usize> = (1..own.len())
                    .filter(|k| own[*k] == b'.' && own[k - 1].is_ascii_digit())
                    .collect();
                if points.is_empty() {
                    continue;
                }
                let mut from = points[dice.roll(points.len())];
                while from > 0 && own[from - 1].is_ascii_digit() {
                    from -= 1;
                }
                let to = end(&own, from);
                own.splice(from..to, NUMBERS[dice.roll(12)].bytes());
            }
            _ => {
                let Some(from) = own[at..].iter().position(|own| *own == b'#') else { continue };
                let from = at + from + 1;
                let to = end(&own, from);
                own.splice(from..to, (1 + dice.roll(150)).to_string().into_bytes());
            }
        }
    }
    own
}

#[test]
fn damaged_files_do_not_panic() {
    let limits = Limits { work: 1_000_000, ..Limits::default() };
    let mut read = 0;
    for seed in 1..=1000_u64 {
        let mut dice = Dice(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15));
        let (name, text) = FILES[dice.roll(FILES.len())];
        let Ok(model) = Model::read_with(name, &damaged(text, &mut dice), &limits) else {
            continue;
        };
        read += 1;
        for own in model.parts().iter().flat_map(|part| part.solids().iter().take(5)) {
            if let Ok(found) = own.mass_properties(1000.0) {
                assert!(found.mass > 0.0 && found.mass.is_finite(), "{name} {seed}");
                assert!(found.centre.iter().all(|x| x.is_finite()), "{name} {seed}");
            }
            if let Ok(mesh) = own.mesh(None) {
                assert!(mesh.is_closed(), "{name} {seed}");
            }
            for near in [[0.0; 3], [0.01, 0.0, 0.02]] {
                let _ = own.frame("axis", &Feature::axis(near));
                let _ = own.frame("face", &Feature::face(near));
                let _ = own.frame("circle", &Feature::circle(near));
                let _ = own.frame("edge", &Feature::edge(near));
                let _ = own.frame("corner", &Feature::corner(near));
            }
        }
    }
    assert!(read > 200, "only {read} files could be read, so little was tested");
}

fn with_data(data: &str) -> String {
    let (head, _) = text("block").split_once("DATA;").unwrap();
    format!("{head}DATA;\n{data}\nENDSEC;\nEND-ISO-10303-21;\n")
}

#[test]
fn deep_files_do_not_overflow_the_stack() {
    for depth in [100, 1_000_000] {
        let data = format!("#1=A({}{});", "(".repeat(depth), ")".repeat(depth));
        coded(Model::read("deep", with_data(&data).as_bytes()), "step-limit");
        let open = format!("#1=A({}", "(".repeat(depth));
        coded(Model::read("deep", with_data(&open).as_bytes()), "step-limit");
    }
}

#[test]
fn sizes_and_work_have_limits() {
    let own = text("many").as_bytes();
    let limits = Limits { bytes: 1000, ..Limits::default() };
    coded(Model::read_with("many", own, &limits), "step-limit");
    let limits = Limits { work: 100, ..Limits::default() };
    let model = Model::read_with("many", own, &limits).unwrap();
    coded(model.parts()[0].solids()[0].mesh(None), "step-limit");
    let own = coded(model.parts()[0].solids()[0].mass_properties(1.0), "step-limit");
    assert!(own.message.contains("`round`"), "{own:?}");
    // Triangles much smaller than any use needs.
    let ball = only(&Model::read("ball", text("ball").as_bytes()).unwrap());
    coded(ball.mesh(Some(1e-9)), "step-limit");
}

#[test]
fn records_that_use_themselves_end() {
    let text =
        common::changed("cylinder", "#17=AXIS2_PLACEMENT_3D('',#14,#15,#16)", "#17=PLANE('',#17)");
    assert!(Model::read("loop", text.as_bytes()).is_err());
    let text = common::changed("block", "MANIFOLD_SOLID_BREP", "MAPPED_ITEM");
    assert!(Model::read("loop", text.as_bytes()).is_err());
}

#[test]
fn other_files_are_not_step() {
    for own in ["", "solid part\nendsolid part\n", "ISO-10303-21;", "\u{0}\u{1}\u{2}"] {
        let found = coded(Model::read("part.stp", own.as_bytes()), "invalid-step");
        assert!(found.message.contains("`part.stp`"), "{found:?}");
    }
    coded(Model::open("no/such/file.step"), "unreadable-file");
    coded(Model::read("empty", with_data("").as_bytes()), "step-unsupported");
}
