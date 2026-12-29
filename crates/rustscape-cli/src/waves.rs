//! `rustscape waves`: bodies in water waves from the files of other programs.

use std::fmt::Write as _;
use std::path::Path;

use rustscape::Diagnostic;
use rustscape::session::{density, seconds};
use rustscape::waves::{
    Coefficients, Errors, Finding, FitOptions, Floating, Heave, Hull, Kind, MOTIONS, Matrix,
    Memory, Motion, ReadOptions, Sea, SeaOptions, Spectrum, open,
};
use serde_json::{Value, json};

use crate::arguments::{Arguments, Command, Flag};
use crate::cad::save;
use crate::fmt::formatted;
use crate::report::{complain, print};
use crate::run::tell;
use crate::{Outcome, Verdict, moor, refuse};

/// How long a sea must not return, in seconds.
const LONG: f64 = 10_800.0;
/// How alike two parts of a sea are when it counts as the same again.
const ALIKE: f64 = 0.5;

const FLAGS: &[Flag] = &[
    Flag::with(
        "--density",
        "DENSITY",
        "of the water, such as `1025 kg/m^3`; only files of WAMIT need it, and lines of\n\
         `moor` with a mass (default there: 1025 kg/m^3)",
    ),
    Flag::with(
        "--body",
        "NAME|NUMBER",
        "with `memory` and `write`: one body of the file (default: all, but the first with\n\
         `write` without `--mechanism`); with `moor`: the name of the body in the mechanism\n\
         (default: float)",
    ),
    Flag::with(
        "--motions",
        "LIST",
        "with `memory` and `--mechanism`: the motions of each body, such as\n\
         `surge,heave,pitch` (default: all that the file has)",
    ),
    Flag::switch(
        "--repair",
        "with `memory` and `write`: put straight lines in the place of false bands, and\n\
         say where",
    ),
    Flag::switch(
        "--accept",
        "with `memory` and `write`: use the table although the check found mistakes",
    ),
    Flag::with(
        "--until",
        "FREQUENCY",
        "with `memory` and `write`: use the table up to this many rad/s only",
    ),
    Flag::with(
        "--error",
        "PART",
        "with `memory` and `write`: the wanted error of the memory, as a part of the\n\
         largest value (default: 0.01)",
    ),
    Flag::with(
        "--states",
        "NUMBER",
        "with `memory` and `write`: the most states of the memory (default: 24)",
    ),
    Flag::with(
        "--sea",
        "regular|pierson-moskowitz|jonswap",
        "with `write`: the kind of waves (default: water at rest)",
    ),
    Flag::with(
        "--height",
        "METRES",
        "with `--sea`: from trough to crest, or the significant height",
    ),
    Flag::with("--period", "TIME", "with `--sea`: the period, or that of the peak"),
    Flag::with("--sharpness", "NUMBER", "with `--sea jonswap`: of the peak (default: 3.3)"),
    Flag::with(
        "--direction",
        "DEGREES",
        "with `--sea`: where the waves go, from `x` to `y` (default: 0)",
    ),
    Flag::with("--count", "NUMBER", "with `--sea`: how many waves make the sea (default: 200)"),
    Flag::with("--seed", "NUMBER", "with `--sea`: the same number gives the same sea (default: 1)"),
    Flag::with(
        "--soft-start",
        "TIME",
        "with `--sea`: how long the waves take to grow (default: none)",
    ),
    Flag::switch("--mechanism", "with `write`: make a mechanism of all bodies, in all motions"),
    Flag::list(
        "--mass",
        "[NAME=]KILOGRAMS",
        "with `write`: of a body (default: that of the water it displaces)",
    ),
    Flag::list(
        "--inertia",
        "[NAME=]\"X Y Z\"",
        "with `--mechanism`: moments of inertia in kg*m^2 about the axes through the\n\
         centre of mass; bodies that turn need them",
    ),
    Flag::list(
        "--centre",
        "[NAME=]\"X Y Z\"",
        "with `--mechanism`: where the centre of mass rests, in metres (default: as in\n\
         the file)",
    ),
    Flag::list(
        "--reference",
        "[NAME=]\"X Y Z\"",
        "with `--mechanism`: the point for the moments, in metres, if the file does not\n\
         say it",
    ),
    Flag::list(
        "--shape",
        "[NAME=]SHAPE",
        "with `--mechanism`: the closed surface of a body on which the pressure of the sea\n\
         acts, such as `cylinder({10, 'm'}, {5, 'm'})`, for large motions",
    ),
    Flag::with("--depth", "METRES", "with `moor`: of the water; anchors there lie on the seabed"),
    Flag::with(
        "--rest",
        "\"X Y Z\"",
        "with `moor`: where the origin of the body rests, in metres (default: 0 0 0)",
    ),
    Flag::with(
        "--reach",
        "METRES",
        "with `moor`: make a table for each line, for a body that moves so far to all sides",
    ),
    Flag::with(
        "--points",
        "NUMBER",
        "with `--reach`: how many distances a table has (default: 41)",
    ),
    Flag::list(
        "--reading",
        "CHOICE=VALUE",
        "with `moor`: how to read the table, as for `rustscape fit`",
    ),
    Flag::with(
        "--name",
        "NAME",
        "with `write`: the name of the component; with `moor`: that of the item\n\
         (default: mooring_lines)",
    ),
    Flag {
        short: Some("-o"),
        ..Flag::with(
            "--output",
            "TEXT",
            "with `write` and `moor`: write the text into this file, which must not exist yet",
        )
    },
    Flag::switch("--overwrite", "let the new text take the place of an old one"),
    Flag::with("--format", "text|json", "how to show what is found (default: text)"),
];

