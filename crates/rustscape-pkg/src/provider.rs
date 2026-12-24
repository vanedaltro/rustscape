//! What the resolver learns from the sources of packages.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustscape_ir::Diagnostic;
use semver::Version;

use crate::content::Content;
use crate::git::Repository;
use crate::lock::{Lock, Locked};
use crate::manifest::Manifest;
use crate::resolve::{Need, Provider};
use crate::source::{Located, below};
use crate::{Outcome, archive};

/// Where a project keeps its packages and what it fetched.
const STORE: &str = ".rustscape";

/// Endings of model files.
const MODELS: [&str; 3] = [".scape", ".ssc", ".m"];

/// The most bytes of packages that are kept in memory. The search for versions
/// can look at many of them.
const ROOM: u64 = 512 << 20;

/// What a package that was read says about itself.
#[derive(Debug, Clone)]
pub(crate) struct Fetched {
    pub manifest: Arc<Manifest>,
    pub commit: Option<String>,
    pub checksum: String,
}

/// A package, its source, and a version if the source has several.
type Key = (String, Located, Option<Version>);

/// The sources of the packages of one project.
pub(crate) struct Sources<'a> {
    root: &'a Path,
    network: bool,
    /// Earlier choices, whose content must not change.
    lock: &'a Lock,
    known: BTreeMap<Key, Fetched>,
    /// The files of the last packages that were read, and how many bytes of
    /// them are kept.
    contents: VecDeque<(Key, Arc<Content>)>,
    room: u64,
    /// Repositories that are up to date.
    fresh: BTreeSet<Located>,
    /// The versions of repositories with their commits.
    tags: BTreeMap<(String, Located), Vec<(Version, String)>>,
}

/// The directory of an installed package.
pub(crate) fn installed(root: &Path, name: &str, version: &Version) -> PathBuf {
    root.join(STORE).join("packages").join(format!("{name}-{version}"))
}

/// Checks that a package defines names only in its own namespace.
fn check_names(name: &str, manifest: &Manifest, content: &Content) -> Outcome<()> {
    let models =
        if manifest.models.is_empty() { String::new() } else { format!("{}/", manifest.models) };
    let mut count = 0;
    for path in content.paths() {
        let Some(inner) = path.strip_prefix(&models) else { continue };
        if !MODELS.iter().any(|ending| inner.ends_with(ending)) {
            continue;
        }
        count += 1;
        let first = inner.split('/').next().unwrap_or_default();
        let first = first.split('.').next().unwrap_or_default();
        if first.strip_prefix('+').unwrap_or(first) != name {
            let text = format!("the package `{name}` has the model file `{path}`");
            return Err(Diagnostic::error("invalid-manifest", text).help(format!(
                "its models belong into `{models}{name}`, so that no two packages define one name"
            )));
        }
    }
    if count == 0 {
        let text = format!("the package `{name}` has no model files in `{models}{name}`");
        return Err(Diagnostic::error("invalid-manifest", text));
    }
    Ok(())
}

impl<'a> Sources<'a> {
    pub fn new(root: &'a Path, network: bool, lock: &'a Lock) -> Self {
        let (known, tags) = (BTreeMap::new(), BTreeMap::new());
        let (contents, fresh) = (VecDeque::new(), BTreeSet::new());
        Self { root, network, lock, known, contents, room: ROOM, fresh, tags }
    }

    fn repository(&self, source: &Located) -> Outcome<Option<Repository>> {
        let Located::Git { location, .. } = source else { return Ok(None) };
        let own = Repository::new(self.root, &self.root.join(STORE).join("git"), location);
        own.check()?;
        Ok(Some(own))
    }

