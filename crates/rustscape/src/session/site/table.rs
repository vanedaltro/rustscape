//! Tables of sea states at a site.

use super::SeaState;
use crate::Diagnostic;
use crate::session::quantity::{parse, to_si};
use crate::session::question::tidy;
use crate::session::{ColumnKind, MeasuredTable, Outcome};
use crate::waves::Spectrum;

/// What a column of the table can be, the unit that it has if it states none, and names
/// by which it is known, as small letters and digits only.
struct Role {
    name: &'static str,
    unit: &'static str,
    known: &'static [&'static str],
}

const HEIGHT: usize = 0;
const PERIOD: usize = 1;
const ENERGY: usize = 2;
const CROSSING: usize = 3;
const DIRECTION: usize = 4;
const HOURS: usize = 5;

const ROLES: [Role; 6] = [
    Role {
        name: "height",
        unit: "m",
        known: &[
            "height",
            "h",
            "hs",
            "hm0",
            "h13",
            "significantheight",
            "waveheight",
            "significantwaveheight",
        ],
    },
    Role {
        name: "period",
        unit: "s",
        known: &["period", "t", "tp", "peakperiod", "waveperiod", "peakwaveperiod"],
    },
    Role { name: "energy period", unit: "s", known: &["energyperiod", "te", "tm10"] },
    Role {
        name: "crossing period",
        unit: "s",
        known: &["crossingperiod", "zerocrossingperiod", "tz", "tm02", "t02"],
    },
    Role {
        name: "direction",
        unit: "deg",
        known: &["direction", "dir", "wavedirection", "meandirection"],
    },
    Role {
        name: "hours",
        unit: "hr",
        known: &["hours", "hour", "hoursperyear", "hoursinayear", "hoursayear"],
    },
];

fn wrong<T>(text: impl Into<String>, help: &str) -> Outcome<T> {
    Err(Diagnostic::error("invalid-site", text).help(help).into())
}

/// The column for each role.
fn columns(
    table: &MeasuredTable,
    given: &[String],
    notes: &mut Vec<Diagnostic>,
) -> Outcome<[Option<usize>; 6]> {
    let names = ROLES.map(|own| format!("`{}`", own.name)).join(", ");
    let mut found = [None; 6];
    for text in given {
        let parts = text.split_once('=').map(|(role, column)| (tidy(role), column.trim()));
        let place =
            parts.as_ref().and_then(|(role, _)| ROLES.iter().position(|own| own.name == role));
        let (Some((_, column)), Some(place)) = (parts, place) else {
            let help = format!("write it as in `height = Hs`; there are {names}");
            return wrong(format!("`{text}` does not say what a column is"), &help);
        };
        if found[place].is_some() {
            return wrong(format!("`{}` has two columns", ROLES[place].name), "name only one");
        }
        found[place] = Some(table.column(column)?);
    }
    let simple = |own: &str| -> String {
        own.chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase()
    };
    // One period is enough, so a named one leaves the others out.
    let has_period = found[PERIOD..=CROSSING].iter().any(Option::is_some);
    for (place, role) in ROLES.iter().enumerate() {
        let is_period = (PERIOD..=CROSSING).contains(&place);
        if found[place].is_some() || is_period && has_period {
            continue;
        }
        let fits = |own: &str| role.known.contains(&&*simple(own));
        let all = table.columns.iter().enumerate();
        let all: Vec<usize> =
            all.filter(|(_, own)| fits(&own.name) || fits(&own.title)).map(|(k, _)| k).collect();
        match all[..] {
            [] => {}
            [one] => found[place] = Some(one),
            _ => {
                let text = format!("`{}` has several columns for the {}", table.file, role.name);
                let help = format!("choose one, as in `{} = column {}`", role.name, all[0] + 1);
                return wrong(text, &help);
            }
        }
    }
    let missing = |what: &str, example: &str| {
        let help = format!("name it, as in `{example}`");
        wrong(format!("`{}` has no column that is known as the {what}", table.file), &help)
    };
    if found[HEIGHT].is_none() {
        return missing("height", "height = Hs");
    }
    if found[HOURS].is_none() {
        return missing("hours in a year", "hours = column 3");
    }
    // The period of the peak is the one that a spectrum needs.
    let Some(period) = (PERIOD..=CROSSING).find(|own| found[*own].is_some()) else {
        return missing("period", "period = Tp");
    };
    for (place, own) in found.iter_mut().enumerate() {
        if (PERIOD..=CROSSING).contains(&place) && place != period {
            *own = None;
        }
    }
    let unused = table.columns.iter().enumerate().filter(|(k, _)| !found.contains(&Some(*k)));
    let unused: Vec<String> = unused.map(|(_, own)| format!("`{}`", own.name)).collect();
    if !unused.is_empty() {
        let text = format!("not used of `{}`: {}", table.file, unused.join(", "));
        notes.push(Diagnostic::note("table-reading", text));
    }
    Ok(found)
}

