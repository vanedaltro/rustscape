//! The pages of the project: the first page, the page that runs models with the
//! engine for the browser, the documentation, the gallery and the mechanisms.

mod check;
mod colour;
mod document;
mod drawing;
mod editor;
mod engine;
mod flow;
mod licences;
mod machines;
mod pages;
mod scene;
mod words;

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where the pages are built. Nothing in it is committed.
const PLACE: &str = "target/site";
const SOURCE: &str = "site";
/// Directories of the source that are not for visitors.
const PRIVATE: [&str; 2] = ["check", "plan"];
const FRAME: &str = "site/plan/frame.html";
const EXAMPLES: &str = "site/run/examples.txt";
const PACKS: &str = "packs";
pub const TARGET: &str = "wasm32-unknown-unknown";
/// The most bytes that the engine may have with gzip, which is what a visitor
/// loads. `docs/architecture.md` says where new code goes, so that it stays
/// below. Of these, about a tenth reads CAD files and finds their joints, which
/// only the model editor needs.
const LARGEST: usize = 2_460_000;
/// The same for the larger engine: it also has bodies in water, and
/// analyses such as the search for the best design. A page loads it for a model
/// or a question that needs it, and nobody else does.
const LARGEST_WITH_ALL: usize = 2_700_000;
/// The same for the engine that answers questions about radio circuits. Its solver
/// for states that repeat comes with a simulator of its own, so it is a file of its
/// own, which only such a question loads.
const LARGEST_FOR_RADIO: usize = 2_900_000;
/// The same for the engine that says why a run did what it did and runs the tests that
/// stand beside models. These do not fit into the larger engine, and only somebody who
/// asks loads it.
const LARGEST_FOR_WHY: usize = 2_700_000;
/// The same for the engine that fits parameters to measurements. This does not fit into
/// one of the others either, and only somebody with a table loads it.
const LARGEST_FOR_FIT: usize = 2_700_000;

pub use editor::{build as editor, tool as editor_tool};
pub use licences::{program as program_licences, tools as tool_licences};

/// Builds everything below `target/site`. The model editor needs a tool that
/// not everybody has. Without it, and unless the site has to be `whole`, a page
/// takes its place that says so.
pub fn build(whole: bool) -> Result<(), String> {
    let place = Path::new(PLACE);
    if place.exists() {
        fs::remove_dir_all(place).map_err(|problem| at(place, &problem))?;
    }
    copy(Path::new(SOURCE), place)?;
    write(&place.join("licences.txt"), licences::text()?.as_bytes())?;
    let packages = packages()?;
    // A tool that is missing is found before anything takes long.
    let tool = match editor::tool() {
        Err(hint) if whole => return Err(hint),
        own => own,
    };
    // Mistakes in a link are found before anything takes long.
    let names: Vec<String> = packages.iter().map(|own| own.name.clone()).collect();
    let documents = pages::Documents::read(&names)?;
    documents.check()?;
    run_page(&place.join("run"), &packages)?;
    let needs: Vec<_> =
        packages.iter().map(|own| (own.name.clone(), !own.needs.is_empty())).collect();
    let command = engine::Command::build(&needs)?;
    let frame = Frame { text: read(Path::new(FRAME))? };
    let mut index = documents.write(place, &command, &frame)?;
    for name in &names {
        pages::copy_pictures(place, name)?;
    }
    let (some, machines) = machines::build(place, &command, &frame)?;
    index = format!("[{index},\n{machines}]\n");
    write(&place.join("docs/index.json"), index.as_bytes())?;
    let first = place.join("index.html");
    let text = read(&first)?;
    let (before, after) =
        text.split_once("<!-- gallery -->").ok_or("the first page has no place for machines")?;
    write(&first, format!("{before}{some}{after}").as_bytes())?;
    let missing = editor::add(place, tool)?;
    words::build(place)?;
    let count = check::links(place)?;
    eprintln!("{count} links lead somewhere; the site is in {PLACE}");
    if let Some(hint) = missing {
        eprintln!("note: the site has no model editor, only a page that says so. {hint}");
    }
    Ok(())
}

/// Writes the engine and what the page that runs models needs.
fn run_page(run: &Path, packages: &[Package]) -> Result<(), String> {
    for package in packages {
        let path = run.join("packages").join(format!("{}.json", package.name));
        write(&path, package.files()?.as_bytes())?;
    }
    let examples = examples(&read(Path::new(EXAMPLES))?, packages)?;
    write(&run.join("examples.json"), examples.as_bytes())?;
    let engine = compiled_engine(&[], LARGEST)?;
    let analyses = compiled_engine(&["--features", "analyses,water"], LARGEST_WITH_ALL)?;
    let radio = compiled_engine(&["--features", "radio,water"], LARGEST_FOR_RADIO)?;
    let why = compiled_engine(&["--features", "why,tests,water"], LARGEST_FOR_WHY)?;
    let fit = compiled_engine(&["--features", "fit,water"], LARGEST_FOR_FIT)?;
    write(&run.join("engine.wasm"), &engine)?;
    write(&run.join("analyses.wasm"), &analyses)?;
    write(&run.join("radio.wasm"), &radio)?;
    write(&run.join("why.wasm"), &why)?;
    write(&run.join("fit.wasm"), &fit)?;
    // The page says what the engine is, not what it was.
    let page = run.join("index.html");
    let memory = most_memory(&engine).ok_or("the memory of the engine has no limit")?;
    let text = state(&read(&page)?, "size", engine.len().div_ceil(1_000_000))?;
    let text = state(&text, "larger", analyses.len().div_ceil(1_000_000))?;
    write(&page, state(&text, "megabytes", memory)?.as_bytes())?;
    Ok(())
}