pub const COMMAND: Command = Command {
    name: "waves",
    summary: "Use bodies in waves from WEC-Sim, Capytaine, NEMOH, WAMIT and Aqwa.",
    usage: "check|memory|write|moor FILE [OPTION ...]",
    flags: FLAGS,
    notes: "\
`check` says what the file has, and lists the false bands, dampings below zero
and other mistakes in its tables. It repairs nothing.
`memory` finds the linear system that stands for the waves that the bodies make.
With `--format json` it gives the matrices.
`moor` makes an item of a mechanism that holds a body as the lines of a table do: a
`mooring` with a matrix for small motions, or with `--reach` a `mooring_table` for
each line. The table has the columns `anchor x`, `anchor y`, `anchor z`, `end x`,
`end y`, `end z`, `length`, `stiffness`, either `weight` (of a metre in the water) or
`mass` and `diameter`, and perhaps `friction`.
`write` makes a component in Scape of a body in heave, perhaps in a sea, or with
`--mechanism` a mechanism of all bodies that push each other through the water.

FILE ends in `.h5` (WEC-Sim), `.nc` (Capytaine), `.out` (WAMIT) or `.AH1`
(Aqwa), or is the folder of NEMOH.

docs/water.md explains all of it.

examples:
  rustscape waves check Sphere
  rustscape waves memory rm3.out --density '1000 kg/m^3' --motions heave --format json
  rustscape waves write Sphere --repair -o sphere.scape
  rustscape waves write Sphere --repair --sea jonswap --height 2.5 --period '8 s'
  rustscape waves write rm3.h5 --mechanism --motions heave -o rm3.scape
  rustscape waves moor lines.csv --depth 70 --body float --rest '0 0 -0.7'
",
    work,
};

