//! What the resolver learns from the sources of packages.

use std::collections::{BTreeMap, BTreeSet};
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

/// A package that was read.
#[derive(Debug, Clone)]
pub(crate) struct Fetched {
    pub content: Arc<Content>,
    pub manifest: Arc<Manifest>,
    pub commit: Option<String>,
}

/// The sources of the packages of one project.
pub(crate) struct Sources<'a> {
    root: &'a Path,
    network: bool,
    /// Earlier choices, whose content must not change.
    lock: &'a Lock,
    known: BTreeMap<(String, Located, Option<Version>), Fetched>,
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
        Self { root, network, lock, known, fresh: BTreeSet::new(), tags }
    }

    fn repository(&self, source: &Located) -> Option<Repository> {
        let Located::Git { location, .. } = source else { return None };
        Some(Repository::new(self.root, &self.root.join(STORE).join("git"), location))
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

    /// Reads a package from its source, or an earlier choice from where it is
    /// installed. `version` is needed if the source has several.
    pub fn fetch(
        &mut self,
        name: &str,
        source: &Located,
        version: Option<&Version>,
    ) -> Outcome<Fetched> {
        let key = (name.to_owned(), source.clone(), version.cloned());
        if let Some(known) = self.known.get(&key) {
            return Ok(known.clone());
        }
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
                let repository = self.repository(source).ok_or_else(|| {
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
        let own = Fetched { content: Arc::new(content), manifest: Arc::new(manifest), commit };
        self.known.insert(key, own.clone());
        Ok(own)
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
            (self.repository(source), source)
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
