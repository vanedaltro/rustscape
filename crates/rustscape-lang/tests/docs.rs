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
    let list = page("diagnostics.md");
    let list = list.split("## Meaning").next().unwrap();
    let mut codes: Vec<ErrorCode> = Vec::new();
    for (path, text) in corpus("invalid") {
        codes.extend(parse_file(&path, &text).errors().iter().map(|error| error.code));
    }
    for code in codes {
        assert!(list.contains(&format!("| `{code}` |")), "`{code}` is not documented");
    }
}

#[test]
fn examples_in_the_reference_are_models() {
    let reference = page("reference.md");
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

/// The value of a variable in an example of a page, after a run.
#[track_caller]
fn value_in(page: &str, name: &str, overrides: &[(&str, &str)], time: f64, variable: &str) -> f64 {
    let texts = blocks(page);
    let (_, _, text) =
        texts.iter().find(|(_, _, text)| text.contains(&format!("component {name}\n"))).unwrap();
    let file = format!("{name}.scape");
    let model = models::model_of(&[(&file, text)], name, overrides);
    models::values(&model, time, &[variable])[0]
}

fn page(name: &str) -> String {
    pages().into_iter().find(|(path, _)| path.ends_with(name)).unwrap().1
}

#[test]
fn the_models_about_events_run() {
    let page = page("events.md");
    let value = |name: &str, overrides: &[(&str, &str)], time: f64, variable: &str| {
        value_in(&page, name, overrides, time, variable)
    };
    let mut names: Vec<String> = Vec::new();
    for (line, tag, text) in blocks(&page) {
        assert_eq!(tag, "scape", "line {line}");
        let name = text.split_whitespace().nth(1).unwrap().to_owned();
        let project = Project::new().source(format!("{name}.scape"), text.as_str());
        assert!(project.check().is_empty(), "{}", models::text(&project.check()));
        names.push(name);
    }
    let all = ["sampler", "turnstile", "stiction", "bouncer", "relay", "conveyor", "average"];
    assert_eq!(names, all);

    models::close(value("sampler", &[], 1.0, "out"), 3.0 * f64::sin(0.85), 1e-6);
    let slower = 3.0 * f64::sin(0.75);
    models::close(value("sampler", &[("period", "1 s")], 1.2, "out"), 3.0 * f64::sin(0.25), 1e-6);
    models::close(value("sampler", &[("period", "0.6 s")], 1.0, "out"), slower, 1e-6);
    for (time, count, last) in [(3.9, 4.0, -1.0), (4.5, 1.0, -2.0)] {
        models::close(value("turnstile", &[], time, "count"), count, 0.0);
        models::close(value("turnstile", &[], time, "last"), last, 0.0);
    }
    models::close(value("stiction", &[], 0.29, "slips"), 0.0, 0.0);
    models::close(value("stiction", &[], 0.31, "slips"), 1.0, 0.0);
    models::close(value("stiction", &[], 0.31, "friction"), 1.0, 0.0);
    let speed = f64::sqrt(2.0 * 9.81);
    let after = 0.6 * speed - 9.81 * (0.7 - speed / 9.81);
    models::close(value("bouncer", &[], 0.7, "speed"), after, 1e-6);
    models::close(value("relay", &[], 0.5, "i"), 2.0, 1e-9);
    models::close(value("relay", &[], 1.5, "v"), 10.0, 1e-9);
    models::close(value("relay", &[("closed_at_start", "false")], 0.5, "v"), 10.0, 1e-9);
    models::close(value("conveyor", &[], 0.25, "fixed"), 5.0, 1e-9);
    models::close(value("conveyor", &[], 2.2, "fixed"), 1.7, 1e-6);
    models::close(value("conveyor", &[], 2.2, "slower"), 0.65, 1e-6);
    models::close(value("average", &[], 0.5, "mean_power"), 1.0, 1e-6);
    models::close(value("average", &[], 2.0, "mean_power"), 2.0, 1e-6);
    models::close(value("average", &[], 2.0, "energy"), 4.0, 1e-6);
    let run = models::run(
        &models::model_of(&[("average.scape", &blocks(&page).pop().unwrap().2)], "average", &[]),
        1.0,
    );
    assert!(run.value("integ_1").is_some() && run.value("integ_2").is_some());
}

#[test]
fn the_circuits_of_the_reference_run() {
    let reference = page("reference.md");
    let value = |name: &str, overrides: &[(&str, &str)], time: f64, variable: &str| {
        value_in(&reference, name, overrides, time, variable)
    };
    models::close(value("limited_actuators", &[], 1.5, "given(1)"), 1.5, 1e-9);
    models::close(value("limited_actuators", &[], 1.5, "given(2)"), 2.0, 1e-9);
    models::close(value("leaking_tank", &[], 8.0, "level"), 0.2, 1e-6);
    models::close(value("fan_curve", &[], 1.0, "p"), 122.0, 1e-6);
    let flow = std::f64::consts::PI * (0.0025 * 2.0 + 0.000_625);
    models::close(value("heated_pipe", &[], 0.0, "q"), flow, 1e-9);
    models::close(value("mixing_valve", &[], 0.0, "opening"), 0.5, 1e-12);
    models::close(value("mixing_valve", &[("rest", "position.open")], 0.0, "opening"), 1.0, 1e-12);
    models::close(value("torch", &[], 0.0, "lamp.i"), 0.2, 1e-9);
    models::close(value("filter_chain", &[("stages", "6")], 1.0, "highest"), 5.0, 1e-6);
    let warm = 80.0 - 60.0 * f64::exp(-1.0) + 273.15;
    models::close(value("thermometer", &[], 30.0, "T"), warm, 1e-5);
    models::close(value("settling_tank", &[], 0.0, "level"), 0.5, 1e-9);
    models::close(value("motor_brake", &[], 0.0, "t"), 5.0, 1e-9);
    models::close(value("pipe_section", &[("diameter", "5 cm")], 0.0, "contents"), 0.003_927, 1e-6);
}

#[test]
fn codes_about_the_meaning_of_models_exist() {
    let list = page("diagnostics.md");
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
    let table = list.split("## Meaning").nth(1).unwrap().split("## Solving").next().unwrap();
    let codes = table.lines().filter_map(|line| line.strip_prefix("| `")?.split('`').next());
    let codes: Vec<&str> = codes.collect();
    assert!(codes.len() > 40);
    for code in codes {
        assert!(sources.contains(&format!("\"{code}\"")), "`{code}` is not used");
    }
}
