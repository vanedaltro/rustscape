//! Choosing one version of each package so that everybody can use it.
//!
//! The newest versions are tried first, except where an earlier choice is
//! kept. If two packages do not agree, older versions of them are tried.

use std::collections::BTreeMap;

use rustscape_ir::Diagnostic;
use semver::{Version, VersionReq};

use crate::Outcome;
use crate::source::Located;

/// The most choices that are tried.
const PATIENCE: usize = 20_000;

/// The most packages of a project.
const MOST: usize = 500;

/// Somebody needs a package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Need {
    pub name: String,
    pub version: VersionReq,
    pub source: Located,
}

/// What is known about packages.
pub(crate) trait Provider {
    /// The versions that a source has.
    fn versions(&mut self, name: &str, source: &Located) -> Outcome<Vec<Version>>;

    /// What a version needs.
    fn needs(&mut self, name: &str, source: &Located, version: &Version) -> Outcome<Vec<Need>>;
}

/// A chosen version.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Choice {
    pub version: Version,
    pub source: Located,
    /// The names of the packages that it needs.
    pub needs: Vec<String>,
}

pub(crate) type Choices = BTreeMap<String, Choice>;

/// A need with the packages that led to it, from the project on.
#[derive(Debug, Clone)]
struct Asked {
    need: Need,
    chain: Vec<String>,
}

impl std::fmt::Display for Asked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} needs {} {}", self.chain.join(" -> "), self.need.name, self.need.version)
    }
}

fn lines<'a>(list: impl IntoIterator<Item = &'a Asked>) -> String {
    list.into_iter().fold(String::new(), |text, asked| format!("{text}\n  {asked}"))
}

struct Search<'a, P> {
    provider: &'a mut P,
    prefer: &'a BTreeMap<String, Version>,
    asked: Vec<Asked>,
    /// How many of these the project itself has.
    own: usize,
    chosen: BTreeMap<String, (Choice, Vec<String>)>,
    /// Why the first attempt failed, which had the newest versions.
    conflict: Option<Diagnostic>,
    /// The first choice that something later did not suit, although another one
    /// would. It explains a failure if nothing else does.
    exclusion: Option<Diagnostic>,
    tried: usize,
}

/// Explains why no version suits everybody, with the fewest needs that show it.
fn disagreement(name: &str, all: &[&Asked], versions: &[Version]) -> Diagnostic {
    let suits = |asked: &[&Asked]| {
        versions.iter().any(|v| asked.iter().all(|asked| asked.need.version.matches(v)))
    };
    let list: Vec<String> = versions.iter().rev().take(10).map(ToString::to_string).collect();
    let help = match list.as_slice() {
        [] => "its source has no version at all".to_owned(),
        [only] => format!("its source has only {only}"),
        _ => format!("its source has {}", list.join(", ")),
    };
    if let Some(alone) = all.iter().find(|asked| !suits(&[asked])) {
        let text = format!("there is no such version of `{name}`:{}", lines([*alone]));
        return Diagnostic::error("no-version", text).help(help);
    }
    let pairs = (0..all.len()).flat_map(|b| (0..b).map(move |a| [all[a], all[b]]));
    let pair = pairs.into_iter().find(|pair| !suits(pair));
    let shown = pair.map_or_else(|| lines(all.iter().copied()), lines);
    let text = format!("no version of `{name}` suits all packages that need it:{shown}");
    Diagnostic::error("version-conflict", text).help(help)
}

