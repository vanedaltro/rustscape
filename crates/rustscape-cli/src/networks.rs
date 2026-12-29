//! What commands about networks with waves at their ports have in common: frequencies,
//! tables and Touchstone files.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use rustscape::rf::{Complex, WriteOptions};
use rustscape::session::{
    AnswerFormat, NoiseAt, RadioNetwork, hertz, logarithmic, quantity, write_options,
};
use serde_json::{Map, Value, json};

use crate::arguments::{Arguments, Flag};
use crate::optimise::{count, format, to_file};
use crate::report::{complain, print};
use crate::run::{fail, tell};
use crate::{Outcome, Verdict, refuse};

/// Which frequencies.
pub const FREQUENCIES: [Flag; 6] = [
    Flag::list("--at", "FREQUENCY", "a single frequency, such as `2.4 GHz`; can be given often"),
    Flag::with("--from", "FREQUENCY", "the lowest frequency of a range"),
    Flag::with("--to", "FREQUENCY", "the highest frequency of a range"),
    Flag::with("--points", "NUMBER", "of the range, with equal steps (default: 101)"),
    Flag::with("--per-decade", "NUMBER", "of the range, with equal factors instead of steps"),
    Flag::with("--like", "FILE", "take the frequencies of a Touchstone file"),
];

/// How networks are shown and written.
pub const SHOWING: [Flag; 8] = [
    Flag::with("--format", "NAME", "what to print: `text` (default), `csv` or `json`"),
    Flag {
        name: "--output",
        short: Some("-o"),
        value: Some("FILE"),
        many: false,
        help: "write a Touchstone file, whose name ends in `.s2p` for two ports, or a table\n\
               that ends in `.csv` or `.json`",
    },
    Flag::with(
        "--parameter",
        "NAME",
        "show or write `Y`, `Z`, `H` or `G` instead of `S`; tables also have `ABCD`",
    ),
    Flag::with(
        "--reference",
        "OHMS",
        "change the references of the ports: one for all, or one for each, as in `50,75`",
    ),
    Flag::with("--touchstone", "NUMBER", "the version of a Touchstone file: `1` (default) or `2`"),
    Flag::with(
        "--numbers",
        "NAME",
        "in Touchstone files: `RI` for real and imaginary parts (default), `MA` for size and\n\
         angle, `DB` for decibels and angle",
    ),
    Flag::with(
        "--frequency-unit",
        "NAME",
        "of frequencies in Touchstone files: `Hz` (default) to `GHz`",
    ),
    Flag::with("--digits", "NUMBER", "of numbers in Touchstone files (default: all)"),
];

/// A power as a ratio in decibels.
pub fn decibels(ratio: f64) -> f64 {
    10.0 * ratio.log10()
}

/// The frequencies in Hz that somebody asks for, if any.
pub fn frequencies(arguments: &Arguments) -> Outcome<Option<Vec<f64>>> {
    // Files for runs over time begin at 0 Hz.
    let own = |name: &str, text: &str| match hertz(text) {
        Ok(found) if found >= 0.0 && found.is_finite() => Ok(found),
        _ => refuse(format!("`{name}` needs a frequency such as `2.4 GHz`, not `{text}`")),
    };
    let end = |name| arguments.text(name)?.map(|text| own(name, text)).transpose();
    let mut list = Vec::new();
    for text in arguments.texts("--at")? {
        list.push(own("--at", text)?);
    }
    let ends = (end("--from")?, end("--to")?);
    let (points, decade) =
        (count::<u32>(arguments, "--points")?, count::<u32>(arguments, "--per-decade")?);
    match ends {
        (Some(low), Some(high)) if low < high => match (points, decade) {
            (Some(_), Some(_)) => {
                return refuse("choose `--points` or `--per-decade`, not both");
            }
            (None, Some(_)) if low == 0.0 => {
                return refuse("with `--per-decade`, `--from` must be above 0 Hz");
            }
            (None, Some(decade)) => list.extend(logarithmic(low, high, decade)?),
            (points, None) => {
                let points = points.unwrap_or(101);
                if !(2..=10_000_000).contains(&points) {
                    return refuse("`--points` is from 2 to ten million");
                }
                let step = (high - low) / f64::from(points - 1);
                list.extend((0..points - 1).map(|k| low + step * f64::from(k)));
                list.push(high);
            }
        },
        (Some(_), Some(_)) => return refuse("`--to` must be above `--from`"),
        (None, None) if points.or(decade).is_none() => {}
        _ => return refuse("a range needs both `--from` and `--to`"),
    }
    if let Some(path) = arguments.raw("--like") {
        list.extend(RadioNetwork::open(path)?.frequencies());
    }
    list.sort_by(f64::total_cmp);
    list.dedup();
    Ok((!list.is_empty()).then_some(list))
}

