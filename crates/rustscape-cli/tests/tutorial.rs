//! Follows the pages in `docs/tutorial`: runs every command in them and compares
//! what they show.

mod common;

use std::path::Path;

use common::{Directory, repository};

/// The fenced blocks with a tag, each with its first line.
fn blocks(page: &str, wanted: &str) -> Vec<(usize, String)> {
    let mut blocks = Vec::new();
    let mut open: Option<(bool, usize, String)> = None;
    for (index, line) in page.lines().enumerate() {
        match (line.strip_prefix("```"), &mut open) {
            (Some(tag), None) => open = Some((tag == wanted, index + 2, String::new())),
            (Some(_), Some(_)) => {
                let (fits, line, text) = open.take().unwrap();
                blocks.extend(fits.then_some((line, text)));
            }
            (None, Some((_, _, text))) => text.extend([line, "\n"]),
            (None, None) => {}
        }
    }
    assert!(open.is_none(), "a block does not end");
    blocks
}

/// Splits a command at spaces outside of double quotes.
fn words(command: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut quoted = false;
    for c in command.chars() {
        match c {
            '"' => quoted = !quoted,
            ' ' if !quoted => words.push(String::new()),
            _ => words.last_mut().unwrap().push(c),
        }
    }
    assert!(!quoted, "{command}");
    words.retain(|word| !word.is_empty());
    words
}

/// Whether a piece of output is what is shown. Numbers with decimals must be
/// what is found after rounding, with a little room for other machines.
fn same(shown: &str, found: &str) -> bool {
    let digits = |text: &str| {
        let number = text.split(['e', 'E']).next().unwrap_or_default();
        number.split_once('.').map(|(_, digits)| i32::try_from(digits.len()).unwrap())
    };
    let (Some(digits), Ok(a), Ok(b)) = (digits(shown), shown.parse::<f64>(), found.parse::<f64>())
    else {
        return shown == found;
    };
    let exponent = shown.split(['e', 'E']).nth(1).map_or(0, |text| text.parse().unwrap());
    (a - b).abs() <= 0.6 * 10_f64.powi(exponent - digits)
}

fn same_line(shown: &str, found: &str) -> bool {
    let split = |text: &str| -> Vec<String> {
        text.split([' ', ',']).filter(|part| !part.is_empty()).map(str::to_owned).collect()
    };
    let (shown, found) = (split(shown), split(found));
    shown.len() == found.len() && shown.iter().zip(&found).all(|(a, b)| same(a, b))
}

/// Compares lines; `...` stands for any number of them.
fn fits(shown: &[&str], found: &[&str]) -> bool {
    match shown.split_first() {
        None => found.is_empty(),
        Some((&"...", rest)) => (0..=found.len()).any(|skipped| fits(rest, &found[skipped..])),
        Some((first, rest)) => {
            found.first().is_some_and(|line| same_line(first, line)) && fits(rest, &found[1..])
        }
    }
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let to = to.join(path.file_name().unwrap());
        if path.is_dir() {
            copy(&path, &to);
        } else {
            std::fs::copy(&path, to).unwrap();
        }
    }
}

/// Each page with the directories of its files.
const PAGES: [(&str, &[&str]); 2] =
    [("README.md", &["circuit", "charger", "cooling"]), ("verilog-a.md", &["verilog"])];

fn page(name: &str) -> String {
    let path = repository().join("docs/tutorial").join(name);
    std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

#[test]
fn every_command_does_what_is_shown() {
    let here = Directory::new();
    copy(&repository().join("docs/tutorial"), &here.0);
    let mut count = 0;
    let all = PAGES.iter().flat_map(|(name, _)| blocks(&page(name), "console"));
    for (line, block) in all {
        assert!(block.starts_with("$ "), "line {line}: a command is missing");
        for step in block.split("$ ").skip(1) {
            let mut lines = step.trim_end().lines();
            let command = lines.next().unwrap();
            let shown: Vec<&str> = lines.collect();
            let words = words(command);
            assert_eq!(words[0], "rustscape", "line {line}");
            let done = here.run(&words[1..]);
            let failed = shown.iter().any(|line| line.starts_with("error"));
            assert_eq!(done.code, Some(i32::from(failed)), "line {line}: {done:?}");
            // Windows writes the paths of files in its own way.
            let text = (done.output + &done.errors).replace('\\', "/");
            let found: Vec<&str> = text.trim_end().lines().collect();
            assert!(fits(&shown, &found), "`{command}` in line {line} shows\n{text}");
            count += 1;
        }
    }
    assert!(count >= 20, "only {count} commands were found");
}

#[test]
fn the_files_are_those_of_the_text() {
    for (name, directories) in PAGES {
        let page = page(name);
        let shown = [blocks(&page, "scape"), blocks(&page, "verilog")].concat();
        let mut count = 0;
        for directory in directories {
            let files = repository().join("docs/tutorial").join(directory);
            for entry in std::fs::read_dir(files).unwrap() {
                let path = entry.unwrap().path();
                let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
                let name = format!("{directory}/{}", path.file_name().unwrap().to_str().unwrap());
                assert!(shown.iter().any(|(_, block)| *block == text), "{name} is not shown");
                assert!(page.contains(&format!("`{name}`")), "{name} is not named");
                count += 1;
            }
        }
        assert_eq!(count, shown.len(), "a block of {name} has no file");
    }
}

#[test]
fn output_is_compared_with_rounding() {
    assert!(same("5.6891", "5.689084114807924") && !same("5.6891", "5.6889"));
    assert!(same("0.0", "7.1e-54") && same("8.10003e-5", "8.100034e-5"));
    assert!(!same("5.8939", "5.89382") && !same("11", "12") && same("a", "a"));
    assert!(fits(&["a", "...", "d"], &["a", "b", "c", "d"]) && !fits(&["a"], &["a", "b"]));
}
