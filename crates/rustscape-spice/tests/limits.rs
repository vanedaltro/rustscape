//! Netlists can come from anywhere: what they may read, and how much work they
//! can cause.
#![allow(clippy::unwrap_used)]

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use rustscape_ir::{Diagnostic, Library};
use rustscape_spice::{Analysis, Netlist, Options, electrical};

/// A directory that is removed at the end of a test.
struct Directory(PathBuf);

impl Directory {
    fn with(files: &[(&str, &str)]) -> Self {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!("spice-{}-{number}", std::process::id());
        let own = Self(Path::new(env!("CARGO_TARGET_TMPDIR")).join(name));
        for (name, text) in files {
            let path = own.0.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
        own
    }

    fn open(&self, name: &str, libraries: &[&str]) -> Result<Netlist, Vec<Diagnostic>> {
        let libraries = libraries.iter().map(|name| self.0.join(name)).collect();
        Netlist::open(self.0.join(name), &Options { libraries, ..Options::default() })
    }
}

impl Drop for Directory {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn made(netlist: &Netlist) -> Result<usize, Vec<Diagnostic>> {
    let mut library = Library::new();
    let domain = electrical(&mut library);
    let circuit = netlist.circuit(&mut library, domain, &Analysis::OperatingPoint)?;
    Ok(circuit.elements.len())
}

fn code(result: Result<Netlist, Vec<Diagnostic>>) -> String {
    let errors = result.and_then(|own| made(&own)).unwrap_err();
    errors[0].code.as_deref().unwrap().to_owned()
}

fn given(text: &str) -> String {
    code(Netlist::parse("t.cir", text, &Options::default()))
}

#[test]
fn files_include_others_beside_them() {
    let here = Directory::with(&[
        ("main.cir", "t\n.include \"parts/one.inc\"\n.lib 'parts\\all.lib' TT\n.end"),
        ("parts/one.inc", "* first line counts\nr1 a 0 1\n.include two.inc\n.end\nr1 a 0 1\n"),
        ("parts/two.inc", "r2 a 0 1\n"),
        (
            "parts/all.lib",
            "junk outside is not read\n.lib tt\n.lib 'all.lib' common\nr3 a 0 1\n.endl tt\n\
             .lib ff\nr3 a 0 2\nbroken\n.endl\n.lib common\nr4 a 0 1\n.endl\n",
        ),
    ]);
    let netlist = here.open("main.cir", &[]).unwrap_or_else(|errors| panic!("{errors:?}"));
    assert_eq!(made(&netlist).unwrap(), 4);
}

#[test]
fn a_message_names_the_included_file_and_its_line() {
    let here = Directory::with(&[
        ("main.cir", "t\n.include parts/one.inc\n"),
        ("parts/one.inc", "r1 a 0 1\n\nr2 a 0 {1 + }\n"),
        ("section.cir", "t\n.lib parts/one.inc tt\n"),
    ]);
    let errors = made(&here.open("main.cir", &[]).unwrap()).unwrap_err();
    let text = errors[0].to_string();
    assert!(text.contains("one.inc:3:") && text.contains("r2 a 0 {1 + }"), "{text}");
    let errors = here.open("section.cir", &[]).unwrap_err();
    let text = errors[0].to_string();
    assert!(text.contains("no section `tt`") && text.contains("section.cir:2:1"), "{text}");
}

#[test]
fn files_outside_are_not_read() {
    let here = Directory::with(&[
        ("secret.inc", "r1 a 0 1\n"),
        ("work/up.cir", "t\n.include ../secret.inc\n"),
        ("work/far.cir", "t\n.include /etc/hosts\n"),
        ("work/sub/up.inc", ".include ../../secret.inc\n"),
        ("work/two.cir", "t\n.include sub/up.inc\n"),
        ("work/lib.cir", "t\n.include secret.inc\n"),
    ]);
    assert_eq!(code(here.open("work/up.cir", &[])), "not-allowed");
    assert_eq!(code(here.open("work/two.cir", &[])), "not-allowed");
    if cfg!(unix) {
        assert_eq!(code(here.open("work/far.cir", &[])), "not-allowed");
    }
    assert_eq!(code(here.open("work/lib.cir", &[])), "unreadable");
    // The user can allow a directory.
    assert_eq!(made(&here.open("work/lib.cir", &["."]).unwrap()).unwrap(), 1);
    assert_eq!(made(&here.open("work/up.cir", &["."]).unwrap()).unwrap(), 1);
    // A text has no directory.
    let text = format!("t\n.include {}\n", here.0.join("secret.inc").display());
    assert!(["unreadable", "not-allowed"].contains(&given(&text).as_str()));
}

#[cfg(unix)]
#[test]
fn links_and_special_files_do_not_help() {
    let here = Directory::with(&[
        ("secret.inc", "r1 a 0 1\n"),
        ("work/link.cir", "t\n.include link.inc\n"),
        ("work/folder.cir", "t\n.include sub\n"),
        ("work/sub/x", ""),
    ]);
    std::os::unix::fs::symlink(here.0.join("secret.inc"), here.0.join("work/link.inc")).unwrap();
    assert_eq!(code(here.open("work/link.cir", &[])), "not-allowed");
    assert_eq!(code(here.open("work/folder.cir", &[])), "unreadable");
    let device = Netlist::open("/dev/zero", &Options::default());
    assert_eq!(code(device), "unreadable");
}

#[test]
fn includes_have_limits() {
    let here = Directory::with(&[
        ("loop.cir", "t\n.include loop.inc\n"),
        ("loop.inc", ".include loop.inc\n"),
        ("twice.cir", "t\n.include twice.inc\n"),
        ("twice.inc", ".include twice.inc\n.include twice.inc\n"),
    ]);
    assert_eq!(code(here.open("loop.cir", &[])), "too-deep");
    let errors = here.open("twice.cir", &[]).unwrap_err();
    // Of thousands of messages, some are shown.
    assert_eq!(errors.len(), 101);
    assert_eq!(errors[100].code.as_deref(), Some("more-messages"));
}

#[test]
fn a_file_can_be_too_large() {
    let text = "* 789\n".repeat(3_000_000);
    assert_eq!(given(&text), "too-large");
}

/// Two uses in each of 40 levels would be a million million elements.
#[test]
fn circuits_have_limits() {
    let mut text = "t\nv1 a 0 1\nx1 a s40\n.subckt s0 a\nr1 a 0 1k\n.ends\n".to_owned();
    for k in 1..=40 {
        let below = k - 1;
        writeln!(text, ".subckt s{k} a\nxa a s{below}\nxb a s{below}\n.ends").unwrap();
    }
    assert_eq!(given(&text), "too-large");
    let mut text = "t\nx1 a s60\n.subckt s0 a\nr1 a 0 1k\n.ends\n".to_owned();
    for k in 1..=60 {
        writeln!(text, ".subckt s{k} a\nxa a s{}\n.ends", k - 1).unwrap();
    }
    assert_eq!(given(&text), "too-deep");
    let text = format!("t\n{}", ".subckt s p\n".repeat(100_000));
    assert!(["too-deep", "duplicate-name"].contains(&given(&text).as_str()));
}

#[test]
fn expressions_have_limits() {
    let long = |open: &str, close: &str| {
        let (open, close) = (open.repeat(50_000), close.repeat(50_000));
        given(&format!("t\nr1 a 0 {{{open}1{close}}}\n"))
    };
    for (open, close) in [("(", ")"), ("-", ""), ("1+", ""), ("1**", ""), ("1?1:", ""), ("!", "")] {
        assert_eq!(long(open, close), "too-deep", "{open}");
    }
    assert_eq!(given("t\n.func f(x) {f(x)}\nr1 a 0 {f(1)}\n"), "too-deep");
    let mut text = "t\n.func f0(x) {x}\n".to_owned();
    for k in 1..=60 {
        writeln!(text, ".func f{k}(x) {{f{0}(x)*f{0}(x)}}", k - 1).unwrap();
    }
    assert_eq!(given(&format!("{text}r1 a 0 {{f60(1)}}\n")), "too-large");
}

#[test]
fn couplings_have_a_limit() {
    let mut text = "t\n".to_owned();
    for k in 1..=102 {
        writeln!(text, "l{k} n{k} 0 1").unwrap();
    }
    for k in 2..=102 {
        writeln!(text, "k{k} l1 l{k} 0.01").unwrap();
    }
    assert_eq!(given(&text), "too-large");
}

/// Parameters in the usual order are not nested, however many there are.
#[test]
fn a_long_row_of_parameters_is_no_problem() {
    let mut text = "t\n.param p0=1\n".to_owned();
    for k in 1..2000 {
        writeln!(text, ".param p{k}={{p{}+1}}", k - 1).unwrap();
    }
    text.push_str("v1 a 0 {p1999}\nr1 a 0 1\n.op");
    let netlist = Netlist::parse("t.cir", &text, &Options::default()).unwrap();
    assert!(made(&netlist).is_ok(), "{:?}", made(&netlist));
}

/// Parameters that need a wrong one were computed anew by each other one, which
/// took minutes.
#[test]
fn a_mistake_in_a_long_row_of_parameters_is_found_at_once() {
    let mut text = "t\n.param p0={1/0}\n".to_owned();
    for k in 1..6000 {
        writeln!(text, ".param p{k}={{p{}+1}}", k - 1).unwrap();
    }
    text.push_str("v1 a 0 {p5999}\nr1 a 0 1\n.op");
    let begin = std::time::Instant::now();
    let netlist = Netlist::parse("t.cir", &text, &Options::default()).unwrap();
    assert_eq!(made(&netlist).unwrap_err()[0].code.as_deref(), Some("invalid-value"));
    assert!(begin.elapsed().as_secs() < 10, "{:?}", begin.elapsed());
}
