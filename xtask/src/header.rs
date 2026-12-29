//! Writes the header of the C interface from the source of `rustscape-capi`.
//!
//! The crate uses few forms, so this knows only those and refuses everything
//! else: opaque types, `#[repr(C)]` structs, `#[repr(i32)]` enumerations without
//! data, types of functions, constants, and `extern "C"` functions. It also
//! compares the binary interface with that of the last release.

use std::fmt::Write as _;

use syn::{Expr, Fields, FnArg, GenericArgument, Item, Lit, Meta, Pat, PathArguments, Type};

const SOURCE: &str = "crates/rustscape-capi/src";
const HEADER: &str = "crates/rustscape-capi/include/rustscape.h";
const LISTING: &str = "docs/api/rustscape-c.txt";

/// The modules in the order of the header.
const MODULES: [&str; 33] = [
    "status",
    "version",
    "message",
    "list",
    "callback",
    "options",
    "project",
    "assembly",
    "model",
    "simulation",
    "output",
    "results",
    "split",
    "report",
    "explain",
    "point",
    "linear",
    "noise",
    "design",
    "sweep",
    "faults",
    "watch",
    "sensitivity",
    "fit",
    "optimise",
    "digital",
    "mixed",
    "netlist",
    "network",
    "line",
    "periodic",
    "unit",
    "object",
];

/// The numbers of the binary interface.
const MAJOR: &str = "RUSTSCAPE_ABI_MAJOR";
const MINOR: &str = "RUSTSCAPE_ABI_MINOR";

/// Modules that may contain `unsafe` code.
const UNSAFE: [&str; 2] = ["foreign", "callback"];

const BEGIN: &str = "\
/*
 * The C interface of rustscape, a simulator for physical systems.
 *
 * This file is made from the source by `cargo xtask header update`. Changes by
 * hand are lost.
 *
 * Rules that hold everywhere:
 *
 * - A function that can fail returns a `rustscape_status`. After a failure,
 *   `rustscape_last_error` tells more. A function that fails sets the objects
 *   it should have made to null.
 * - Texts are UTF-8 and end with a zero byte. Numbers without a unit are in SI
 *   units, and times are in seconds.
 * - The program owns every object that it gets through a pointer to a pointer
 *   and gives it back to the function whose name ends in `_release`. Null is
 *   allowed there. An object keeps what it needs of others, so the order does
 *   not matter.
 * - Texts and lists of numbers that the library gives belong to the object that
 *   was asked and are valid until this is released. The program must not change
 *   or free them.
 * - The library does not keep texts, lists and structs that the program passes.
 * - All objects except simulations can be used by several threads at once.
 *
 * An object is not an address. The library notices null, objects that were
 * released, and objects of another kind. It cannot notice other wrong pointers,
 * and lists that are shorter than the program says.
 */
#ifndef RUSTSCAPE_H
#define RUSTSCAPE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern \"C\" {
#endif
";

const END: &str = "
#ifdef __cplusplus
}
#endif

#endif /* RUSTSCAPE_H */
";

type Outcome<T> = Result<T, String>;

/// What was found in the source.
#[derive(Default)]
struct Output {
    /// Names of types, which come first because all others use them.
    names: String,
    body: String,
    /// The binary interface, one item on each line.
    listing: Vec<String>,
}

/// Fails if the header or its use is not up to date, or programs that use the
/// last release would not work any more.
pub fn check() -> Outcome<()> {
    let output = generate()?;
    // Git may have changed the ends of lines.
    if read(HEADER)?.replace("\r\n", "\n") != header(&output) {
        return Err(format!("{HEADER} is out of date; run `cargo xtask header update`"));
    }
    let old = read(LISTING)?;
    let old: Vec<String> = old.lines().map(str::to_owned).collect();
    let breaks = breaks(&old, &output.listing);
    if breaks.is_empty() {
        return if hides_additions(&old, &output.listing) {
            Err(format!("the interface has more than the last release; raise `{MINOR}`"))
        } else {
            Ok(())
        };
    }
    Err(format!(
        "programs that use the last release would not work with this library. Undo this, or \
         raise `RUSTSCAPE_ABI_MAJOR` and the number in `build.rs`:\n{}",
        breaks.join("\n")
    ))
}

