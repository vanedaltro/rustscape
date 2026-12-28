//! `rustscape cad`: makes mechanisms from the assemblies of CAD files.

use std::fmt::Write as _;
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};

use rustscape::language::syntax::decode;
use rustscape::multibody::Frame;
use rustscape::session::{
    Assembly, AssemblyChange, AssemblyJoint, AssemblyOptions, AssemblyPart, AssemblyText, Error,
    JointChoice, density,
};
use rustscape::step::Site;
use rustscape::{Diagnostic, Origin};
use serde_json::{Value, json};

use crate::arguments::{Arguments, Command, Flag};
use crate::fmt::replace;
use crate::report::{complain, machine_readable, print};
use crate::run::{fail, tell};
use crate::{Outcome, Verdict, refuse};

/// How many features of a part are shown to people.
const SHOWN: usize = 20;

pub const COMMAND: Command = Command {
    name: "cad",
    summary: "Make mechanisms from the assemblies in STEP files.",
    usage: "parts|write|joints|update FILE [PART ...|TEXT] [OPTION ...]",
    flags: &[
        Flag::with(
            "--density",
            "DENSITY",
            "of all parts for which `--mass` says nothing, such as `7850 kg/m^3`",
        ),
        Flag::list(
            "--mass",
            "PART=MASS",
            "of one part: a density such as `2700 kg/m^3`, a mass such as `0.8 kg`, or mass,\n\
             centre and principal moments of inertia about it by hand, such as\n\
             `0.8 kg; [20 0 0] mm; [2 3 4] kg*cm^2`; can be given several times",
        ),
        Flag::list(
            "--accept",
            "NUMBER[:KIND][=NAME]",
            "with `joints`: put this joint of the list into TEXT, perhaps as another kind and\n\
             with a name, as in `2`, `2=elbow` or `3:fixed`; can be given several times",
        ),
        Flag::switch(
            "--accept-clear",
            "with `joints`: put all joints into TEXT that the list calls clear and that are\n\
             not in it yet",
        ),
        Flag::with(
            "--base",
            "BODY",
            "with `joints`: the body that keeps its place and from which the others are\n\
             reached",
        ),
        Flag::with(
            "--name",
            "NAME",
            "with `write`: the name of the mechanism (default: from that of the file)",
        ),
        Flag::with(
            "--file",
            "PATH",
            "with `write` and `update`: the path by which the text names FILE, from the\n\
             folder of the text (default: where FILE is)",
        ),
        Flag {
            short: Some("-o"),
            ..Flag::with(
                "--output",
                "TEXT",
                "write the new text into this file, which must not exist yet",
            )
        },
        Flag::switch(
            "--overwrite",
            "let the new text take the place of an old one: of `--output`, or without it of\n\
             TEXT",
        ),
        Flag::with("--format", "text|json", "how to show what is found (default: text)"),
    ],
    notes: "\
`parts` lists the parts with their volume, mass, centre and inertia, and their
holes, pins and flat faces, for all parts or those with a name PART.
`write` makes a mechanism in Scape in which every part keeps its place.
`joints` lists the joints that the shapes suggest, with a number for each. With
`--accept` or `--accept-clear` it puts them into TEXT.
`update` compares TEXT with FILE, which has changed, says what is different, and
brings the text up to date. Your own joints, names and comments stay.

A new text goes to standard output, and no file changes, unless `--output` or
`--overwrite` is given. Texts name the STEP file by its path from their own
folder, so it must be in this folder or below it.

docs/cad.md explains all of it, docs/command-line.md the JSON.

examples:
  rustscape cad parts arm.step --density '7850 kg/m^3'
  rustscape cad write arm.step --density '7.85 g/cm^3' --mass 'grip=0.2 kg' -o arm.scape
  rustscape cad joints arm.step
  rustscape cad joints arm.step arm.scape --accept 1=shoulder --base stand --overwrite
  rustscape cad update arm.step arm.scape --overwrite
",
    work,
};

