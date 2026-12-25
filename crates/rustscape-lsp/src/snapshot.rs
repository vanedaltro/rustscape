//! All files of a project at one moment, and where their names lead.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;

use rustscape::Origin;
use rustscape::language::model::{File, Workspace};
use rustscape::language::syntax::{Profile, Span};

use crate::names::{Names, Target};
use crate::parts::is_unit;
use crate::text::Text;
use crate::verilog::{self, Meaning, Verilog, path_of};

/// The key of the program with the modules that components in Scape use. No
/// file can have this name.
pub const JOINED: &str = "";

/// The files of a project. Copies are cheap.
#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    /// The files in Scape.
    pub files: Workspace,
    /// The programs in Verilog by the path of their file, and [`JOINED`].
    pub programs: BTreeMap<String, Arc<Verilog>>,
    /// Texts of files that differ from what is stored, except model files.
    pub unsaved: BTreeMap<String, Text>,
    /// Directories for included files.
    pub directories: Vec<PathBuf>,
    /// Domains for nets of further disciplines.
    pub disciplines: Vec<(String, String)>,
}

/// A place in a file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Place {
    /// The path of the file, or of a text of the library.
    pub path: String,
    /// The first and last byte.
    pub start: usize,
    /// The end.
    pub end: usize,
}

/// A name in a file, with what it stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    /// Where the name is.
    pub span: Span,
    /// What it stands for.
    pub target: Target,
    /// The place of the other name that an import gives it.
    pub alias: Option<Span>,
    /// Whether it also stands for something else, as the text of a macro does.
    pub is_ambiguous: bool,
}

/// Whether a path is that of a file in Scape.
#[must_use]
pub fn is_scape(path: &str) -> bool {
    Profile::of_file(path).is_some()
}

/// Whether a path is that of a program in Verilog-A or Verilog-AMS, which
/// includes what it needs.
#[must_use]
pub fn is_program(path: &str) -> bool {
    std::path::Path::new(path).extension().is_some_and(|ending| ending == "va") || is_part(path)
}

/// Whether a file with this path is a program only if no other includes it.
/// Files that are made to be included, such as `disciplines.vams`, have the same
/// ending as programs in Verilog-AMS.
#[must_use]
pub fn is_part(path: &str) -> bool {
    std::path::Path::new(path).extension().is_some_and(|ending| ending == "vams")
}

impl Snapshot {
    /// The text of a file or of a text in the library.
    #[must_use]
    pub fn text(&self, path: &str) -> Option<Text> {
        if let Some(file) = self.files.file(path).filter(|file| file.interface().is_none()) {
            return Some(Text::stored(file.parse().tree().source()));
        }
        let unsaved = self.unsaved.get(path);
        unsaved.or_else(|| self.programs.values().find_map(|p| p.texts.get(path))).cloned()
    }

    /// The modules for which components in Scape have a name.
    #[must_use]
    pub fn joined(&self) -> Option<&Arc<Verilog>> {
        self.programs.get(JOINED)
    }

    /// What is declared at a place in a program.
    #[must_use]
    pub fn outer(&self, origin: &Origin) -> Option<Target> {
        self.joined()?.target_at(origin)
    }