/// Writes the header.
pub fn update() -> Outcome<()> {
    write(HEADER, &header(&generate()?))
}

/// Makes the present binary interface that of a release.
pub fn release() -> Outcome<()> {
    check()?;
    write(LISTING, &(generate()?.listing.join("\n") + "\n"))
}

fn read(path: &str) -> Outcome<String> {
    std::fs::read_to_string(path).map_err(|error| format!("{path}: {error}"))
}

fn write(path: &str, text: &str) -> Outcome<()> {
    std::fs::write(path, text).map_err(|error| format!("{path}: {error}"))
}

fn header(output: &Output) -> String {
    format!(
        "{BEGIN}\n{}{}{END}",
        output.names.trim_end_matches('\n').to_owned() + "\n",
        output.body
    )
}

fn generate() -> Outcome<Output> {
    check_modules()?;
    let mut output = Output::default();
    for module in MODULES {
        let text = read(&format!("{SOURCE}/{module}.rs"))?;
        add(&mut output, &text).map_err(|error| format!("{module}.rs: {error}"))?;
    }
    Ok(output)
}

/// Every file must be known, and `unsafe` code only where it is expected.
fn check_modules() -> Outcome<()> {
    let entries = std::fs::read_dir(SOURCE).map_err(|error| format!("{SOURCE}: {error}"))?;
    for path in entries.flatten().map(|entry| entry.path()) {
        let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        if matches!(name.as_str(), "lib" | "tests") {
            continue;
        }
        if !MODULES.contains(&name.as_str()) && name != "foreign" {
            return Err(format!("the module `{name}` is not listed in `xtask/src/header.rs`"));
        }
        let text = read(&path.display().to_string())?;
        let is_unsafe =
            ["unsafe {", "unsafe fn", "unsafe impl"].iter().any(|own| text.contains(own));
        if is_unsafe && !UNSAFE.contains(&name.as_str()) {
            return Err(format!("`{name}.rs` has `unsafe` code; move it to `foreign.rs`"));
        }
    }
    Ok(())
}

/// Adds the public items of a module.
fn add(output: &mut Output, source: &str) -> Outcome<()> {
    let file = syn::parse_file(source).map_err(|error| error.to_string())?;
    let title = docs(&file.attrs).replace('\n', "\n * ").replace("\n * \n", "\n *\n");
    let line = "-".repeat(74);
    let _ = write!(output.body, "\n/* {line}\n * {title}\n * {line} */\n");
    // Names of types can be used before their definition, but not the others.
    let place = |item: &Item| match item {
        Item::Const(_) => 0,
        Item::Enum(_) => 1,
        Item::Type(_) => 2,
        Item::Struct(_) => 3,
        _ => 4,
    };
    let mut items: Vec<&Item> = file.items.iter().filter(|item| is_exported(item)).collect();
    items.sort_by_key(|item| place(item));
    for item in items {
        add_item(output, item)?;
    }
    Ok(())
}

fn is_exported(item: &Item) -> bool {
    match item {
        Item::Const(own) => own.ident.to_string().starts_with("RUSTSCAPE_"),
        Item::Enum(own) => own.ident.to_string().starts_with("rustscape_"),
        Item::Type(own) => own.ident.to_string().starts_with("rustscape_"),
        Item::Struct(own) => own.ident.to_string().starts_with("rustscape_"),
        Item::Fn(own) => own.sig.abi.is_some(),
        _ => false,
    }
}