/// The options that only some actions have.
const FIT: [&str; 6] = ["--body", "--repair", "--accept", "--until", "--error", "--states"];
const WRITE: [&str; 6] = ["--sea", "--mechanism", "--mass", "--name", "--output", "--overwrite"];
const MECHANISM: [&str; 5] = ["--motions", "--inertia", "--centre", "--reference", "--shape"];
const SEA: [&str; 7] =
    ["--height", "--period", "--sharpness", "--direction", "--count", "--seed", "--soft-start"];

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    const ACTIONS: &str = "`check`, `memory`, `write` or `moor`";
    let Some((action, rest)) = arguments.free.split_first() else {
        return refuse(format!("say what to do: {ACTIONS}"));
    };
    let action = &*action.to_string_lossy();
    if !["check", "memory", "write", "moor"].contains(&action) {
        return refuse(format!("there is no `{action}`; use {ACTIONS}"));
    }
    let [file] = rest else {
        return refuse(format!("name one file, as in `rustscape waves {action} body.nc`"));
    };
    let wrong = |list: &[&'static str]| list.iter().find(|own| arguments.has(own)).copied();
    if action == "moor" {
        let others = FIT[1..].iter().chain(&WRITE[..3]).chain(&MECHANISM).chain(&SEA);
        if let Some(flag) = others.chain(&["--format"]).find(|own| arguments.has(own)) {
            return refuse(format!("`{flag}` has no meaning with `moor`"));
        }
        return moor::work(arguments, Path::new(file));
    }
    if let Some(flag) = wrong(&moor::FLAGS) {
        return refuse(format!("`{flag}` has a meaning only with `moor`"));
    }
    let foreign = match action {
        "check" => wrong(&FIT).or_else(|| wrong(&MECHANISM)).or_else(|| wrong(&WRITE)),
        "memory" => wrong(&WRITE).or_else(|| wrong(&MECHANISM[1..])),
        _ => wrong(&["--format"]),
    };
    if let Some(flag) = foreign {
        return refuse(format!("`{flag}` has no meaning with `{action}`"));
    }
    if let (false, Some(flag)) = (arguments.has("--sea"), wrong(&SEA)) {
        return refuse(format!("`{flag}` needs `--sea`"));
    }
    if action == "write"
        && !arguments.has("--mechanism")
        && let Some(flag) = wrong(&MECHANISM)
    {
        return refuse(format!("`{flag}` needs `--mechanism`"));
    }
    let json = match arguments.text("--format")? {
        None | Some("text") => false,
        Some("json") => true,
        Some(other) => {
            return refuse(format!("`--format` is `text` or `json`, not `{other}`"));
        }
    };
    let density = arguments.text("--density")?.map(density).transpose()?;
    let own = match open(Path::new(file), &ReadOptions { density }) {
        Ok(own) => own,
        // As with other commands, a file that cannot be opened is a wrong
        // argument, and a damaged one is a mistake in the file.
        Err(error)
            if matches!(error.code.as_deref(), Some("unreadable-file" | "invalid-argument")) =>
        {
            let help = error.help.map_or_default(|own| format!("; {own}"));
            return refuse(error.message + &help);
        }
        Err(error) => return Ok(failed(&error)),
    };
    let done = match action {
        "check" => return check(&own, json),
        "memory" => memory(arguments, own, json)?,
        _ => write(arguments, own)?,
    };
    match done {
        Ok(verdict) => Ok(verdict),
        Err(error) => Ok(failed(&error)),
    }
}

fn failed(error: &Diagnostic) -> Verdict {
    tell([error]);
    Verdict::Bad
}

/// The inner error is one of the file.
type Done<T> = Outcome<Result<T, Diagnostic>>;

/// Takes the value, or returns the inner error.
macro_rules! known {
    ($own:expr) => {
        match $own {
            Ok(own) => own,
            Err(error) => return Ok(Err(error)),
        }
    };
}

/// Whether a finding makes the values of a table wrong. The others say what a
/// table lacks.
fn serious(own: &Finding) -> bool {
    matches!(
        own.kind,
        Kind::NotFinite | Kind::NegativeDamping | Kind::GivesEnergy | Kind::FalseBand
    )
}

fn check(own: &Coefficients, json: bool) -> Outcome<Verdict> {
    let found = own.check();
    if json {
        let bodies: Vec<Value> = own.bodies.iter().map(body_json).collect();
        let list: Vec<Value> = found.iter().map(|one| finding_json(own, one)).collect();
        let text = json!({
            "version": 1,
            "source": own.source,
            "density": own.density,
            "gravity": own.gravity,
            "depth": own.depth.is_finite().then_some(own.depth),
            "frequencies": own.frequencies,
            "directions": own.directions,
            "bodies": bodies,
            "findings": list,
        });
        print(&format!("{text:#}\n"))?;
    } else {
        print(&about(own, &found))?;
    }
    Ok(if found.iter().any(serious) { Verdict::Bad } else { Verdict::Good })
}

