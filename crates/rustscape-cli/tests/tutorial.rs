//! Follows the pages in `docs/tutorial` and the front page: runs every command in
//! them and compares what they show.

mod common;

use std::collections::HashMap;
use std::path::Path;

use common::{Directory, repository};
use rustscape::waves::{Coefficients, Complex, Matrix, ReadOptions, open};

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
            let fails = |line: &&str| {
                ["error[", "error:", "No design"].iter().any(|start| line.starts_with(start))
                    || line.contains(": the damping is below zero")
            };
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

/// The page about the wave energy converter, and a copy of its files that finds the
/// packages.
fn converter() -> (String, Directory) {
    let here = Directory::new();
    copy(&repository().join("docs/tutorial/rm3"), &here.0.join("rm3"));
    let packs = repository().join("packs").display().to_string().replace('\\', "/");
    // Windows begins the full names of paths with this.
    let packs = packs.trim_start_matches("//?/");
    let project = here.read("rm3/rustscape.toml");
    assert_eq!(project.matches("../../../packs/").count(), 3);
    here.write("rm3/rustscape.toml", project.replace("../../../packs", packs));
    let page = page("wave-energy.md");
    let install = blocks(&page, "sh").remove(0).1;
    here.run(&words(install.trim_end())[1..]).with(0);
    (page, here)
}

/// The years with long seas are too long for a test; the page says so.
#[test]
fn a_wave_energy_converter_does_what_is_shown() {
    let (page, here) = converter();
    let count = follow(&page, &here);
    assert_eq!(count, 13);
    // The moorings in the file are those that the command wrote.
    let command = words(
        page.lines()
            .find_map(|line| line.strip_prefix("$ rustscape waves moor "))
            .expect("the command for moorings"),
    );
    let arguments = ["waves", "moor"].into_iter().chain(command.iter().map(String::as_str));
    let item = here.run(&arguments.collect::<Vec<_>>()).with(0).output;
    let plain = |text: &str| text.split_whitespace().collect::<String>();
    assert!(plain(&here.read("rm3/moored.scape")).contains(&plain(&item)), "{item}");
}

#[test]
fn the_files_of_the_wave_energy_converter_are_those_of_the_text() {
    let page = page("wave-energy.md");
    let shown = ["scape", "toml", "csv"].map(|tag| blocks(&page, tag)).concat();
    let mut count = 0;
    for entry in std::fs::read_dir(repository().join("docs/tutorial/rm3")).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        // Written by the commands of the page, if somebody followed it here.
        if [".rustscape", "rustscape.lock", "water.scape", "plane.scape"].contains(&&*name) {
            continue;
        }
        assert!(page.contains(&format!("`rm3/{name}`")), "{name} is not named");
        if ["rm3.h5", "LICENSE", "ORIGIN.txt"].contains(&&*name) {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        assert!(shown.iter().any(|(_, block)| *block == text), "{name} is not shown");
        count += 1;
    }
    assert_eq!(count, shown.len(), "a block has no file");
}

/// The columns of a table, by their names without units.
fn columns(text: &str) -> HashMap<String, Vec<f64>> {
    let mut lines = text.lines();
    let names = lines.next().unwrap().split(',').map(|name| name.split(" [").next().unwrap());
    let mut own: Vec<(String, Vec<f64>)> = names.map(|name| (name.to_owned(), vec![])).collect();
    for line in lines {
        for ((_, column), value) in own.iter_mut().zip(line.split(',')) {
            column.push(value.parse().unwrap());
        }
    }
    own.into_iter().collect()
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / f64::from(u32::try_from(values.len()).unwrap())
}

fn largest(values: &[f64]) -> f64 {
    values.iter().fold(0.0, |most, own| own.abs().max(most))
}

/// Fails if the page does not have a text with numbers of a run.
fn says(page: &str, text: &str) {
    assert!(page.contains(text), "the page does not say `{text}`");
}

/// Writes the bodies with a command of the page.
fn bodies(page: &str, here: &Directory, word: &str) {
    let mut lines = page.lines().filter_map(|line| line.strip_prefix("$ rustscape waves write "));
    let command = lines.find(|line| line.contains(word)).unwrap();
    let command = format!("waves write {}", command.trim_end_matches(" --overwrite"));
    here.run(&[words(&command), vec!["--overwrite".into()]].concat()).with(0);
}