/// The options that only some actions have.
const OWN: [(&str, &[&str]); 8] = [
    ("--density", &["parts", "write", "update"]),
    ("--mass", &["parts", "write", "update"]),
    ("--accept", &["joints"]),
    ("--accept-clear", &["joints"]),
    ("--base", &["joints"]),
    ("--name", &["write"]),
    ("--file", &["write", "update"]),
    ("--output", &["write", "joints", "update"]),
];

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    const ACTIONS: &str = "`parts`, `write`, `joints` or `update`";
    let Some((action, rest)) = arguments.free.split_first() else {
        return refuse(format!("say what to do: {ACTIONS}"));
    };
    let action = &*action.to_string_lossy();
    if !["parts", "write", "joints", "update"].contains(&action) {
        return refuse(format!("there is no `{action}`; use {ACTIONS}"));
    }
    let Some((file, rest)) = rest.split_first() else {
        return refuse(format!("name a STEP file, as in `rustscape cad {action} arm.step`"));
    };
    let changes = [("--overwrite", ["write", "joints", "update"].as_slice())];
    for (flag, actions) in OWN.iter().chain(&changes) {
        if arguments.has(flag) && !actions.contains(&action) {
            return refuse(format!("`{flag}` has no meaning with `{action}`"));
        }
    }
    let json = match arguments.text("--format")? {
        None | Some("text") => false,
        Some("json") => true,
        Some(other) => {
            return refuse(format!("`--format` is `text` or `json`, not `{other}`"));
        }
    };
    let own = Work { arguments, file: Path::new(file), json };
    let done = match (action, rest) {
        ("parts", names) => {
            let names: Vec<String> =
                names.iter().map(|own| own.to_string_lossy().into_owned()).collect();
            own.parts(&names)?
        }
        ("write", []) => own.write()?,
        ("joints", []) => own.joints()?,
        ("joints", [text]) => own.accept(Path::new(text))?,
        ("update", [text]) => own.update(Path::new(text))?,
        ("update", []) => return refuse("name the text that is to be brought up to date"),
        _ => return refuse("too many arguments"),
    };
    match done {
        Ok(verdict) => Ok(verdict),
        Err(error) => failed(&error),
    }
}

/// A missing file and a wrong option are mistakes in the use of the command, and
/// all else is one in the files.
fn failed(error: &Error) -> Outcome<Verdict> {
    let use_of = ["unreadable-file", "unknown-density", "invalid-value", "invalid-argument"];
    if use_of.contains(&error.code()) && error.messages().len() == 1 {
        return Err(error.clone().into());
    }
    Ok(fail(error))
}

/// What came of the work: the inner error is one of the files.
type Done = Outcome<Result<Verdict, Error>>;

struct Work<'a> {
    arguments: &'a Arguments,
    /// The STEP file.
    file: &'a Path,
    json: bool,
}

/// Takes the value, or returns the inner error.
macro_rules! known {
    ($own:expr) => {
        match $own {
            Ok(own) => own,
            Err(error) => return Ok(Err(error)),
        }
    };
}

