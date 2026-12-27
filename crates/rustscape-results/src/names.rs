//! Hierarchical names: patterns and suggestions.

use rustscape_ir::{Diagnostic, Severity};

/// Chooses variables by patterns of their hierarchical names.
///
/// A name consists of parts separated by dots, such as `drive.motor.i`. In a
/// pattern, `*` stands for any characters within one part, `?` for a single
/// character, and a part that is just `**` for any number of parts, also none:
///
/// | Pattern | Chooses |
/// |---|---|
/// | `motor.*` | the variables of `motor`, but not of the components inside it |
/// | `motor.**` | everything inside `motor` |
/// | `**.i` | every variable `i` |
///
/// The name of an array stands for all its elements: `r.i` chooses `r(1).i`,
/// and `x` chooses both `x(1)` and `x[0]`. Derivatives, such as
/// `der(motor.w)`, are chosen only by patterns that begin with `der(`; that in
/// `der(motor.**)` applies to the name in the parentheses.
///
/// In a model with amplitudes, a recording also finds the parts of a variable
/// by its original name: `motor.i` or `motor.*` choose `motor.i.re`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Selection {
    wanted: Vec<String>,
    unwanted: Vec<String>,
    /// Exact names that are chosen in any case.
    kept: Vec<String>,
}

impl Default for Selection {
    fn default() -> Self {
        Self::all()
    }
}

impl Selection {
    /// Every variable.
    #[must_use]
    pub fn all() -> Self {
        Self::new(&["**"])
    }

    /// The variables that match at least one of several patterns.
    #[must_use]
    pub fn new(patterns: &[&str]) -> Self {
        let wanted = patterns.iter().map(ToString::to_string).collect();
        Self { wanted, unwanted: Vec::new(), kept: Vec::new() }
    }

    /// Leaves out the variables that match one of these patterns.
    #[must_use]
    pub fn without(mut self, patterns: &[&str]) -> Self {
        self.unwanted.extend(patterns.iter().map(ToString::to_string));
        self
    }

    /// Also chooses the variables with these exact names, whatever the patterns
    /// say.
    #[must_use]
    pub fn keeping(mut self, names: impl IntoIterator<Item = String>) -> Self {
        self.kept.extend(names);
        self
    }

    /// Whether a name is chosen.
    #[must_use]
    pub fn contains(&self, name: &str) -> bool {
        let any = |patterns: &[String]| patterns.iter().any(|pattern| matches(pattern, name));
        any(&self.wanted) && !any(&self.unwanted) || self.kept.iter().any(|own| own == name)
    }

    /// Whether something with several names is chosen, by any of them.
    pub(crate) fn takes(&self, names: &[&str]) -> bool {
        let any = |patterns: &[String]| {
            patterns.iter().any(|pattern| names.iter().any(|name| matches(pattern, name)))
        };
        let kept = || self.kept.iter().any(|own| names.contains(&own.as_str()));
        any(&self.wanted) && !any(&self.unwanted) || kept()
    }

    /// The chosen names, in their order.
    ///
    /// # Errors
    ///
    /// Fails if a pattern of wanted variables matches nothing.
    pub fn choose<'a>(&self, names: &[&'a str]) -> Result<Vec<&'a str>, Vec<Diagnostic>> {
        self.check(names)?;
        Ok(names.iter().copied().filter(|name| self.contains(name)).collect())
    }

    /// Reports patterns of wanted variables that match nothing.
    pub(crate) fn check(&self, names: &[&str]) -> Result<(), Vec<Diagnostic>> {
        let idle = self
            .wanted
            .iter()
            // All variables of a model without any, such as a mechanism whose
            // parts are all fixed, are none.
            .filter(|pattern| !(names.is_empty() && *pattern == "**"))
            .filter(|pattern| !names.iter().any(|name| matches(pattern, name)))
            .map(|pattern| unknown("no variable matches", pattern, names.iter().copied()));
        let errors: Vec<Diagnostic> = idle.collect();
        if !errors.is_empty() {
            return Err(errors);
        }
        Ok(())
    }
}

/// Whether a name matches a pattern.
fn matches(pattern: &str, name: &str) -> bool {
    let inner = |text: &str| Some(text.strip_prefix("der(")?.strip_suffix(')')?.to_owned());
    if let Some(name) = inner(name) {
        if let Some(pattern) = inner(pattern) {
            return matches(&pattern, &name);
        }
        if !pattern.starts_with("der(") {
            return false;
        }
    }
    let pattern: Vec<&str> = pattern.split('.').collect();
    parts_match(&pattern, &name.split('.').collect::<Vec<_>>())
}

/// Matches parts of names; takes time proportional to the product of lengths.
fn parts_match(pattern: &[&str], name: &[&str]) -> bool {
    glob(
        pattern,
        name,
        |part| *part == "**",
        |part, text| {
            let part: Vec<char> = part.chars().collect();
            let same = |text: &str| {
                let text: Vec<char> = text.chars().collect();
                glob(&part, &text, |c| *c == '*', |a, b| *a == '?' || a == b)
            };
            // An element of an array also goes by the name of the array.
            same(text) || text.split_once(['[', '(']).is_some_and(|(array, _)| same(array))
        },
    )
}

