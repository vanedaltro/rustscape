//! `rustscape waves moor`: lines from a table as an item of a mechanism.

use std::fmt::Write as _;
use std::path::Path;

use rustscape::Diagnostic;
use rustscape::session::{
    ColumnKind, CompileOptions, MeasuredTable, Project, TableReading, density, quantity,
};
use rustscape::waves::{Catenary, Holding, LineTable, MooredLine};

use crate::arguments::Arguments;
use crate::cad::save;
use crate::fmt::formatted;
use crate::report::{complain, print};
use crate::run::{fail, tell};
use crate::waves::{positive, whole};
use crate::{Outcome, Verdict, refuse};

/// Gravity in m/s^2.
const GRAVITY: f64 = 9.81;

/// The columns of a table of lines, with the unit of those that state none.
const COLUMNS: [(&str, &str); 12] = [
    ("anchor x", "m"),
    ("anchor y", "m"),
    ("anchor z", "m"),
    ("end x", "m"),
    ("end y", "m"),
    ("end z", "m"),
    ("length", "m"),
    ("weight", "N/m"),
    ("mass", "kg/m"),
    ("diameter", "m"),
    ("stiffness", "N"),
    ("friction", "1"),
];

/// The options that only this action has.
pub const FLAGS: [&str; 4] = ["--depth", "--rest", "--reach", "--points"];

pub fn work(arguments: &Arguments, file: &Path) -> Outcome<Verdict> {
    let output = arguments.raw("--output").map(Path::new);
    if arguments.has("--overwrite") && output.is_none() {
        return refuse("`--overwrite` needs `--output`, the file to write");
    }
    let Some(depth) = positive(arguments, "--depth", "m")? else {
        return refuse("`moor` needs `--depth`, how deep the water is, in metres");
    };
    let reach = positive(arguments, "--reach", "m")?;
    let points: Option<usize> = whole(arguments, "--points")?;
    if points.is_some() && reach.is_none() {
        return refuse("`--points` needs `--reach`, which asks for tables");
    }
    let rest = match arguments.text("--rest")? {
        None => [0.0; 3],
        Some(text) => {
            let parts = text.split([' ', ',']).filter(|own| !own.is_empty());
            let list: Result<Vec<f64>, _> = parts.map(str::parse).collect();
            let list = list.ok().filter(|own| own.iter().all(|own| own.is_finite()));
            match list.and_then(|own| <[f64; 3]>::try_from(own).ok()) {
                Some(own) => own,
                None => return refuse(format!("`--rest` needs three numbers, not `{text}`")),
            }
        }
    };
    let body = arguments.text("--body")?.unwrap_or("float");
    let name = arguments.text("--name")?.unwrap_or("mooring_lines");
    let water = arguments.text("--density")?.map(density).transpose()?.unwrap_or(1025.0);
    let bytes = match std::fs::read(file) {
        Ok(bytes) => bytes,
        Err(problem) => return refuse(format!("cannot read `{}`: {problem}", file.display())),
    };
    let shown = file.display().to_string();
    let mut reading = TableReading::default();
    for text in arguments.texts("--reading")? {
        let Some((name, value)) = text.split_once('=') else {
            return refuse(format!("`--reading` needs CHOICE=VALUE, not `{text}`"));
        };
        reading.set(name.trim(), value.trim())?;
    }
    let table = match MeasuredTable::read(&shown, &bytes, &reading) {
        Ok(table) => table,
        Err(error) => return Ok(fail(&error)),
    };
    tell(&table.notes);
    let made = lines(&table, water).and_then(|lines| {
        let text = match reach {
            None => Holding::new(&lines, rest, depth)?.text(name, body, rest)?,
            Some(reach) => {
                let points = points.unwrap_or(41);
                let mut text = String::new();
                for (k, own) in lines.iter().enumerate() {
                    let named = |mut error: Diagnostic| {
                        error.message = format!("line {}: {}", k + 1, error.message);
                        error
                    };
                    let own = LineTable::new(*own, depth, reach, points).map_err(named)?;
                    text += &own.text(&format!("{name}{}", k + 1), body, rest)?;
                }
                text
            }
        };
        Ok((text, lines))
    });
    let (item, lines) = match made {
        Ok(made) => made,
        Err(error) => {
            tell([&error]);
            return Ok(Verdict::Bad);
        }
    };
    let text = match checked(&item, body) {
        Ok(text) => text,
        Err(Problem::Text(problems)) => {
            tell(&problems);
            return Ok(Verdict::Bad);
        }
        Err(Problem::Model(error)) => {
            let verdict = fail(&error);
            if reach.is_some() {
                complain("more points with `--points`, or less reach, make a table smoother");
            }
            return Ok(verdict);
        }
    };
    for (k, own) in lines.iter().enumerate().filter(|(_, own)| own.anchor[2] > 0.0) {
        complain(&format!(
            "note: the anchor of line {} is {} m above the water; heights below it are negative",
            k + 1,
            own.anchor[2]
        ));
    }
    tell_rest(&lines, rest, depth);
    match output {
        Some(output) => {
            save(output, &text, arguments.has("--overwrite"))?;
            print(&format!("{}\n", output.display()))?;
        }
        None => print(&text)?,
    }
    Ok(Verdict::Good)
}