fn add_item(output: &mut Output, item: &Item) -> Outcome<()> {
    match item {
        Item::Const(own) => {
            let (name, value) = (&own.ident, number(&own.expr)?);
            let _ = write!(output.body, "\n{}#define {name} {value}\n", comment(&own.attrs, "")?);
            if name == MAJOR || name == MINOR {
                output.listing.push(format!("{name} {value}"));
            }
        }
        Item::Enum(own) => add_enum(output, own)?,
        Item::Type(own) => {
            let Type::Path(path) = &*own.ty else { return Err(unknown(&own.ident)) };
            let Some(Type::FnPtr(function)) = argument(path) else {
                return Err(unknown(&own.ident));
            };
            let mut inputs = Vec::new();
            for input in &function.inputs {
                let name = input.name.as_ref().map(|(name, _)| name.to_string());
                let name = name.ok_or("arguments of functions need names")?;
                inputs.push(declare(&input.ty, &name)?);
            }
            let result = returned(&function.output)?;
            let text = format!("typedef {result}(*{})({});", own.ident, inputs.join(", "));
            let _ = write!(output.body, "\n{}{text}\n", comment(&own.attrs, "")?);
            output.listing.push(text);
        }
        Item::Struct(own) => add_struct(output, own)?,
        Item::Fn(own) => add_function(output, own)?,
        _ => return Err("this form is not known".to_owned()),
    }
    Ok(())
}

fn add_enum(output: &mut Output, own: &syn::ItemEnum) -> Outcome<()> {
    let name = own.ident.to_string();
    let mut lines = Vec::new();
    for variant in &own.variants {
        let (_, value) = variant.discriminant.as_ref().ok_or("every variant needs a number")?;
        let constant = format!("{}_{}", name.to_uppercase(), shout(&variant.ident.to_string()));
        let value = number(value)?;
        lines.push(format!("{}  {constant} = {value}", comment(&variant.attrs, "  ")?));
        output.listing.push(format!("{constant} {value}"));
    }
    let lines = lines.join(",\n");
    let text = comment(&own.attrs, "")?;
    let _ = write!(output.body, "\n{text}typedef int32_t {name};\nenum {{\n{lines}\n}};\n");
    Ok(())
}

fn add_struct(output: &mut Output, own: &syn::ItemStruct) -> Outcome<()> {
    let name = &own.ident;
    let is_open = own.attrs.iter().any(|attribute| attribute.path().is_ident("repr"));
    let text = comment(&own.attrs, "")?;
    if !is_open {
        let _ = write!(output.names, "{text}typedef struct {name} {name};\n\n");
        return Ok(());
    }
    let _ = write!(output.names, "typedef struct {name} {name};\n\n");
    let Fields::Named(fields) = &own.fields else { return Err(unknown(name)) };
    let (mut lines, mut listing) = (String::new(), Vec::new());
    for field in &fields.named {
        let own = field.ident.as_ref().map_or_else(String::new, ToString::to_string);
        let declaration = declare(&field.ty, &own)?;
        let _ = writeln!(lines, "{}  {declaration};", comment(&field.attrs, "  ")?);
        listing.push(declaration);
    }
    let _ = write!(output.body, "\n{text}struct {name} {{\n{lines}}};\n");
    output.listing.push(format!("struct {name}: {}", listing.join("; ")));
    Ok(())
}

