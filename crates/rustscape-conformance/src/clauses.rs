//! The coverage of the standards for Verilog, clause by clause.

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::Path;

use serde::Deserialize;

use crate::manifest::{Case, Reference};

/// Around the table in the documentation.
const MARKS: [&str; 2] = ["<!-- coverage: begin -->\n", "<!-- coverage: end -->\n"];

/// How much of a clause is supported.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Coverage {
    /// All of it that belongs to this part of the language.
    Supported,
    /// All but what the note says, which gives an error.
    Partly,
    /// Nothing: its use gives an error, which is not planned to change.
    Refused,
    /// Nothing yet: its use gives an error.
    Later,
    /// It says nothing that a program could use.
    Nothing,
}

/// A clause of a standard.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clause {
    /// Its number, such as `4.5.3`.
    pub number: String,
    /// What it is about, in our own words.
    pub title: String,
    /// How much of it is supported.
    pub coverage: Coverage,
    /// What is missing, or where the clause has its counterpart.
    #[serde(default)]
    pub note: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ClauseFile {
    clause: Vec<Clause>,
}

/// Reads the list of clauses.
///
/// # Errors
///
/// Returns a message if the file is malformed or a clause is repeated.
pub fn load(path: &Path) -> Result<Vec<Clause>, String> {
    let context = |e: &dyn std::fmt::Display| format!("{}: {e}", path.display());
    let text = std::fs::read_to_string(path).map_err(|e| context(&e))?;
    let clauses = toml::from_str::<ClauseFile>(&text).map_err(|e| context(&e))?.clause;
    let mut seen = BTreeSet::new();
    match clauses.iter().find(|clause| !seen.insert(&clause.number)) {
        Some(repeated) => Err(context(&format!("clause {} is listed twice", repeated.number))),
        None => Ok(clauses),
    }
}

/// What a case shows about clauses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    /// The name of the case.
    pub name: String,
    /// The clauses.
    pub clauses: Vec<String>,
    /// Whether the rule is that of rustscape and not of the standard.
    pub own_rule: bool,
    /// Whether the program is refused before it runs.
    pub refused: bool,
}

impl From<&Case> for Shown {
    fn from(case: &Case) -> Self {
        Self {
            name: case.name.clone(),
            clauses: case.manifest.clauses.clone(),
            own_rule: case.manifest.own_rule.is_some(),
            refused: matches!(case.manifest.reference, Reference::Error { time: None, .. }),
        }
    }
}

/// The cases for a clause: those that work, and those that are refused before
/// they run.
fn evidence(clause: &Clause, cases: &[Shown]) -> (usize, usize) {
    let own = cases.iter().filter(|case| case.clauses.contains(&clause.number) && !case.own_rule);
    let (refused, works): (Vec<_>, Vec<_>) = own.partition(|case| case.refused);
    (works.len(), refused.len())
}

/// Every claim that no case shows, and every case for an unknown clause.
#[must_use]
pub fn problems(clauses: &[Clause], cases: &[Shown]) -> Vec<String> {
    let known: BTreeSet<&str> = clauses.iter().map(|clause| clause.number.as_str()).collect();
    let mut problems = Vec::new();
    for case in cases {
        for number in &case.clauses {
            if !known.contains(number.as_str()) {
                problems.push(format!("{}: unknown clause {number}", case.name));
            }
        }
    }
    for clause in clauses {
        let (works, refused) = evidence(clause, cases);
        let (needs_works, needs_refused) = match clause.coverage {
            Coverage::Supported => (true, false),
            Coverage::Partly => (true, true),
            Coverage::Refused | Coverage::Later => (false, true),
            Coverage::Nothing => (false, false),
        };
        let number = &clause.number;
        if needs_works && works == 0 {
            problems.push(format!("clause {number}: no case shows that it works"));
        }
        if needs_refused && refused == 0 {
            problems.push(format!("clause {number}: no case shows the error for what is missing"));
        }
        if !needs_works && works > 0 {
            problems.push(format!("clause {number}: a case uses it, but the list says it cannot"));
        }
        let explained = !clause.note.is_empty();
        if !explained && !matches!(clause.coverage, Coverage::Supported) {
            problems.push(format!("clause {number}: the note is missing"));
        }
    }
    problems
}

