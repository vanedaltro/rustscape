//! Tells for which platforms a shared library was made.

#[cfg(feature = "import")]
use std::io::Read;
use std::path::Path;

use rustscape_ir::Diagnostic;

use crate::RUNTIME_MARK;

/// The mark backwards, so that a program or library with this code does not
/// contain the mark itself.
const REVERSED: [u8; RUNTIME_MARK.len()] = {
    let mut bytes = [0; RUNTIME_MARK.len()];
    let mut k = 0;
    while k < bytes.len() {
        bytes[k] = RUNTIME_MARK.as_bytes()[bytes.len() - 1 - k];
        k += 1;
    }
    bytes
};

/// A runtime library and the platforms on which it runs, in the words of the
/// standard, such as `x86_64-linux`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Library {
    /// The directories below `binaries`.
    pub platforms: Vec<String>,
    /// `so`, `dylib` or `dll`.
    pub extension: &'static str,
    pub(crate) contents: Vec<u8>,
    /// The licences of what the library contains, for the unit.
    pub(crate) licences: Option<Vec<u8>>,
}

/// The name of the runtime library as compiled for this system.
#[must_use]
pub fn runtime_name() -> String {
    let (before, after) = (std::env::consts::DLL_PREFIX, std::env::consts::DLL_SUFFIX);
    format!("{before}rustscape_fmu{after}")
}

impl Library {
    /// Reads a library that somebody named, without loading it. If a file with
    /// its name and the ending `licences.txt` lies beside it, units get that too.
    ///
    /// # Errors
    ///
    /// Fails if the file cannot be read, is no shared library for a known
    /// platform, or is not the runtime for this version of rustscape.
    pub fn read(path: &Path) -> Result<Self, Diagnostic> {
        let contents = std::fs::read(path).map_err(|problem| {
            let text = format!("cannot read `{}`: {problem}", path.display());
            Diagnostic::error("unreadable", text)
        })?;
        let mut library = Self::new(contents).map_err(|reason| {
            let text = format!("`{}` cannot be the runtime of a unit: {reason}", path.display());
            Diagnostic::error("unsuitable-runtime", text)
        })?;
        library.licences = std::fs::read(path.with_extension("licences.txt")).ok();
        Ok(library)
    }

    fn new(contents: Vec<u8>) -> Result<Self, String> {
        let (platforms, extension) =
            recognise(&contents).ok_or("it is no shared library for a known platform")?;
        let mark: Vec<u8> = REVERSED.iter().rev().copied().collect();
        if !contains(&contents, &mark) {
            return Err("it is not `rustscape_fmu` of this version of rustscape".to_owned());
        }
        // Compilers put the places of source files into libraries.
        #[allow(deprecated, reason = "right again since Rust 1.85")]
        let home = std::env::home_dir().filter(|home| home.components().count() > 2);
        if let Some(home) = home
            && contains(&contents, home.to_string_lossy().as_bytes())
        {
            return Err("it contains the path of your home directory, which would become part \
                 of the unit; build it with `cargo xtask fmu install DIRECTORY`"
                .to_owned());
        }
        Ok(Self { platforms, extension, contents, licences: None })
    }
}

/// The platforms on which any shared library runs, from its header.
#[cfg(feature = "import")]
pub fn platforms(path: &Path) -> Result<Vec<String>, String> {
    // The header is at the beginning, and the file can have any size.
    let mut contents = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(1 << 20).read_to_end(&mut contents))
        .map_err(|problem| problem.to_string())?;
    Ok(recognise(&contents).map_or_default(|(platforms, _)| platforms))
}

fn contains(contents: &[u8], part: &[u8]) -> bool {
    let Some(first) = part.first() else { return true };
    let mut rest = contents;
    while let Some(position) = rest.iter().position(|byte| byte == first) {
        rest = &rest[position..];
        if rest.starts_with(part) {
            return true;
        }
        rest = &rest[1..];
    }
    false
}

/// A number in a file header.
fn number<const N: usize>(contents: &[u8], position: usize) -> Option<[u8; N]> {
    contents.get(position..position.checked_add(N)?)?.try_into().ok()
}

