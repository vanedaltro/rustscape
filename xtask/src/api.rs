//! Compares the public interface of the crates with that of the last release.
//! `docs/api-stability.md` describes the rules.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::Command;

/// The crates that other programs may use.
const CRATES: [&str; 8] = [
    "rustscape",
    "rustscape-analysis",
    "rustscape-compile",
    "rustscape-ir",
    "rustscape-lang",
    "rustscape-results",
    "rustscape-solve",
    "rustscape-units",
];

/// The listing depends on both, so they are fixed.
const TOOLCHAIN: &str = "nightly-2026-12-06";
const TOOL: &str = "0.53.0";

const DECLARATIONS: &str = "docs/api/breaking.md";
const RELEASE: &str = "docs/api/release.txt";

/// Properties of types that follow from others or matter to nobody, and those
/// that a type does not have.
const NOISE: [&str; 7] = [
    "impl !",
    "impl core::marker::Forget for ",
    "impl core::marker::Freeze for ",
    "impl core::marker::Move for ",
    "impl core::marker::StructuralPartialEq for ",
    "impl core::marker::Unpin for ",
    "impl core::marker::UnsafeUnpin for ",
];

/// Programs write these with `..Default::default()`, so that a new field is
/// not felt.
const OPTIONS: [&str; 10] = [
    "rustscape::session::CompileOptions",
    "rustscape::session::DesignStudy",
    "rustscape::session::Options",
    "rustscape::session::RadioOptions",
    "rustscape::session::SweepOptions",
    "rustscape::session::WatchOptions",
    "rustscape_analysis::FitOptions",
    "rustscape_analysis::OptimiseOptions",
    "rustscape_compile::Options",
    "rustscape_solve::Settings",
];

type Listing = BTreeSet<String>;

/// Fails if something that a program can rely on is gone or changed, and
/// `docs/api/breaking.md` does not say so.
pub fn check() -> Result<(), String> {
    let mut breaks = Listing::new();
    for name in CRATES {
        breaks.extend(breaking(&stored(name)?, &current(name)?));
    }
    compare(&breaks, &declared(&read(DECLARATIONS)?)?)
}

/// Makes the present interface that of a release, if the version fits.
pub fn release() -> Result<(), String> {
    let version = env!("CARGO_PKG_VERSION");
    let first = !std::path::Path::new(RELEASE).exists();
    let mut listings = Vec::new();
    let mut breaks = Listing::new();
    for name in CRATES {
        let listing = current(name)?;
        if !first {
            breaks.extend(breaking(&stored(name)?, &listing));
        }
        listings.push((name, listing));
    }
    if !first {
        compare(&breaks, &declared(&read(DECLARATIONS)?)?)?;
        let last = read(RELEASE)?;
        fits(last.trim(), version, !breaks.is_empty())?;
    }
    for (name, listing) in listings {
        let text = listing.iter().fold(String::new(), |text, line| text + line + "\n");
        write(&path(name).display().to_string(), &text)?;
    }
    let empty = read(DECLARATIONS)?;
    let empty = empty.split_inclusive('\n').filter(|line| !line.starts_with("- `"));
    write(DECLARATIONS, &empty.collect::<String>())?;
    write(RELEASE, &format!("{version}\n"))
}

fn path(name: &str) -> PathBuf {
    PathBuf::from(format!("docs/api/{name}.txt"))
}

fn read(path: &str) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))
}

fn write(path: &str, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|error| format!("{path}: {error}"))
}

fn stored(name: &str) -> Result<Listing, String> {
    Ok(lines(&read(&path(name).display().to_string())?))
}

fn lines(text: &str) -> Listing {
    let useful = |line: &&str| !line.is_empty() && !NOISE.iter().any(|own| line.starts_with(own));
    text.lines().filter(useful).map(str::to_owned).collect()
}

/// Asks the compiler for everything that a crate makes public.
fn current(name: &str) -> Result<Listing, String> {
    let hint = format!(
        "install the tools with `rustup toolchain install {TOOLCHAIN} --profile minimal` and \
         `cargo install --locked cargo-public-api@{TOOL}`"
    );
    let mut command = Command::new("rustup");
    // This program was started by a cargo that has told its own toolchain.
    command.args(["run", TOOLCHAIN, "cargo", "public-api"]).env_remove("RUSTUP_TOOLCHAIN");
    let output = command
        .args(["--package", name, "--omit", "blanket-impls", "--color", "never"])
        .output()
        .map_err(|error| format!("cannot run `rustup`: {error}; {hint}"))?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr);
        let text = text.trim_end();
        return Err(format!("cannot list `{name}`:\n{text}\nif this is because of a tool, {hint}"));
    }
    Ok(lines(&String::from_utf8_lossy(&output.stdout)))
}