/// The values of a column in the SI unit.
fn values(table: &MeasuredTable, column: usize, role: &Role) -> Outcome<Vec<f64>> {
    if let Some(open) = table.question_about(column) {
        return Err(open.message.clone().into());
    }
    let own = &table.columns[column];
    if own.kind != ColumnKind::Numbers {
        return wrong(
            format!("column `{}` of `{}` has no numbers", own.name, table.file),
            "choose another one, as in `height = Hs`",
        );
    }
    let usual = parse(role.unit)?;
    let unit = match &own.unit {
        // Letters at the end of a name are a unit only if they fit.
        Some(unit) if !own.unit_is_stated => {
            parse(unit).ok().filter(|own| own.is_commensurate(&usual)).map(|_| unit.as_str())
        }
        // The registry of units does not know the usual sign for hours.
        Some(unit) if role.name == "hours" && ["h", "hours", "hour"].contains(&unit.as_str()) => {
            None
        }
        Some(unit) => Some(unit.as_str()),
        None => None,
    };
    let convert = |(value, line): (&f64, &usize)| {
        if value.is_nan() {
            let text = format!("line {line} of `{}` has no {}", table.file, role.name);
            let place = table.place(*line);
            let error = Diagnostic::error("invalid-site", text).at(&place, "is not complete");
            return Err(error
                .help("a state is never left out in silence; fill or remove it")
                .into());
        }
        Ok(to_si(&own.name, &usual, *value, Some(unit.unwrap_or(role.unit)))?)
    };
    own.values.iter().zip(&table.lines).map(convert).collect()
}

impl SeaState {
    /// Reads the states of a table: one in each row, with the height, the period and the
    /// hours in a year, and the direction if there is one. Also returns what to know
    /// about it.
    ///
    /// Columns are found by usual names such as `Hs`, `Tp`, `Te` and `hours`. `given` names
    /// others, as in `height = column 2`; there are `height`, `period`, `energy period`,
    /// `crossing period`, `direction` and `hours`. Without a unit they are in m, s, degrees
    /// and h. The other two periods are converted to that of the peak with the
    /// `sharpness` of the spectrum; without one, the waves are regular and have the
    /// period of the table.
    ///
    /// # Errors
    ///
    /// Fails if a column is missing or has two meanings, or if a row is not complete or
    /// makes no sense.
    pub fn read(
        table: &MeasuredTable,
        given: &[String],
        sharpness: Option<f64>,
    ) -> Outcome<(Vec<Self>, Vec<Diagnostic>)> {
        let mut notes = table.notes.clone();
        let found = columns(table, given, &mut notes)?;
        let read =
            |place: usize| found[place].map(|own| values(table, own, &ROLES[place])).transpose();
        let (heights, hours) =
            (read(HEIGHT)?.unwrap_or_default(), read(HOURS)?.unwrap_or_default());
        let directions = read(DIRECTION)?;
        let mut periods = Vec::new();
        for place in PERIOD..=CROSSING {
            let Some(own) = read(place)? else { continue };
            let one = sharpness.map(|own| Spectrum::jonswap(1.0, 1.0, own)).transpose()?;
            let part = match (&one, place) {
                (Some(one), ENERGY) => one.energy_period(),
                (Some(one), CROSSING) => one.crossing_period(),
                _ => 1.0,
            };
            if part < 1.0 {
                let text = format!(
                    "the period of the peak is that of the table divided by {part:.4}, as in the \
                     chosen spectrum"
                );
                notes.push(Diagnostic::note("table-reading", text));
            }
            periods = own.into_iter().map(|own| own / part).collect();
        }
        let mut states = Vec::new();
        for (k, line) in table.lines.iter().enumerate() {
            let (height, period, hours) = (heights[k], periods[k], hours[k] / 3600.0);
            let good = |own: f64| own >= 0.0 && own.is_finite();
            if !(good(height) && good(hours) && period > 0.0 && period.is_finite()) {
                let text = format!("line {line} of `{}` is no state of a sea", table.file);
                let error = Diagnostic::error("invalid-site", text);
                let error = error.at(&table.place(*line), "makes no sense");
                let help = "heights and hours are not below zero, and periods above it";
                return Err(error.help(help).into());
            }
            let direction = directions.as_ref().map(|own| own[k]);
            states.push(Self { height, period, direction, hours, line: Some(*line) });
        }
        if states.is_empty() {
            return wrong(format!("`{}` has no states", table.file), "each row is one state");
        }
        Ok((states, notes))
    }
}
