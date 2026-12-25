//! A project and the packages that it uses.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use rustscape_ir::Diagnostic;
use semver::Version;

use crate::content::Content;
use crate::lock::{Lock, Locked};
use crate::manifest::Manifest;
use crate::provider::{Sources, installed};
use crate::resolve::{Need, resolve};
use crate::source::{Asker, Located, below};
use crate::{LOCK, MANIFEST, Outcome};

/// A directory with a manifest.
#[derive(Debug, Clone)]
pub struct Project {
    root: PathBuf,
    manifest: Manifest,
}

/// Which packages may get another version than the lock file has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Update {
    /// None, unless the manifest asks for it.
    #[default]
    Keep,
    /// These.
    Names(Vec<String>),
    /// All.
    All,
}

/// How to install packages.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Install {
    /// Whether the network may be used for packages that are not here.
    pub network: bool,
    /// Which packages may change.
    pub update: Update,
    /// Whether it is an error if the lock file does not suit the manifest.
    pub locked: bool,
}

/// What an installation did to a package.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Change {
    /// Nothing.
    Same,
    /// The project did not use it before.
    New,
    /// It had this version before.
    From(Version),
    /// The version is the same, but not the content.
    Content,
}

/// A package that a project uses.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Package {
    /// The name.
    pub name: String,
    /// The chosen version.
    pub version: Version,
    /// Where it comes from, in words.
    pub source: String,
    /// The checksum of its content.
    pub checksum: String,
    /// The packages that it needs.
    pub needs: Vec<String>,
    /// The directory on this computer.
    pub directory: PathBuf,
    /// The directory with its models.
    pub models: PathBuf,
    /// Files with native code, which are never loaded.
    pub native: Vec<String>,
}

/// What an installation did.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Report {
    /// All packages in the order of their names.
    pub packages: Vec<Package>,
    /// What happened to each of them.
    pub changes: Vec<Change>,
    /// Packages of the last lock file that are not used any more.
    pub removed: Vec<String>,
}

fn unreadable(path: &Path, problem: &std::io::Error) -> Diagnostic {
    Diagnostic::error("unreadable", format!("cannot open `{}`: {problem}", path.display()))
}

fn unwritable(path: &Path, problem: &std::io::Error) -> Diagnostic {
    Diagnostic::error("unwritable", format!("cannot write `{}`: {problem}", path.display()))
}

/// Writes a file so that nobody ever sees a part of it.
fn replace(path: &Path, text: &str) -> std::io::Result<()> {
    let mut new = path.as_os_str().to_owned();
    new.push(format!(".{}", std::process::id()));
    std::fs::write(&new, text).and_then(|()| std::fs::rename(&new, path)).inspect_err(|_| {
        let _ = std::fs::remove_file(&new);
    })
}

/// A package whose content is not what the lock file says.
fn changed(name: &str, locked: &Locked, found: &str) -> Diagnostic {
    let text =
        format!("the content of `{name}` {} has changed since it was locked", locked.version);
    let advice = if matches!(locked.source, Located::Path(_)) {
        format!("run `rustscape package update {name}` if you want the present content")
    } else {
        "run `rustscape package install` to get the right one again".to_owned()
    };
    Diagnostic::error("changed-content", text)
        .help(format!("its checksum is {found} instead of {}; {advice}", locked.checksum))
}

impl Project {
    /// Opens the project in a directory.
    ///
    /// # Errors
    ///
    /// Fails if the directory has no manifest or it has mistakes, such as a file
    /// in place of the directory with the models.
    pub fn open(root: impl Into<PathBuf>) -> Outcome<Self> {
        let root = root.into();
        let path = root.join(MANIFEST);
        let text = std::fs::read_to_string(&path).map_err(|problem| {
            unreadable(&path, &problem).help("a project with packages has this file at its top")
        })?;
        let manifest = Manifest::parse(&path.display().to_string(), &text)?;
        // A single file could be native code, which only its user may name.
        let models = root.join(&manifest.models);
        if models.exists() && !models.is_dir() {
            let text = format!(
                "`{}` names `{}` as the directory with the models, but it is a file",
                path.display(),
                manifest.models
            );
            return Err(Diagnostic::error("invalid-manifest", text));
        }
        Ok(Self { root, manifest })
    }

