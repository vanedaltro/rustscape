//! Names of the model in messages.
//!
//! Operators, filters and the phasor mode add variables and equations of their
//! own. Their names contain `#`, which no name of a user can, and mean nothing
//! to a reader. Messages say what they stand for and in which part instead.

use crate::Model;

/// What the added names with a number after `#` stand for. Any other is only
/// called a helper.
const PURPOSES: [(&str, &str); 4] = [
    ("decay", "the decaying offset"),
    ("der", "the rate of change of an expression"),
    ("charge", "a charge"),
    ("noise", "a noise source"),
];

/// The part before the first segment with `#`, that segment before `#`, and
/// what follows `#`.
fn split(name: &str) -> Option<(&str, &str, &str)> {
    let mark = name.find('#')?;
    let (before, after) = (&name[..mark], &name[mark + 1..]);
    let (path, own) = before.rsplit_once('.').unwrap_or(("", before));
    Some((path, own, after))
}

fn component(model: &str, name: &str) -> String {
    let path = match split(name) {
        Some((path, ..)) => path,
        None => name.rsplit_once('.').map_or("", |(path, _)| path),
    };
    if path.is_empty() { model.to_owned() } else { path.to_owned() }
}

fn words(model: &str, name: &str) -> String {
    // The derivative of something that was added.
    let name = if name.contains('#') { name.strip_prefix("der(").unwrap_or(name) } else { name };
    let Some((_, own, after)) = split(name) else {
        return format!("`{}`", if name.is_empty() { model } else { name });
    };
    let part = component(model, name);
    if own.is_empty() {
        return format!("`{part}`");
    }
    // `x#given` belongs to a variable `x`, `decay#3` to none.
    if !after.starts_with(|c: char| c.is_ascii_digit()) {
        return format!("a helper of `{}`", &name[..name.len() - after.len() - 1]);
    }
    let purpose = PURPOSES.iter().find(|(purpose, _)| *purpose == own);
    format!("{} in `{part}`", purpose.map_or("a helper variable", |(_, text)| text))
}

impl Model {
    /// The component that something with a hierarchical name is part of: the
    /// name of the model for the outermost. What was added to a component
    /// belongs to it.
    #[must_use]
    pub fn component_of(&self, name: &str) -> String {
        component(&self.name, name)
    }

    /// How a message calls a variable or the owner of an equation: its name
    /// between backticks, or, if it was added to the model, what it stands for
    /// and where, such as "the decaying offset in `grid.line`". An empty name
    /// is the model itself.
    #[must_use]
    pub fn in_words(&self, name: &str) -> String {
        words(&self.name, name)
    }
}

#[cfg(test)]
mod tests {
    use super::{component, words};

    #[test]
    fn added_names_are_put_into_words() {
        for (name, part, text) in [
            ("", "grid", "`grid`"),
            ("x", "grid", "`x`"),
            ("load.x", "load", "`load.x`"),
            ("decay#0", "grid", "the decaying offset in `grid`"),
            ("a.load.decay#12.re.3", "a.load", "the decaying offset in `a.load`"),
            ("a.x#given", "a", "a helper of `a.x`"),
            ("a.der#7", "a", "the rate of change of an expression in `a`"),
            ("a.before#7", "a", "a helper variable in `a`"),
            ("arm.body.#wx", "arm.body", "`arm.body`"),
        ] {
            assert_eq!(component("grid", name), part, "{name}");
            assert_eq!(words("grid", name), text, "{name}");
        }
        assert_eq!(words("grid", "der(a.x#sum)"), "a helper of `a.x`");
        assert_eq!(words("grid", "der(a.decay#1.re)"), "the decaying offset in `a`");
    }
}