/// The heights of both bodies and the power of the damper for a wave of one metre, from
/// the equation of motion for one frequency.
fn from_the_table(own: &Coefficients, w: f64, damping: f64) -> [f64; 3] {
    let next = own.frequencies.partition_point(|one| *one < w);
    let (low, high) = (own.frequencies[next - 1], own.frequencies[next]);
    let part = (w - low) / (high - low);
    let places = [2, 8];
    let at = |list: &[Matrix], row: usize, column: usize| {
        let one = |k: usize| {
            f64::midpoint(
                list[k][(places[row], places[column])],
                list[k][(places[column], places[row])],
            )
        };
        one(next - 1) * (1.0 - part) + one(next) * part
    };
    let term = |row: usize, column: usize| {
        let (mut mass, mut loss) =
            (at(&own.added_mass, row, column), at(&own.damping, row, column));
        loss += if row == column { damping } else { -damping };
        let mut still = 0.0;
        if row == column {
            let body = &own.bodies[row];
            mass += own.density * body.volume.unwrap();
            still = body.stiffness.as_ref().unwrap()[(2, 2)];
        }
        Complex::new(still - w * w * mass, w * loss)
    };
    let force = places.map(|place| own.wave_force(place, w, 0.0).unwrap());
    let cross = |a: Complex, b: Complex, c: Complex, d: Complex| a * d + (b * c).times(-1.0);
    let whole = cross(term(0, 0), term(0, 1), term(1, 0), term(1, 1)).size();
    let float = cross(force[0], term(0, 1), force[1], term(1, 1));
    let spar = cross(term(0, 0), force[0], term(1, 0), force[1]);
    let slide = (float + spar.times(-1.0)).size() / whole;
    [float.size() / whole, spar.size() / whole, 0.5 * damping * (w * slide).powi(2)]
}

/// The numbers in the text about the damper and the moorings.
#[test]
fn the_text_about_the_damped_converter_has_the_numbers_of_its_runs() {
    let (page, here) = converter();
    bodies(&page, &here, "--sea regular");
    let run = |name: &str, more: &str| {
        let line =
            format!("run rm3 {name} --record brake.absorbed --record bodies.*_joint.* {more}");
        columns(&here.run(&words(&line)).with(0).output)
    };
    let more = "--record bodies.*.power --stop \"168 s\" --interval \"0.05 s\"";
    let own = run("damped", more);
    let end = &own["time"].iter().position(|time| *time > 152.0 + 1e-6).unwrap();
    let last = |name: &str| &own[name][*end..];
    let [float, spar] =
        ["float", "spar"].map(|name| largest(last(&format!("bodies.{name}_joint.q"))));
    says(&page, &format!("float moves by {float:.2} m up and down, and the spar by {spar:.2} m"));
    let [waves, wake] =
        ["sea", "wake"].map(|name| 1e-3 * mean(last(&format!("bodies.{name}.power"))));
    let taken = mean(last("brake.absorbed"));
    says(&page, &format!("**{taken:.1} kW**"));
    says(&page, &format!("waves to the bodies | {waves:.1} |"));
    says(&page, &format!("that the bodies make | {wake:.1} |"));
    says(&page, &format!("Into the damper | {taken:.1} |"));
    assert!((waves - wake - taken).abs() < 1e-3 * waves, "{waves} {wake} {taken}");

    // Against the table itself.
    let table = open(&here.0.join("rm3/rm3.h5"), &ReadOptions::default()).unwrap();
    let w = std::f64::consts::TAU / 8.0;
    let [a, b, power] = from_the_table(&table, w, 1.2e6);
    let (a, b, power) = (1.25 * a, 1.25 * b, 1.25e-3 * 1.25 * power);
    says(&page, &format!("gives {a:.2} m, {b:.2} m and {power:.1} kW"));
    assert!((float / a - 1.0).abs() < 3e-3 && (taken / power - 1.0).abs() < 3e-3);
    let passing = 1000.0 * 9.81_f64.powi(2) * 2.5_f64.powi(2) * 8.0 / 32e3 / std::f64::consts::PI;
    says(&page, &format!("carries {passing:.1} kW through each metre"));
    says(&page, &format!("what passes through {:.1} m", taken / passing));

    bodies(&page, &here, "--motions heave --repair --sea jonswap");
    let own = run("damped", "--stop \"660 s\" --interval \"0.1 s\"");
    says(&page, &format!("up to {:.1} MW for a moment", 1e-3 * largest(&own["brake.absorbed"])));
    bodies(&page, &here, "--motions surge,heave,pitch");
    let own = run("moored_damper", "--stop \"660 s\" --interval \"0.2 s\"");
    let away = largest(&own["bodies.spar_joint.q1"]);
    says(&page, &format!("The spar goes up to {away:.2} m along"));
    let tilt = largest(&own["bodies.spar_joint.q3"]).to_degrees();
    says(&page, &format!("tilts by up to {tilt:.1} degrees"));
}

