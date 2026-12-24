//! Rejects files that may not be part of the repository.
//!
//! This catches accidents. It cannot recognise copied code without a notice,
//! so review and the contributor declaration still matter.

use std::path::Path;
use std::process::Command;

/// File types used only by proprietary simulators.
const PROPRIETARY_TYPES: [&str; 6] = ["slx", "slxp", "mdl", "mldatx", "mlx", "sscp"];

/// Accellera files that may be included, each pinned to the Git object id of
/// its unmodified contents.
const STANDARD_FILES: [(&str, &str); 3] = [
    ("crates/rustscape-vams/include/constants.vams", "ba39324f231f17115be141988d8083d21eb56172"),
    ("crates/rustscape-vams/include/disciplines.vams", "3098d3c59834f88da8f4e7e6c8839e255c701c20"),
    (
        "crates/rustscape-vams/include/driver_access.vams",
        "16fe039914ee988e6fa7e3ab0b184cdce002b5f2",
    ),
];

/// Checks every file that is tracked, or would be if added.
pub fn check() -> Result<(), String> {
    let listing =
        git(&["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--deduplicate"])?;
    let mut problems = Vec::new();
    for name in listing.split('\0').filter(|name| !name.is_empty()) {
        let path = Path::new(name);
        // Skips deleted files and links to directories.
        if !path.is_file() {
            continue;
        }
        let contents = std::fs::read(path).map_err(|e| format!("{name}: {e}"))?;
        if let Some(reason) = problem(name, &contents, &STANDARD_FILES, object_id) {
            problems.push(format!("{name}: {reason}"));
        }
    }
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
}

fn problem(
    name: &str,
    contents: &[u8],
    standard_files: &[(&str, &str)],
    object_id: fn(&str) -> Result<String, String>,
) -> Option<String> {
    let extension = Path::new(name)
        .extension()
        .map_or_else(String::new, |e| e.to_string_lossy().to_lowercase());
    if extension == "pdf" || contents.starts_with(b"%PDF-") {
        return Some("PDF files are not accepted; link to the document instead".to_owned());
    }
    if PROPRIETARY_TYPES.contains(&extension.as_str()) {
        return Some(format!("`.{extension}` files belong to a proprietary simulator"));
    }
    let text = String::from_utf8_lossy(contents).to_lowercase();
    if has_notice(&text, "mathworks") {
        return Some("carries a MathWorks copyright notice".to_owned());
    }
    if has_notice(&text, "accellera") {
        let Some((_, pinned)) = standard_files.iter().find(|(allowed, _)| *allowed == name) else {
            return Some(
                "carries an Accellera copyright notice and is not a listed file".to_owned(),
            );
        };
        return match object_id(name) {
            Ok(actual) if actual == *pinned => None,
            Ok(_) => Some("differs from the original standard file".to_owned()),
            Err(error) => Some(error),
        };
    }
    None
}

/// Finds a line reading "copyright", then a year, then the owner. Prose that
/// only mentions an owner's copyright has no year and is not a notice.
fn has_notice(lowercase_text: &str, owner: &str) -> bool {
    lowercase_text.lines().any(|line| {
        line.split_once("copyright").and_then(|(_, rest)| rest.split_once(owner)).is_some_and(
            |(between, _)| {
                between
                    .split(|c: char| !c.is_ascii_digit())
                    .any(|digits| digits.len() == 4 && matches!(&digits[..2], "19" | "20"))
            },
        )
    })
}

fn object_id(name: &str) -> Result<String, String> {
    git(&["hash-object", "--no-filters", "--", name]).map(|id| id.trim().to_owned())
}

fn git(arguments: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .args(arguments)
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).trim().to_owned());
    }
    String::from_utf8(output.stdout).map_err(|_| "a file name is not valid text".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixtures are assembled here because storing them as files would make
    /// the repository fail its own check.
    fn notice(owner: &str) -> Vec<u8> {
        format!("% Example\n% Copyright 2005-2013 {owner}, Inc.\n").into_bytes()
    }

    fn check_file(name: &str, contents: &[u8]) -> Option<String> {
        problem(name, contents, &[("std/a.vams", "id-1")], |_| Ok("id-1".to_owned()))
    }

    #[test]
    fn rejects_pdf_files_by_name_or_content() {
        assert!(check_file("docs/Manual.PDF", b"").unwrap().contains("PDF"));
        assert!(check_file("docs/manual.txt", b"%PDF-1.6 ...").unwrap().contains("PDF"));
    }

    #[test]
    fn rejects_proprietary_notices_and_types() {
        assert!(check_file("a.ssc", &notice("The MathWorks")).unwrap().contains("MathWorks"));
        let owner = "MathWorks";
        let symbol = format!("Copyright \u{a9} 2020 {owner}");
        assert!(check_file("a.m", symbol.as_bytes()).is_some());
        assert!(check_file("model.slx", b"").unwrap().contains(".slx"));
    }

    #[test]
    fn accepts_prose_and_ordinary_files() {
        assert_eq!(check_file("a.md", b"No files with a MathWorks copyright notice."), None);
        assert_eq!(check_file("LICENSE", b"Copyright (c) 2026 The rustscape contributors"), None);
        assert_eq!(check_file("image.png", &[0x89, 0x50, 0xff, 0x00]), None);
    }

    #[test]
    fn accepts_only_listed_unmodified_standard_files() {
        let text = notice("Accellera Systems Initiative");
        assert_eq!(check_file("std/a.vams", &text), None);
        assert!(check_file("std/b.vams", &text).unwrap().contains("not a listed file"));
        let changed =
            problem("std/a.vams", &text, &[("std/a.vams", "id-1")], |_| Ok("id-2".to_owned()));
        assert!(changed.unwrap().contains("differs"));
    }
}