/// What a file has, for people.
fn about(own: &Coefficients, found: &[Finding]) -> String {
    let mut text = String::new();
    let depth = if own.depth.is_finite() {
        format!("{} m deep", own.depth)
    } else {
        "of any depth".to_owned()
    };
    let _ = writeln!(text, "from {}, water of {} kg/m^3, {depth}", own.source, own.density);
    if let (Some(first), Some(last)) = (own.frequencies.first(), own.frequencies.last()) {
        let count = own.frequencies.len();
        let _ = writeln!(text, "{count} frequencies from {first:.4} to {last:.4} rad/s");
    }
    if !own.directions.is_empty() {
        let list: Vec<String> =
            own.directions.iter().map(|own| format!("{:.1}", own.to_degrees())).collect();
        let _ = writeln!(text, "directions of the waves in degrees: {}", list.join(", "));
    }
    for (index, body) in own.bodies.iter().enumerate() {
        let motions: Vec<&str> =
            MOTIONS.iter().filter(|one| body.motions[one.index()]).map(|one| one.name()).collect();
        let _ = writeln!(text, "body {}: {} ({})", index + 1, body.name, motions.join(", "));
        if let Some(volume) = body.volume {
            let _ = writeln!(text, "  displaces {volume:.6} m^3");
        }
        if let Some(stiffness) = &body.stiffness {
            let _ = writeln!(text, "  stiffness in heave {:.6e} N/m", stiffness[(2, 2)]);
        }
    }
    if found.is_empty() {
        text += "nothing wrong was found\n";
    }
    for one in found {
        let _ = writeln!(text, "{}", one.text);
    }
    text
}

fn body_json(own: &rustscape::waves::Body) -> Value {
    let motions: Vec<&str> =
        MOTIONS.iter().filter(|one| own.motions[one.index()]).map(|one| one.name()).collect();
    json!({
        "name": own.name,
        "motions": motions,
        "reference": own.reference,
        "volume": own.volume,
        "centre_of_buoyancy": own.centre_of_buoyancy,
        "centre_of_gravity": own.centre_of_gravity,
        "stiffness": own.stiffness.as_ref().map(rows),
    })
}

fn rows(own: &Matrix) -> Vec<&[f64]> {
    (0..own.rows()).map(|row| own.row(row)).collect()
}

fn finding_json(own: &Coefficients, one: &Finding) -> Value {
    let kind = match one.kind {
        Kind::NotFinite => "not-finite",
        Kind::NegativeDamping => "negative-damping",
        Kind::GivesEnergy => "gives-energy",
        Kind::FalseBand => "false-band",
        Kind::EndsEarly => "ends-early",
        Kind::BeginsLate => "begins-late",
        Kind::NotSymmetric => "not-symmetric",
    };
    json!({
        "kind": kind,
        "force": own.name(one.row),
        "motion": own.name(one.column),
        "from": one.band.from,
        "to": one.band.to,
        "size": one.size,
        "text": one.text,
    })
}

/// A positive number, perhaps with its unit.
pub fn positive(arguments: &Arguments, name: &str, unit: &str) -> Outcome<Option<f64>> {
    Ok(match plain(arguments, name, unit)? {
        Some(own) if own > 0.0 => Some(own),
        None => None,
        Some(own) => return refuse(format!("`{name}` must be above zero, not `{own}`")),
    })
}

fn plain(arguments: &Arguments, name: &str, unit: &str) -> Outcome<Option<f64>> {
    let Some(text) = arguments.text(name)? else { return Ok(None) };
    let own = text.trim();
    let own = own.strip_suffix(unit).unwrap_or(own).trim_end();
    match own.parse::<f64>() {
        Ok(own) if own.is_finite() => Ok(Some(own)),
        _ if unit.is_empty() => refuse(format!("`{name}` needs a number, not `{text}`")),
        _ => refuse(format!("`{name}` needs a number in {unit}, not `{text}`")),
    }
}

pub fn whole<T: std::str::FromStr>(arguments: &Arguments, name: &str) -> Outcome<Option<T>> {
    let Some(text) = arguments.text(name)? else { return Ok(None) };
    match text.trim().parse() {
        Ok(own) => Ok(Some(own)),
        Err(_) => refuse(format!("`{name}` needs a whole number, not `{text}`")),
    }
}

/// The table that a memory follows: cut, and repaired if that was asked for.
fn prepared(arguments: &Arguments, mut own: Coefficients, places: &[usize]) -> Done<Coefficients> {
    if let Some(last) = positive(arguments, "--until", "rad/s")? {
        own = known!(own.until(last));
    }
    let found = own.check();
    if arguments.has("--repair") {
        let ours: Vec<Finding> = found
            .into_iter()
            .filter(|one| places.contains(&one.row) && places.contains(&one.column))
            .collect();
        let repair = known!(own.repair(&ours));
        for one in &repair.replaced {
            complain(&format!("replaced: {}", one.text));
        }
        for one in &repair.left {
            complain(&format!("still there: {}", one.text));
        }
        own = repair.coefficients;
    }
    Ok(Ok(own))
}

