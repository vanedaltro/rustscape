//! `rustscape diff`: compares two versions of a model and draws the difference.

use std::path::{Path, PathBuf};

use rustscape::session::Project;

use crate::arguments::{Arguments, Command, Flag};
use crate::report::print;
use crate::run::fail;
use crate::{Outcome, Verdict, check, files, refuse};

pub const COMMAND: Command = Command {
    name: "diff",
    summary: "Show what differs between two versions of a model.",
    usage: "OLD NEW [COMPONENT] | --from REVISION [--to REVISION] PATH [COMPONENT]",
    flags: &[
        Flag::with(
            "--from",
            "REVISION",
            "the old version is that of a commit in Git, such as `HEAD` or `main`",
        ),
        Flag::with(
            "--to",
            "REVISION",
            "the new version is that of another commit (default: the files as they are)",
        ),
        Flag {
            name: "--output",
            short: Some("-o"),
            value: Some("FILE"),
            many: false,
            help: "draw both versions in one picture, as SVG with colours for light and dark\n\
                   pages; `-` writes it to standard output instead of the text",
        },
        Flag::with("--format", "text|json", "how to show the differences (default: text)"),
        check::LIBRARY,
        check::VERILOG,
        check::DISCIPLINE,
        check::ROBOT,
        check::MESHES,
    ],
    notes: "\
OLD, NEW and PATH are model files or directories, and COMPONENT is as for
`rustscape run`. Parts and connections are compared by their names. Spaces, comments
and the order of declarations make no difference, except for `at` and `turn`, which
place a part in the picture. Commits are only read: files and index stay as they are.

The exit code is 0 whether there are differences or not.
docs/model-tests.md describes the picture, docs/command-line.md the JSON.

examples:
  rustscape diff old/bench.scape bench.scape
  rustscape diff --from HEAD bench.scape -o changes.svg
  rustscape diff --from main --to feature models drives.winch --format json
",
    work,
};

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let json = match arguments.text("--format")? {
        None | Some("text") => false,
        Some("json") => true,
        Some(other) => return refuse(format!("`--format` is `text` or `json`, not `{other}`")),
    };
    let (from, to) = (arguments.text("--from")?, arguments.text("--to")?);
    let output = arguments.raw("--output");
    let alone = output.is_some_and(|output| output == "-");
    if alone && json {
        return refuse("standard output takes the picture or the JSON; write one to a file");
    }
    let paths: Vec<PathBuf> = arguments.free.iter().map(PathBuf::from).collect();
    let (old, new, component) = match (from, &paths[..]) {
        (Some(from), [path, rest @ ..]) if rest.len() < 2 => {
            commits(arguments, path, (from, to), rest.first().map(PathBuf::as_path))?
        }
        (Some(_), []) => return refuse("name a model file or a directory"),
        (Some(_), _) => {
            return refuse("too many arguments; with `--from` there is one path and one component");
        }
        (None, _) if to.is_some() => {
            return refuse("`--to` needs `--from`, which names the old version");
        }
        (None, [old, new, rest @ ..]) if rest.len() < 2 => {
            let project = |path: &PathBuf| check::project(arguments, std::slice::from_ref(path));
            (project(old)?, project(new)?, rest.first().map(|name| name.display().to_string()))
        }
        (None, [_, _, ..]) => {
            return refuse("too many arguments; there are two versions and one component");
        }
        (None, _) => return refuse("name two versions, or a commit with `--from`"),
    };
    let found = match old.difference(&new, component.as_deref()) {
        Ok(found) => found,
        Err(error) => return Ok(fail(&error)),
    };
    if let Some(output) = output.filter(|_| !alone)
        && let Err(problem) = std::fs::write(output, found.adaptive_svg())
    {
        return refuse(format!("cannot write `{}`: {problem}", output.to_string_lossy()));
    }
    print(&if alone {
        found.adaptive_svg()
    } else if json {
        found.to_json()
    } else {
        found.to_text()
    })?;
    Ok(Verdict::Good)
}

/// Both versions of a path in a repository, and the name of the component.
fn commits(
    arguments: &Arguments,
    path: &Path,
    (from, to): (&str, Option<&str>),
    component: Option<&Path>,
) -> Outcome<(Project, Project, Option<String>)> {
    let version = |revision: Option<&str>| match revision {
        Some(revision) => {
            let mut project = check::project(arguments, &[])?;
            project.add_revision(path, revision)?;
            Ok(project)
        }
        // A file that is gone was removed.
        None if !path.exists() => check::project(arguments, &[]),
        None => check::project(arguments, &[path.to_owned()]),
    };
    let (old, new) = (version(Some(from))?, version(to)?);
    if old.components().is_empty() && new.components().is_empty() {
        return refuse(format!("neither version has a model at `{}`", path.display()));
    }
    let component = match component {
        Some(name) => name.display().to_string(),
        // A file has the name of its component, also where it does not exist.
        None if !path.is_dir() && files::is_scape(path) => {
            path.file_stem().unwrap_or_default().to_string_lossy().into_owned()
        }
        None if new.components().is_empty() => old.only_component()?,
        None => new.only_component()?,
    };
    Ok((old, new, Some(component)))
}