fn add_function(output: &mut Output, own: &syn::ItemFn) -> Outcome<()> {
    let name = own.sig.ident.to_string();
    let has_name = |attribute: &syn::Attribute| match &attribute.meta {
        Meta::List(list) => list.path.is_ident("unsafe") && list.tokens.to_string() == "no_mangle",
        _ => false,
    };
    if !name.starts_with("rustscape_") || !own.attrs.iter().any(has_name) {
        return Err(format!("`{name}` needs `#[unsafe(no_mangle)]` and a name with `rustscape_`"));
    }
    let mut inputs = Vec::new();
    for input in &own.sig.inputs {
        let FnArg::Typed(input) = input else { return Err(unknown(&own.sig.ident)) };
        let Pat::Ident(argument) = &*input.pat else { return Err(unknown(&own.sig.ident)) };
        inputs.push(declare(&input.ty, &argument.ident.to_string())?);
    }
    let result = returned(&own.sig.output)?;
    let inputs = if inputs.is_empty() { vec!["void".to_owned()] } else { inputs };
    let short = format!("{result}{name}({});", inputs.join(", "));
    output.listing.push(short.clone());
    let text = if short.len() <= 80 {
        short
    } else {
        format!("{result}{name}(\n    {});", inputs.join(",\n    "))
    };
    let _ = write!(output.body, "\n{}{text}\n", comment(&own.attrs, "")?);
    Ok(())
}

fn unknown(name: &syn::Ident) -> String {
    format!("the form of `{name}` is not known to `xtask/src/header.rs`")
}

/// The lines of the documentation of an item.
fn docs(attributes: &[syn::Attribute]) -> String {
    let line = |attribute: &syn::Attribute| {
        let Meta::NameValue(own) = &attribute.meta else { return None };
        let Expr::Lit(literal) = &own.value else { return None };
        let Lit::Str(text) = &literal.lit else { return None };
        own.path.is_ident("doc").then(|| {
            let text = text.value();
            text.strip_prefix(' ').unwrap_or(&text).to_owned()
        })
    };
    attributes.iter().filter_map(line).collect::<Vec<_>>().join("\n")
}

/// The documentation of an item as a comment, which everything must have.
fn comment(attributes: &[syn::Attribute], indent: &str) -> Outcome<String> {
    let text = docs(attributes);
    if text.is_empty() {
        return Err("everything in the header needs a description".to_owned());
    }
    if !text.contains('\n') {
        return Ok(format!("{indent}/** {text} */\n"));
    }
    let lines = text.lines().map(|line| format!("{indent} * {line}").trim_end().to_owned() + "\n");
    Ok(format!("{indent}/**\n{}{indent} */\n", lines.collect::<String>()))
}

fn number(value: &Expr) -> Outcome<String> {
    match value {
        Expr::Lit(own) => match &own.lit {
            Lit::Int(number) => Ok(number.base10_digits().to_owned()),
            _ => Err("only integers are allowed here".to_owned()),
        },
        _ => Err("only integers are allowed here".to_owned()),
    }
}

/// `InvalidArgument` becomes `INVALID_ARGUMENT`.
fn shout(name: &str) -> String {
    let mut text = String::new();
    for (k, c) in name.chars().enumerate() {
        if c.is_uppercase() && k > 0 {
            text.push('_');
        }
        text.extend(c.to_uppercase());
    }
    text
}

fn returned(output: &syn::ReturnType) -> Outcome<String> {
    match output {
        syn::ReturnType::Default => Ok("void ".to_owned()),
        syn::ReturnType::Type(_, own) => declare(own, ""),
    }
}

/// The first type between `<` and `>`.
fn argument(path: &syn::TypePath) -> Option<&Type> {
    match &path.path.segments.last()?.arguments {
        PathArguments::AngleBracketed(list) => list.args.iter().find_map(|own| match own {
            GenericArgument::Type(own) => Some(own),
            _ => None,
        }),
        _ => None,
    }
}

/// Declares a name with a type, which has a space or `*` before the name.
fn declare(own: &Type, name: &str) -> Outcome<String> {
    Ok(format!("{}{name}", c_type(own)?))
}

