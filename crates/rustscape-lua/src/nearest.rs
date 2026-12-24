//! Which known name was probably meant.

/// The number of characters to insert, remove, replace or swap with their
/// neighbour to get from one word to another.
fn distance(from: &str, to: &str) -> usize {
    let (from, to): (Vec<char>, Vec<char>) = (from.chars().collect(), to.chars().collect());
    let mut before = Vec::new();
    let mut last: Vec<usize> = (0..=to.len()).collect();
    for i in 1..=from.len() {
        let mut row = vec![i];
        for j in 1..=to.len() {
            let replaced = last[j - 1] + usize::from(from[i - 1] != to[j - 1]);
            let mut best = replaced.min(last[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && from[i - 1] == to[j - 2] && from[i - 2] == to[j - 1] {
                best = best.min(before.get(j - 2).map_or(best, |swapped: &usize| swapped + 1));
            }
            row.push(best);
        }
        before = std::mem::replace(&mut last, row);
    }
    last[to.len()]
}

/// The known name that is most like a wrong one, if any is similar.
pub fn nearest<'a>(wrong: &str, known: &[&'a str]) -> Option<&'a str> {
    // Nobody means a short name with text of this length.
    if wrong.len() > 64 {
        return None;
    }
    let wrong = wrong.to_lowercase().replace('-', "_");
    let measured = known.iter().map(|name| (distance(&wrong, name), *name));
    let (changes, name) = measured.min_by_key(|(changes, _)| *changes)?;
    (changes <= 1 + name.len() / 4).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::{distance, nearest};

    #[test]
    fn distances_count_changes() {
        for (from, to, changes) in [
            ("stop", "stop", 0),
            ("", "stop", 4),
            ("stpo", "stop", 1),
            ("stopp", "stop", 1),
            ("record", "recrod", 1),
            ("kitten", "sitting", 3),
        ] {
            assert_eq!(distance(from, to), changes, "{from} {to}");
            assert_eq!(distance(to, from), changes, "{to} {from}");
        }
    }

    #[test]
    fn only_similar_names_are_proposed() {
        let known = ["stop", "rtol", "atol", "max_step", "memory_limit"];
        assert_eq!(nearest("stopp", &known), Some("stop"));
        assert_eq!(nearest("max-step", &known), Some("max_step"));
        assert_eq!(nearest("maxstep", &known), Some("max_step"));
        assert_eq!(nearest("colour", &known), None);
        assert_eq!(nearest("", &known), None);
        assert_eq!(nearest("x", &[]), None);
        assert_eq!(nearest(&"x".repeat(1 << 20), &known), None);
    }
}
