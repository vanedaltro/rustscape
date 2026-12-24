//! `rustscape generate`.

mod common;

use common::{Directory, RC};

#[test]
fn two_files_are_written() {
    let here = Directory::with(&[("rc.scape", RC)]);
    let read = |path: &str| std::fs::read_to_string(here.0.join(path)).unwrap();
    let base = ["generate", "rc.scape", "--step", "50 us"];
    let run = |more: &[&str]| here.run(&[&base[..], more].concat()).with(0).output;
    assert_eq!(run(&[]), format!("{}\n{}\n", shown("./rc.h"), shown("./rc.c")));
    assert!(read("rc.h").contains("typedef double rc_real;"));
    assert!(read("rc.c").contains("rc.scape:") && !read("rc.c").contains("rc_p_R"));
    let more = ["-o", "build/c", "--name", "low", "--number", "single", "--tunable", "R"];
    run(&more);
    let header = read("build/c/low.h");
    assert!(header.contains("typedef float low_real;") && header.contains("low_p_R"), "{header}");
    // Nothing tells where the files were made.
    let place = here.0.to_string_lossy().into_owned();
    for text in [read("rc.c"), read("rc.h"), read("build/c/low.c"), header] {
        assert!(!text.contains(&place));
    }
}

/// `./` and what follows it, with the separator of this system.
fn shown(path: &str) -> String {
    std::path::Path::new(".").join(&path[2..]).display().to_string()
}

#[test]
fn what_cannot_be_done_is_explained() {
    let late = "component late
  variables
    y = 0;
    z = 0;
  end
  equations
    y == delay(time, {1, 's'})/{1, 's'};
    z == delay(time, {2, 's'})/{1, 's'};
  end
end
";
    let here = Directory::with(&[("rc.scape", RC), ("late.scape", late)]);
    let message = here.run(&["generate", "late.scape", "--step", "1 ms"]).with(1).errors;
    assert!(message.contains("late.scape:7") && message.contains("late.scape:8"), "{message}");
    assert!(!here.0.join("late.c").exists());
    let base = ["generate", "rc.scape"];
    let fail = |code: i32, more: &[&str]| here.run(&[&base[..], more].concat()).with(code).errors;
    assert!(fail(2, &[]).contains("--step"));
    assert!(fail(1, &["--step", "1 ms", "--name", "2x"]).contains("2x"));
    assert!(fail(1, &["--step", "1 ms", "--tunable", "Q"]).contains('Q'));
    assert!(fail(2, &["--step", "1 ms", "--number", "half"]).contains("`single`"));
    assert!(fail(2, &["--step", "1 ms", "--newton", "0"]).contains("from 1 to 1000"));
    assert!(fail(2, &["--step", "1 ms", "--method", "bdf"]).contains("`trapezoidal`"));
    assert!(fail(2, &["--step", "1 ms", "-o", "rc.scape/x"]).contains("cannot create"));
}