fn c_type(own: &Type) -> Outcome<String> {
    match own {
        Type::Ptr(own) => {
            let inner = c_type(&own.elem)?;
            let is_const = matches!(own.mutability, syn::PointerMutability::Const(_));
            Ok(format!("{}{}*", if is_const { "const " } else { "" }, inner))
        }
        Type::Path(path) => {
            let name = path.path.segments.last().map(|own| own.ident.to_string());
            let name = name.unwrap_or_default();
            let of = |before: &str, after: &str| -> Outcome<String> {
                let inner = argument(path).ok_or_else(|| format!("`{name}` needs an argument"))?;
                Ok(format!("{before}{}{after}", c_type(inner)?))
            };
            Ok(match name.as_str() {
                "c_char" => "char ".into(),
                "c_void" => "void ".into(),
                "f64" => "double ".into(),
                "i32" => "int32_t ".into(),
                "i64" => "int64_t ".into(),
                "u32" => "uint32_t ".into(),
                "u64" => "uint64_t ".into(),
                "usize" => "size_t ".into(),
                "Text" => "const char *".into(),
                "Texts" => "const char *const *".into(),
                "Numbers" => "const double *".into(),
                "OutText" => "const char **".into(),
                "OutNumbers" => "const double **".into(),
                "Buffer" => "double *".into(),
                "Letters" => "char *".into(),
                "In" | "RecordIn" => of("const ", "*")?,
                "Give" | "Out" | "RecordOut" | "Use" => of("", "*")?,
                "Made" => of("", "**")?,
                // For a list of lists, `const` stands behind the first `*`.
                "Items" => match of("", "")? {
                    inner if inner.ends_with('*') => format!("{inner}const *"),
                    inner => format!("const {inner}*"),
                },
                own if own.starts_with("rustscape_") => format!("{own} "),
                own => return Err(format!("the type `{own}` has no form in C")),
            })
        }
        _ => Err("a type has no form in C".to_owned()),
    }
}

/// What would stop programs that were made with an old interface. New items and
/// new fields at the end of structs with a size do not.
fn breaks(old: &[String], new: &[String]) -> Vec<String> {
    if line_of(old, MAJOR) != line_of(new, MAJOR) {
        // Another number promises nothing.
        return Vec::new();
    }
    let is_kept = |line: &&String| {
        let is_longer = |own: &String| {
            line.contains(": size_t size; ") && own.starts_with(&format!("{line}; "))
        };
        new.iter().any(|own| own == *line || is_longer(own))
    };
    let lines = old.iter().filter(|line| !line.starts_with(MINOR));
    lines.filter(|line| !is_kept(line)).map(|line| format!("- {line}")).collect()
}

fn line_of<'a>(list: &'a [String], name: &str) -> Option<&'a String> {
    list.iter().find(|line| line.starts_with(name))
}

/// Whether something is new although the numbers are those of the last release.
/// Programs that use it could not notice that a library is too old.
fn hides_additions(old: &[String], new: &[String]) -> bool {
    let is_same = |name| line_of(old, name) == line_of(new, name);
    is_same(MAJOR) && is_same(MINOR) && new.iter().any(|line| !old.contains(line))
}

#[cfg(test)]
mod tests {
    use super::{Output, add, breaks, hides_additions};

    const SOURCE: &str = r#"
//! Things.
//!
//! More about them.

/// A thing.
pub struct rustscape_thing {
    _private: [u8; 0],
}

/// Kinds.
#[repr(i32)]
pub enum rustscape_kind {
    /// The first.
    VeryFirst = 0,
}

/// Called.
pub type rustscape_call = Option<unsafe extern "C" fn(user: *mut c_void, x: *const f64) -> i32>;

/// Choices.
#[repr(C)]
pub struct rustscape_choice {
    /// The size.
    pub size: usize,
    /// Names.
    pub names: Texts,
}

/// Makes a thing
/// from lists.
#[unsafe(no_mangle)]
pub extern "C" fn rustscape_make(lists: Items<Numbers>, choice: RecordIn<rustscape_choice>, thing: Made<rustscape_thing>) -> rustscape_status {
    helper()
}

fn helper() {}
"#;

    fn output(source: &str) -> Output {
        let mut output = Output::default();
        add(&mut output, source).unwrap();
        output
    }