    /// The nearest directory with a manifest around a file or directory.
    #[must_use]
    pub fn find(path: &Path) -> Option<PathBuf> {
        // Without this, `..` and links would lead astray.
        let whole = path.canonicalize().ok()?;
        let has = |directory: &Path| directory.join(MANIFEST).is_file();
        if path.is_dir() && has(path) {
            return Some(path.to_owned());
        }
        whole.ancestors().skip(1).find(|directory| has(directory)).map(Path::to_owned)
    }

    /// The directory.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// What the project says about itself.
    #[must_use]
    pub fn manifest(&self) -> &Manifest {
        &self.manifest
    }

    /// The directory with the models of the project itself.
    #[must_use]
    pub fn models(&self) -> PathBuf {
        self.root.join(&self.manifest.models)
    }

    fn lock(&self) -> Outcome<Option<Lock>> {
        let path = self.root.join(LOCK);
        match std::fs::read_to_string(&path) {
            Ok(text) => Lock::parse(&text).map(Some),
            Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(problem) => Err(unreadable(&path, &problem)),
        }
    }

    fn needs(&self) -> Outcome<Vec<Need>> {
        let own = Asker::Directory(".".to_owned());
        let need = |(name, dependency): (&String, &crate::Dependency)| {
            Ok(Need {
                name: name.clone(),
                version: dependency.version.clone(),
                source: Located::new(name, &dependency.source, &own)?,
            })
        };
        self.manifest.dependencies.iter().map(need).collect()
    }

    /// The choices of the lock file, if they suit the manifest.
    fn suitable(&self, lock: &Lock, needs: &[Need]) -> Option<Lock> {
        let suits = |need: &Need| {
            let own = lock.0.get(&need.name);
            own.is_some_and(|own| need.version.matches(&own.version) && own.source == need.source)
        };
        let all = needs.iter().all(suits);
        all.then(|| lock.reached(self.manifest.dependencies.keys())).flatten()
    }

    /// Chooses versions, as far as the lock file leaves a choice, fetches what
    /// is missing and writes the lock file.
    ///
    /// Nothing in a package is run or loaded.
    ///
    /// # Errors
    ///
    /// Fails if no versions suit all packages, a source cannot be read, the
    /// network is needed but not allowed, or the content of a package is not
    /// what it was. The lock file then stays as it is.
    pub fn install(&self, options: &Install) -> Outcome<Report> {
        let before = self.lock()?.unwrap_or_default();
        let needs = self.needs()?;
        let free = |name: &String| match &options.update {
            Update::Keep => false,
            Update::Names(names) => names.contains(name),
            Update::All => true,
        };
        if let Update::Names(names) = &options.update {
            let known = |name: &&String| {
                before.0.contains_key(*name) || self.manifest.dependencies.contains_key(*name)
            };
            if let Some(name) = names.iter().find(|name| !known(name)) {
                let text = format!("this project does not use a package `{name}`");
                return Err(Diagnostic::error("unknown-name", text));
            }
        }
        let usable = (options.update == Update::Keep)
            .then_some(&before)
            .and_then(|lock| self.suitable(lock, &needs));
        if usable.is_none() && options.locked {
            let text = format!("`{LOCK}` does not suit `{MANIFEST}`");
            return Err(Diagnostic::error("outdated-lock", text)
                .help("run `rustscape package install` without `--locked`"));
        }
        let mut kept = before.clone();
        kept.0.retain(|name, _| !free(name));
        let mut sources = Sources::new(&self.root, options.network, &kept);
        let after = match usable {
            Some(lock) => lock,
            None => self.choose(needs, &mut sources, &kept)?,
        };
        let mut packages = Vec::new();
        for (name, locked) in &after.0 {
            packages.push(self.provide(name, locked, &mut sources)?);
        }
        if after != before || !self.root.join(LOCK).is_file() {
            let path = self.root.join(LOCK);
            replace(&path, &after.text()?).map_err(|problem| unwritable(&path, &problem))?;
        }
        let change = |(name, own): (&String, &Locked)| match before.0.get(name) {
            None => Change::New,
            Some(old) if old.version != own.version => Change::From(old.version.clone()),
            Some(old) if old.checksum != own.checksum => Change::Content,
            Some(_) => Change::Same,
        };
        let gone = before.0.keys().filter(|name| !after.0.contains_key(*name));
        Ok(Report {
            packages,
            changes: after.0.iter().map(change).collect(),
            removed: gone.cloned().collect(),
        })
    }