/// What the text computes from the tables on the page.
#[test]
fn the_text_about_the_converter_agrees_with_its_tables() {
    let page = page("wave-energy.md");
    let work = |from: &str| -> Vec<f64> {
        let lines = page[page.find(from).unwrap()..].lines().skip(3).take(5);
        lines.map(|line| line.split(',').nth(1).unwrap().parse().unwrap()).collect()
    };
    let free = work("$ rustscape run rm3 damped --stop \"660 s\"");
    let moored = work("$ rustscape run rm3 moored_damper");
    says(&page, &format!("that is {:.1} kW on average", (free[4] - free[0]) / 0.48));
    let steps = free.windows(2).map(|pair| (pair[1] - pair[0]) / 0.12);
    let (low, high) =
        steps.fold((f64::MAX, 0.0), |(low, high), own| (f64::min(low, own), f64::max(high, own)));
    says(&page, &format!("{low:.0} kW in one interval of two minutes, {high:.0} kW in another"));
    let less = 100.0 * (1.0 - moored[4] / free[4]);
    says(&page, &format!("after 600 s is {less:.1} % less than without moorings"));
    says(&page, "160.0,38.1642\n168.0,40.4577");
    says(&page, &format!("gives {:.3} MJ in 8 s", 40.4577 - 38.1642));

    // The long study, which was run by hand, agrees with itself.
    let cells = |start: &str| -> Vec<f64> {
        let line = page.lines().find(|line| line.starts_with(start)).unwrap();
        let cells = line.trim_matches('|').split('|');
        cells.filter_map(|cell| cell.split_whitespace().next()?.parse().ok()).collect()
    };
    let rows = ["| 1 m |", "| 1.5 m |", "| 2.5 m |", "| 3.5 m |", "| 4.5 m |"].map(cells);
    let whole: f64 = rows.iter().map(|row| row[5]).sum();
    assert!((whole - 686.0).abs() < 1.5, "{whole}");
    for row in &rows {
        assert!((row[2] * row[4] * 1e-3 - row[5]).abs() < 1.0, "{row:?}");
    }
    let last = |column: usize| rows[3][column] + rows[4][column];
    let (hours, energy) = (100.0 * last(2) / 8760.0, 100.0 * last(5) / whole);
    says(&page, &format!("{hours:.0} % of the hours and {energy:.0} % of the energy"));
}

/// The best damping for regular waves is the one that the equation of motion gives.
#[test]
fn the_best_damping_on_the_page_follows_from_the_table() {
    let page = page("wave-energy.md");
    let folder = repository().join("docs/tutorial/rm3");
    let table = open(&folder.join("rm3.h5"), &ReadOptions::default()).unwrap();
    let site = columns(&std::fs::read_to_string(folder.join("made_up_site.csv")).unwrap());
    // The energy of a year in MWh.
    let year = |damping: f64| -> f64 {
        let one = |k: usize| {
            let power = from_the_table(&table, std::f64::consts::TAU / site["Tp"][k], damping)[2];
            1e-6 * site["hours"][k] * power * (0.5 * site["Hs"][k]).powi(2)
        };
        (0..site["Tp"].len()).map(one).sum()
    };
    let all = (100..1000).map(|k| 1e4 * f64::from(k));
    let best = all.max_by(|a, b| year(*a).total_cmp(&year(*b))).unwrap();
    let shown = |start: &str| -> f64 {
        let line = page.lines().find_map(|line| line.trim_start().strip_prefix(start)).unwrap();
        line.split_whitespace().next().unwrap().parse().unwrap()
    };
    let near = |a: f64, b: f64, part: f64| assert!((a / b - 1.0).abs() < part, "{a} {b}");
    near(1e3 * shown("brake.damping = "), best, 0.02);
    near(shown("with the values of the model: "), year(1.2e6), 0.005);
    near(shown("with the best design: "), year(best), 0.005);
}

