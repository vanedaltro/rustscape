//! Damaged programs give errors or run, but never panic or need much memory.

use std::path::Path;

use rustscape_digital::{Engine, Settings};
use rustscape_vams::Project;

/// A simple generator, so that each run is the same.
struct Dice(u64);

impl Dice {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % limit as u64).unwrap()
    }
}

/// Splits a text into words, signs and spaces.
fn pieces(text: &str) -> Vec<&str> {
    let mut result = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
        let end = if word(first) {
            rest.find(|c| !word(c)).unwrap_or(rest.len())
        } else {
            first.len_utf8()
        };
        let (piece, after) = rest.split_at(end);
        result.push(piece);
        rest = after;
    }
    result
}

fn programs() -> Vec<String> {
    let suite = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/digital");
    let mut paths: Vec<_> =
        std::fs::read_dir(suite).unwrap().map(|entry| entry.unwrap().path()).collect();
    paths.sort();
    let own = paths.iter().filter(|path| path.extension().is_some_and(|ending| ending == "v"));
    own.map(|path| std::fs::read_to_string(path).unwrap()).collect()
}

fn attempt(text: &str) -> bool {
    let program = Project::new().source("t.v", text).parse();
    let _ = program.check();
    let Ok(design) = program.digital(&[], &[]) else { return false };
    let settings = Settings { steps: 20_000, ..Settings::default() };
    let Ok(mut engine) = Engine::new(design.program, settings) else { return false };
    let all: Vec<u32> = (0..).take(engine.program().items.len()).collect();
    engine.record(&all);
    let middle = engine.advance(20).map(|_| engine.snapshot());
    let Ok(middle) = middle else { return true };
    let first = engine.advance(60).map(|_| engine.take_messages()).ok();
    engine.restore(&middle);
    let _ = engine.take_messages();
    let second = engine.advance(60).map(|_| engine.take_messages());
    if let (Some(first), Ok(second)) = (first, second) {
        assert!(first.ends_with(&second), "{text}");
    }
    true
}

/// Changes some pieces of a program.
fn damage(text: &str, others: &[String], dice: &mut Dice) -> String {
    let mut own = pieces(text);
    let foreign = pieces(&others[dice.below(others.len())]);
    for _ in 0..=dice.below(3) {
        let place = dice.below(own.len());
        match dice.below(5) {
            0 => {
                own.remove(place);
            }
            1 => own.insert(place, own[dice.below(own.len())]),
            2 => own[place] = own[dice.below(own.len())],
            3 => own[place] = foreign[dice.below(foreign.len())],
            _ => {
                let signs =
                    ["0", "-1", "x", "4'bx", "99999", "1.5", "[", "]", "(", ";", "begin", "@", "#"];
                own[place] = signs[dice.below(signs.len())];
            }
        }
        if own.is_empty() {
            break;
        }
    }
    own.concat()
}

#[test]
fn damaged_programs_do_no_harm() {
    let programs = programs();
    let rounds: u64 =
        std::env::var("RUSTSCAPE_ROUNDS").ok().and_then(|text| text.parse().ok()).unwrap_or(20);
    let seed: u64 =
        std::env::var("RUSTSCAPE_SEED").ok().and_then(|text| text.parse().ok()).unwrap_or(1);
    let (mut ran, mut all) = (0, 0);
    for round in 0..rounds {
        for (index, program) in programs.iter().enumerate() {
            let mut dice = Dice((seed + round) << 32 | (index as u64 + 1));
            let text = damage(program, &programs, &mut dice);
            if std::env::var_os("RUSTSCAPE_SHOW").is_some() {
                std::fs::write(env!("CARGO_TARGET_TMPDIR").to_owned() + "/last.v", &text).unwrap();
            }
            ran += u32::from(attempt(&text));
            all += 1;
        }
    }
    assert!(ran * 10 > all, "only {ran} of {all} programs ran");
}

/// Each program would need many gigabytes if only its events were counted.
#[test]
fn long_vectors_that_wait_do_not_use_up_the_memory() {
    for body in [
        "integer i; initial for (i = 0; i < 100000000; i = i + 1) a <= #i 65535'b0;",
        "initial forever a <= 65535'b0;",
        "event e; initial forever a <= @(e) b;",
    ] {
        let text = format!("module t; reg [65535:0] a, b = 1;\n{body}\nendmodule");
        let design = Project::new().source("t.v", text).parse().digital(&[], &[]).unwrap();
        let mut engine = Engine::new(design.program, Settings::default()).unwrap();
        let error = engine.advance(1).expect_err(body);
        assert_eq!(error.code.as_deref(), Some("too-large"), "{body}: {error}");
    }
}
