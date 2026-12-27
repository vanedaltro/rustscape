//! The examples of the desktop program, which contains them. A browser loads
//! them from the site.

use crate::work::{Example, Group};

/// A model: how long it runs, what it shows, its text, and its other files with
/// their names.
type Model = (&'static str, &'static str, &'static str, &'static [(&'static str, &'static str)]);

include!(concat!(env!("OUT_DIR"), "/examples.rs"));

/// All of them, as they are listed in `site/run/examples.txt`.
pub fn all() -> Vec<Group> {
    let example = |(stop, show, text, files): &Model| {
        let title = text.lines().find_map(|own| own.trim_start().strip_prefix('%'));
        let show = show.split(',').map(str::trim).filter(|own| !own.is_empty());
        Example {
            title: title.unwrap_or_default().trim().to_owned(),
            stop: (*stop).to_owned(),
            show: show.map(str::to_owned).collect(),
            text: (*text).to_owned(),
            files: files.iter().map(|own| (own.0.to_owned(), own.1.to_owned())).collect(),
        }
    };
    let group = |(name, all): &(&str, &[Model])| Group {
        name: (*name).to_owned(),
        examples: all.iter().map(example).collect(),
    };
    EXAMPLES.iter().map(group).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_field_has_examples() {
        let all = all();
        assert!(all.len() > 6);
        for own in &all {
            assert!(!own.examples.is_empty(), "{}", own.name);
            assert!(own.examples.iter().all(|own| !own.title.is_empty()));
        }
    }
}
