//! The packages of the project, which the desktop program contains.

/// A package.
#[derive(Debug)]
pub struct Package {
    /// The name that begins the names of its parts.
    pub name: &'static str,
    /// The names of the packages that it needs.
    pub needs: &'static [&'static str],
    /// The texts of its models, by their paths.
    pub files: &'static [(&'static str, &'static str)],
}

include!(concat!(env!("OUT_DIR"), "/packages.rs"));

/// The packages that a text uses, with those that they need. A name that only
/// looks like a package adds one that nobody uses, which does no harm.
pub fn needed(text: &str) -> Vec<&'static Package> {
    let mut found: Vec<&'static Package> = Vec::new();
    let mut open: Vec<&str> =
        PACKAGES.iter().map(|own| own.name).filter(|name| mentions(text, name)).collect();
    while let Some(name) = open.pop() {
        if found.iter().any(|own| own.name == name) {
            continue;
        }
        if let Some(own) = PACKAGES.iter().find(|own| own.name == name) {
            found.push(own);
            open.extend(own.needs);
        }
    }
    found
}

/// Whether a text has a name with this beginning, outside of comments.
fn mentions(text: &str, name: &str) -> bool {
    let part = |letter: char| letter.is_alphanumeric() || letter == '_' || letter == '.';
    let code = |line: &'_ str| line.find('%').unwrap_or(line.len());
    text.lines().map(|line| &line[..code(line)]).any(|line| {
        line.match_indices(name)
            .any(|(at, _)| line[at + name.len()..].starts_with('.') && !line[..at].ends_with(part))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packages_are_found_by_their_names() {
        let names = |text| {
            let mut names: Vec<_> = needed(text).iter().map(|own| own.name).collect();
            names.sort_unstable();
            names
        };
        assert_eq!(names("a = battery.cell;"), ["battery"]);
        assert_eq!(names("a = foundation.electrical.elements.resistor;"), [""; 0]);
        assert_eq!(names("% battery.cell\nx = battery;"), [""; 0]);
        assert!(PACKAGES.iter().all(|own| !own.files.is_empty()));
        // Every package that another one needs is there.
        let known = |name: &&str| PACKAGES.iter().any(|own| own.name == *name);
        assert!(PACKAGES.iter().all(|own| own.needs.iter().all(&known)));
    }
}