impl Work<'_> {
    fn options(&self) -> Outcome<AssemblyOptions> {
        let mut masses = Vec::new();
        for text in self.arguments.texts("--mass")? {
            let Some((part, mass)) = text.rsplit_once('=') else {
                return refuse(format!("`--mass` needs PART=MASS, not `{text}`"));
            };
            masses.push((part.trim().to_owned(), mass.trim().to_owned()));
        }
        Ok(AssemblyOptions {
            name: self.arguments.text("--name")?.map(str::to_owned),
            file: self.arguments.text("--file")?.map(str::to_owned),
            density: self.arguments.text("--density")?.map(density).transpose()?,
            masses,
        })
    }

    fn parts(&self, names: &[String]) -> Done {
        let options = self.options()?;
        let assembly = known!(Assembly::open(self.file));
        let mut parts = known!(assembly.parts(&options));
        if !names.is_empty() {
            let mut wanted = Vec::new();
            for name in names {
                wanted.push(known!(assembly.find(name)));
            }
            let mut place = 0;
            parts.retain(|_| {
                place += 1;
                wanted.contains(&(place - 1))
            });
        }
        let mut found = Vec::new();
        for part in &mut parts {
            let features = assembly.features(Some(&part.name)).unwrap_or_else(|error| {
                part.problem.get_or_insert_with(|| error.messages()[0].clone());
                Vec::new()
            });
            found.push(features);
        }
        let problems = parts.iter().filter_map(|own| own.problem.as_ref());
        let messages: Vec<&Diagnostic> = assembly.warnings().iter().chain(problems).collect();
        let verdict = if parts.iter().any(|own| own.problem.is_some()) {
            Verdict::Bad
        } else {
            Verdict::Good
        };
        if self.json {
            let list: Vec<Value> =
                parts.iter().zip(&found).map(|(part, found)| part_json(part, found)).collect();
            show_json(&[("parts", list.into())], messages)?;
        } else {
            let text = parts.iter().zip(&found).map(|(part, found)| part_text(part, found));
            print(&text.collect::<String>())?;
            tell(messages);
        }
        Ok(Ok(verdict))
    }

    fn joints(&self) -> Done {
        for flag in ["--accept", "--accept-clear", "--base", "--output", "--overwrite"] {
            if self.arguments.has(flag) {
                return refuse(format!(
                    "`{flag}` needs the text that gets the joints, behind FILE"
                ));
            }
        }
        let assembly = known!(Assembly::open(self.file));
        let joints = assembly.joints();
        let messages = assembly.warnings().iter().chain(assembly.notes());
        if self.json {
            let list: Vec<Value> =
                joints.iter().enumerate().map(|(k, own)| joint_json(k, own)).collect();
            show_json(&[("joints", list.into())], messages)?;
        } else {
            let text = joints.iter().enumerate().map(|(k, own)| joint_text(k, own));
            print(&text.collect::<String>())?;
            tell(messages);
        }
        Ok(Ok(Verdict::Good))
    }

    fn write(&self) -> Done {
        let mut options = self.options()?;
        let output = self.output()?;
        if options.name.is_none()
            && let Some(name) = output.as_ref().and_then(|own| own.file_stem()?.to_str())
        {
            options.name = Some(name.to_owned());
        }
        let assembly = known!(Assembly::open(self.file));
        if options.file.is_none() {
            options.file = Some(self.path_from(folder(output.as_deref()))?);
        }
        let text = known!(assembly.write(&options));
        self.finish(&text, None, output.as_deref())
    }

    fn accept(&self, path: &Path) -> Done {
        let mut wanted = Vec::new();
        for text in self.arguments.texts("--accept")? {
            wanted.push(choice(text)?);
        }
        let clear = self.arguments.has("--accept-clear");
        if wanted.is_empty() && !clear {
            return refuse("say which joints to put into the text: `--accept` or `--accept-clear`");
        }
        let output = self.output()?;
        if let Some(output) = &output
            && real(folder(Some(output))).ok() != real(folder(Some(path))).ok()
        {
            return refuse(
                "the new text must be in the folder of the old one, because the path of the STEP \
                 file in it begins there",
            );
        }
        let old = read(path)?;
        let old = known!(text_of(path, &old));
        let assembly = known!(Assembly::open(self.file));
        let named = |error: Error| Error::from(about(path, error.messages()));
        if clear {
            let joints = assembly.joints();
            let pair = |own: &JointChoice| joints.get(own.joint).map(|own| &own.bodies);
            for own in known!(assembly.clear_joints(old).map_err(named)) {
                if !wanted.iter().any(|other| pair(other) == pair(&own)) {
                    wanted.push(own);
                }
            }
        }
        if let Some(own) = wanted.iter().find(|own| own.joint >= assembly.joints().len()) {
            let count = assembly.joints().len();
            return refuse(format!("there is no joint {}; the list has {count}", own.joint + 1));
        }
        let text =
            known!(assembly.accept(old, &wanted, self.arguments.text("--base")?).map_err(named));
        self.finish(&text, Some((path, old)), output.as_deref())
    }

    fn update(&self, path: &Path) -> Done {
        let mut options = self.options()?;
        let output = self.output()?;
        let old = read(path)?;
        let old = known!(text_of(path, &old));
        let assembly = known!(Assembly::open(self.file));
        if options.file.is_none() {
            let folder = folder(Some(output.as_deref().unwrap_or(path)));
            options.file = Some(self.path_from(folder)?);
        }
        let text = known!(
            assembly.update(old, &options).map_err(|own| about(path, own.messages()).into())
        );
        self.finish(&text, Some((path, old)), output.as_deref())
    }

    /// Where the new text goes, if it is a file of its own.
    fn output(&self) -> Outcome<Option<PathBuf>> {
        let Some(path) = self.arguments.raw("--output").map(PathBuf::from) else {
            return Ok(None);
        };
        if path.extension().is_none_or(|own| own != "scape") {
            return refuse("the file of `--output` must end in `.scape`");
        }
        Ok(Some(path))
    }

    /// The path of the STEP file as a text in a folder names it.
    fn path_from(&self, folder: &Path) -> Outcome<String> {
        let resolved = |path: &Path| {
            real(path)
                .or_else(|problem| refuse(format!("cannot open `{}`: {problem}", path.display())))
        };
        let (from, file) = (resolved(folder)?, resolved(self.file)?);
        let inner = file.strip_prefix(&from).ok().and_then(|inner| {
            let parts = inner.components().map(|own| own.as_os_str().to_str());
            Some(parts.collect::<Option<Vec<_>>>()?.join("/"))
        });
        let shown = self.file.display();
        inner.map_or_else(
            || {
                refuse(format!(
                    "a text in `{}` cannot name `{shown}`, which is outside this folder; put it \
                     there or below, or say with `--file` where it will be",
                    folder.display()
                ))
            },
            Ok,
        )
    }

    /// Shows what is new, and then writes the text where it was asked for.
    fn finish(
        &self,
        new: &AssemblyText,
        old: Option<(&Path, &str)>,
        output: Option<&Path>,
    ) -> Done {
        let messages = match old {
            Some((path, _)) => about(path, &new.messages),
            None => new.messages.clone(),
        };
        if !self.json {
            for change in &new.changes {
                complain(&change.text);
            }
            tell(&messages);
        }
        let same = old.is_some_and(|(_, old)| old == new.text);
        let overwrite = self.arguments.has("--overwrite");
        if overwrite && old.is_none() && output.is_none() {
            return refuse("`--overwrite` needs `--output`, the file to write");
        }
        let own = old.filter(|_| overwrite).map(|(path, _)| path);
        let path = output.or(own);
        // The old text is the new one already.
        let written = path.filter(|_| output.is_some() || !same);
        if let Some(path) = written {
            save(path, &new.text, overwrite)?;
        }
        let shown = written.map(|own| own.display().to_string());
        if self.json {
            let changes: Vec<Value> = new.changes.iter().map(change_json).collect();
            let fields = [
                ("text", new.text.clone().into()),
                ("changed", (!same).into()),
                ("changes", changes.into()),
                ("written", shown.into()),
            ];
            show_json(&fields, &messages)?;
        } else if let Some(shown) = shown {
            print(&format!("{shown}\n"))?;
        } else if overwrite {
            complain("nothing is to be changed");
        } else {
            print(&new.text)?;
        }
        Ok(Ok(Verdict::Good))
    }
}

