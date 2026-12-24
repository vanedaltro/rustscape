//! Compares the scenario files of several languages bit for bit.
//! `bindings/scenario/README.md` describes them.

use std::path::{Path, PathBuf};

const FIRST: &str = "rustscape-scenario 1";

/// Compares files with the first of them, or all files in `target/scenario`.
pub fn compare(names: &[&str]) -> Result<(), String> {
    let mut paths: Vec<PathBuf> = names.iter().map(PathBuf::from).collect();
    if paths.is_empty() {
        let directory = Path::new("target/scenario");
        let entries = std::fs::read_dir(directory)
            .map_err(|error| format!("{error}: {}", directory.display()))?;
        paths = entries.flatten().map(|entry| entry.path()).collect();
        paths.retain(|path| path.extension().is_some_and(|ending| ending == "txt"));
        paths.sort();
    }
    let [first, others @ ..] = paths.as_slice() else { return Err("there are no files".into()) };
    if others.is_empty() {
        return Err(format!("there is only {}", first.display()));
    }
    let read = |path: &Path| {
        let name = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|error| format!("{name}: {error}"))?;
        check(&text).map_err(|problem| format!("{name}: {problem}"))?;
        Ok::<_, String>((name, text))
    };
    let (name, text) = read(first)?;
    let mut problems = Vec::new();
    for other in others {
        let (other, own) = read(other)?;
        match difference(&text, &own) {
            Some(problem) => problems.push(format!("{name} and {other} differ {problem}")),
            None => eprintln!("{name} and {other} are the same"),
        }
    }
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
}

fn number(digits: &str) -> Option<f64> {
    let fits = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
    let right = digits.len() == 16 && digits.chars().all(fits);
    right.then(|| u64::from_str_radix(digits, 16).ok().map(f64::from_bits)).flatten()
}

/// Whether a file has the right form and is complete.
fn check(text: &str) -> Result<(), String> {
    let mut lines = text.lines().enumerate();
    if lines.next().map(|(_, line)| line) != Some(FIRST) {
        return Err(format!("the first line must be `{FIRST}`"));
    }
    let mut inside = false;
    while let Some((k, line)) = lines.next() {
        let wrong = |line: &str| Err(format!("line {}: `{line}` has no meaning here", k + 1));
        match line.split(' ').collect::<Vec<_>>()[..] {
            ["section", _] => inside = true,
            ["end"] if inside => {
                return match lines.next() {
                    None => Ok(()),
                    Some((_, line)) => Err(format!("`{line}` follows the end")),
                };
            }
            ["column", _, count] if inside => {
                let Ok(count) = count.parse::<usize>() else { return wrong(line) };
                let mut rows = lines.by_ref().take(count);
                let mut found = 0;
                if let Some((k, line)) = rows.find(|(_, line)| {
                    found += 1;
                    number(line).is_none()
                }) {
                    return Err(format!("line {}: `{line}` is not a number", k + 1));
                }
                if found < count {
                    return Err("the file ends inside a column".into());
                }
            }
            ["value", _, digits] if inside && number(digits).is_some() => {}
            ["text", _, _, ..] if inside => {}
            _ => return wrong(line),
        }
    }
    Err("the last line must be `end`".into())
}

/// Describes the first difference of two files.
fn difference(first: &str, second: &str) -> Option<String> {
    let (mut section, mut item, mut row) = ("", "", 0);
    let mut others = second.lines();
    for line in first.lines() {
        let other = others.next().unwrap_or_default();
        let digits = number(line);
        if digits.is_some() {
            row += 1;
        } else if let Some(name) = line.strip_prefix("section ").filter(|_| line == other) {
            (section, item, row) = (name, "", 0);
        } else if line == other {
            (item, row) = (line.split(' ').nth(1).unwrap_or_default(), 0);
        }
        if line == other {
            continue;
        }
        let place = match (section, digits) {
            ("", _) => "at the beginning".to_owned(),
            (_, Some(_)) => format!("in section `{section}`, column `{item}`, row {row}"),
            _ => format!("in section `{section}`"),
        };
        return Some(format!("{place}: {} and {}", shown(line), shown(other)));
    }
    None
}

/// A line with its number in decimal.
fn shown(line: &str) -> String {
    let last = line.rsplit(' ').next().unwrap_or_default();
    match number(last) {
        Some(value) => format!("`{line}` ({value:e})"),
        None => format!("`{line}`"),
    }
}

#[cfg(test)]
mod tests {
    use super::{check, difference};

    const FILE: &str = "rustscape-scenario 1
section run
column T 2
3ff0000000000000
4000000000000000
value T 4000000000000000
section error
text code no-start
end
";

    #[test]
    fn the_first_difference_is_named() {
        assert_eq!(check(FILE), Ok(()));
        assert_eq!(difference(FILE, FILE), None);
        assert_eq!(difference(FILE, &FILE.replace('\n', "\r\n")), None);
        // One unit in the last place.
        let other = FILE.replacen("\n4000000000000000", "\n4000000000000001", 1);
        let found = difference(FILE, &other).unwrap();
        assert!(found.starts_with("in section `run`, column `T`, row 2: "), "{found}");
        assert!(found.contains("(2e0)") && found.contains("(2.0000000000000004e0)"), "{found}");
        // Zeros of both signs are not the same.
        let zero = FILE.replace("value T 4000", "value T 0000");
        let found = difference(&zero, &zero.replace("T 0000", "T 8000")).unwrap();
        assert!(found.starts_with("in section `run`: `value T 0000"), "{found}");
        let other = FILE.replace("no-start", "no-solution");
        assert!(difference(FILE, &other).unwrap().starts_with("in section `error`"));
        let other = FILE.replace("section error\ntext code no-start\n", "");
        assert!(difference(FILE, &other).unwrap().contains("`end`"));
    }

    #[test]
    fn incomplete_files_are_refused() {
        for (part, instead) in [
            ("end\n", ""),
            ("scenario 1", "scenario 2"),
            ("T 2", "T 3"),
            ("T 2", "T two"),
            ("3ff0000000000000", "1.0"),
            ("value T 4000000000000000", "value T 2.0"),
            ("section run\n", ""),
            ("end\n", "end\nend\n"),
        ] {
            assert!(check(&FILE.replace(part, instead)).is_err(), "{part} -> {instead}");
        }
        assert_ne!(check(""), Ok(()));
        let cut = "rustscape-scenario 1\nsection a\ncolumn T 2\n3ff0000000000000\n";
        assert!(check(cut).unwrap_err().contains("inside a column"));
    }
}
