//! The pages of the project, with the engine for the browser.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where the pages are built. Nothing in it is committed.
const PLACE: &str = "target/site";
const SOURCE: &str = "site";
/// Directories of the source that are not for visitors.
const PRIVATE: [&str; 1] = ["check"];
const EXAMPLES: &str = "site/run/examples.txt";
const PACKS: &str = "packs";
const TARGET: &str = "wasm32-unknown-unknown";
/// The most bytes that the engine may have, about a tenth more than it had when
/// this was written. A visitor has to load it.
const LARGEST: usize = 8_500_000;

/// Builds everything below `target/site`.
pub fn build() -> Result<(), String> {
    let place = Path::new(PLACE);
    if place.exists() {
        fs::remove_dir_all(place).map_err(|problem| at(place, &problem))?;
    }
    copy(Path::new(SOURCE), place)?;
    let run = place.join("run");
    let packages = packages()?;
    let folder = run.join("packages");
    fs::create_dir_all(&folder).map_err(|problem| at(&folder, &problem))?;
    for package in &packages {
        write(&folder.join(format!("{}.json", package.name)), package.files()?.as_bytes())?;
    }
    write(
        &run.join("examples.json"),
        examples(&read(Path::new(EXAMPLES))?, &packages)?.as_bytes(),
    )?;
    let engine = engine()?;
    write(&run.join("engine.wasm"), &engine)?;
    // The page says what the engine is, not what it was.
    let page = run.join("index.html");
    let memory = most_memory(&engine).ok_or("the memory of the engine has no limit")?;
    let text = state(&read(&page)?, "size", engine.len().div_ceil(1_000_000))?;
    write(&page, state(&text, "megabytes", memory)?.as_bytes())?;
    eprintln!("the engine has {} bytes; the site is in {PLACE}", engine.len());
    Ok(())
}

/// Compares runs of the engine for the browser with the command line; needs
/// Node.js 22 or later.
pub fn compare() -> Result<(), String> {
    crate::execute(Command::new("node").arg("site/check/parts.mjs"), "install Node.js")?;
    build()?;
    crate::cargo(&["build", "--locked", "--package", "rustscape-cli"])?;
    crate::execute(Command::new("node").arg("site/check/compare.mjs"), "install Node.js")
}

fn at(path: &Path, problem: &dyn std::fmt::Display) -> String {
    format!("{}: {problem}", path.display())
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|problem| at(path, &problem))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    fs::write(path, bytes).map_err(|problem| at(path, &problem))
}

/// What is in a directory, in the order of names and without hidden files.
fn inside(path: &Path) -> Result<Vec<PathBuf>, String> {
    let mut list = Vec::new();
    for entry in fs::read_dir(path).map_err(|problem| at(path, &problem))? {
        let entry = entry.map_err(|problem| at(path, &problem))?;
        if !entry.file_name().to_string_lossy().starts_with('.') {
            list.push(entry.path());
        }
    }
    list.sort();
    Ok(list)
}

fn name_of(path: &Path) -> String {
    path.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    fs::create_dir_all(to).map_err(|problem| at(to, &problem))?;
    for path in inside(from)? {
        let name = name_of(&path);
        if path.is_file() {
            fs::copy(&path, to.join(name)).map_err(|problem| at(&path, &problem))?;
        } else if !PRIVATE.contains(&name.as_str()) {
            copy(&path, &to.join(name))?;
        }
    }
    Ok(())
}

/// Compiles the engine and checks it.
fn engine() -> Result<Vec<u8>, String> {
    let mut command = Command::new(env!("CARGO"));
    command.args(["build", "--locked", "--package", "rustscape-web", "--lib"]);
    command.args(["--profile", "web", "--target", TARGET]);
    // Messages of the engine should not name directories of this computer.
    if let Some(home) = std::env::home_dir() {
        let flag = format!("--remap-path-prefix={}=~", home.display());
        command.env("CARGO_ENCODED_RUSTFLAGS", flag);
    }
    crate::execute(&mut command, "")?;
    let place = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| "target".into(), PathBuf::from);
    let path = place.join(TARGET).join("web/rustscape_web.wasm");
    let bytes = fs::read(&path).map_err(|problem| at(&path, &problem))?;
    let imports = section(&bytes, 2).ok_or_else(|| at(&path, &"this is no WebAssembly module"))?;
    if number(imports).is_some_and(|(count, _)| count > 0) {
        return Err("the engine asks the browser for functions; it should need none".to_owned());
    }
    if bytes.len() > LARGEST {
        let size = bytes.len();
        return Err(format!("the engine has {size} bytes, and visitors should load {LARGEST}"));
    }
    Ok(bytes)
}