/// The messages about a text, with its path at their places. The engine sees only
/// the text and calls it `mechanism.scape`.
fn about(path: &Path, messages: &[Diagnostic]) -> Vec<Diagnostic> {
    let mut messages = messages.to_vec();
    let labels = messages.iter_mut().flat_map(|own| &mut own.labels);
    for (origin, _) in labels {
        if let Origin::Source { file, .. } = origin
            && **file == *"mechanism.scape"
        {
            *file = path.display().to_string().into();
        }
    }
    messages
}

/// The folder of a file, or the current one.
fn folder(path: Option<&Path>) -> &Path {
    let folder = path.and_then(Path::parent).filter(|own| !own.as_os_str().is_empty());
    folder.unwrap_or(Path::new("."))
}

fn real(path: &Path) -> std::io::Result<PathBuf> {
    path.canonicalize()
}

fn read(path: &Path) -> Outcome<Vec<u8>> {
    let shown = path.display();
    if path.exists() && !path.is_file() {
        return refuse(format!("cannot open `{shown}`: it is no file"));
    }
    std::fs::read(path).or_else(|problem| refuse(format!("cannot open `{shown}`: {problem}")))
}

fn text_of<'b>(path: &Path, bytes: &'b [u8]) -> Result<&'b str, Error> {
    Ok(decode(&path.display().to_string(), bytes)?)
}