/// Where a network goes.
enum Target {
    Screen(AnswerFormat),
    Table(PathBuf, AnswerFormat),
    Touchstone(PathBuf),
}

/// What to do with a network, read before anything is computed.
pub struct Wishes {
    target: Target,
    writing: WriteOptions,
    kind: String,
    references: Option<Vec<Complex>>,
}

/// Several numbers with one kind of unit, such as `50,75`.
pub fn list(arguments: &Arguments, name: &str, like: &str) -> Outcome<Option<Vec<f64>>> {
    let Some(text) = arguments.text(name)? else { return Ok(None) };
    Ok(Some(text.split(',').map(|own| quantity(own, like)).collect::<Result<_, _>>()?))
}

/// Reads the options of [`SHOWING`].
pub fn wishes(arguments: &Arguments) -> Outcome<Wishes> {
    let screen = format(arguments.text("--format")?)?;
    let output = arguments.raw("--output").map(Path::new);
    let ending = output.and_then(Path::extension).map(|own| own.to_string_lossy().to_lowercase());
    let is_touchstone = |own: &str| {
        own == "ts"
            || own
                .strip_prefix('s')
                .and_then(|own| own.strip_suffix('p'))
                .is_some_and(|own| own.parse::<usize>().is_ok())
    };
    let target = match (output, ending) {
        (None, _) => Target::Screen(screen),
        (Some(path), Some(own)) if is_touchstone(&own) => Target::Touchstone(path.to_owned()),
        (Some(path), Some(own)) if own == "csv" || own == "json" => {
            let (path, format) = to_file(path)?;
            Target::Table(path, format)
        }
        (Some(path), _) => {
            return refuse(format!(
                "`{}` must end in `.s2p` with the number of ports, `.csv` or `.json`",
                path.display()
            ));
        }
    };
    let to_file = matches!(target, Target::Touchstone(_));
    if !to_file {
        let own = ["--touchstone", "--numbers", "--frequency-unit", "--digits"];
        if let Some(name) = own.into_iter().find(|name| arguments.has(name)) {
            return refuse(format!("`{name}` is for a Touchstone file, which `--output` names"));
        }
    }
    let kind = arguments.text("--parameter")?.unwrap_or("S").to_uppercase();
    let writing = write_options(
        arguments.text("--touchstone")?,
        to_file.then_some(&kind),
        arguments.text("--numbers")?,
        arguments.text("--frequency-unit")?,
        count(arguments, "--digits")?,
    )?;
    if arguments.has("--group-delay") && (to_file || kind != "S") {
        return refuse("`--group-delay` is for tables of S-parameters");
    }
    let references = list(arguments, "--reference", "Ohm")?
        .map(|own| own.into_iter().map(Complex::from).collect());
    Ok(Wishes { target, writing, kind, references })
}

/// Shows or writes a network.
pub fn finish(network: RadioNetwork, wishes: &Wishes, delays: bool) -> Outcome<Verdict> {
    tell(network.warnings());
    let network = match &wishes.references {
        Some(own) => match network.renormalised(own) {
            Ok(network) => {
                if delays {
                    complain(
                        "note: with `--reference`, group delays follow from the slope between \
                         neighbouring frequencies",
                    );
                }
                network
            }
            Err(error) => return Ok(fail(&error)),
        },
        None => network,
    };
    let (path, format) = match &wishes.target {
        Target::Touchstone(path) => {
            return match network.save(path, &wishes.writing) {
                Ok(()) => Ok(Verdict::Good),
                Err(error) => Ok(fail(&error)),
            };
        }
        Target::Table(path, format) => (Some(path), *format),
        Target::Screen(format) => (None, *format),
    };
    let text = match Shown::new(&network, &wishes.kind, delays) {
        Ok(shown) => shown.write(format),
        Err(error) => return Ok(fail(&error)),
    };
    match path {
        Some(path) => match std::fs::write(path, text) {
            Ok(()) => {}
            Err(problem) => return refuse(format!("cannot write `{}`: {problem}", path.display())),
        },
        None => print(&text)?,
    }
    Ok(Verdict::Good)
}