/// Says what the lines do to the body at rest.
fn tell_rest(lines: &[MooredLine], rest: [f64; 3], depth: f64) {
    if let Ok(own) = Holding::new(lines, rest, depth) {
        let stiffness = [0, 1, 2].map(|k| own.stiffness[(k, k)]);
        let three = |own: [f64; 3]| own.map(|own| format!("{own:.0}")).join(", ");
        complain(&format!(
            "along x, y and z, the lines pull at rest with {} N, and their stiffness there is {} N/m",
            three(own.force),
            three(stiffness)
        ));
    }
}

fn unusable(text: String) -> Diagnostic {
    Diagnostic::error("invalid-lines", text)
}

/// The lines of a table.
fn lines(table: &MeasuredTable, water: f64) -> Result<Vec<MooredLine>, Diagnostic> {
    let simple = |own: &str| -> String {
        own.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase()
    };
    let mut found: [Option<Vec<f64>>; 12] = Default::default();
    let mut used = Vec::new();
    for ((name, unit), found) in COLUMNS.iter().zip(&mut found) {
        let wanted = simple(name);
        let mut all = table.columns.iter().enumerate();
        let fits = |own: &str| simple(own) == wanted;
        let Some((k, own)) = all.find(|(_, own)| fits(&own.name) || fits(&own.title)) else {
            continue;
        };
        used.push(k);
        if let Some(open) = table.question_about(k) {
            return Err(open.message.clone());
        }
        if own.kind != ColumnKind::Numbers {
            return Err(unusable(format!("column `{name}` of `{}` has no numbers", table.file)));
        }
        let given = own.unit.as_deref().filter(|_| own.unit_is_stated).unwrap_or(unit);
        let mut values = Vec::new();
        for (value, line) in own.values.iter().zip(&table.lines) {
            if value.is_nan() {
                let error = unusable(format!("line {line} of `{}` has no `{name}`", table.file));
                return Err(error.at(&table.place(*line), "is not complete"));
            }
            values.push(quantity(&format!("{value:?} {given}"), unit).map_err(|_| {
                unusable(format!("column `{name}` is in `{given}` and not in a unit like `{unit}`"))
            })?);
        }
        *found = Some(values);
    }
    let unused = table.columns.iter().enumerate().filter(|(k, _)| !used.contains(k));
    let unused: Vec<String> = unused.map(|(_, own)| format!("`{}`", own.name)).collect();
    if !unused.is_empty() {
        complain(&format!("note: not used of `{}`: {}", table.file, unused.join(", ")));
    }
    let [ax, ay, az, ex, ey, ez, length, weight, mass, diameter, stiffness, friction] = found;
    let needed = |own: Option<Vec<f64>>, name: &str| {
        own.ok_or_else(|| {
            let mut names = String::new();
            for (k, (name, unit)) in COLUMNS.iter().enumerate() {
                let _ = write!(names, "{}`{name}` in {unit}", if k == 0 { "" } else { ", " });
            }
            unusable(format!("`{}` has no column `{name}`", table.file))
                .help(format!("there can be {names}"))
        })
    };
    let [ax, ay, az] = [needed(ax, "anchor x")?, needed(ay, "anchor y")?, needed(az, "anchor z")?];
    let [ex, ey, ez] = [needed(ex, "end x")?, needed(ey, "end y")?, needed(ez, "end z")?];
    let (length, stiffness) = (needed(length, "length")?, needed(stiffness, "stiffness")?);
    let weight = match (weight, mass, diameter) {
        (Some(weight), None, None) => weight,
        (None, Some(mass), Some(diameter)) => {
            let lift = |own: &f64| water * 0.25 * std::f64::consts::PI * own * own;
            mass.iter().zip(&diameter).map(|(own, wide)| GRAVITY * (own - lift(wide))).collect()
        }
        _ => {
            return Err(unusable(format!(
                "`{}` needs either `weight`, that of a metre in the water, or `mass` and `diameter`",
                table.file
            )));
        }
    };
    if table.lines.is_empty() {
        return Err(unusable(format!("`{}` has no lines", table.file)));
    }
    let one = |k: usize| MooredLine {
        line: Catenary::new(length[k], weight[k], stiffness[k])
            .rubbing(friction.as_ref().map_or(0.0, |own| own[k])),
        anchor: [ax[k], ay[k], az[k]],
        fairlead: [ex[k], ey[k], ez[k]],
    };
    Ok((0..table.lines.len()).map(one).collect())
}

enum Problem {
    Text(Vec<Diagnostic>),
    Model(rustscape::session::Error),
}

/// The items in the standard style, after they were built once within a mechanism.
fn checked(item: &str, body: &str) -> Result<String, Problem> {
    const HEAD: &str = "contacts\n";
    let text = format!(
        "mechanism moored\nbodies\n{body} = sphere({{1, 'kg'}}, {{1, 'm'}});\nend\njoints\n\
         free_joint = free(ground, {body});\nend\n{HEAD}{item}end\nend\n"
    );
    let path = "moored.scape";
    let text = formatted(path, text.as_bytes(), Path::new(path)).map_err(Problem::Text)?;
    let project = Project::from_text(path, &text);
    let built = project.model(None, &[]);
    built.and_then(|own| own.compile(&CompileOptions::default())).map_err(Problem::Model)?;
    // What stands between the head of the section and its end.
    let inside = text.lines().skip_while(|own| own.trim() != HEAD.trim()).skip(1);
    let inside = inside.take_while(|own| own.trim() != "end");
    let shift = |own: &str| own.strip_prefix("    ").unwrap_or(own).to_owned() + "\n";
    Ok(inside.map(shift).collect())
}