/// Writes a new file, or replaces one if that was asked for.
pub fn save(path: &Path, text: &str, overwrite: bool) -> Outcome<()> {
    let shown = path.display();
    let new = OpenOptions::new().write(true).create_new(true).open(path);
    let done = match new {
        Ok(mut file) => file.write_all(text.as_bytes()).and_then(|()| file.sync_all()),
        Err(problem) if problem.kind() == ErrorKind::AlreadyExists && overwrite => {
            replace(path, text)
        }
        Err(problem) if problem.kind() == ErrorKind::AlreadyExists => {
            return refuse(format!(
                "`{shown}` exists already; `--overwrite` puts the new text in its place"
            ));
        }
        Err(problem) => Err(problem),
    };
    done.or_else(|problem| refuse(format!("cannot write `{shown}`: {problem}")))
}

/// Reads `NUMBER[:KIND][=NAME]`.
fn choice(text: &str) -> Outcome<JointChoice> {
    let (head, name) = match text.split_once('=') {
        Some((head, name)) => (head, Some(name.trim())),
        None => (text, None),
    };
    let (number, kind) = match head.split_once(':') {
        Some((number, kind)) => (number, Some(kind.trim())),
        None => (head, None),
    };
    let number = number.trim().parse::<usize>().ok().and_then(|own| own.checked_sub(1));
    let Some(joint) = number.filter(|_| name != Some("") && kind != Some("")) else {
        return refuse(format!(
            "`--accept` needs the number of a joint, such as `2`, `2=elbow` or `3:fixed`, not \
             `{text}`"
        ));
    };
    Ok(JointChoice { joint, kind: kind.map(str::to_owned), name: name.map(str::to_owned) })
}

/// Writes an object as described in `docs/command-line.md`.
fn show_json<'m>(
    fields: &[(&str, Value)],
    messages: impl IntoIterator<Item = &'m Diagnostic>,
) -> Outcome<()> {
    let mut own = json!({ "version": 1 });
    for (name, value) in fields {
        own[*name] = value.clone();
    }
    own["diagnostics"] = messages.into_iter().map(machine_readable).collect::<Vec<_>>().into();
    print(&format!("{own:#}\n"))
}

fn part_json(part: &AssemblyPart, features: &[Site]) -> Value {
    let mass = part.mass.as_ref();
    let feature = |own: &Site| {
        json!({
            "kind": own.kind.word(),
            "position": own.frame.position,
            "axis": along(&own.frame),
            "radius": own.radius,
            "length": own.length,
            "area": own.area,
        })
    };
    json!({
        "name": part.name,
        "bodies": part.bodies,
        "solids": part.solids,
        "volume": part.volume.map(|own| own.0),
        "volume_error": part.volume.map(|own| own.1),
        "mass": mass.map(|own| own.mass),
        "centre": part.centre,
        "inertia": mass.map(|own| own.inertia),
        "features": features.iter().map(feature).collect::<Vec<_>>(),
        "problem": part.problem.as_ref().map(machine_readable),
    })
}

fn joint_json(k: usize, joint: &AssemblyJoint) -> Value {
    json!({
        "number": k + 1,
        "kind": joint.kind,
        "others": joint.others,
        "confidence": joint.confidence,
        "clear": joint.clear,
        "bodies": joint.bodies,
        "position": joint.position,
        "axis": joint.axis,
        "reason": joint.reason,
    })
}