/// What all pages share, except for the first one and the one that runs models.
pub struct Frame {
    text: String,
}

impl Frame {
    /// A page with its head, its main part and a line about its source. `part`
    /// is the part of the site that it belongs to.
    pub fn fill(
        &self,
        address: &str,
        title: &str,
        about: &str,
        [head, main, source]: [&str; 3],
        part: &str,
    ) -> String {
        let mut page = String::new();
        let mut rest = &*self.text;
        while let Some((before, after)) = rest.split_once("{{") {
            let (name, after) = after.split_once("}}").unwrap_or((after, ""));
            page.push_str(before);
            match name {
                "title" => page.push_str(&escaped(title)),
                "about" => page.push_str(&escaped(about)),
                "root" => page.push_str(&pages::way(address, "")),
                "head" => page.push_str(head),
                "main" => page.push_str(main),
                "source" => page.push_str(source),
                own if own == part => page.push_str(" aria-current=\"true\""),
                _ => {}
            }
            rest = after;
        }
        page + rest
    }
}

/// A text in HTML, also within values.
fn escaped(text: &str) -> String {
    let mut own = String::with_capacity(text.len());
    for letter in text.chars() {
        match letter {
            '&' => own.push_str("&amp;"),
            '<' => own.push_str("&lt;"),
            '>' => own.push_str("&gt;"),
            '"' => own.push_str("&quot;"),
            _ => own.push(letter),
        }
    }
    own
}

/// Compares runs of the engine for the browser with the command line; needs
/// Node.js 22 or later.
pub fn compare() -> Result<(), String> {
    crate::execute(Command::new("node").arg("site/check/parts.mjs"), "install Node.js")?;
    build(false)?;
    crate::cargo(&["build", "--locked", "--package", "rustscape-cli"])?;
    crate::execute(Command::new("node").arg("site/check/compare.mjs"), "install Node.js")
}

pub fn at(path: &Path, problem: &dyn std::fmt::Display) -> String {
    format!("{}: {problem}", path.display())
}

pub fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|problem| at(path, &problem))
}

/// Writes a file, and makes its directory if there is none.
pub fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(place) = path.parent() {
        fs::create_dir_all(place).map_err(|problem| at(place, &problem))?;
    }
    fs::write(path, bytes).map_err(|problem| at(path, &problem))
}

/// What is in a directory, in the order of names and without hidden files.
pub fn inside(path: &Path) -> Result<Vec<PathBuf>, String> {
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

/// Messages of a program should not name directories of this computer.
pub fn without_home(command: &mut Command) {
    if let Some(home) = std::env::home_dir() {
        let flag = format!("--remap-path-prefix={}=~", home.display());
        command.env("CARGO_ENCODED_RUSTFLAGS", flag);
    }
}

/// As [`without_home`], for programs that people run without a compiler. On
/// Windows, they would need a library that is not on every computer.
pub fn for_strangers(command: &mut Command) {
    without_home(command);
    if cfg!(target_env = "msvc") {
        let home = std::env::home_dir().unwrap_or_default();
        let flags =
            format!("--remap-path-prefix={}=~\x1f-Ctarget-feature=+crt-static", home.display());
        command.env("CARGO_ENCODED_RUSTFLAGS", flags);
    }
}

/// Compiles the engine and checks it. With gzip, it may have as many bytes as
/// `largest`.
fn compiled_engine(options: &[&str], largest: usize) -> Result<Vec<u8>, String> {
    let mut command = Command::new(env!("CARGO"));
    command.args(["build", "--locked", "--package", "rustscape-web", "--lib"]);
    command.args(["--profile", "web", "--target", TARGET]).args(options);
    without_home(&mut command);
    crate::execute(&mut command, "")?;
    let place = std::env::var_os("CARGO_TARGET_DIR").map_or_else(|| "target".into(), PathBuf::from);
    let path = place.join(TARGET).join("web/rustscape_web.wasm");
    let bytes = fs::read(&path).map_err(|problem| at(&path, &problem))?;
    let imports = section(&bytes, 2).ok_or_else(|| at(&path, &"this is no WebAssembly module"))?;
    if number(imports).is_some_and(|(count, _)| count > 0) {
        return Err("the engine asks the browser for functions; it should need none".to_owned());
    }
    let small = editor::compressed(&bytes).map_err(|problem| at(&path, &problem))?;
    eprintln!("an engine has {} bytes, and {small} of {largest} with gzip", bytes.len());
    if small > largest {
        return Err(format!(
            "the engine has {small} bytes with gzip, and visitors should load {largest}; \
             `docs/architecture.md` says where new code goes"
        ));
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
        let mut files = Vec::new();
        for name in fields.next().unwrap_or_default().split(',').map(str::trim) {
            if !name.is_empty() {
                let text = read(&Path::new(path).with_file_name(name))?;
                files.push(format!("{}:{}", quoted(name), quoted(&text)));
            }
        }
        let files = match files.len() {
            0 => String::new(),
            _ => format!(",\"files\":{{{}}}", files.join(",")),
        };
        let example = format!(
            "{{\"path\":{},\"title\":{},\"stop\":{},\"show\":{},\"text\":{}{files}}}",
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
    fn frames_are_filled() {
        let frame =
            Frame { text: "<a href=\"{{root}}x\"{{docs}}>{{title}}</a>{{main}}".to_owned() };
        let page = frame.fill("docs/a/b.html", "A & {{b}}", "", ["", "<p>", ""], "docs");
        assert_eq!(page, "<a href=\"../../x\" aria-current=\"true\">A &amp; {{b}}</a><p>");
        assert_eq!(frame.fill("", "", "", [""; 3], "other"), "<a href=\"./x\"></a>");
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
