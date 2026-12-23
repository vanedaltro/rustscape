//! Any input is reprinted exactly, without a panic or an endless loop.

mod support;

use std::sync::LazyLock;
use std::time::{Duration, Instant};

use proptest::prelude::*;
use rustscape_lang::syntax::{Profile, format, parse};
use support::generate::{PIECES, Random, any_text, valid_file};

static CORPUS: LazyLock<Vec<String>> = LazyLock::new(support::corpus_texts);

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 2000,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn random_bytes(bytes in prop::collection::vec(any::<u8>(), 0..300)) {
        support::check(&String::from_utf8_lossy(&bytes));
    }

    #[test]
    fn random_ascii(text in "[ -~\n]{0,200}") {
        support::check(&text);
    }

    #[test]
    fn random_pieces(
        pieces in prop::collection::vec((prop::sample::select(&PIECES[..]), any::<bool>()), 0..80),
    ) {
        let spaced = pieces.iter().flat_map(|(piece, space)| [*piece, if *space { " " } else { "" }]);
        support::check(&spaced.collect::<String>());
    }

    #[test]
    fn mutated_files(seed in any::<u64>()) {
        support::check(&any_text(&mut Random(seed), &CORPUS));
    }

    #[test]
    fn valid_files_with_irregular_white_space(seed in any::<u64>()) {
        support::check_valid(&valid_file(&mut Random(seed)));
    }
}

/// A rule that looks back over the whole file would take minutes here.
#[test]
fn long_files_take_time_in_proportion() {
    let more =
        ["a = b;\n", "  end\n", "x == 1 % c\n", "if a, ", "x = [1 ", "f(1,", "if a, 1 else 2 end "];
    for piece in PIECES.into_iter().chain(more) {
        for start in ["", "component c\nequations\n", "component c\nparameters\na = ["] {
            let text = format!("{start}{}", format!("{piece} ").repeat(20_000));
            let begin = Instant::now();
            let file = parse("long", &text, Profile::Native);
            drop((file.ast(), file.diagnostics(), format(&file)));
            let time = begin.elapsed();
            assert!(time < Duration::from_secs(4), "{piece:?} after {start:?}: {time:?}");
        }
    }
}