/// What can stop a program from compiling: lines that are gone, and additions
/// to items that programs may list completely.
fn breaking(old: &Listing, new: &Listing) -> Listing {
    let removed = old.difference(new).map(|line| format!("- {line}"));
    let added =
        new.difference(old).filter(|line| is_felt(old, line)).map(|line| format!("+ {line}"));
    removed.chain(added).collect()
}

/// Whether a new line adds a variant, a field or a member of a trait to
/// something that exists and is not `#[non_exhaustive]`.
fn is_felt(old: &Listing, line: &str) -> bool {
    let Some(rest) = line.strip_prefix("pub ") else { return false };
    let is_path = |text: &str| text.contains("::");
    let word = rest.split([' ', '(', '<']).next().unwrap_or_default();
    let member = ["fn ", "const ", "type ", "unsafe fn ", "const fn ", "async fn "];
    let (path, kinds): (&str, &[&str]) = if is_path(word) {
        (word.trim_end_matches(':'), &["enum", "struct", "union"])
    } else if let Some(rest) = member.iter().find_map(|own| rest.strip_prefix(own)) {
        (path_in(rest), &["trait"])
    } else {
        return false;
    };
    let Some((parent, _)) = path.rsplit_once("::") else { return false };
    if OPTIONS.contains(&parent) {
        return false;
    }
    // The parent of a field can be a variant.
    let is_variant = kinds.len() > 1 && old.contains(&format!("pub {parent}"));
    is_variant
        || kinds.iter().any(|kind| {
            let start = format!("pub {kind} {parent}");
            let ends = |rest: &str| !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_');
            let is_it = |own: &String| {
                own.strip_prefix(&start).is_some_and(|rest| ends(rest) && !rest.starts_with("::"))
            };
            old.iter().any(is_it)
        })
}

/// The path at the beginning of a text.
fn path_in(text: &str) -> &str {
    let is_part = |c: char| c.is_alphanumeric() || c == '_' || c == ':';
    let end = text.find(|c| !is_part(c)).unwrap_or(text.len());
    text[..end].trim_end_matches(':')
}

/// Reads lines like ``- `- pub fn a::b()`: nobody needs it``.
fn declared(text: &str) -> Result<Listing, String> {
    let mut found = Listing::new();
    for line in text.lines().filter(|line| line.starts_with("- `")) {
        let parts = line[3..].split_once("`: ");
        let Some((item, _)) = parts.filter(|(_, reason)| !matches!(reason.trim(), "" | "REASON"))
        else {
            return Err(format!("{DECLARATIONS}: this line gives no reason after `: `\n  {line}"));
        };
        found.insert(item.to_owned());
    }
    Ok(found)
}

fn compare(breaks: &Listing, declared: &Listing) -> Result<(), String> {
    let mut text = String::new();
    let mut tell = |title: &str, lines: Vec<&String>| {
        if !lines.is_empty() {
            let _ = writeln!(text, "{title}");
            for line in lines {
                let _ = writeln!(text, "- `{line}`: REASON");
            }
        }
    };
    tell(
        &format!(
            "programs that use the last release may not compile. Undo this, or add these lines \
             with reasons to {DECLARATIONS}:"
        ),
        breaks.difference(declared).collect(),
    );
    tell(
        &format!("{DECLARATIONS} declares what has not happened:"),
        declared.difference(breaks).collect(),
    );
    if text.is_empty() { Ok(()) } else { Err(text.trim_end().to_owned()) }
}

