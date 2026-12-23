//! The published list of functions is the one that is implemented.

use std::path::Path;

use rustscape_lang::value::guide;

/// Run with `UPDATE_GUIDE=1` to write the file.
#[test]
fn guide_matches_the_table() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/language/functions.md");
    if std::env::var_os("UPDATE_GUIDE").is_some() {
        std::fs::write(&path, guide()).unwrap();
    }
    let published = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    assert!(
        published == guide(),
        "docs/language/functions.md is out of date; run \
         `UPDATE_GUIDE=1 cargo test -p rustscape-lang --test guide`"
    );
}