fn change_json(change: &AssemblyChange) -> Value {
    json!({ "kind": change.kind, "bodies": change.bodies, "text": change.text })
}

fn along(frame: &Frame) -> [f64; 3] {
    frame.rotation.map(|row| row[2] + 0.0)
}

/// A number with six digits that count, as people read it.
fn six(x: f64) -> String {
    if x == 0.0 || !x.is_finite() {
        return format!("{}", x + 0.0);
    }
    let rounded: f64 = format!("{x:.5e}").parse().unwrap_or(x);
    if (1e-4..1e7).contains(&rounded.abs()) { format!("{rounded}") } else { format!("{rounded:e}") }
}

/// Three numbers. What is tiny beside the others is what rounding left of 0.
fn three(own: [f64; 3], factor: f64) -> String {
    let most = own.iter().fold(0.0_f64, |most, x| most.max(x.abs()));
    let tidy = own.map(|x| if x.abs() < 1e-9 * most { "0".into() } else { six(x * factor) });
    format!("[{}]", tidy.join(" "))
}

/// A place in mm, to a millionth.
fn place(own: [f64; 3]) -> String {
    format!("[{}] mm", own.map(|x| six((x * 1e9).round() / 1e6 + 0.0)).join(" "))
}

fn part_text(part: &AssemblyPart, features: &[Site]) -> String {
    let mut text = if part.name.is_empty() { "(no name)" } else { &part.name }.to_owned();
    let uses = match part.bodies.len() {
        0 | 1 => String::new(),
        uses => format!(", used {uses} times"),
    };
    let solids =
        if part.solids == 1 { "1 solid".into() } else { format!("{} solids", part.solids) };
    let _ = writeln!(text, ": {solids}{uses}");
    if let Some((volume, _)) = part.volume {
        let _ = writeln!(text, "  volume   {} cm^3", six(volume * 1e6));
    }
    if let Some(own) = &part.mass {
        let _ = writeln!(text, "  mass     {} kg", six(own.mass));
    }
    if let Some(centre) = part.centre {
        let _ = writeln!(text, "  centre   {}", place(centre));
    }
    if let Some(own) = &part.mass {
        let i = &own.inertia;
        let moments = [i[0][0], i[1][1], i[2][2]];
        let _ = writeln!(text, "  inertia  {} kg*cm^2", three(moments, 1e4));
        let products = [i[0][1], i[1][2], i[2][0]];
        let most = moments.iter().fold(0.0_f64, |most, x| most.max(*x));
        if products.iter().any(|x| x.abs() > 1e-9 * most) {
            let _ = writeln!(text, "  products {} kg*cm^2", three(products, 1e4));
        }
    }
    for own in features.iter().take(SHOWN) {
        let kind = own.kind.word();
        let along = three(along(&own.frame).map(|x| (x * 1e6).round() / 1e6 + 0.0), 1.0);
        let at = place(own.frame.position);
        let size = match (own.radius, own.length, own.area) {
            (Some(radius), Some(length), _) => {
                format!("radius {} mm, {} mm long", six(radius * 1e3), six(length * 1e3))
            }
            (.., Some(area)) => format!("{} mm^2", six(area * 1e6)),
            _ => String::new(),
        };
        let _ = writeln!(text, "  {kind:<8} {size} at {at} along {along}");
    }
    if features.len() > SHOWN {
        let more = features.len() - SHOWN;
        let _ = writeln!(text, "  and {more} more; `--format json` has all of them");
    }
    text
}

fn joint_text(k: usize, joint: &AssemblyJoint) -> String {
    let [a, b] = &joint.bodies;
    let clear = if joint.clear { ", clear" } else { "" };
    let others = match joint.others.as_slice() {
        [] => String::new(),
        others => format!("\n   or {}", others.join(" or ")),
    };
    format!(
        "{}: {} between {a} and {b} (confidence {}{clear})\n   {}{others}\n",
        k + 1,
        joint.kind,
        joint.confidence,
        joint.reason
    )
}