/// A column of a table: its name for programs, its title for people with a factor for
/// the unit there, and its values.
struct Column {
    name: String,
    title: Option<(String, f64)>,
    values: Vec<f64>,
}

/// Everything that a table of a network has.
struct Shown<'n> {
    network: &'n RadioNetwork,
    kind: &'n str,
    elements: Vec<(usize, usize, Vec<Complex>)>,
    columns: Vec<Column>,
    noise: Vec<NoiseAt>,
}

impl<'n> Shown<'n> {
    fn new(
        network: &'n RadioNetwork,
        kind: &'n str,
        delays: bool,
    ) -> rustscape::session::Outcome<Self> {
        let ports = network.ports().len();
        // As files have them: the first port as the source comes first.
        let ways = (1..=ports).flat_map(|from| (1..=ports).map(move |to| (to, from)));
        let mut ways: Vec<(usize, usize)> = ways.collect();
        if kind == "ABCD" {
            // In the order of their letters.
            ways.sort_unstable();
        }
        let all = network.matrices(kind)?;
        let mut elements = Vec::new();
        for (to, from) in &ways {
            let values = all.iter().filter_map(|own| own.get(to - 1, from - 1)).collect();
            elements.push((*to, *from, values));
        }
        let mut columns = Vec::new();
        let mut add = |name: &str, title: Option<(&str, f64)>, values: Vec<f64>| {
            let title = title.map(|(own, factor)| (own.to_owned(), factor));
            columns.push(Column { name: name.to_owned(), title, values });
        };
        if kind == "S" && ports == 2 {
            let own = network.stability()?;
            let of = |value: fn(&rustscape::rf::Stability) -> f64| own.iter().map(value).collect();
            add("k", Some(("K", 1.0)), of(|own| own.k));
            add("delta", None, of(|own| own.delta));
            add("mu", Some(("mu", 1.0)), of(|own| own.mu));
            add("mu_source", None, of(|own| own.mu_source));
            // No number where there is none.
            let largest =
                |own: &rustscape::rf::Stability| own.available_gain.map_or(f64::NAN, decibels);
            add("available_gain_db", Some(("MAG dB", 1.0)), of(largest));
            add("stable_gain_db", Some(("MSG dB", 1.0)), of(|own| decibels(own.stable_gain)));
        }
        if kind == "S" && delays {
            for (to, from) in &ways {
                let title = format!("delay{to}{from} ns");
                let title = (to != from).then_some((title.as_str(), 1e9));
                add(&format!("delay{to}{from}"), title, network.group_delay(*to, *from)?);
            }
        }
        let mut noise = Vec::new();
        if ports == 2 && network.has_noise() && !network.touchstone().noise.is_empty() {
            noise = network.noise(2, 1)?;
        }
        Ok(Self { network, kind, elements, columns, noise })
    }

    /// Whether the noise belongs to the frequencies of the table.
    fn has_same_noise(&self) -> bool {
        let own = self.network.frequencies();
        own.len() == self.noise.len()
            && own.iter().zip(&self.noise).all(|(one, other)| *one == other.frequency)
    }

    fn write(&self, format: AnswerFormat) -> String {
        match format {
            AnswerFormat::Csv => self.csv(),
            AnswerFormat::Json => self.json(),
            _ => self.text(),
        }
    }

    fn noise_columns(&self) -> Vec<(&'static str, Vec<f64>)> {
        let of = |value: fn(&NoiseAt) -> f64| self.noise.iter().map(value).collect();
        vec![
            ("noise_figure_db", of(|own| own.parameters.figure())),
            ("least_noise_figure_db", of(|own| own.parameters.minimum_figure())),
            ("best_source.re", of(|own| own.parameters.best_source.re)),
            ("best_source.im", of(|own| own.parameters.best_source.im)),
            ("noise_resistance", of(|own| own.parameters.resistance())),
        ]
    }