fn fitting(arguments: &Arguments) -> Outcome<FitOptions> {
    let known = FitOptions::default();
    Ok(FitOptions {
        error: positive(arguments, "--error", "")?.unwrap_or(known.error),
        most_states: whole(arguments, "--states")?.unwrap_or(known.most_states),
        accept: arguments.has("--accept"),
        ..known
    })
}

/// Fits, and says how well that went.
fn fitted(
    arguments: &Arguments,
    own: Coefficients,
    places: &[usize],
) -> Done<(Coefficients, Memory)> {
    let options = fitting(arguments)?;
    let own = known!(prepared(arguments, own, places)?);
    let memory = known!(Memory::fit(&own, places, &options).map_err(|error| {
        if arguments.has("--repair") || !own.check().iter().any(serious) {
            error
        } else {
            error.help("`--repair` replaces such bands, and `rustscape waves check` lists them")
        }
    }));
    if !memory.reached {
        complain(&format!(
            "warning: with {} states the error is {:.2} %, more than the wanted {:.2} %",
            memory.states(),
            100.0 * memory.errors.worst(),
            100.0 * options.error
        ));
    }
    Ok(Ok((own, memory)))
}

/// The rows that `--body` and `--motions` choose.
fn chosen(arguments: &Arguments, own: &Coefficients) -> Done<(Vec<usize>, Vec<usize>)> {
    let mut motions = MOTIONS.to_vec();
    if let Some(text) = arguments.text("--motions")? {
        motions.clear();
        for name in text.split(',') {
            let Some(motion) = Motion::find(name.trim()) else {
                let list: Vec<&str> = MOTIONS.iter().map(|own| own.name()).collect();
                return refuse(format!(
                    "there is no motion `{}`; use {}",
                    name.trim(),
                    list.join(", ")
                ));
            };
            motions.push(motion);
        }
    }
    let bodies = match arguments.text("--body")? {
        Some(name) => vec![known!(own.body(name))],
        None => (0..own.bodies.len()).collect(),
    };
    let mut places: Vec<usize> = bodies
        .iter()
        .flat_map(|body| motions.iter().map(|motion| Coefficients::place(*body, *motion)))
        .collect();
    if !arguments.has("--motions") {
        places.retain(|place| own.has(*place));
    }
    Ok(Ok((bodies, places)))
}

fn memory(arguments: &Arguments, own: Coefficients, json: bool) -> Done<Verdict> {
    let (_, places) = known!(chosen(arguments, &own)?);
    let (own, memory) = known!(fitted(arguments, own, &places)?);
    let names: Vec<String> = memory.places.iter().map(|place| own.name(*place)).collect();
    if json {
        let Errors { mean, damping, added_mass, kernel, skew, .. } = memory.errors;
        let text = json!({
            "version": 1,
            "motions": names,
            "added_mass_infinite": rows(&memory.added_mass_infinite),
            "state": rows(&memory.state),
            "input": rows(&memory.input),
            "passive": memory.is_passive(),
            "reached": memory.reached,
            "errors": {
                "mean": mean,
                "damping": damping,
                "added_mass": added_mass,
                "kernel": kernel,
                "skew": skew,
            },
        });
        print(&format!("{text:#}\n"))?;
    } else {
        print(&format!("motions: {}\n{}", names.join(", "), quality(&memory)))?;
    }
    Ok(Ok(Verdict::Good))
}

fn quality(own: &Memory) -> String {
    let Errors { mean, damping, added_mass, kernel, skew, .. } = own.errors;
    let part = |own: f64| format!("{:.2} %", 100.0 * own);
    let mut text = format!(
        "{} states, {}\nerror of the damping: {} on average, {} at most\nerror of the added mass: \
         {} at most\nerror of the answer to a push: {} at most\n",
        own.states(),
        if own.is_passive() { "never gives out energy" } else { "can give out energy" },
        part(mean),
        part(damping),
        part(added_mass),
        part(kernel),
    );
    if skew > 0.001 {
        let _ = writeln!(text, "the table itself is not symmetric by {}", part(skew));
    }
    text
}