fn recognise(contents: &[u8]) -> Option<(Vec<String>, &'static str)> {
    match number::<4>(contents, 0)? {
        [0x7f, b'E', b'L', b'F'] => Some((vec![elf(contents)?], "so")),
        [b'M', b'Z', ..] => Some((vec![pe(contents)?], "dll")),
        [0xcf, 0xfa, 0xed, 0xfe] => {
            Some((vec![mach(u32::from_le_bytes(number(contents, 4)?))?], "dylib"))
        }
        [0xca, 0xfe, 0xba, 0xbe] => {
            // One file with the code for several processors. Old ones that the
            // standard has no name for, such as i386, do not matter.
            let count = u32::from_be_bytes(number(contents, 4)?);
            let list = (0..count.min(16) as usize)
                .filter_map(|k| mach(u32::from_be_bytes(number(contents, 8 + 20 * k)?)));
            Some((list.collect::<Vec<_>>(), "dylib")).filter(|(list, _)| !list.is_empty())
        }
        _ => None,
    }
}

fn mach(processor: u32) -> Option<String> {
    match processor {
        0x0100_0007 => Some("x86_64-darwin".to_owned()),
        0x0100_000c => Some("aarch64-darwin".to_owned()),
        _ => None,
    }
}

fn elf(contents: &[u8]) -> Option<String> {
    // 64 bits, little endian, System V or GNU, a shared library.
    let class = number::<4>(contents, 4)?;
    if !matches!(class, [2, 1, 1, 0 | 3]) || number::<2>(contents, 16)? != [3, 0] {
        return None;
    }
    let processor = match u16::from_le_bytes(number(contents, 18)?) {
        62 => "x86_64",
        183 => "aarch64",
        243 => "riscv64",
        _ => return None,
    };
    Some(format!("{processor}-linux"))
}

fn pe(contents: &[u8]) -> Option<String> {
    let start = u32::from_le_bytes(number(contents, 0x3c)?) as usize;
    if number::<4>(contents, start)? != *b"PE\0\0" {
        return None;
    }
    let processor = match u16::from_le_bytes(number(contents, start.checked_add(4)?)?) {
        0x8664 => "x86_64",
        0xaa64 => "aarch64",
        0x014c => "x86",
        _ => return None,
    };
    Some(format!("{processor}-windows"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_mark(mut header: Vec<u8>) -> Vec<u8> {
        header.resize(256, 0);
        header.extend(RUNTIME_MARK.as_bytes());
        header
    }

    fn elf(processor: u8, kind: u8) -> Vec<u8> {
        let mut header = b"\x7fELF\x02\x01\x01\0".to_vec();
        header.resize(16, 0);
        header.extend([kind, 0, processor, 0]);
        header
    }

    /// Headers written by hand from the descriptions of the formats.
    #[test]
    fn platforms_are_in_the_header() {
        let mut windows = b"MZ".to_vec();
        windows.resize(0x3c, 0);
        windows.extend([0x80, 0, 0, 0]);
        windows.resize(0x80, 0);
        windows.extend(b"PE\0\0\x64\x86");
        // The first is i386, as in units from before 2019.
        let mut both = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 3];
        for processor in [[0, 0, 0, 7], [1, 0, 0, 7], [1, 0, 0, 12]] {
            both.extend(processor);
            both.extend([0; 16]);
        }
        let apple = vec![0xcf, 0xfa, 0xed, 0xfe, 12, 0, 0, 1];
        for (header, platforms, extension) in [
            (elf(62, 3), vec!["x86_64-linux"], "so"),
            (elf(183, 3), vec!["aarch64-linux"], "so"),
            (windows, vec!["x86_64-windows"], "dll"),
            (apple, vec!["aarch64-darwin"], "dylib"),
            (both, vec!["x86_64-darwin", "aarch64-darwin"], "dylib"),
        ] {
            let library = Library::new(with_mark(header)).unwrap();
            assert_eq!(
                (library.platforms, library.extension),
                (platforms.into_iter().map(str::to_owned).collect(), extension)
            );
        }
    }

    #[test]
    fn other_files_are_refused() {
        // Another processor, a program instead of a library, a text, and
        // headers that end early.
        for header in [elf(8, 3), elf(62, 2), b"#!/bin/sh".to_vec()] {
            assert!(Library::new(with_mark(header)).unwrap_err().contains("known platform"));
        }
        for length in 0..20 {
            assert!(Library::new(elf(62, 3)[..length].to_vec()).is_err());
        }
        assert!(Library::new(b"MZ".to_vec()).is_err());
        assert!(Library::new(elf(62, 3)).unwrap_err().contains("this version"));
    }

    #[test]
    #[allow(deprecated, reason = "as above")]
    fn personal_paths_are_refused() {
        let Some(home) = std::env::home_dir().filter(|home| home.components().count() > 2) else {
            return;
        };
        let mut library = with_mark(elf(62, 3));
        library.extend(home.join("x.rs").to_string_lossy().as_bytes());
        assert!(Library::new(library).unwrap_err().contains("home directory"));
    }
}
