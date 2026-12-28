//! Names that a misspelt one can stand for.

/// How many names are proposed.
const MOST: usize = 3;

/// Longer names are not compared, because that would take long.
const LONGEST: usize = 100;

/// The names that are closest to one that does not exist, the closest first.
/// Upper and lower case count as equal.
pub fn similar<'n>(name: &str, known: impl Iterator<Item = &'n str>) -> Vec<&'n str> {
    let wanted: Vec<char> = name.to_lowercase().chars().collect();
    if wanted.len() > LONGEST {
        return Vec::new();
    }
    let allowed = (wanted.len() / 3).clamp(1, 4);
    let last = |name: &str| name.rsplit('.').next().unwrap_or(name).to_lowercase();
    let own = last(name);
    let mut found: Vec<(usize, &str)> = known
        .filter(|other| other.len() <= 2 * LONGEST)
        .filter_map(|other| {
            let letters: Vec<char> = other.to_lowercase().chars().collect();
            let far = distance(&wanted, &letters);
            // The part in front can be missing or another one.
            let same = own.len() > 1 && last(other) == own;
            (far <= allowed || same).then_some((if same { far.min(allowed) } else { far }, other))
        })
        .collect();
    found.sort_unstable();
    found.truncate(MOST);
    found.into_iter().map(|(_, name)| name).collect()
}

/// Number of letters to insert, drop or replace, or neighbours to swap.
fn distance(a: &[char], b: &[char]) -> usize {
    let mut before: Vec<usize> = Vec::new();
    let mut above: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut row = vec![i];
        for j in 1..=b.len() {
            let other = above[j - 1] + usize::from(a[i - 1] != b[j - 1]);
            let mut best = other.min(above[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                best = best.min(before[j - 2] + 1);
            }
            row.push(best);
        }
        before = std::mem::replace(&mut above, row);
    }
    above[b.len()]
}

#[cfg(test)]
mod tests {
    use super::similar;

    #[test]
    fn close_names_are_found() {
        let names = ["motor.w", "motor.i", "winding.T", "coil.i", "rotor.w"];
        let find = |name: &str| similar(name, names.into_iter());
        assert_eq!(find("wnding.T"), ["winding.T"]);
        assert_eq!(find("motr.w"), ["motor.w", "motor.i", "rotor.w"]);
        assert_eq!(find("winding.t"), ["winding.T"]);
        assert_eq!(find("pressure"), [""; 0]);
        assert_eq!(find(&"x".repeat(500)), [""; 0]);
    }
}
