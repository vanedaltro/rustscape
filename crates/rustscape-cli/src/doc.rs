//! `rustscape doc`: writes reference pages for a package.

use std::fmt::Write;
use std::path::{Path, PathBuf};

use rustscape::session::{Pages, find_package, package_pages, readable};

use crate::arguments::{Arguments, Command, Flag};
use crate::report::{complain, is_error, print};
use crate::run::fail;
use crate::{Outcome, Verdict, refuse};

pub const COMMAND: Command = Command {
    name: "doc",
    summary: "Write reference pages for a package, with checked links and examples.",
    usage: "[DIRECTORY] [OPTION ...]",
    flags: &[
        Flag {
            name: "--output",
            short: Some("-o"),
            value: Some("DIRECTORY"),
            many: false,
            help: "where to write the pages (default: `reference` in the package)",
        },
        Flag::switch(
            "--check",
            "write nothing, but fail if the pages in the directory are not up to date",
        ),
    ],
    notes: "\
DIRECTORY has the file `rustscape.toml`; without it, the nearest one around the
current directory counts. The pages are Markdown with diagrams in SVG. They
describe the ports, parameters, units and equations of all public components, and
contain the examples and guides of the package.

Every link is followed and every example is run. Broken links and examples with
other results than they promise are errors, and then nothing is written. Links to
the web are not followed; they are listed on standard error.

docs/packages.md describes what the pages are made from.

examples:
  rustscape doc
  rustscape doc pumps --check
",
    work,
};

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let root = match arguments.free.as_slice() {
        [] => match find_package(".") {
            Some(root) => root,
            None => return refuse("there is no `rustscape.toml` here or above; name a directory"),
        },
        [root] => PathBuf::from(root),
        _ => return refuse("too many arguments; there is one directory"),
    };
    let output = arguments.raw("--output").map_or_else(|| root.join("reference"), PathBuf::from);
    let pages = match package_pages(&root) {
        Ok(pages) => pages,
        Err(error) => return Ok(fail(&error)),
    };
    for message in &pages.messages {
        complain(&(readable(message) + "\n"));
    }
    if !pages.addresses.is_empty() {
        complain("links to the web, which were not followed:");
        pages.addresses.iter().for_each(|address| complain(&format!("  {address}")));
    }
    if pages.messages.iter().any(is_error) {
        return Ok(Verdict::Bad);
    }
    let changed = changed(&pages, &output);
    let left = left_over(&pages, &output);
    if arguments.has("--check") {
        let mut text = String::new();
        for path in changed.iter().chain(&left) {
            let _ = writeln!(text, "{}", path.display());
        }
        print(&text)?;
        let current = changed.is_empty() && left.is_empty();
        return Ok(if current { Verdict::Good } else { Verdict::Bad });
    }
    for (name, content) in &pages.files {
        write(&output.join(name), content)?;
    }
    print(&format!(
        "{} files in `{}`, {} changed\n",
        pages.files.len(),
        output.display(),
        changed.len()
    ))?;
    if !left.is_empty() {
        complain("pages about something that the package does not have any more; delete them:");
        for path in &left {
            complain(&format!("  {}", path.display()));
        }
    }
    Ok(Verdict::Good)
}

/// The files that are missing or have another content.
fn changed(pages: &Pages, output: &Path) -> Vec<PathBuf> {
    let files = pages.files.iter().map(|(name, content)| (output.join(name), content));
    let differs =
        |(path, content): &(PathBuf, &Vec<u8>)| std::fs::read(path).ok().as_ref() != Some(*content);
    files.filter(differs).map(|(path, _)| path).collect()
}

/// Pages of an earlier version that the package does not have any more.
fn left_over(pages: &Pages, output: &Path) -> Vec<PathBuf> {
    let made = |path: &Path| {
        let name = path.file_name().and_then(|name| name.to_str());
        path.extension().is_some_and(|ending| ending == "md")
            && name.is_some_and(|name| !pages.files.contains_key(name))
            && std::fs::read(path)
                .is_ok_and(|text| text.starts_with(b"<!-- Made by `rustscape doc`"))
    };
    let entries = std::fs::read_dir(output).into_iter().flatten().flatten();
    let mut found: Vec<PathBuf> =
        entries.map(|entry| entry.path()).filter(|path| made(path)).collect();
    found.sort();
    found
}

fn write(path: &Path, content: &[u8]) -> Outcome<()> {
    let directory = path.parent().map_or(Ok(()), std::fs::create_dir_all);
    match directory.and_then(|()| std::fs::write(path, content)) {
        Ok(()) => Ok(()),
        Err(problem) => refuse(format!("cannot write `{}`: {problem}", path.display())),
    }
}