fn write(arguments: &Arguments, own: Coefficients) -> Done<Verdict> {
    let output = arguments.raw("--output").map(Path::new);
    if output.is_some_and(|own| own.extension().is_none_or(|own| own != "scape")) {
        return refuse("the file of `--output` must end in `.scape`");
    }
    if arguments.has("--overwrite") && output.is_none() {
        return refuse("`--overwrite` needs `--output`, the file to write");
    }
    // Refuses wrong arguments before the work begins.
    sea(arguments, &own)?;
    let given = arguments.text("--name")?;
    let name = given.or_else(|| output?.file_stem()?.to_str()).unwrap_or("body");
    if output.is_some_and(|own| own.file_stem().is_none_or(|own| own != name)) {
        return refuse("a component must have the name of its file");
    }
    let whole = arguments.has("--mechanism");
    let (hulls, places) = if whole {
        let (bodies, places) = known!(chosen(arguments, &own)?);
        (known!(hulls(arguments, &own, &bodies)?), places)
    } else {
        let body = match arguments.text("--body")? {
            Some(name) => known!(own.body(name)),
            None => 0,
        };
        let hulls = known!(hulls(arguments, &own, &[body])?);
        (hulls, vec![Coefficients::place(body, Motion::Heave)])
    };
    if whole {
        // Asks for what is missing before the long work.
        known!(Floating::check(&own, &hulls, &places));
    }
    let (own, memory) = known!(fitted(arguments, own, &places)?);
    // The sea has the frequencies that are left of the table.
    let sea = match sea(arguments, &own)? {
        Some(sea) => Some(known!(sea)),
        None => None,
    };
    if let Some(sea) = &sea {
        tell_sea(sea);
        tell_start(sea, whole.then_some(&*places));
    }
    let (coefficients, memory, sea) = (&own, &memory, sea.as_ref());
    let text = if whole {
        Floating { name, coefficients, hulls: &hulls, memory, sea }.text()
    } else {
        let Hull { body, mass, .. } = hulls[0];
        Heave { name, coefficients, body, memory, mass, sea }.text()
    };
    let text = known!(text);
    let path = format!("{name}.scape");
    let text = match formatted(&path, text.as_bytes(), Path::new(&path)) {
        Ok(text) => text,
        Err(problems) => {
            tell(&problems);
            return Ok(Ok(Verdict::Bad));
        }
    };
    for line in quality(memory).lines() {
        complain(line);
    }
    match output {
        Some(output) => {
            save(output, &text, arguments.has("--overwrite"))?;
            print(&format!("{}\n", output.display()))?;
        }
        None => print(&text)?,
    }
    Ok(Ok(Verdict::Good))
}

/// What the arguments say about each body.
fn hulls(arguments: &Arguments, own: &Coefficients, bodies: &[usize]) -> Done<Vec<Hull>> {
    let mut hulls: Vec<Hull> =
        bodies.iter().map(|body| Hull { body: *body, ..Hull::default() }).collect();
    for flag in ["--mass", "--inertia", "--centre", "--reference", "--shape"] {
        let mut done = Vec::new();
        for text in arguments.texts(flag)? {
            // A shape has such signs too.
            let parts = if flag == "--shape" {
                text.split_once('=').filter(|(name, _)| !name.contains('('))
            } else {
                text.rsplit_once('=')
            };
            let (name, value) = match parts {
                Some((name, value)) => (Some(name.trim()), value),
                None => (None, text),
            };
            let place = match name {
                Some(name) => {
                    let body = known!(own.body(name));
                    let place = bodies.iter().position(|own| *own == body);
                    let Some(place) = place else {
                        return refuse(format!("`{flag}`: `{name}` is not one of the bodies"));
                    };
                    place
                }
                None if bodies.len() == 1 => 0,
                None => {
                    let first = &own.bodies[bodies[0]].name;
                    return refuse(format!(
                        "`{flag}` needs the name of a body, as in `{flag} '{first}={value}'`"
                    ));
                }
            };
            if done.contains(&place) {
                return refuse(format!("`{flag}` was given twice for the same body"));
            }
            done.push(place);
            let hull = &mut hulls[place];
            if flag == "--mass" {
                let mass = value.trim();
                let mass = mass.strip_suffix("kg").unwrap_or(mass).trim_end().parse::<f64>();
                match mass {
                    Ok(mass) if mass > 0.0 && mass.is_finite() => hull.mass = Some(mass),
                    _ => return refuse(format!("`--mass` needs a number of kg, not `{value}`")),
                }
                continue;
            }
            if flag == "--shape" {
                hull.shape = Some(value.trim().to_owned());
                continue;
            }
            let parts = value.split([' ', ',']).filter(|own| !own.is_empty());
            let list: Result<Vec<f64>, _> = parts.map(str::parse).collect();
            let list = list.ok().filter(|own| own.iter().all(|own| own.is_finite()));
            let Some(list) = list.and_then(|own| <[f64; 3]>::try_from(own).ok()) else {
                return refuse(format!("`{flag}` needs three numbers, not `{value}`"));
            };
            match flag {
                "--inertia" => hull.inertia = Some(list),
                "--centre" => hull.centre = Some(list),
                _ => hull.reference = Some(list),
            }
        }
    }
    Ok(Ok(hulls))
}

