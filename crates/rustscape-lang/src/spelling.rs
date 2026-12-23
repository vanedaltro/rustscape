//! Finding the name that a misspelt one most likely stands for.

/// Names longer than this are not compared, because that would take long.
const LONGEST: usize = 40;

/// The candidate whose spelling is closest, if any is close. Upper and lower
/// case count as equal; of equally close ones the first is chosen.
pub(crate) fn closest<'c>(
    name: &str,
    candidates: impl IntoIterator<Item = &'c str>,
) -> Option<&'c str> {
    let length = name.chars().count();
    if length > LONGEST {
        return None;
    }
    let allowed = match length {
        0..=2 => 0,
        3..=5 => 1,
        _ => 2,
    };
    let lower = name.to_lowercase();
    candidates
        .into_iter()
        .filter(|candidate| candidate.len() <= 2 * LONGEST && *candidate != name)
        .map(|candidate| (distance(&lower, &candidate.to_lowercase()), candidate))
        .filter(|(distance, _)| *distance <= allowed)
        .min_by_key(|(distance, _)| *distance)
        .map(|(_, candidate)| candidate)
}

/// Number of letters to insert, drop, replace or swap with a neighbour.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut before: Vec<usize> = Vec::new();
    let mut previous: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let replace = previous[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut best = replace.min(previous[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(before[j - 2] + 1);
            }
            row.push(best);
        }
        before = std::mem::replace(&mut previous, row);
    }
    previous[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_close_names() {
        let names = ["resistor", "R", "voltage", "Resistance"];
        assert_eq!(closest("resisotr", names), Some("resistor"));
        assert_eq!(closest("Voltage", names), Some("voltage"));
        assert_eq!(closest("resistence", names), Some("Resistance"));
        assert_eq!(closest("r", names), Some("R"));
        assert_eq!(closest("Q", names), None);
        assert_eq!(closest("current", names), None);
        assert_eq!(closest(&"x".repeat(100), names), None);
    }
}