    fn choose(&self, needs: Vec<Need>, sources: &mut Sources, kept: &Lock) -> Outcome<Lock> {
        let prefer: BTreeMap<String, Version> =
            kept.0.iter().map(|(name, own)| (name.clone(), own.version.clone())).collect();
        let title = format!("{} {}", self.manifest.name, self.manifest.version);
        let choices = resolve(&title, needs, sources, &prefer)?;
        let mut lock = Lock::default();
        for (name, choice) in choices {
            let several = sources.has_several(&name, &choice.source)?;
            let fetched =
                sources.fetch(&name, &choice.source, several.then_some(&choice.version))?;
            let own = Locked {
                version: choice.version,
                source: choice.source,
                commit: fetched.commit,
                checksum: fetched.checksum,
                needs: choice.needs,
            };
            // The same version must not change unless that was asked for.
            if let Some(old) = kept.0.get(&name)
                && (&old.version, &old.source) == (&own.version, &own.source)
                && old.checksum != own.checksum
            {
                return Err(changed(&name, old, &own.checksum));
            }
            lock.0.insert(name, own);
        }
        Ok(lock)
    }

    /// The directory in which a chosen package is or will be.
    fn place(&self, name: &str, locked: &Locked) -> PathBuf {
        match &locked.source {
            Located::Path(path) => below(&self.root, path),
            _ => installed(&self.root, name, &locked.version),
        }
    }

    /// Makes sure that a package is where it should be, with the right content.
    fn provide(&self, name: &str, locked: &Locked, sources: &mut Sources) -> Outcome<Package> {
        let directory = self.place(name, locked);
        if let Ok(content) = Content::read_directory(&directory)
            && content.checksum() == locked.checksum
        {
            return Self::describe(name, locked, directory, &content);
        }
        if matches!(locked.source, Located::Path(_)) {
            // The directory of somebody is never written to, even if it changed
            // just now.
            let found = Content::read_directory(&directory)?.checksum();
            return Err(changed(name, locked, &found));
        }
        let several = sources.has_several(name, &locked.source)?;
        let content = sources.content(name, &locked.source, several.then_some(&locked.version))?;
        let found = content.checksum();
        if found != locked.checksum {
            let help = "the source gives other content than before; do not use it unless you know \
                        why";
            return Err(changed(name, locked, &found).help(help));
        }
        let failed = |problem: std::io::Error| unwritable(&directory, &problem);
        let mut new = directory.clone().into_os_string();
        new.push(format!(".{}", std::process::id()));
        let new = PathBuf::from(new);
        let written = content.write(&new).and_then(|()| {
            if directory.exists() {
                std::fs::remove_dir_all(&directory)?;
            }
            std::fs::rename(&new, &directory)
        });
        written.map_err(|problem| {
            let _ = std::fs::remove_dir_all(&new);
            failed(problem)
        })?;
        Self::describe(name, locked, directory, &content)
    }

    fn describe(
        name: &str,
        locked: &Locked,
        directory: PathBuf,
        content: &Content,
    ) -> Outcome<Package> {
        let manifest = Manifest::of_package(name, content.get(MANIFEST))?;
        Ok(Package {
            name: name.to_owned(),
            version: locked.version.clone(),
            source: locked.source.to_string(),
            checksum: locked.checksum.clone(),
            needs: locked.needs.clone(),
            models: directory.join(&manifest.models),
            directory,
            native: content.native(),
        })
    }