/// The sea that the arguments describe.
fn sea(arguments: &Arguments, own: &Coefficients) -> Outcome<Option<Result<Sea, Diagnostic>>> {
    let Some(kind) = arguments.text("--sea")? else { return Ok(None) };
    let (Some(height), Some(period)) =
        (positive(arguments, "--height", "m")?, arguments.text("--period")?)
    else {
        return refuse("`--sea` needs `--height` and `--period`");
    };
    let period = seconds(period)?;
    let sharpness = positive(arguments, "--sharpness", "")?;
    if sharpness.is_some() && kind != "jonswap" {
        return refuse("`--sharpness` needs `--sea jonswap`");
    }
    let mut options = SeaOptions::of(own);
    if let Some(degrees) = plain(arguments, "--direction", "deg")? {
        options.direction = degrees.to_radians();
    }
    if let Some(count) = whole(arguments, "--count")? {
        options.waves = count;
    }
    if let Some(seed) = whole(arguments, "--seed")? {
        options.seed = seed;
    }
    if let Some(time) = arguments.text("--soft-start")? {
        options.soft_start = seconds(time)?;
    }
    let spectrum = match kind {
        "regular" => {
            if arguments.has("--count") || arguments.has("--seed") {
                return refuse("`--sea regular` is one wave, without `--count` and `--seed`");
            }
            return Ok(Some(Sea::regular(height, period, &options)));
        }
        "pierson-moskowitz" => Spectrum::pierson_moskowitz(height, period),
        "jonswap" => Spectrum::jonswap(height, period, sharpness.unwrap_or(3.3)),
        other => {
            return refuse(format!(
                "`--sea` is `regular`, `pierson-moskowitz` or `jonswap`, not `{other}`"
            ));
        }
    };
    Ok(Some(spectrum.and_then(|own| Sea::irregular(&own, &options))))
}

/// Says what a sea does to bodies at its start, and to those that nothing holds.
/// `places` are the motions of the bodies of a mechanism.
fn tell_start(own: &Sea, places: Option<&[usize]>) {
    if own.soft_start <= 0.0 {
        let most = own.waves.iter().max_by(|a, b| a.amplitude.total_cmp(&b.amplitude));
        // Some periods of the highest wave, in tens of seconds.
        let period = most.map_or(10.0, |own| std::f64::consts::TAU / own.frequency);
        let time = 10.0 * (0.5 * period).ceil().clamp(1.0, 100.0);
        complain(&format!(
            "note: the waves begin at once, which is a push that no sea has; with \
             `--soft-start '{time} s'` they grow from nothing, and a run is right after that time"
        ));
    }
    let free = [Motion::Surge, Motion::Sway, Motion::Yaw]
        .into_iter()
        .filter(|own| places.is_some_and(|places| places.iter().any(|k| k % 6 == own.index())));
    let free: Vec<&str> = free.map(Motion::name).collect();
    if !free.is_empty() {
        complain(&format!(
            "note: nothing brings a floating body back in {}, so what pushes it at the start moves \
             it away for good; hold it with a `mooring` in `contacts`, and let the waves grow slowly",
            free.join(", ")
        ));
    }
}

/// Says when a sea comes again, and what the table left out.
fn tell_sea(own: &Sea) {
    if own.waves.len() > 1 {
        if let Some(back) = own.returns(LONG).filter(|own| own.likeness > ALIKE) {
            complain(&format!(
                "warning: after {:.0} s the sea is much like at the start ({:.0} %); use more \
                 waves for longer runs",
                back.after,
                100.0 * back.likeness
            ));
        }
        if own.left_out > 0.005 {
            complain(&format!(
                "warning: {:.1} % of the energy of the sea is outside the frequencies of the file \
                 and was left out",
                100.0 * own.left_out
            ));
        }
    }
}