    #[test]
    fn known_forms_are_translated() {
        let found = output(SOURCE);
        let names = "/** A thing. */\ntypedef struct rustscape_thing rustscape_thing;\n\n\
                     typedef struct rustscape_choice rustscape_choice;\n\n";
        assert_eq!(found.names, names);
        for part in [
            " * Things.\n *\n * More about them.\n",
            "typedef int32_t rustscape_kind;\nenum {\n  /** The first. */\n  \
             RUSTSCAPE_KIND_VERY_FIRST = 0\n};\n",
            "typedef int32_t (*rustscape_call)(void *user, const double *x);\n",
            "struct rustscape_choice {\n  /** The size. */\n  size_t size;\n  /** Names. */\n  \
             const char *const *names;\n};\n",
            "/**\n * Makes a thing\n * from lists.\n */\nrustscape_status rustscape_make(\n    \
             const double *const *lists,\n    const rustscape_choice *choice,\n    \
             rustscape_thing **thing);\n",
        ] {
            assert!(found.body.contains(part), "{part}\n--- is not in\n{}", found.body);
        }
        assert!(!found.body.contains("helper"));
    }

    #[test]
    fn unknown_forms_are_refused() {
        for (old, new) in [
            ("Items<Numbers>", "Vec<f64>"),
            ("/// Names.\n", ""),
            ("#[unsafe(no_mangle)]\n", ""),
            ("VeryFirst = 0", "VeryFirst"),
        ] {
            let source = SOURCE.replace(old, new);
            assert_ne!(source, SOURCE);
            assert!(add(&mut Output::default(), &source).is_err(), "{old}");
        }
    }

    #[test]
    fn additions_need_another_number() {
        let list = |own: &[&str]| own.iter().map(|line| (*line).to_owned()).collect::<Vec<_>>();
        let old = list(&["RUSTSCAPE_ABI_MAJOR 1", "RUSTSCAPE_ABI_MINOR 0", "void a(void);"]);
        let same = list(&["RUSTSCAPE_ABI_MAJOR 1", "RUSTSCAPE_ABI_MINOR 0", "void a(void);", "b"]);
        let next = list(&["RUSTSCAPE_ABI_MAJOR 1", "RUSTSCAPE_ABI_MINOR 1", "void a(void);", "b"]);
        assert!(!hides_additions(&old, &old));
        assert!(hides_additions(&old, &same));
        assert!(!hides_additions(&old, &next));
        assert_eq!(breaks(&old, &next), [""; 0]);
        // Nothing was released yet.
        assert!(!hides_additions(&[], &same));
    }

    #[test]
    fn only_additions_keep_old_programs_working() {
        let old = ["RUSTSCAPE_ABI_MAJOR 1".to_owned()].into_iter().chain(output(SOURCE).listing);
        let old: Vec<String> = old.collect();
        let changed = |from: &str, to: &str| {
            let new: Vec<String> = old.iter().map(|line| line.replace(from, to)).collect();
            assert_ne!(new, old);
            breaks(&old, &new).len()
        };
        assert_eq!(breaks(&old, &old), [""; 0]);
        assert_eq!(changed("*names", "*names; double more"), 0);
        assert_eq!(changed("size_t size; ", "size_t size; double more; "), 1);
        assert_eq!(changed("VERY_FIRST 0", "VERY_FIRST 1"), 1);
        assert_eq!(changed("rustscape_make(", "rustscape_build("), 1);
        assert_eq!(changed("MAJOR 1", "MAJOR 2"), 0);
        let mut more = old.clone();
        more.push("rustscape_status rustscape_new(void);".to_owned());
        assert_eq!(breaks(&old, &more), [""; 0]);
        // Without a size, the library cannot know what a program has.
        let plain = ["struct rustscape_pair: double a".to_owned()];
        assert_eq!(
            breaks(&plain, &["struct rustscape_pair: double a; double b".to_owned()]).len(),
            1
        );
    }
}