    fn text(&self) -> String {
        let network = self.network;
        let mut text = String::new();
        let references = network.references().iter().map(|own| ohms(*own));
        let ports: Vec<String> = network
            .ports()
            .iter()
            .zip(references)
            .zip(1..)
            .map(|((name, own), k)| {
                let named = *name != k.to_string();
                if named { format!("{k} `{name}` {own}") } else { format!("{k} {own}") }
            })
            .collect();
        let _ = writeln!(text, "ports: {}", ports.join(", "));
        let highest = network.frequencies().last().copied().unwrap_or(0.0);
        let (unit, factor) = scale(highest);
        let mut titles = vec![unit.to_owned()];
        let mut table = vec![
            network.frequencies().iter().map(|own| trimmed(own / factor)).collect::<Vec<String>>(),
        ];
        let mut add =
            |title: String, values: &mut dyn Iterator<Item = f64>, show: fn(f64) -> String| {
                titles.push(title);
                table.push(values.map(show).collect());
            };
        let decimals: fn(f64) -> String = |own| rounded(own, 3);
        for (to, from, values) in &self.elements {
            if self.kind == "S" {
                let sizes = |own: &Complex| decibels(own.re * own.re + own.im * own.im);
                add(format!("S{to}{from} dB"), &mut values.iter().map(sizes), decimals);
            } else {
                let name = element(self.kind, *to, *from);
                add(format!("{name}.re"), &mut values.iter().map(|own| own.re), significant);
                add(format!("{name}.im"), &mut values.iter().map(|own| own.im), significant);
            }
        }
        for own in &self.columns {
            if let Some((title, factor)) = &own.title {
                add(title.clone(), &mut own.values.iter().map(|own| own * factor), decimals);
            }
        }
        if self.has_same_noise() {
            let own = self.noise_columns();
            add("NF dB".to_owned(), &mut own[0].1.iter().copied(), decimals);
            add("NFmin dB".to_owned(), &mut own[1].1.iter().copied(), decimals);
        }
        text += &aligned(&titles, &table);
        if !self.noise.is_empty() && !self.has_same_noise() {
            text += "\nnoise\n";
            let own = self.noise_columns();
            let titles = [unit, "NF dB", "NFmin dB"].map(str::to_owned);
            let frequencies = self.noise.iter().map(|own| trimmed(own.frequency / factor));
            let values = |k: usize| own[k].1.iter().map(|own| rounded(*own, 3)).collect();
            text += &aligned(&titles, &[frequencies.collect(), values(0), values(1)]);
        }
        text
    }

    fn csv(&self) -> String {
        let mut titles = vec!["frequency [Hz]".to_owned()];
        let mut table = vec![self.network.frequencies().to_vec()];
        for (to, from, values) in &self.elements {
            let name = element(self.kind, *to, *from);
            titles.extend([format!("{name}.re"), format!("{name}.im")]);
            table.push(values.iter().map(|own| own.re).collect());
            table.push(values.iter().map(|own| own.im).collect());
        }
        for own in &self.columns {
            titles.push(own.name.clone());
            table.push(own.values.clone());
        }
        if self.has_same_noise() {
            for (name, values) in self.noise_columns() {
                titles.push(name.to_owned());
                table.push(values);
            }
        } else if !self.noise.is_empty() {
            complain("note: the noise has frequencies of its own; `--format json` has it");
        }
        rows(&titles, &table)
    }

    fn json(&self) -> String {
        let network = self.network;
        let pairs =
            |own: &[Complex]| -> Vec<[f64; 2]> { own.iter().map(|own| [own.re, own.im]).collect() };
        let mut elements = Map::new();
        for (to, from, values) in &self.elements {
            elements.insert(element(self.kind, *to, *from), json!(pairs(values)));
        }
        let mut all = json!({
            "version": 1,
            "ports": network.ports(),
            "references": pairs(network.references()),
            "frequencies": network.frequencies(),
            "parameter": self.kind,
            "elements": elements,
        });
        for own in &self.columns {
            all[&own.name] = own.values.iter().map(|own| number(*own)).collect();
        }
        if !self.noise.is_empty() {
            let mut noise = Map::new();
            let frequencies: Vec<f64> = self.noise.iter().map(|own| own.frequency).collect();
            noise.insert("frequencies".into(), json!(frequencies));
            for (name, values) in self.noise_columns() {
                noise.insert(name.into(), values.into_iter().map(number).collect());
            }
            all["noise"] = Value::Object(noise);
        }
        format!("{all:#}\n")
    }
}