/// The contents of a section of a WebAssembly module, which are empty if it is
/// not there, or nothing if this is no such module.
fn section(module: &[u8], wanted: u8) -> Option<&[u8]> {
    let mut rest = module.strip_prefix(b"\0asm\x01\0\0\0")?;
    while let Some((kind, after)) = rest.split_first() {
        let (length, content) = number(after)?;
        let (section, after) = content.split_at_checked(length)?;
        if *kind == wanted {
            return Some(section);
        }
        rest = after;
    }
    Some(&[])
}

/// The most megabytes of memory that a module can have.
fn most_memory(module: &[u8]) -> Option<usize> {
    let (_, memory) = number(section(module, 5)?)?;
    let (flags, limits) = memory.split_first()?;
    let (_, most) = number(limits)?;
    // A page has 64 KiB.
    if flags & 1 == 1 { Some(number(most)?.0 / 16) } else { None }
}

/// Writes a number into the element of a page with this name.
fn state(page: &str, id: &str, value: usize) -> Result<String, String> {
    let start = format!("<span id=\"{id}\">");
    let place =
        page.split_once(&start).and_then(|(before, rest)| Some((before, rest.split_once('<')?.1)));
    let (before, after) = place.ok_or_else(|| format!("the page has no element `{id}`"))?;
    Ok(format!("{before}{start}{value}<{after}"))
}

/// Reads a number of the format, seven bits in each byte and the lowest first.
fn number(bytes: &[u8]) -> Option<(usize, &[u8])> {
    let mut value = 0;
    for (place, byte) in bytes.iter().enumerate().take(5) {
        value |= usize::from(byte & 0x7f) << (7 * place);
        if byte & 0x80 == 0 {
            return Some((value, &bytes[place + 1..]));
        }
    }
    None
}

/// A text in JSON.
fn quoted(text: &str) -> String {
    let mut result = String::from("\"");
    for letter in text.chars() {
        match letter {
            '"' | '\\' => result.extend(['\\', letter]),
            '\n' => result.push_str("\\n"),
            _ if letter < ' ' => {
                let _ = write!(result, "\\u{:04x}", u32::from(letter));
            }
            _ => result.push(letter),
        }
    }
    result + "\""
}

fn list(texts: impl IntoIterator<Item = String>) -> String {
    let texts: Vec<String> = texts.into_iter().map(|text| quoted(&text)).collect();
    format!("[{}]", texts.join(","))
}

/// A directory below `packs`.
struct Package {
    name: String,
    models: PathBuf,
    /// The packages that it needs.
    needs: Vec<String>,
}

fn packages() -> Result<Vec<Package>, String> {
    let mut packages = Vec::new();
    for path in inside(Path::new(PACKS))?.into_iter().filter(|path| path.is_dir()) {
        let needs = needs(&read(&path.join("rustscape.toml"))?);
        packages.push(Package { name: name_of(&path), models: path.join("models"), needs });
    }
    Ok(packages)
}

/// The names in the table `dependencies` of a manifest.
fn needs(manifest: &str) -> Vec<String> {
    let table = manifest.lines().skip_while(|line| line.trim() != "[dependencies]").skip(1);
    let table = table.take_while(|line| !line.starts_with('['));
    table.filter_map(|line| Some(line.split_once('=')?.0.trim().to_owned())).collect()
}

impl Package {
    /// The texts of all models by their paths, as an object in JSON.
    fn files(&self) -> Result<String, String> {
        let mut files = Vec::new();
        self.collect(&self.models, &mut files)?;
        Ok(format!("{{{}}}", files.join(",\n")))
    }