/// Whether a version may follow another, by the rules of Cargo.
fn fits(last: &str, next: &str, breaks: bool) -> Result<(), String> {
    let read = |text: &str| -> Option<[u64; 3]> {
        let numbers = text.split('-').next()?.split('.').map(|part| part.parse().ok());
        numbers.collect::<Option<Vec<u64>>>()?.try_into().ok()
    };
    let (Some(old), Some(new)) = (read(last), read(next)) else {
        return Err(format!("`{last}` or `{next}` is not a version"));
    };
    if new <= old {
        return Err(format!("the version must be above {last}, but it is {next}"));
    }
    // The first number that is not zero, or the last one, says what fits.
    let place = old.iter().position(|part| *part > 0).unwrap_or(2);
    if breaks && old[..=place] == new[..=place] {
        return Err(format!(
            "version {next} promises to fit {last}, but there are breaking changes"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Listing, breaking, compare, declared, fits, lines};

    const OLD: &str = "pub mod a
pub struct rustscape::session::Options
pub enum a::Kind
pub a::Kind::One
pub a::Kind::Wide
pub a::Kind::Wide::width: f64
#[non_exhaustive] pub enum a::Open
pub a::Open::One
pub struct a::Point
pub a::Point::x: f64
pub fn a::Point::new(f64) -> Self
pub trait a::Shape
pub fn a::Shape::area(&self) -> f64
impl core::marker::Send for a::Point
impl core::marker::Freeze for a::Point
";

    fn with(more: &str) -> Vec<String> {
        breaking(&lines(OLD), &lines(&format!("{OLD}{more}\n"))).into_iter().collect()
    }

    #[test]
    fn additions_that_nobody_feels_are_free() {
        for line in [
            "pub fn a::Point::length(&self) -> f64",
            "pub fn a::free(a::Point)",
            "pub rustscape::session::Options::more: f64",
            "pub a::Open::Two",
            "pub struct a::Pointer",
            "pub a::Pointer::x: f64",
            "pub enum a::Shapes",
            "pub a::Shapes::One",
            "impl core::marker::Sync for a::Point",
        ] {
            assert_eq!(with(line), [""; 0], "{line}");
        }
    }

    #[test]
    fn additions_to_complete_lists_break() {
        for line in [
            "pub a::Kind::Two",
            "pub a::Kind::Two(a::Point)",
            "pub a::Kind::Wide::height: f64",
            "pub a::Point::y: core::option::Option<f64>",
            "pub fn a::Shape::length(&self) -> f64",
            "pub fn a::Shape::with<T: a::Other>(&self, T)",
            "pub type a::Shape::Unit",
            "pub const a::Shape::SIDES: usize",
        ] {
            assert_eq!(with(line), [format!("+ {line}")]);
        }
    }

    #[test]
    fn what_is_gone_or_changed_must_be_declared() {
        let new = OLD
            .replace("new(f64)", "new(f32)")
            .replace("impl core::marker::Send for a::Point\n", "");
        let new = new.replace("impl core::marker::Freeze for a::Point\n", "");
        let breaks = breaking(&lines(OLD), &lines(&new));
        let expected =
            ["- impl core::marker::Send for a::Point", "- pub fn a::Point::new(f64) -> Self"];
        assert_eq!(breaks, expected.map(str::to_owned).into());
        let message = compare(&breaks, &Listing::new()).unwrap_err();
        assert!(message.contains("- `- pub fn a::Point::new(f64) -> Self`: REASON"), "{message}");

        let text = "# Changes\n\n- `- impl core::marker::Send for a::Point`: it has a `Cell`\n\
                    - `- pub fn a::Point::new(f64) -> Self`: less memory\n";
        let known = declared(text).unwrap();
        assert_eq!(compare(&breaks, &known), Ok(()));
        let message = compare(&Listing::new(), &known).unwrap_err();
        assert!(message.contains("has not happened"), "{message}");
        assert!(declared("- `- pub mod a`: \n").is_err());
        assert!(declared("- `- pub mod a`: REASON\n").is_err());
        assert!(declared("- `- pub mod a`\n").is_err());
    }

    #[test]
    fn versions_follow_the_rules_of_cargo() {
        assert_eq!(fits("1.2.3", "1.2.4", false), Ok(()));
        assert_eq!(fits("1.2.3", "2.0.0", true), Ok(()));
        assert_eq!(fits("0.2.3", "0.3.0", true), Ok(()));
        assert_eq!(fits("0.0.0", "0.0.1", true), Ok(()));
        assert_eq!(fits("0.0.9", "0.1.0", true), Ok(()));
        for (last, next, breaks) in [
            ("1.2.3", "1.3.0", true),
            ("0.2.3", "0.2.4", true),
            ("0.2.3", "0.2.3", false),
            ("0.2.3", "0.2.2", false),
            ("0.2", "0.3.0", false),
        ] {
            assert!(fits(last, next, breaks).is_err(), "{last} {next}");
        }
    }
}
