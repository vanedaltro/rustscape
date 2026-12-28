//! Follows the pages in `docs/tutorial` and the front page: runs every command in
//! them and compares what they show.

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
const PAGES: [(&str, &[&str]); 4] = [
    ("README.md", &["circuit", "charger", "cooling"]),
    ("verilog-a.md", &["verilog"]),
    ("robot-arm.md", &["arm"]),
    ("measurement.md", &["measurement"]),
];

/// The files of the example that the page about the robot arm uses.
const ARM: [&str; 3] = ["robot_arm.scape", "robot_arm.step", "joint_drive.scape"];

fn page(name: &str) -> String {
    let path = repository().join("docs/tutorial").join(name);
    std::fs::read_to_string(path).unwrap().replace("\r\n", "\n")
}

/// Runs the commands of a page and returns how many there are.
fn follow(page: &str, here: &Directory) -> usize {
    let mut count = 0;
    for (line, block) in blocks(page, "console") {
        assert!(block.starts_with("$ "), "line {line}: a command is missing");
        for step in block.split("$ ").skip(1) {
            let mut lines = step.trim_end().lines();
            let command = lines.next().unwrap();
            let shown: Vec<&str> = lines.collect();
            let words = words(command);
            assert_eq!(words[0], "rustscape", "line {line}");
            let done = here.run(&words[1..]);
            let fails = |line: &&str| line.starts_with("error") || line.starts_with("No design");
            let failed = shown.iter().any(fails);
            assert_eq!(done.code, Some(i32::from(failed)), "line {line}: {done:?}");
            // Windows writes the paths of files in its own way.
            let text = (done.output + &done.errors).replace('\\', "/");
            let found: Vec<&str> = text.trim_end().lines().collect();
            assert!(fits(&shown, &found), "`{command}` in line {line} shows\n{text}");
            count += 1;
        }
    }
    count
}

#[test]
fn every_command_does_what_is_shown() {
    let here = Directory::new();
    copy(&repository().join("docs/tutorial"), &here.0);
    let command = blocks(&page("robot-arm.md"), "sh").remove(0).1;
    for file in ARM {
        assert!(command.contains(&format!(" ../examples/robot/{file} ")), "{file} is not copied");
        std::fs::copy(
            repository().join("docs/examples/robot").join(file),
            here.0.join("arm").join(file),
        )
        .unwrap();
    }
    let count: usize = PAGES.iter().map(|(name, _)| follow(&page(name), &here)).sum();
    assert!(count >= 20, "only {count} commands were found");
}

#[test]
fn the_front_page_shows_what_happens() {
    let page = std::fs::read_to_string(repository().join("README.md")).unwrap();
    let page = page.replace("\r\n", "\n");
    let here = Directory::new();
    copy(&repository().join("docs/examples"), &here.0.join("docs/examples"));
    assert_eq!(follow(&page, &here), 1);
    let model = std::fs::read_to_string(here.0.join("docs/examples/motor.scape")).unwrap();
    assert_eq!(blocks(&page, "scape")[0].1, model.replace("\r\n", "\n"));
    // The commands whose output is not shown.
    let mut count = 0;
    for (line, block) in blocks(&page, "sh") {
        for command in block.lines().filter(|command| command.starts_with("rustscape ")) {
            let done = here.run(&words(command)[1..]);
            assert_eq!(done.code, Some(0), "line {line}: {done:?}");
            count += 1;
        }
    }
    assert_eq!(count, 2);
}

#[test]
fn the_files_are_those_of_the_text() {
    for (name, directories) in PAGES {
        let page = page(name);
        let shown = ["scape", "verilog", "json"].map(|tag| blocks(&page, tag)).concat();
        let mut count = 0;
        for directory in directories {
            let files = repository().join("docs/tutorial").join(directory);
            for entry in std::fs::read_dir(files).unwrap() {
                let path = entry.unwrap().path();
                // Tests and their stored curves belong to another guide.
                let shown_name = path.file_name().unwrap().to_str().unwrap();
                if shown_name.contains(".test") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
                let name = format!("{directory}/{shown_name}");
                assert!(page.contains(&format!("`{name}`")), "{name} is not named");
                // Tables are too long to show them.
                if name.ends_with("csv") {
                    continue;
                }
                assert!(shown.iter().any(|(_, block)| *block == text), "{name} is not shown");
                count += 1;
            }
        }
        assert_eq!(count, shown.len(), "a block of {name} has no file");
    }
}

/// The tables about cooling are a part of the data of the battery package.
#[test]
fn the_measurement_is_that_of_the_package() {
    let read = |name: &str| {
        let text = std::fs::read_to_string(repository().join(name)).unwrap();
        let rows = text.lines().filter(|line| !line.starts_with('#'));
        rows.map(|line| line.split(',').map(str::to_owned).collect()).collect::<Vec<Vec<String>>>()
    };
    let all = read("packs/battery/data/lg_m50.csv");
    let place = |name: &str| all[0].iter().position(|own| own == name).unwrap();
    for cell in ["2", "3", "4"] {
        let own = read(&format!("docs/tutorial/measurement/cell-{cell}.csv"));
        let columns: Vec<usize> = own[0].iter().map(|name| place(name)).collect();
        let rest =
            |row: &&Vec<String>| row[place("cell")] == cell && row[place("current_A")] == "0";
        let expected = all.iter().filter(rest);
        let expected: Vec<Vec<String>> =
            expected.map(|row| columns.iter().map(|k| row[*k].clone()).collect()).collect();
        assert_eq!(own[1..], expected);
    }
}

#[test]
fn output_is_compared_with_rounding() {
    assert!(same("5.6891", "5.689084114807924") && !same("5.6891", "5.6889"));
    assert!(same("0.0", "7.1e-54") && same("8.10003e-5", "8.100034e-5"));
    assert!(!same("5.8939", "5.89382") && !same("11", "12") && same("a", "a"));
    assert!(fits(&["a", "...", "d"], &["a", "b", "c", "d"]) && !fits(&["a"], &["a", "b"]));
}