    /// An earlier choice of a version from the same source.
    fn kept(&self, name: &str, source: &Located, version: Option<&Version>) -> Option<&'a Locked> {
        let own = self.lock.0.get(name)?;
        let same = own.source == *source && version.is_none_or(|version| own.version == *version);
        same.then_some(own)
    }

    /// Gets the latest state of a repository, once.
    fn refresh(&mut self, source: &Located, repository: &Repository) -> Outcome<()> {
        if !self.fresh.contains(source) {
            repository.fetch(self.network)?;
            self.fresh.insert(source.clone());
        }
        Ok(())
    }

    /// The commit of a version, or of the reference in the source.
    fn commit(
        &mut self,
        (name, source): (&str, &Located),
        version: Option<&Version>,
        repository: &Repository,
    ) -> Outcome<String> {
        if let Some(commit) = self.kept(name, source, version).and_then(|own| own.commit.clone()) {
            if !repository.has(&commit) {
                self.refresh(source, repository)?;
            }
            return Ok(commit);
        }
        self.refresh(source, repository)?;
        if let Located::Git { reference: Some(reference), .. } = source {
            return repository.commit(reference);
        }
        let tags = self.tags.get(&(name.to_owned(), source.clone()));
        let own = tags.into_iter().flatten().find(|(own, _)| Some(own) == version);
        let tag = own.map(|(_, tag)| format!("refs/tags/{tag}")).ok_or_else(|| {
            Diagnostic::error("no-version", format!("there is no such version of `{name}`"))
        })?;
        repository.commit(&tag)
    }

    /// What a package says about itself. `version` is needed if the source has
    /// several.
    pub fn fetch(
        &mut self,
        name: &str,
        source: &Located,
        version: Option<&Version>,
    ) -> Outcome<Fetched> {
        let key = (name.to_owned(), source.clone(), version.cloned());
        match self.known.get(&key) {
            Some(known) => Ok(known.clone()),
            None => Ok(self.read(key)?.0),
        }
    }

    /// The files of a package, which are read again if they are not in memory
    /// any more.
    pub fn content(
        &mut self,
        name: &str,
        source: &Located,
        version: Option<&Version>,
    ) -> Outcome<Arc<Content>> {
        let key = (name.to_owned(), source.clone(), version.cloned());
        match self.contents.iter().find(|(own, _)| *own == key) {
            Some((_, content)) => Ok(Arc::clone(content)),
            None => Ok(self.read(key)?.1),
        }
    }

    /// Reads a package from its source, or an earlier choice from where it is
    /// installed.
    fn read(&mut self, key: Key) -> Outcome<(Fetched, Arc<Content>)> {
        let (name, source, version) = (&*key.0, &key.1, key.2.as_ref());
        let kept = self.kept(name, source, version);
        let stored = kept.filter(|_| !matches!(source, Located::Path(_))).and_then(|own| {
            let content =
                Content::read_directory(&installed(self.root, name, &own.version)).ok()?;
            (content.checksum() == own.checksum).then(|| (content, own.commit.clone()))
        });
        let (content, commit) = match (stored, source) {
            (Some(stored), _) => stored,
            (None, Located::Path(path)) => {
                (Content::read_directory(&below(self.root, path))?, None)
            }
            (None, Located::Archive { location, sha256 }) => {
                let place = (location, sha256.as_deref());
                (archive::read(self.root, name, place, version, self.network)?, None)
            }
            (None, Located::Git { directory, .. }) => {
                let repository = self.repository(source)?.ok_or_else(|| {
                    Diagnostic::error("internal", "a repository without an address")
                })?;
                let commit = self.commit((name, source), version, &repository)?;
                (repository.read(&commit, directory.as_deref())?, Some(commit))
            }
        };
        let manifest = Manifest::of_package(name, content.get(crate::MANIFEST))?;
        check_names(name, &manifest, &content)?;
        if let Some(version) = version.filter(|version| **version != manifest.version) {
            let text = format!(
                "`{name}` {version} from {source} calls itself version {}",
                manifest.version
            );
            return Err(Diagnostic::error("invalid-manifest", text)
                .help("its tag or the name of its archive must have the version of its manifest"));
        }
        let own = Fetched { manifest: Arc::new(manifest), commit, checksum: content.checksum() };
        let content = Arc::new(content);
        self.known.insert(key.clone(), own.clone());
        self.contents.push_back((key, Arc::clone(&content)));
        let size = |all: &VecDeque<(Key, Arc<Content>)>| -> u64 {
            all.iter().map(|(_, content)| content.size()).sum()
        };
        while size(&self.contents) > self.room {
            self.contents.pop_front();
        }
        Ok((own, content))
    }

    /// Whether a source has several versions, so that one must be named.
    pub fn has_several(&self, name: &str, source: &Located) -> Outcome<bool> {
        Ok(match source {
            Located::Path(_) | Located::Git { reference: Some(_), .. } => false,
            Located::Git { .. } => true,
            Located::Archive { location, .. } => {
                archive::versions(self.root, name, location)?.is_some()
            }
        })
    }
}

impl Provider for Sources<'_> {
    fn versions(&mut self, name: &str, source: &Located) -> Outcome<Vec<Version>> {
        if let Located::Archive { location, .. } = source
            && let Some(list) = archive::versions(self.root, name, location)?
        {
            return Ok(list);
        }
        if let (Some(repository), Located::Git { reference: None, .. }) =
            (self.repository(source)?, source)
        {
            if let Some(kept) = self.kept(name, source, None)
                && !self.network
                && repository.remote
            {
                // The choice is still good, even if nobody can ask for others.
                return Ok(vec![kept.version.clone()]);
            }
            self.refresh(source, &repository)?;
            let tags = repository.versions(name)?;
            let versions = tags.iter().map(|(version, _)| version.clone()).collect();
            self.tags.insert((name.to_owned(), source.clone()), tags);
            return Ok(versions);
        }
        Ok(vec![self.fetch(name, source, None)?.manifest.version.clone()])
    }

    fn needs(&mut self, name: &str, source: &Located, version: &Version) -> Outcome<Vec<Need>> {
        let version = self.has_several(name, source)?.then_some(version);
        let own = self.fetch(name, source, version)?;
        let asker = source.asker();
        let need = |(name, dependency): (&String, &crate::Dependency)| {
            Ok(Need {
                name: name.clone(),
                version: dependency.version.clone(),
                source: Located::new(name, &dependency.source, &asker)?,
            })
        };
        own.manifest.dependencies.iter().map(need).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Many versions of large packages must not fill the memory.
    #[test]
    fn files_of_old_candidates_are_forgotten() {
        let place = std::env::temp_dir().join(format!("pkg-candidates-{}", std::process::id()));
        let sources = |name: &str| Located::Path(name.to_owned());
        for name in ["one", "two"] {
            let models = place.join(name).join("models").join(name);
            std::fs::create_dir_all(&models).unwrap();
            let manifest = format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\n");
            std::fs::write(place.join(name).join(crate::MANIFEST), manifest).unwrap();
            let model = format!("component part\n% {}\nend\n", "x".repeat(1000));
            std::fs::write(models.join("part.scape"), model).unwrap();
        }
        let lock = Lock::default();
        let mut own = Sources::new(&place, false, &lock);
        own.room = 1500;
        for name in ["one", "two", "one"] {
            let content = own.content(name, &sources(name), None).unwrap();
            assert_eq!(content.checksum(), own.fetch(name, &sources(name), None).unwrap().checksum);
            assert_eq!(own.contents.len(), 1, "{name}");
        }
        assert_eq!(own.known.len(), 2);
        std::fs::remove_dir_all(&place).unwrap();
    }
}