    /// Something that finds names in the files in Scape.
    #[must_use]
    pub fn names(&self) -> Names<'_> {
        Names::new(&self.files, Box::new(|origin| self.outer(origin)))
    }

    /// The target that a name in Verilog-A stands for.
    #[must_use]
    pub fn target_of(&self, meaning: &Meaning) -> Option<Target> {
        match meaning {
            Meaning::Here(target) => Some(target.clone()),
            Meaning::Outside(name) => self.names().definition(self.component(name)?),
            Meaning::Inside(name, member) => {
                let table = self.names().members(self.component(name)?);
                table.iter().find(|other| other.name == member)?.target.clone()
            }
        }
    }

    /// The name at an offset of a file.
    #[must_use]
    pub fn at(&self, path: &str, offset: usize) -> Option<Found> {
        if let Some(file) = self.files.file(path) {
            let names = self.names().occurrences(file);
            let around = |span: Span| span.start <= offset && offset <= span.end;
            let found = names.into_iter().rfind(|found| around(found.span))?;
            let (span, target, alias) = (found.span, found.target, found.alias);
            return Some(Found { span, target, alias, is_ambiguous: false });
        }
        let programs = self.programs.values();
        let meanings = programs.flat_map(|program| program.meanings(path, offset));
        let meanings: Vec<(Span, Target)> = meanings
            .filter_map(|(span, meaning)| Some((part_of(span, meaning), self.target_of(meaning)?)))
            .collect();
        let (span, target) = meanings.first()?.clone();
        let is_ambiguous = meanings.iter().any(|(_, other)| *other != target);
        Some(Found { span, target, alias: None, is_ambiguous })
    }

    /// Where something is declared.
    #[must_use]
    pub fn declaration(&self, target: &Target) -> Option<Place> {
        let Target::Declared(path, start) = target else { return None };
        let (start, path) = (*start, path.clone());
        let end = if let Some(file) = self.files.file(&path).filter(|f| f.interface().is_none()) {
            let mut tokens = file.parse().tree().root().tokens();
            tokens.find(|token| token.span().start == start)?.span().end
        } else {
            self.symbol(target)?.span.end
        };
        Some(Place { path, start, end })
    }

    /// The symbol of a program that a target is.
    #[must_use]
    pub fn symbol(&self, target: &Target) -> Option<&verilog::Symbol> {
        self.programs.values().find_map(|program| program.symbols.get(target))
    }

    /// The name with which something is declared.
    #[must_use]
    pub fn name_of(&self, target: &Target) -> Option<String> {
        if let Some(symbol) = self.symbol(target) {
            return Some(symbol.name.clone());
        }
        let place = self.declaration(target)?;
        Some(self.text(&place.path)?.source()[place.start..place.end].to_owned())
    }

    /// All names in the files of the user that stand for something. A name that
    /// an import gives it has an alias.
    #[must_use]
    pub fn references(&self, target: &Target) -> BTreeMap<String, Vec<Found>> {
        let name = match target {
            Target::Namespace(name) => name.rsplit('.').next().unwrap_or(name).to_owned(),
            Target::Builtin(name) => name.clone(),
            Target::Declared(..) => match self.name_of(target) {
                Some(name) => name,
                None => return BTreeMap::new(),
            },
        };
        let mut result: BTreeMap<String, Vec<Found>> = BTreeMap::new();
        {
            let mut names = self.names();
            let own = self.files.files().filter(|file| file.interface().is_none());
            let own = own.filter(|file| !file.is_builtin() && !is_unit(file.path()));
            for file in own.filter(|file| file.mentions(&name)) {
                let found = names.occurrences(file).into_iter();
                let found = found.filter(|found| found.target == *target);
                let found = found.map(|found| Found {
                    span: found.span,
                    target: found.target,
                    alias: found.alias,
                    is_ambiguous: false,
                });
                let found: Vec<Found> = found.collect();
                if !found.is_empty() {
                    result.insert(file.path().to_owned(), found);
                }
            }
        }
        let paths = self.programs.values().flat_map(|program| program.texts.keys());
        let paths: BTreeSet<&String> = paths.collect();
        for path in paths.into_iter().filter(|path| is_file(path)) {
            let found = self.in_program(path, target);
            if !found.is_empty() {
                result.insert(path.clone(), found);
            }
        }
        result
    }

    fn in_program(&self, path: &str, target: &Target) -> Vec<Found> {
        // Each place with all that it stands for in any of the programs.
        let mut places: BTreeMap<(usize, usize), BTreeSet<Target>> = BTreeMap::new();
        for program in self.programs.values() {
            for (span, meaning) in program.names_in(path) {
                if let Some(target) = self.target_of(meaning) {
                    let span = part_of(span, meaning);
                    places.entry((span.start, span.end)).or_default().insert(target);
                }
            }
        }
        let wanted = places.into_iter().filter(|(_, targets)| targets.contains(target));
        let found = wanted.map(|((start, end), targets)| Found {
            span: Span::new(start, end),
            target: target.clone(),
            alias: None,
            is_ambiguous: targets.len() > 1,
        });
        found.collect()
    }

    /// The same files with other texts. Programs are read again if one of
    /// their files changes.
    #[must_use]
    pub fn with_changes(&self, changes: &BTreeMap<String, Option<String>>) -> Self {
        let mut new = self.clone();
        for (path, text) in changes {
            match text {
                Some(text) if is_scape(path) => drop(new.files.set(path, text)),
                Some(text) => drop(new.unsaved.insert(path.clone(), Text::new(text.as_str()))),
                None => new.files.remove(path),
            }
        }
        for (key, program) in &self.programs {
            if program.texts.keys().any(|path| changes.contains_key(path)) {
                let project = new.project(&self.files_of(key));
                new.programs.insert(key.clone(), Arc::new(Verilog::new(&project.parse())));
            }
        }
        new
    }

    /// The files that a program consists of, without the included ones.
    fn files_of(&self, key: &str) -> Vec<String> {
        if key != JOINED {
            return vec![key.to_owned()];
        }
        self.joined().map_or_else(Vec::new, |joined| joined.files.clone())
    }

    /// A program for the front end.
    #[must_use]
    pub fn project(&self, files: &[String]) -> rustscape::verilog::Project {
        verilog::project(files, &self.directories, &self.unsaved)
    }

    /// The modules of a program for use in Scape.
    #[must_use]
    pub fn modules(&self, files: &[String]) -> rustscape::verilog::Modules {
        let modules = rustscape::verilog::Modules::new(self.project(files));
        let disciplines = self.disciplines.iter();
        disciplines.fold(modules, |all, (name, domain)| all.discipline(name, domain))
    }

    /// The file with the component of a name in a program, for completion.
    #[must_use]
    pub fn component(&self, name: &str) -> Option<File<'_>> {
        self.files.defining(name).find(|file| file.interface().is_none())
    }
}

/// Whether a path is that of a file and not of a text in the library.
#[must_use]
pub fn is_file(path: &str) -> bool {
    std::path::Path::new(path).is_absolute()
}

fn part_of(span: Span, meaning: &Meaning) -> Span {
    match meaning {
        Meaning::Outside(name) => verilog::last_part(span, name),
        Meaning::Here(_) | Meaning::Inside(..) => span,
    }
}

/// The path in a message in the spelling of the system.
#[must_use]
pub fn path_in(origin: &Origin) -> Option<String> {
    match origin {
        Origin::Source { file, .. } => Some(path_of(file)),
        Origin::Generated { .. } => None,
    }
}