impl<P: Provider> Search<'_, P> {
    /// The source that counts for a package, or why there is none.
    fn source(&self, name: &str, all: &[&Asked]) -> Result<Located, Diagnostic> {
        let own = self.asked[..self.own].iter().find(|asked| asked.need.name == name);
        let first = own.unwrap_or(all[0]);
        let other = all.iter().find(|asked| asked.need.source != first.need.source);
        match other {
            Some(other) if own.is_none() => {
                let from = |asked: &Asked| format!("\n  {asked} from {}", asked.need.source);
                let text =
                    format!("`{name}` is wanted from two sources:{}{}", from(first), from(other));
                Err(Diagnostic::error("source-conflict", text)
                    .help("name it in the manifest of the project, whose source then counts"))
            }
            _ => Ok(first.need.source.clone()),
        }
    }

    fn fail(&mut self, why: Diagnostic) -> bool {
        self.conflict.get_or_insert(why);
        false
    }

    /// Chooses a version of the next package and, with it, of all others.
    /// Returns whether that was possible.
    fn choose(&mut self) -> Outcome<bool> {
        let open = self.asked.iter().find(|asked| !self.chosen.contains_key(&asked.need.name));
        let Some(name) = open.map(|asked| asked.need.name.clone()) else { return Ok(true) };
        if self.chosen.len() >= MOST {
            let text = format!("a project can use at most {MOST} packages");
            return Err(Diagnostic::error("too-large", text));
        }
        let all: Vec<&Asked> = self.asked.iter().filter(|asked| asked.need.name == name).collect();
        let source = match self.source(&name, &all) {
            Ok(source) => source,
            Err(why) => return Ok(self.fail(why)),
        };
        let mut versions = self.provider.versions(&name, &source)?;
        versions.sort();
        let fits = |v: &&Version| all.iter().all(|asked| asked.need.version.matches(v));
        let mut fitting: Vec<Version> = versions.iter().rev().filter(fits).cloned().collect();
        if fitting.is_empty() {
            let why = disagreement(&name, &all, &versions);
            return Ok(self.fail(why));
        }
        let chain = all[0].chain.clone();
        if let Some(kept) = self.prefer.get(&name) {
            // The sort is stable, so the others stay in their order.
            fitting.sort_by_key(|version| version != kept);
        }
        for version in fitting {
            self.tried += 1;
            if self.tried > PATIENCE {
                let text = "no suitable versions were found after many attempts";
                let error = Diagnostic::error("version-conflict", text);
                return Err(self.conflict.take().unwrap_or(error));
            }
            let needs = self.provider.needs(&name, &source, &version)?;
            let mut chain = chain.clone();
            chain.push(format!("{name} {version}"));
            let names = needs.iter().map(|need| need.name.clone()).collect();
            let choice = Choice { version, source: source.clone(), needs: names };
            self.chosen.insert(name.clone(), (choice, chain.clone()));
            let before = self.asked.len();
            self.asked.extend(needs.into_iter().map(|need| Asked { need, chain: chain.clone() }));
            if self.agrees(before)? && self.choose()? {
                return Ok(true);
            }
            self.asked.truncate(before);
            self.chosen.remove(&name);
        }
        Ok(false)
    }

    /// Whether the needs from a position on suit the packages chosen before.
    fn agrees(&mut self, from: usize) -> Outcome<bool> {
        for position in from..self.asked.len() {
            let name = self.asked[position].need.name.clone();
            let Some((choice, _)) = self.chosen.get(&name) else { continue };
            let (version, source) = (choice.version.clone(), choice.source.clone());
            let all: Vec<&Asked> =
                self.asked[..=position].iter().filter(|asked| asked.need.name == name).collect();
            if let Err(why) = self.source(&name, &all) {
                return Ok(self.fail(why));
            }
            if !self.asked[position].need.version.matches(&version) {
                let mut versions = self.provider.versions(&name, &source)?;
                versions.sort();
                let fits = |v: &Version| all.iter().all(|asked| asked.need.version.matches(v));
                if versions.iter().any(fits) {
                    // Another choice may do, which the search will try.
                    let others: Vec<&Asked> = all[..all.len() - 1].to_vec();
                    let first = others.first().copied().into_iter();
                    let shown = lines(first.chain([&self.asked[position]]));
                    let text = format!(
                        "`{name}` {version} does not suit all packages that need it, and its other \
                         versions lead to conflicts too:{shown}"
                    );
                    let why = Diagnostic::error("version-conflict", text);
                    self.exclusion.get_or_insert(why);
                    return Ok(false);
                }
                let why = disagreement(&name, &all, &versions);
                return Ok(self.fail(why));
            }
        }
        Ok(true)
    }
}

