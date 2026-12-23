//! Parses the examples in `docs/language` and compares its tables with the code.

mod support;

use std::path::{Path, PathBuf};

use rustscape_lang::model::Project;
use rustscape_lang::syntax::{ErrorCode, Profile, parse};
use support::{check, corpus, models, parse_file};

fn pages() -> Vec<(PathBuf, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/language");
    let mut paths: Vec<_> =
        std::fs::read_dir(root).unwrap().map(|entry| entry.unwrap().path()).collect();
    paths.retain(|path| path.extension().is_some_and(|extension| extension == "md"));
    paths.sort();
    paths.into_iter().map(|path| (path.clone(), std::fs::read_to_string(path).unwrap())).collect()
}

/// The fenced blocks of a page with their first line and their tag.
fn blocks(page: &str) -> Vec<(usize, String, String)> {
    let mut blocks = Vec::new();
    let mut open: Option<(usize, String, String)> = None;
    for (index, line) in page.lines().enumerate() {
        match (line.trim_start().strip_prefix("```"), &mut open) {
            (Some(tag), None) => open = Some((index + 2, tag.trim().to_owned(), String::new())),
            (Some(_), Some(_)) => blocks.extend(open.take()),
            (None, Some((_, _, text))) => {
                text.push_str(line);
                text.push('\n');
            }
            (None, None) => {}
        }
    }
    assert!(open.is_none(), "a fenced block does not end");
    blocks
}

#[test]
fn examples_in_the_documentation_parse() {
    let mut count = 0;
    for (path, page) in pages() {
        for (line, tag, text) in blocks(&page) {
            let profile = match tag.as_str() {
                "ssc" => Profile::Compatible,
                "scape" => Profile::Native,
                _ => continue,
            };
            let place = format!("{}:{line}", path.display());
            let file = parse(&place, &text, profile);
            let messages: Vec<_> = file.diagnostics().iter().map(ToString::to_string).collect();
            assert!(file.is_valid(), "block at {place}:\n{}", messages.join("\n"));
            check(&text);
            count += 1;
        }
    }
    assert!(count > 10, "only {count} examples were found");
}

#[test]
fn every_error_code_in_the_corpus_is_documented() {
    let grammar = pages().into_iter().find(|(path, _)| path.ends_with("grammar.md")).unwrap().1;
    let mut codes: Vec<ErrorCode> = Vec::new();
    for (path, text) in corpus("invalid") {
        codes.extend(parse_file(&path, &text).errors().iter().map(|error| error.code));
    }
    for code in codes {
        assert!(grammar.contains(&format!("| `{code}` |")), "`{code}` is not documented");
    }
}

#[test]
fn examples_in_the_reference_are_models() {
    let reference = pages().into_iter().find(|(path, _)| path.ends_with("reference.md")).unwrap().1;
    let mut count = 0;
    for (line, tag, text) in blocks(&reference) {
        if tag != "scape" {
            continue;
        }
        let mut words = text.split_whitespace();
        words.find(|word| matches!(*word, "component" | "domain")).unwrap();
        let name = words.next().unwrap();
        let project = Project::new().source(format!("{name}.scape"), text.as_str());
        let messages = models::text(&project.check());
        assert!(messages.is_empty(), "block at line {line}:\n{messages}");
        if text.starts_with("component") || text.starts_with("import") {
            let whole = match project.model(name, &[]) {
                Ok(_) => true,
                // A part of a circuit is no model of its own.
                Err(errors) => errors.iter().all(|e| e.code.as_deref() == Some("no-reference")),
            };
            assert!(whole, "block at line {line}");
        }
        count += 1;
    }
    assert!(count >= 9, "only {count} examples were found");
}

#[test]
fn the_circuits_of_the_reference_run() {
    let reference = pages().into_iter().find(|(path, _)| path.ends_with("reference.md")).unwrap().1;
    let value = |name: &str, overrides: &[(&str, &str)], time: f64, variable: &str| {
        let texts = blocks(&reference);
        let (_, _, text) = texts
            .iter()
            .find(|(_, _, text)| text.contains(&format!("component {name}\n")))
            .unwrap();
        let file = format!("{name}.scape");
        let model = models::model_of(&[(&file, text)], name, overrides);
        models::values(&model, time, &[variable])[0]
    };
    models::close(value("torch", &[], 0.0, "lamp.i"), 0.2, 1e-9);
    models::close(value("filter_chain", &[("stages", "6")], 1.0, "highest"), 5.0, 1e-6);
    let warm = 80.0 - 60.0 * f64::exp(-1.0) + 273.15;
    models::close(value("thermometer", &[], 30.0, "T"), warm, 1e-5);
    models::close(value("settling_tank", &[], 0.0, "level"), 0.5, 1e-9);
    models::close(value("motor_brake", &[], 0.0, "t"), 5.0, 1e-9);
    models::close(value("pipe_section", &[("diameter", "5 cm")], 0.0, "contents"), 0.003_927, 1e-6);
}

#[test]
fn codes_of_the_reference_exist() {
    let reference = pages().into_iter().find(|(path, _)| path.ends_with("reference.md")).unwrap().1;
    let mut sources = String::new();
    for directory in ["src/model", "src/value", "src/value/functions", "../rustscape-ir/src"] {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join(directory);
        for entry in std::fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            if path.is_file() {
                sources += &std::fs::read_to_string(path).unwrap();
            }
        }
    }
    let table = reference.split("## Messages").nth(1).unwrap();
    let codes = table.lines().filter_map(|line| line.strip_prefix("| `")?.split('`').next());
    let codes: Vec<&str> = codes.collect();
    assert!(codes.len() > 40);
    for code in codes {
        assert!(sources.contains(&format!("\"{code}\"")), "`{code}` is not used");
    }
}