/// Matches a list against a pattern in which some items stand for any number
/// of others.
fn glob<P, T>(
    pattern: &[P],
    list: &[T],
    any: impl Fn(&P) -> bool,
    same: impl Fn(&P, &T) -> bool,
) -> bool {
    // Which beginnings of the list the pattern so far can stand for.
    let mut reached = vec![false; list.len() + 1];
    reached[0] = true;
    for item in pattern {
        if any(item) {
            let first = reached.iter().position(|r| *r).unwrap_or(reached.len());
            reached[first..].fill(true);
        } else {
            for k in (0..list.len()).rev() {
                reached[k + 1] = reached[k] && same(item, &list[k]);
            }
            reached[0] = false;
        }
    }
    reached[list.len()]
}

/// An error without a location.
pub(crate) fn error(message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(Severity::Error, message)
}

/// Says that a name does not exist and what may have been meant.
pub(crate) fn unknown<'a>(
    what: &str,
    name: &str,
    known: impl Iterator<Item = &'a str>,
) -> Diagnostic {
    let message = error(format!("{what} `{name}`")).with_code("unknown-name");
    match closest(name, known) {
        Some(other) => message.help(format!("did you mean `{other}`?")),
        None => message,
    }
}

/// The known name that is spelled most like another, if any is close.
fn closest<'a>(name: &str, known: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let lower: Vec<char> = name.to_lowercase().chars().take(256).collect();
    let allowed = (lower.len() / 4).clamp(1, 3);
    known
        .filter_map(|other| {
            let letters: Vec<char> = other.to_lowercase().chars().take(256).collect();
            let near = letters.len().abs_diff(lower.len()) <= allowed;
            let distance = near.then(|| distance(&lower, &letters))?;
            (distance <= allowed).then_some((distance, other))
        })
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, other)| other)
}

/// Number of letters to insert, drop or replace.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut diagonal = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let replace = diagonal + usize::from(x != y);
            diagonal = row[j + 1];
            row[j + 1] = replace.min(diagonal + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kept_names_are_chosen_in_any_case() {
        let selection = Selection::new(&["a*"]).without(&["ab"]).keeping(["ab".into(), "c".into()]);
        assert_eq!(selection.choose(&["a", "ab", "b", "c"]).unwrap(), ["a", "ab", "c"]);
        assert!(selection.takes(&["c", "d"]) && !selection.takes(&["b", "d"]));
        // They need not exist, unlike what the user asks for.
        assert_eq!(selection.choose(&["a"]).unwrap(), ["a"]);
    }

    #[test]
    fn stars_stay_within_a_part() {
        for (pattern, name, expected) in [
            ("motor.*", "motor.i", true),
            ("motor.*", "motor.rotor.w", false),
            ("motor.**", "motor.rotor.w", true),
            ("**.i", "i", true),
            ("**.i", "a.b.i", true),
            ("**.i", "a.b.ii", false),
            ("a.**.z", "a.z", true),
            ("a.**.z", "a.b.c.z", true),
            ("r?.v*", "r1.voltage", true),
            ("r?.v*", "r12.voltage", false),
            ("**", "der(x)", false),
            ("der(**", "der(a.x)", false),
            ("der(a.*", "der(a.x)", true),
            ("der(a.**)", "der(a.b.x)", true),
            ("der(**)", "der(a.x)", true),
            ("der(**.w)", "der(a.x)", false),
            ("der(m.x)", "der(m.x[2, 0])", true),
            ("der(**)", "der(der(x))", false),
            ("der(der(**))", "der(der(a.x))", true),
            ("der(**)", "x", false),
            ("m.x", "m.x[2, 0]", true),
            ("m.x[2*", "m.x[2, 0]", true),
            ("m.x[1*", "m.x[2, 0]", false),
            ("x", "x(2,1)", true),
            ("x(2,*", "x(2,1)", true),
            ("r.i", "r(2).i", true),
            ("r.*", "r(2).x(1)", true),
            ("r(1).i", "r(2).i", false),
            ("der(r.i)", "der(r(2).i(1))", true),
            ("", "a", false),
        ] {
            assert_eq!(matches(pattern, name), expected, "{pattern} and {name}");
        }
    }

    #[test]
    fn long_patterns_take_little_time() {
        let name = "a".repeat(2000);
        assert!(!matches(&"a*".repeat(500).replace("a*a*", "*a*"), &format!("{name}.b")));
        assert!(!matches(&format!("{}b", "*a".repeat(900)), &name));
    }

    #[test]
    fn similar_names_are_suggested() {
        let known = ["motor.current", "motor.w", "load.w"];
        assert_eq!(closest("motor.curent", known.into_iter()), Some("motor.current"));
        assert_eq!(closest("Motor.w", known.into_iter()), Some("motor.w"));
        assert_eq!(closest("something", known.into_iter()), None);
    }
}
