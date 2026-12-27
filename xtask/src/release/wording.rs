//! Texts that change on the day of a release.
//!
//! Until then, nobody may be told to install something that is not there.
//! `wording.toml` has each place as it is before and after.

use std::path::Path;

use serde::Deserialize;

use crate::site::{read, write};

const LIST: &str = "xtask/src/release/wording.toml";

#[derive(Deserialize)]
struct List {
    change: Vec<Change>,
}

/// One place. `{date}` in the later text stands for the day of the release.
#[derive(Deserialize)]
struct Change {
    file: String,
    before: String,
    after: String,
}

impl Change {
    /// Whether the text is the later one. Fails if it is neither, or both.
    fn is_done(&self, text: &str) -> Result<bool, String> {
        let before = text.matches(self.before.trim_end()).count();
        let mut rest = text;
        let after = self.after.trim_end().split("{date}").all(|part| {
            let found = rest.split_once(part);
            rest = found.map_or(rest, |(_, after)| after);
            found.is_some()
        });
        match (before, after) {
            (1, false) => Ok(false),
            (0, true) => Ok(true),
            _ => Err(format!(
                "{}: this text of {LIST} is there {before} times, and the later one {}:\n{}",
                self.file,
                if after { "too" } else { "not" },
                self.before
            )),
        }
    }
}

fn list() -> Result<Vec<Change>, String> {
    let list: List =
        toml::from_str(&read(Path::new(LIST))?).map_err(|problem| format!("{LIST}: {problem}"))?;
    Ok(list.change)
}

/// A text as it is on every system.
fn text(file: &str) -> Result<String, String> {
    Ok(read(Path::new(file))?.replace("\r\n", "\n"))
}

/// Whether the texts are those after the release. Fails if only some are.
pub fn is_released() -> Result<bool, String> {
    let list = list()?;
    let mut done = 0;
    for change in &list {
        done += usize::from(change.is_done(&text(&change.file)?)?);
    }
    if done != 0 && done != list.len() {
        return Err(format!("{done} of {} texts are those after the release", list.len()));
    }
    Ok(done != 0)
}

/// Prints all changes.
pub fn show() -> Result<(), String> {
    let state = if is_released()? { "after" } else { "before" };
    for Change { file, before, after } in list()? {
        println!("== {file}\n-- before\n{before}\n-- after\n{after}");
    }
    println!("The texts are those {state} the release.");
    Ok(())
}

/// Whether a text is a day such as 2027-01-31.
fn is_day(date: &str) -> bool {
    let parts: Vec<&str> = date.split('-').collect();
    let [year, month, day] = parts[..] else { return false };
    let number = |part: &str, count| {
        let right = part.len() == count && part.bytes().all(|c| c.is_ascii_digit());
        right.then(|| part.parse::<u32>().ok()).flatten()
    };
    let (Some(year), Some(month), Some(day)) = (number(year, 4), number(month, 2), number(day, 2))
    else {
        return false;
    };
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let last = match month {
        2 => 28 + u32::from(leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return false,
    };
    (1..=last).contains(&day)
}

/// Changes all texts for a release on a day such as 2027-01-31.
pub fn change(date: &str) -> Result<(), String> {
    if !is_day(date) {
        return Err(format!("`{date}` is no date such as 2027-01-31"));
    }
    if is_released()? {
        return Err("the texts are already those after the release".to_owned());
    }
    for Change { file, before, after } in list()? {
        let own = text(&file)?;
        let after = after.trim_end().replace("{date}", date);
        write(Path::new(&file), own.replace(before.trim_end(), &after).as_bytes())?;
        eprintln!("changed {file}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_there_in_one_form() {
        crate::at_root();
        is_released().unwrap();
    }

    #[test]
    fn only_a_day_that_exists_is_written_into_the_texts() {
        for day in ["2027-01-31", "2028-02-29", "2027-12-01"] {
            assert!(is_day(day), "{day}");
        }
        for day in ["2027-13-01", "2027-02-29", "2027-00-10", "2027-1-31", "31-01-2027", "soon"] {
            assert!(!is_day(day), "{day}");
        }
    }

    #[test]
    fn a_text_is_found_before_and_after() {
        let own = Change {
            file: "a.md".to_owned(),
            before: "Not there yet\n".to_owned(),
            after: "Version 1 of {date}, now\n".to_owned(),
        };
        assert_eq!(own.is_done("a\nNot there yet\nb"), Ok(false));
        assert_eq!(own.is_done("a\nVersion 1 of 2027-01-31, now\nb"), Ok(true));
        assert!(own.is_done("neither").is_err());
        assert!(own.is_done("Not there yet, Not there yet").is_err());
        assert!(own.is_done("Not there yet. Version 1 of 2027-01-31, now").is_err());
    }
}