/// Chooses a version of each package that `project` needs, directly or not.
/// Versions in `prefer` are kept where they suit.
pub(crate) fn resolve(
    project: &str,
    needs: Vec<Need>,
    provider: &mut impl Provider,
    prefer: &BTreeMap<String, Version>,
) -> Outcome<Choices> {
    let chain = vec![project.to_owned()];
    let asked: Vec<Asked> =
        needs.into_iter().map(|need| Asked { need, chain: chain.clone() }).collect();
    let mut search = Search {
        provider,
        prefer,
        own: asked.len(),
        asked,
        chosen: BTreeMap::new(),
        conflict: None,
        exclusion: None,
        tried: 0,
    };
    if search.choose()? {
        return Ok(search.chosen.into_iter().map(|(name, (choice, _))| (name, choice)).collect());
    }
    Err(search.conflict.or(search.exclusion).unwrap_or_else(|| {
        Diagnostic::error("version-conflict", "no versions suit all packages of this project")
    }))
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// Packages with their versions and what each needs.
    #[derive(Debug, Clone, Default)]
    struct Shelf(BTreeMap<String, BTreeMap<Version, Vec<(String, VersionReq)>>>);

    fn need(name: &str, version: &VersionReq) -> Need {
        let source = Located::Path(name.to_owned());
        Need { name: name.to_owned(), version: version.clone(), source }
    }

    impl Provider for Shelf {
        fn versions(&mut self, name: &str, _: &Located) -> Outcome<Vec<Version>> {
            Ok(self.0.get(name).map(|own| own.keys().cloned().collect()).unwrap_or_default())
        }

        fn needs(&mut self, name: &str, _: &Located, version: &Version) -> Outcome<Vec<Need>> {
            Ok(self.0[name][version].iter().map(|(name, req)| need(name, req)).collect())
        }
    }

    /// Reads lines such as `valves 1.2.0: seals ^1, pipes 2`.
    fn shelf(text: &str) -> Shelf {
        let mut shelf = Shelf::default();
        for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let (own, needs) = line.split_once(':').unwrap();
            let (name, version) = own.split_once(' ').unwrap();
            shelf
                .0
                .entry(name.to_owned())
                .or_default()
                .insert(version.parse().unwrap(), list(needs));
        }
        shelf
    }

    fn list(needs: &str) -> Vec<(String, VersionReq)> {
        let own = needs.split(',').map(str::trim).filter(|need| !need.is_empty());
        own.map(|need| need.split_once(' ').unwrap())
            .map(|(name, version)| (name.to_owned(), version.parse().unwrap()))
            .collect()
    }

    fn solve(shelf: &Shelf, needs: &str, prefer: &[(&str, &str)]) -> Outcome<Vec<String>> {
        let needs = list(needs).iter().map(|(name, version)| need(name, version)).collect();
        let prefer =
            prefer.iter().map(|(name, v)| ((*name).to_owned(), v.parse().unwrap())).collect();
        let found = resolve("bench 1.0.0", needs, &mut shelf.clone(), &prefer)?;
        Ok(found.iter().map(|(name, choice)| format!("{name} {}", choice.version)).collect())
    }

    #[test]
    fn the_newest_versions_that_suit_are_chosen() {
        let shelf = shelf(
            "valves 1.0.0: seals ^1
             valves 1.3.0: seals ^1
             valves 2.0.0: seals ^2
             seals 1.0.0:
             seals 1.4.0:
             seals 2.0.0:
             seals 3.0.0-beta.1:",
        );
        assert_eq!(solve(&shelf, "valves 1", &[]).unwrap(), ["seals 1.4.0", "valves 1.3.0"]);
        assert_eq!(solve(&shelf, "valves *", &[]).unwrap(), ["seals 2.0.0", "valves 2.0.0"]);
        // An earlier choice stays as long as it suits.
        let kept = [("seals", "1.0.0"), ("valves", "1.0.0")];
        assert_eq!(solve(&shelf, "valves 1", &kept).unwrap(), ["seals 1.0.0", "valves 1.0.0"]);
        assert_eq!(solve(&shelf, "valves 2", &kept).unwrap(), ["seals 2.0.0", "valves 2.0.0"]);
        // The need of the project comes first, and forces an older version.
        let both = solve(&shelf, "valves *, seals ^1", &[]).unwrap();
        assert_eq!(both, ["seals 1.4.0", "valves 1.3.0"]);
    }

    #[test]
    fn a_conflict_shows_both_chains() {
        let shelf = shelf(
            "valves 1.2.0: seals ^1
             pumps 2.0.0: motors 1
             motors 1.0.0: seals ^2
             pipes 1.0.0: seals *
             seals 1.0.0:
             seals 2.1.0:",
        );
        let error = solve(&shelf, "pipes 1, pumps 2, valves 1", &[]).unwrap_err();
        assert_eq!(error.code.as_deref(), Some("version-conflict"));
        for line in [
            "bench 1.0.0 -> valves 1.2.0 needs seals ^1",
            "bench 1.0.0 -> pumps 2.0.0 -> motors 1.0.0 needs seals ^2",
        ] {
            assert!(error.message.contains(line), "{}", error.message);
        }
        assert!(!error.message.contains("pipes"), "{}", error.message);
        assert_eq!(error.help.as_deref(), Some("its source has 2.1.0, 1.0.0"));

        let error = solve(&shelf, "seals ^3", &[]).unwrap_err();
        assert_eq!(error.code.as_deref(), Some("no-version"));
        assert!(error.message.contains("bench 1.0.0 needs seals ^3"), "{}", error.message);
    }

    /// Each version of `n` leads to a package that needs the other one.
    #[test]
    fn versions_that_exclude_each_other_in_a_circle_show_both_chains() {
        let shelf = shelf(
            "n 1.0.0: a ^2
             n 2.0.0: a ^1
             a 1.0.0: n ^1
             a 2.0.0: n ^2",
        );
        let error = solve(&shelf, "n *", &[]).unwrap_err();
        assert_eq!(error.code.as_deref(), Some("version-conflict"));
        for line in
            ["bench 1.0.0 needs n *", "bench 1.0.0 -> n 2.0.0 -> a 1.0.0 needs n ^1", "`n` 2.0.0"]
        {
            assert!(error.message.contains(line), "{}", error.message);
        }
    }

    #[test]
    fn a_source_must_be_the_same_unless_the_project_decides() {
        struct Two;
        impl Provider for Two {
            fn versions(&mut self, _: &str, _: &Located) -> Outcome<Vec<Version>> {
                Ok(vec![Version::new(1, 0, 0)])
            }
            fn needs(&mut self, name: &str, _: &Located, _: &Version) -> Outcome<Vec<Need>> {
                let source = Located::Path(format!("from_{name}"));
                let need = Need { name: "seals".into(), version: VersionReq::STAR, source };
                Ok(if name == "seals" { Vec::new() } else { vec![need] })
            }
        }
        let mut needs = vec![need("a", &VersionReq::STAR), need("b", &VersionReq::STAR)];
        let error = resolve("x", needs.clone(), &mut Two, &BTreeMap::new()).unwrap_err();
        assert_eq!(error.code.as_deref(), Some("source-conflict"));
        assert!(error.message.contains("from_a") && error.message.contains("from_b"));
        needs.push(need("seals", &VersionReq::STAR));
        let found = resolve("x", needs, &mut Two, &BTreeMap::new()).unwrap();
        assert_eq!(found["seals"].source, Located::Path("seals".into()));
    }

    /// Whether any choice of versions suits, by trying all.
    fn possible(shelf: &Shelf, needs: &[(String, VersionReq)]) -> bool {
        let names: Vec<&String> = shelf.0.keys().collect();
        let counts: Vec<usize> = names.iter().map(|name| shelf.0[*name].len()).collect();
        let total: usize = counts.iter().product();
        (0..total).any(|mut number| {
            let mut chosen = BTreeMap::new();
            for (name, count) in names.iter().zip(&counts) {
                chosen.insert(*name, shelf.0[*name].iter().nth(number % count).unwrap());
                number /= count;
            }
            let (mut pending, mut seen) = (needs.to_vec(), Vec::new());
            while let Some((name, req)) = pending.pop() {
                let Some((version, own)) = chosen.get(&name) else { return false };
                if !req.matches(version) {
                    return false;
                }
                if !seen.contains(&name) {
                    pending.extend(own.iter().cloned());
                    seen.push(name);
                }
            }
            true
        })
    }

    fn some_needs() -> impl Strategy<Value = Vec<(String, VersionReq)>> {
        let one = (0..4_usize, 1..4_u64, 0..3_usize).prop_map(|(name, major, form)| {
            let req = [format!("^{major}"), format!(">={major}"), "*".to_owned()];
            (["a", "b", "c", "d"][name].to_owned(), req[form].parse().unwrap())
        });
        proptest::collection::vec(one, 0..3)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(300))]

        /// The search finds versions exactly if there are some, always the
        /// same, and all of them suit.
        #[test]
        fn the_search_agrees_with_trying_everything(
            own in proptest::collection::vec(some_needs(), 12),
            needs in some_needs(),
        ) {
            let mut shelf = Shelf::default();
            for (number, needs) in own.into_iter().enumerate() {
                let name = ["a", "b", "c", "d"][number / 3];
                let needs = needs.into_iter().filter(|(other, _)| other != name).collect();
                let version = Version::new(number as u64 % 3 + 1, 0, 0);
                shelf.0.entry(name.to_owned()).or_default().insert(version, needs);
            }
            let asked = || needs.iter().map(|(name, version)| need(name, version)).collect();
            let found = resolve("x", asked(), &mut shelf.clone(), &BTreeMap::new());
            prop_assert_eq!(found.is_ok(), possible(&shelf, &needs));
            let again = resolve("x", asked(), &mut shelf.clone(), &BTreeMap::new());
            prop_assert_eq!(&found, &again);
            if let Ok(found) = found {
                let mut all = needs.clone();
                for (name, choice) in &found {
                    all.extend(shelf.0[name][&choice.version].iter().cloned());
                }
                for (name, version) in all {
                    prop_assert!(version.matches(&found[&name].version));
                }
            }
        }
    }
}