/// The name of an element, such as `S21`, or `B` of the matrix ABCD.
fn element(kind: &str, to: usize, from: usize) -> String {
    if kind == "ABCD" {
        return ["A", "B", "C", "D"][2 * (to - 1) + from - 1].to_owned();
    }
    // Ports above 9 need something between them.
    let between = if to > 9 || from > 9 { "_" } else { "" };
    format!("{kind}{to}{between}{from}")
}

/// A number for JSON, which has none that are not finite.
pub fn number(own: f64) -> Value {
    if own.is_finite() { json!(own) } else { Value::Null }
}

fn ohms(own: Complex) -> String {
    if own.im == 0.0 {
        format!("({} Ohm)", trimmed(own.re))
    } else {
        format!("({} {:+}j Ohm)", trimmed(own.re), own.im)
    }
}

/// The unit in which a frequency is short.
pub fn scale(highest: f64) -> (&'static str, f64) {
    match highest {
        own if own >= 1e9 => ("GHz", 1e9),
        own if own >= 1e6 => ("MHz", 1e6),
        own if own >= 1e3 => ("kHz", 1e3),
        _ => ("Hz", 1.0),
    }
}

/// A number with at most nine digits and no zeros at its end.
pub fn trimmed(own: f64) -> String {
    if own == 0.0 || !own.is_finite() {
        return format!("{}", own + 0.0);
    }
    let rounded: f64 = format!("{own:.8e}").parse().unwrap_or(own);
    if (1e-4..1e9).contains(&rounded.abs()) { format!("{rounded}") } else { format!("{rounded:e}") }
}

/// A number for a table that people read.
fn rounded(own: f64, digits: usize) -> String {
    if own.is_nan() {
        "-".to_owned()
    } else if own.is_infinite() {
        if own > 0.0 { "inf" } else { "-inf" }.to_owned()
    } else if own.abs() >= 1e6 {
        format!("{own:.digits$e}")
    } else {
        // Not `-0.000`.
        let text = format!("{own:.digits$}");
        if text.bytes().all(|own| matches!(own, b'-' | b'0' | b'.')) {
            text.trim_start_matches('-').to_owned()
        } else {
            text
        }
    }
}

/// A number for a table whose sizes can differ much, as siemens and ohms do.
fn significant(own: f64) -> String {
    if own == 0.0 || !own.is_finite() {
        return rounded(own, 0);
    }
    let own: f64 = format!("{own:.4e}").parse().unwrap_or(own);
    if (1e-4..1e6).contains(&own.abs()) { format!("{own}") } else { format!("{own:e}") }
}

/// Columns with their titles, all on the right.
pub fn aligned(titles: &[String], columns: &[Vec<String>]) -> String {
    let width = |(title, own): (&String, &Vec<String>)| {
        own.iter().chain([title]).map(|own| own.chars().count()).max().unwrap_or(0)
    };
    let widths: Vec<usize> = titles.iter().zip(columns).map(width).collect();
    let line = |cells: &mut dyn Iterator<Item = &str>| {
        let cells = cells.zip(&widths).map(|(own, width)| format!("{own:>width$}"));
        cells.collect::<Vec<_>>().join("  ") + "\n"
    };
    let mut text = line(&mut titles.iter().map(String::as_str));
    for row in 0..columns.first().map_or(0, Vec::len) {
        text += &line(&mut columns.iter().map(|own| own.get(row).map_or("", String::as_str)));
    }
    text
}

/// Columns as CSV. What is not a number is empty.
pub fn rows(titles: &[String], columns: &[Vec<f64>]) -> String {
    let mut text = titles.join(",") + "\n";
    for row in 0..columns.first().map_or(0, Vec::len) {
        let cell = |own: &Vec<f64>| match own.get(row) {
            Some(own) if !own.is_nan() => format!("{own:?}"),
            _ => String::new(),
        };
        text += &(columns.iter().map(cell).collect::<Vec<_>>().join(",") + "\n");
    }
    text
}