/// The table of what each part takes on the way to the grid.
#[test]
fn the_table_of_losses_is_that_of_the_run() {
    let (page, here) = converter();
    bodies(&page, &here, "--motions heave --repair --sea jonswap");
    let done = here.run(&words(
        "run rm3 to_grid --phasor \"50 Hz\" --stop \"360 s\" --record meter.energy --energy",
    ));
    let done = done.with(0);
    let row = |name: &str| -> Vec<f64> {
        let mut rows = done.errors.lines().map(|line| line.split_whitespace().collect::<Vec<_>>());
        let row = rows.find(|row| row.len() == 5 && row[0] == name).unwrap();
        row[1..].iter().map(|own| 1e-6 * own.parse::<f64>().unwrap()).collect()
    };
    let bodies = row("converter.bodies");
    let taken = bodies[0] - bodies[1];
    let given = -row("store")[1];
    let whole = taken + given;
    says(&page, &format!("by the generator | {taken:.2} | |"));
    says(&page, &format!("lower than they began | {given:.2} | |"));
    says(&page, &format!("| **{whole:.2}** | **100 %** |"));
    let mut sum = 0.0;
    for (name, text) in [
        ("converter.take_off.generator.iron", "Lost in the iron of the generator"),
        ("converter.take_off.generator.winding", "Lost in its winding"),
        ("converter.take_off.converter", "Lost in its converter"),
        ("store", "Lost in the capacitors"),
        ("inverter", "Lost in the inverter"),
        ("transformer", "Lost in the transformer"),
    ] {
        let lost = row(name)[2];
        says(&page, &format!("| {text} | {lost:.2} | {:.1} % |", 100.0 * lost / whole));
        sum += lost;
    }
    let grid = row("grid")[2];
    says(&page, &format!("**{grid:.2}** | **{:.1} %** |", 100.0 * grid / whole));
    assert!((sum + grid - whole).abs() < 1e-3 * whole, "{sum} {grid} {whole}");
    let after: f64 = ["store", "inverter", "transformer"].iter().map(|name| row(name)[2]).sum();
    let part = 100.0 * after / (after + grid);
    says(&page, &format!("what comes after the line lost {part:.1} % of what they got"));
}

/// The shortened file has the numbers of the whole one, a part of which another test
/// has as text.
#[test]
fn the_coefficients_are_those_of_wec_sim() {
    let own =
        open(&repository().join("docs/tutorial/rm3/rm3.h5"), &ReadOptions::default()).unwrap();
    let whole = repository().join("crates/rustscape/tests/wec_sim/rm3_heave.csv");
    let whole = columns(&std::fs::read_to_string(whole).unwrap());
    assert_eq!((own.frequencies.len(), whole["w"].len()), (130, 260));
    for k in 0..130 {
        let known = |name: &str| whole[name][2 * k + 1];
        let same = |found: f64, name: &str| {
            let near = 1e-5 * known(name).abs() + 1e-9 * largest(&whole[name]);
            assert!((found - known(name)).abs() <= near, "{name}: {found} {}", known(name));
        };
        same(own.frequencies[k], "w");
        for (row, to) in [(2, "f"), (8, "s")] {
            for (column, from) in [(2, "f"), (8, "s")] {
                same(own.added_mass[k][(row, column)], &format!("a_{to}{from}"));
                same(own.damping[k][(row, column)], &format!("b_{to}{from}"));
            }
        }
        for (row, name) in [(2, "float"), (8, "spar")] {
            same(own.excitation[0][row][k].re, &format!("f_{name}_re"));
            same(own.excitation[0][row][k].im, &format!("f_{name}_im"));
        }
    }
}

#[test]
fn output_is_compared_with_rounding() {
    assert!(same("5.6891", "5.689084114807924") && !same("5.6891", "5.6889"));
    assert!(same("0.0", "7.1e-54") && same("8.10003e-5", "8.100034e-5"));
    assert!(!same("5.8939", "5.89382") && !same("11", "12") && same("a", "a"));
    assert!(fits(&["a", "...", "d"], &["a", "b", "c", "d"]) && !fits(&["a"], &["a", "b"]));
}
