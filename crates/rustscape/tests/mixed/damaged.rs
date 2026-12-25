//! Programs with random changes do no harm when they run.

use rustscape::session::Options;

use crate::common::{Directory, SplitMix};

/// The words of a program, with the space behind each.
fn words(text: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let own = |c: char| c.is_alphanumeric() || matches!(c, '_' | '`' | '$' | '.');
        let end = if own(first) {
            rest.find(|c| !own(c)).unwrap_or(rest.len())
        } else {
            first.len_utf8()
        };
        result.push(&rest[..end]);
        rest = &rest[end..];
    }
    result
}

fn programs() -> Vec<String> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../conformance/mixed");
    let mut paths: Vec<_> =
        std::fs::read_dir(path).unwrap().map(|entry| entry.unwrap().path()).collect();
    paths.sort();
    paths.into_iter().map(|path| std::fs::read_to_string(path).unwrap()).collect()
}

/// Runs a program as far as it goes within some steps. Returns whether it was
/// built.
fn attempt(directory: &Directory, text: &str) -> bool {
    let project = rustscape::session::Project::open(directory.write("t.vams", text)).unwrap();
    let Ok(model) = project.mixed(None, &[], &rustscape::session::MixedOptions::default()) else {
        return false;
    };
    let Ok(mut run) = model.simulate(&Options::until(1e-7)) else { return true };
    let mut before = None;
    for step in 0..300 {
        match run.advance_once(1e-7) {
            Ok(None) => {}
            Ok(Some(_)) | Err(_) => break,
        }
        if step == 5 {
            before = Some((run.snapshot(), run.time()));
        }
    }
    // A run can go back from any end.
    if let Some((snapshot, time)) = before {
        run.restore(&snapshot).unwrap();
        assert!((run.time() - time).abs() <= f64::EPSILON * time, "{text}");
    }
    true
}

#[test]
fn damaged_programs_run_without_harm() {
    let programs = programs();
    let directory = Directory::new();
    let setting = |name: &str, usual: u64| {
        std::env::var(name).ok().and_then(|text| text.parse().ok()).unwrap_or(usual)
    };
    let (rounds, seed) = (setting("RUSTSCAPE_ROUNDS", 400), setting("RUSTSCAPE_SEED", 1));
    let mut built = 0;
    for round in 0..rounds {
        let mut dice = SplitMix(seed << 32 | round);
        let mut own = words(&programs[dice.below(programs.len())]);
        let other = words(&programs[dice.below(programs.len())]);
        for _ in 0..=dice.below(3) {
            let place = dice.below(own.len());
            match dice.below(4) {
                0 => {
                    own.remove(place);
                }
                1 => own.insert(place, own[dice.below(own.len())]),
                2 => own[place] = other[dice.below(other.len())],
                _ => {
                    let signs = ["0", "-1", "1e30", "1'bz", "V(a)", "x", "#0", "1.5", ";", "@"];
                    own[place] = signs[dice.below(signs.len())];
                }
            }
        }
        let text = own.concat();
        if std::env::var_os("RUSTSCAPE_SHOW").is_some() {
            let path = concat!(env!("CARGO_TARGET_TMPDIR"), "/last.vams");
            std::fs::write(path, &text).unwrap();
        }
        built += u64::from(attempt(&directory, &text));
    }
    assert!(built * 10 > rounds, "only {built} of {rounds} programs were built");
}