    /// The installed packages in the order of their names, after a comparison
    /// of their content with the lock file. This never uses the network and
    /// changes nothing.
    ///
    /// # Errors
    ///
    /// Fails if the lock file does not suit the manifest, or a package is
    /// missing or not what it was.
    pub fn packages(&self) -> Outcome<Vec<Package>> {
        if self.manifest.dependencies.is_empty() {
            return Ok(Vec::new());
        }
        let advice = "run `rustscape package install`";
        let lock = self.lock()?.ok_or_else(|| {
            Diagnostic::error("not-installed", "the packages of this project are not installed")
                .help(advice)
        })?;
        let lock = self.suitable(&lock, &self.needs()?).ok_or_else(|| {
            let text = format!("`{LOCK}` does not suit `{MANIFEST}`");
            Diagnostic::error("outdated-lock", text).help(advice)
        })?;
        let mut packages = Vec::new();
        for (name, locked) in &lock.0 {
            let directory = self.place(name, locked);
            if !directory.is_dir() {
                let text = format!("the package `{name}` {} is not installed", locked.version);
                return Err(Diagnostic::error("not-installed", text).help(advice));
            }
            let content = Content::read_directory(&directory)?;
            let found = content.checksum();
            if found != locked.checksum {
                return Err(changed(name, locked, &found));
            }
            packages.push(Self::describe(name, locked, directory, &content)?);
        }
        Ok(packages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_models_of_a_package_are_a_directory() {
        let place = std::env::temp_dir().join(format!("pkg-models-{}", std::process::id()));
        std::fs::create_dir_all(&place).unwrap();
        let manifest = "[package]\nname = \"bench\"\nversion = \"1.0.0\"\nmodels = \"own.osdi\"\n";
        std::fs::write(place.join(MANIFEST), manifest).unwrap();
        assert!(Project::open(&place).is_ok());
        std::fs::write(place.join("own.osdi"), "").unwrap();
        let error = Project::open(&place).err().unwrap();
        assert_eq!(error.code.as_deref(), Some("invalid-manifest"));
        std::fs::remove_dir_all(&place).unwrap();
    }

    /// A package in a directory belongs to its author. If it changes between the
    /// choice and the last check, it is not replaced by what was read before.
    #[test]
    fn a_directory_that_changes_meanwhile_is_left_alone() {
        let place = std::env::temp_dir().join(format!("pkg-meanwhile-{}", std::process::id()));
        let own = place.join("valves");
        std::fs::create_dir_all(own.join("models/valves")).unwrap();
        std::fs::create_dir_all(place.join("bench")).unwrap();
        let manifest = "[package]\nname = \"valves\"\nversion = \"1.0.0\"\n";
        std::fs::write(own.join(MANIFEST), manifest).unwrap();
        std::fs::write(own.join("models/valves/part.scape"), "component part\nend\n").unwrap();
        std::fs::write(own.join(".hidden"), "x").unwrap();
        let text = "[package]\nname = \"bench\"\nversion = \"0.1.0\"\n[dependencies]\n\
                    valves = { version = \"1\", path = \"../valves\" }\n";
        std::fs::write(place.join("bench").join(MANIFEST), text).unwrap();

        let project = Project::open(place.join("bench")).unwrap();
        let none = Lock::default();
        let mut sources = Sources::new(&project.root, false, &none);
        let lock = project.choose(project.needs().unwrap(), &mut sources, &none).unwrap();
        std::fs::write(own.join("models/valves/new.scape"), "component new\nend\n").unwrap();
        let error = project.provide("valves", &lock.0["valves"], &mut sources).unwrap_err();
        assert_eq!(error.code.as_deref(), Some("changed-content"));
        assert!(own.join("models/valves/new.scape").is_file() && own.join(".hidden").is_file());
        std::fs::remove_dir_all(&place).unwrap();
    }
}