/// The table for the documentation.
#[must_use]
pub fn table(clauses: &[Clause], cases: &[Shown]) -> String {
    let mut out = "| Clause | About | Status | Cases | Notes |\n|---|---|---|---|---|\n".to_owned();
    for clause in clauses {
        let status = match clause.coverage {
            Coverage::Supported => "supported",
            Coverage::Partly => "partly",
            Coverage::Refused => "an error",
            Coverage::Later => "later",
            Coverage::Nothing => "",
        };
        let (works, refused) = evidence(clause, cases);
        let count = match (works + refused, clause.coverage) {
            (_, Coverage::Nothing) => String::new(),
            (count, _) => count.to_string(),
        };
        let Clause { number, title, note, .. } = clause;
        let _ = writeln!(out, "| {number} | {title} | {status} | {count} | {note} |");
    }
    out
}

/// A page with another table between its marks, or `None` if it has no marks.
#[must_use]
pub fn placed(page: &str, table: &str) -> Option<String> {
    let start = page.find(MARKS[0])? + MARKS[0].len();
    let end = start + page.get(start..)?.find(MARKS[1])?;
    Some([&page[..start], table, &page[end..]].concat())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Manifest;

    fn clause(coverage: Coverage) -> Clause {
        let [number, title, note] = ["4.5", "Things", "A note"].map(str::to_owned);
        Clause { number, title, coverage, note }
    }

    fn case(number: &str, refused: bool, own: bool) -> Shown {
        let own = if own { "own_rule = \"ours\"\n" } else { "" };
        let end = if refused {
            "[[messages]]\nseverity = \"error\"\ncode = \"x\"\n[reference]\nkind = \"error\"\n\
             origin = { method = \"documented\", rule = \"r\" }\n"
        } else {
            "[stimulus]\nstop_time = 1.0\n[tolerance]\nabsolute = 1.0\nrelative = 0.0\n\
             [reference]\nkind = \"closed-form\"\nsamples = 2\nsignals = { x = \"1\" }\n\
             origin = { method = \"closed-form\", derivation = \"d\" }\n"
        };
        let text = format!(
            "description = \"d\"\nfeatures = [\"f\"]\ncomponent = \"m\"\nverilog = [\"m.va\"]\n\
             clauses = [\"{number}\"]\n{own}{end}"
        );
        let manifest = Manifest::parse(&text).unwrap();
        let (name, directory) = ("case".to_owned(), std::path::PathBuf::new());
        Shown::from(&Case { name, directory, manifest })
    }

    #[test]
    fn claims_need_cases() {
        let (works, refused) = (case("4.5", false, false), case("4.5", true, false));
        let count = |coverage, cases: &[Shown]| problems(&[clause(coverage)], cases).len();
        let one = std::slice::from_ref;
        assert_eq!(count(Coverage::Supported, one(&works)), 0);
        assert_eq!(count(Coverage::Supported, one(&refused)), 1);
        assert_eq!(count(Coverage::Supported, &[case("4.5", false, true)]), 1);
        assert_eq!(count(Coverage::Partly, one(&works)), 1);
        assert_eq!(count(Coverage::Partly, &[works.clone(), refused.clone()]), 0);
        assert_eq!(count(Coverage::Refused, one(&refused)), 0);
        assert_eq!(count(Coverage::Later, &[]), 1);
        assert_eq!(count(Coverage::Refused, &[works, refused]), 1);
        assert_eq!(count(Coverage::Nothing, &[]), 0);
        assert_eq!(count(Coverage::Nothing, &[case("9.9", false, false)]), 1);
        let silent = Clause { note: String::new(), ..clause(Coverage::Partly) };
        assert!(problems(&[silent], &[]).iter().any(|problem| problem.contains("note")));
    }

    #[test]
    fn the_table_replaces_what_is_between_the_marks() {
        let table = table(&[clause(Coverage::Supported)], &[case("4.5", false, false)]);
        assert!(table.ends_with("| 4.5 | Things | supported | 1 | A note |\n"));
        let page = format!("a\n{}old\n{}b\n", MARKS[0], MARKS[1]);
        let new = placed(&page, "new\n").unwrap();
        assert_eq!(new, format!("a\n{}new\n{}b\n", MARKS[0], MARKS[1]));
        assert_eq!(placed("no marks", "new"), None);
    }
}
