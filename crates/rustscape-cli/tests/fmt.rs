//! `rustscape fmt`.

mod common;

use std::path::Path;

use common::{Directory, repository};

const LOOSE: &str =
    "component  a % first\nvariables\nx=0; % second\nend\nequations\nx==1;\nend\nend";
const TIDY: &str = "component a  % first
    variables
        x = 0;  % second
    end
    equations
        x == 1;
    end
end
";

#[test]
fn files_are_formatted_in_place() {
    let here = Directory::with(&[("a.scape", LOOSE), ("sub/b.ssc", TIDY)]);
    let done = here.run(&["fmt", "--check"]).with(1);
    assert!(done.output.contains("a.scape") && !done.output.contains("b.ssc"), "{done:?}");
    assert_eq!(here.read("a.scape"), LOOSE);
    let done = here.run(&["fmt"]).with(0);
    assert!(done.output.contains("a.scape") && !done.output.contains("b.ssc"), "{done:?}");
    assert_eq!(here.read("a.scape"), TIDY);
    assert_eq!(here.read("sub/b.ssc"), TIDY);
    for arguments in [&["fmt"][..], &["fmt", "--check"]] {
        assert_eq!(here.run(arguments).with(0).output, "");
    }
    // Nothing is left behind.
    assert_eq!(std::fs::read_dir(&here.0).unwrap().count(), 2);
}

#[test]
fn files_with_mistakes_stay_as_they_are() {
    let broken = "component  a\nvariables\nx=;\nend\nend";
    let here = Directory::with(&[("a.scape", broken), ("b.scape", LOOSE)]);
    here.write("c.scape", b"component c % \xff\nend");
    let done = here.run(&["fmt"]).with(1);
    assert!(done.errors.contains("error[missing-expression]"), "{done:?}");
    assert!(done.errors.contains("error[invalid-encoding]"), "{done:?}");
    assert_eq!(here.read("a.scape"), broken);
    assert_eq!(std::fs::read(here.0.join("c.scape")).unwrap(), b"component c % \xff\nend");
    // The others are formatted all the same.
    assert_eq!(here.read("b.scape"), TIDY);
}

#[cfg(unix)]
#[test]
fn links_and_permissions_survive() {
    use std::os::unix::fs::PermissionsExt;

    let here = Directory::with(&[("real/a.scape", LOOSE), ("locked.scape", LOOSE)]);
    let mode = |name: &str| std::fs::metadata(here.0.join(name)).unwrap().permissions().mode();
    let set = |name: &str, mode: u32| {
        let permissions = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(here.0.join(name), permissions).unwrap();
    };
    set("real/a.scape", 0o640);
    set("locked.scape", 0o444);
    std::os::unix::fs::symlink("real/a.scape", here.0.join("link.scape")).unwrap();
    here.run(&["fmt", "link.scape"]).with(0);
    assert_eq!(here.read("real/a.scape"), TIDY);
    assert!(std::fs::symlink_metadata(here.0.join("link.scape")).unwrap().is_symlink());
    assert_eq!(mode("real/a.scape") & 0o777, 0o640);
    let done = here.run(&["fmt", "locked.scape"]).with(2);
    assert!(done.errors.contains("read-only"), "{done:?}");
    assert_eq!(here.read("locked.scape"), LOOSE);
}

fn copy(from: &Path, here: &Directory, into: &str, count: &mut usize) {
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        if path.is_dir() {
            copy(&path, here, &format!("{into}/{name}"), count);
        } else if path.extension().is_some_and(|ending| ending == "scape" || ending == "ssc") {
            here.write(&format!("{into}/{name}"), std::fs::read(&path).unwrap());
            *count += 1;
        }
    }
}

/// Every model file of the repository. Those with mistakes are left alone.
#[test]
fn formatting_twice_is_formatting_once() {
    let (here, mut count) = (Directory::new(), 0);
    for from in
        ["crates/rustscape-lang/tests/corpus", "crates/rustscape-lang/library", "docs/tutorial"]
    {
        copy(&repository().join(from), &here, &from.replace('/', "-"), &mut count);
    }
    assert!(count > 40, "{count}");
    let first = here.run(&["fmt"]).with(1);
    assert!(first.output.lines().count() > 10, "{first:?}");
    let second = here.run(&["fmt"]).with(1);
    assert!(second.output.is_empty(), "{second:?}");
    assert_eq!(second.errors, first.errors);
    // The files that are not wrong on purpose are all fine now.
    let library = here.run(&["fmt", "--check", "crates-rustscape-lang-library", "docs-tutorial"]);
    library.with(0);
    let before = here.run(&["check", "docs-tutorial/cooling"]).with(0);
    assert_eq!(before.output, "");
}