    fn collect(&self, place: &Path, files: &mut Vec<String>) -> Result<(), String> {
        for path in inside(place)? {
            if path.is_dir() {
                self.collect(&path, files)?;
            } else if path.extension().is_some_and(|ending| ending == "scape") {
                let below = path.strip_prefix(&self.models).unwrap_or(&path);
                let parts: Vec<_> = below.iter().map(|part| part.to_string_lossy()).collect();
                files.push(format!("{}:{}", quoted(&parts.join("/")), quoted(&read(&path)?)));
            }
        }
        Ok(())
    }

    /// What stands in a text after the name of the package.
    fn parts(&self) -> Result<Vec<String>, String> {
        let own = inside(&self.models.join(&self.name))?;
        let stem = |path: PathBuf| path.file_stem().map(|own| own.to_string_lossy().into_owned());
        Ok(own.into_iter().filter_map(stem).collect())
    }
}

/// The examples with their texts, and what the page knows about the packages.
fn examples(source: &str, packages: &[Package]) -> Result<String, String> {
    let mut groups: Vec<(&str, Vec<String>)> = Vec::new();
    for line in source.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if !line.contains(".scape") {
            groups.push((line, Vec::new()));
            continue;
        }
        let mut fields = line.split('|').map(str::trim);
        let path = fields.next().unwrap_or_default();
        let text = read(Path::new(path))?;
        let title = text.lines().find_map(|line| line.trim_start().strip_prefix('%'));
        let title = title.ok_or_else(|| format!("{path} has no title"))?.trim();
        let stop = fields.next().unwrap_or_default();
        let show = fields.next().unwrap_or_default().split(',').map(|name| name.trim().to_owned());
        let example = format!(
            "{{\"path\":{},\"title\":{},\"stop\":{},\"show\":{},\"text\":{}}}",
            quoted(path),
            quoted(title),
            quoted(stop),
            list(show.filter(|name| !name.is_empty())),
            quoted(&text)
        );
        let (_, group) =
            groups.last_mut().ok_or_else(|| format!("{EXAMPLES}: {path} is in no group"))?;
        group.push(example);
    }
    let groups: Vec<String> = groups
        .iter()
        .map(|(name, own)| {
            format!("{{\"name\":{},\"examples\":[{}]}}", quoted(name), own.join(",\n"))
        })
        .collect();
    let mut known = Vec::new();
    for own in packages {
        let (needs, parts) = (list(own.needs.iter().cloned()), list(own.parts()?));
        known.push(format!("{}:{{\"needs\":{needs},\"parts\":{parts}}}", quoted(&own.name)));
    }
    Ok(format!("{{\"packages\":{{{}}},\n\"groups\":[{}]}}\n", known.join(","), groups.join(",\n")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_quoted_as_in_json() {
        assert_eq!(quoted("a \"b\" \\ c\n\t"), "\"a \\\"b\\\" \\\\ c\\n\\u0009\"");
        assert_eq!(list(["x".to_owned(), "y".to_owned()]), "[\"x\",\"y\"]");
    }

    #[test]
    fn sections_of_a_module_are_found() {
        let module = |sections: &[u8]| [b"\0asm\x01\0\0\0", sections].concat();
        assert_eq!(section(&module(&[1, 1, 0]), 2), Some(&[][..]));
        assert_eq!(section(&module(&[1, 1, 0, 2, 2, 7, 8]), 2), Some(&[7, 8][..]));
        assert_eq!(section(&module(&[2, 9, 1]), 2), None);
        assert_eq!(section(b"text", 2), None);
        // One memory with 1 to 8192 pages of 64 KiB, which are 512 MiB.
        assert_eq!(most_memory(&module(&[5, 5, 1, 1, 1, 0x80, 0x40])), Some(512));
        assert_eq!(most_memory(&module(&[5, 3, 1, 0, 1])), None);
    }

    #[test]
    fn numbers_are_written_into_a_page() {
        let page = "<b>about <span id=\"size\">1</span> MB</b>";
        assert_eq!(state(page, "size", 25).unwrap(), page.replace("1<", "25<"));
        assert!(state(page, "other", 25).is_err());
    }

    #[test]
    fn dependencies_end_with_their_table() {
        let manifest = "[package]\nname = \"a\"\n\n[dependencies]\nb = { path = \"../b\" }\n\
                        c = \"1\"\n[other]\nd = 1\n";
        assert_eq!(needs(manifest), ["b", "c"]);
        assert_eq!(needs("[package]\nname = \"a\"\n"), [""; 0]);
    }
}
