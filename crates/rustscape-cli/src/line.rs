//! `rustscape line`: cables and strips on boards from their impedances or dimensions.

use std::fmt::Write as _;

use rustscape::rf::{Complex, LineOptions, Substrate};
use rustscape::session::{AnswerFormat, LineLosses, RadioLine, quantity};
use serde_json::{Value, json};

use crate::arguments::{Arguments, Command, Flag};
use crate::networks::{self, FREQUENCIES, SHOWING, list, trimmed};
use crate::optimise::{count, format};
use crate::quantity::{frequency, number};
use crate::report::{complain, print};
use crate::run::{fail, tell};
use crate::{Outcome, Verdict, refuse, touchstone};

/// Decibels for one neper.
const NEPER: f64 = 8.685_889_638_065_037;

pub const COMMAND: Command = Command {
    name: "line",
    summary: "Compute cables and strips on boards, and make components of them.",
    usage: "KIND [OPTION ...]",
    flags: &[
        Flag::with("--width", "LENGTH", "of the strip, as in `1.1 mm`"),
        Flag::with("--gap", "LENGTH", "between two strips, or beside a coplanar one"),
        Flag::with(
            "--impedance",
            "OHMS",
            "in place of `--width`, find the strip that has it; two strips need those of the\n\
             even and the odd mode, as in `60,42`. A `uniform` line is given by it",
        ),
        Flag::with(
            "--permittivity",
            "NUMBER",
            "of the board, relative; for `uniform` the effective one, or two of them",
        ),
        Flag::with(
            "--height",
            "LENGTH",
            "of the board, or the distance of the planes for `stripline`",
        ),
        Flag::with("--thickness", "LENGTH", "of the metal (default: very thin)"),
        Flag::with("--loss-tangent", "NUMBER", "of the board (default: 0)"),
        Flag::with("--conductivity", "S/M", "of the metal, as in `5.8e7` (default: no losses)"),
        Flag::with("--roughness", "LENGTH", "of the metal, its effective value (default: 0)"),
        Flag::with("--resistance", "OHM/M", "with `uniform`: of each conductor"),
        Flag::with(
            "--skin",
            "NUMBER",
            "with `uniform`: the skin effect in ohms for each metre and root of a hertz",
        ),
        Flag::with("--conductance", "S/M", "with `uniform`: from each conductor to the return"),
        Flag::with("--frequency", "FREQUENCY", "where the line has these values (default: 1 GHz)"),
        Flag::with("--length", "LENGTH", "of a piece, for S-parameters or `--component`"),
        FREQUENCIES[0],
        FREQUENCIES[1],
        FREQUENCIES[2],
        FREQUENCIES[3],
        FREQUENCIES[4],
        FREQUENCIES[5],
        Flag::with("--component", "NAME", "write a component of the piece for runs over time"),
        Flag::with(
            "--highest",
            "FREQUENCY",
            "with `--component`: up to where it must be like the line",
        ),
        Flag::with(
            "--error",
            "NUMBER",
            "with `--component`: the largest difference of an S-parameter (default: 0.001)",
        ),
        Flag::with("--poles", "NUMBER", "with `--component`: the most for each mode (default: 30)"),
        Flag::switch(
            "--overwrite",
            "with `--component`: let the new text take the place of an old one",
        ),
        SHOWING[0],
        SHOWING[1],
        SHOWING[2],
        SHOWING[3],
        SHOWING[4],
        SHOWING[5],
        SHOWING[6],
        SHOWING[7],
    ],
    notes: "\
KIND is `microstrip`, `coupled-microstrip`, `stripline`, `coupled-stripline`,
`coplanar`, `coplanar-backed` with a plane below the board, or `uniform` for a line
that is given by its impedance.

Without frequencies, the command shows impedance, effective permittivity, losses and
wavelength at `--frequency`. With `--length` and frequencies it gives S-parameters as
`rustscape radio` does, for references of 50 ohms. Warnings say where a formula is used
outside of its range. docs/radio.md names the formulas.

examples:
  rustscape line microstrip --impedance 50 --permittivity 4.3 --height \"1.5 mm\"
  rustscape line microstrip --width 1.1mm --permittivity 3.55 --height 0.508mm \\
      --length 20mm --from 1GHz --to 10GHz -o strip.s2p
  rustscape line uniform --impedance 75 --permittivity 2.3 --length 10m \\
      --component cable --highest 1GHz -o cable.scape
",
    work,
};

fn length(arguments: &Arguments, name: &str) -> Outcome<Option<f64>> {
    Ok(arguments.text(name)?.map(|text| quantity(text, "m")).transpose()?)
}

/// A number that can be zero.
fn plain(arguments: &Arguments, name: &str, like: &str) -> Outcome<f64> {
    Ok(arguments.text(name)?.map(|text| quantity(text, like)).transpose()?.unwrap_or(0.0))
}

/// The line that somebody describes.
fn line(
    arguments: &Arguments,
    kind: &str,
    at: f64,
) -> Outcome<Result<RadioLine, rustscape::session::Error>> {
    let impedances = list(arguments, "--impedance", "Ohm")?;
    let permittivities = list(arguments, "--permittivity", "1")?;
    let Some(permittivities) = permittivities else {
        return refuse("say the `--permittivity`");
    };
    let board = ["--width", "--gap", "--height", "--thickness", "--conductivity", "--roughness"];
    let own = ["--resistance", "--skin", "--conductance"];
    let foreign: &[&str] = if kind == "uniform" { &board } else { &own };
    if let Some(name) = foreign.iter().find(|name| arguments.has(name)) {
        return refuse(format!("`{name}` has no meaning for a line `{kind}`"));
    }
    let loss_tangent = plain(arguments, "--loss-tangent", "1")?;
    if kind == "uniform" {
        let Some(impedances) = impedances else { return refuse("say the `--impedance`") };
        let losses = LineLosses {
            resistance: plain(arguments, "--resistance", "Ohm/m")?,
            skin: plain(arguments, "--skin", "1")?,
            conductance: plain(arguments, "--conductance", "S/m")?,
            loss_tangent,
            frequency: at,
        };
        return Ok(RadioLine::new(&impedances, &permittivities, &losses));
    }
    let Some(height) = length(arguments, "--height")? else {
        return refuse("say the `--height` of the board");
    };
    let [permittivity] = permittivities[..] else {
        return refuse("a board has one `--permittivity`");
    };
    let mut board = Substrate::new(permittivity, height);
    board.thickness = plain(arguments, "--thickness", "m")?;
    board.loss_tangent = loss_tangent;
    board.roughness = plain(arguments, "--roughness", "m")?;
    if let Some(text) = arguments.text("--conductivity")? {
        board.conductivity = quantity(text, "S/m")?;
    }
    let gap = length(arguments, "--gap")?;
    match (length(arguments, "--width")?, impedances) {
        (Some(width), None) => Ok(RadioLine::on_board(kind, &board, width, gap)),
        (None, Some(own)) if gap.is_none() => {
            Ok(RadioLine::with_impedances(kind, &board, &own, at))
        }
        (None, Some(_)) => refuse("`--impedance` finds the gap too; leave `--gap` out"),
        _ => refuse("say either the `--width` or the `--impedance`"),
    }
}

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let [kind] = arguments.free.as_slice() else {
        return refuse("name the kind of line, as in `rustscape line microstrip`");
    };
    let kind = &*kind.to_string_lossy();
    let at = frequency(arguments, "--frequency")?;
    let line = match line(arguments, kind, at.unwrap_or(1e9))? {
        Ok(line) => line,
        Err(error) => return Ok(fail(&error)),
    };
    let piece = length(arguments, "--length")?;
    let frequencies = networks::frequencies(arguments)?;
    if let Some(name) = arguments.text("--component")? {
        let (Some(piece), Some(highest)) = (piece, frequency(arguments, "--highest")?) else {
            return refuse("`--component` needs `--length` and `--highest`");
        };
        if frequencies.is_some() {
            return refuse("choose S-parameters or `--component`, not both");
        }
        let shown = SHOWING.iter().map(|own| own.name).filter(|own| *own != "--output");
        if let Some(flag) = shown.into_iter().find(|own| arguments.has(own)) {
            return refuse(format!("`{flag}` has no meaning with `--component`"));
        }
        return component(arguments, &line, (name, piece, highest), at);
    }
    let own = ["--highest", "--error", "--poles", "--overwrite"];
    if let Some(name) = own.into_iter().find(|name| arguments.has(name)) {
        return refuse(format!("`{name}` has a meaning only with `--component`"));
    }
    match (piece, frequencies) {
        (Some(piece), Some(frequencies)) => {
            let wishes = networks::wishes(arguments)?;
            // `--reference` comes later, as for other networks.
            match line.network(piece, &frequencies, &[Complex::from(50.0)]) {
                Ok(network) => networks::finish(network, &wishes, false),
                Err(error) => Ok(fail(&error)),
            }
        }
        (None, Some(_)) => refuse(
            "S-parameters need a `--length`; `--frequency` says where to show the line itself",
        ),
        (piece, None) => {
            let shown = SHOWING.iter().skip(1).find(|own| arguments.has(own.name));
            if let Some(flag) = shown {
                return refuse(format!("`{}` needs `--length` and frequencies", flag.name));
            }
            about(&line, at.unwrap_or(1e9), piece, format(arguments.text("--format")?)?)
        }
    }
}

fn component(
    arguments: &Arguments,
    line: &RadioLine,
    (name, piece, highest): (&str, f64, f64),
    at: Option<f64>,
) -> Outcome<Verdict> {
    let mut options = LineOptions::up_to(highest);
    options.error = number(arguments, "--error")?.unwrap_or(options.error);
    options.poles = count(arguments, "--poles")?.unwrap_or(options.poles);
    tell(&line.warnings(at.unwrap_or(highest), highest));
    match line.over_time(name, piece, at, &options) {
        Ok(model) => {
            let states = model.states;
            complain(&format!(
                "note: {states} states; S-parameters differ by at most {:.2e}",
                model.error
            ));
            touchstone::write(arguments, &model.text)
        }
        Err(error) => Ok(fail(&error)),
    }
}

/// What a line is at one frequency.
fn about(line: &RadioLine, at: f64, piece: Option<f64>, format: AnswerFormat) -> Outcome<Verdict> {
    tell(&line.warnings(at, at));
    let waves = match line.waves(at) {
        Ok(waves) => waves,
        Err(error) => return Ok(fail(&error)),
    };
    if format == AnswerFormat::Json {
        let one = |own: &rustscape::session::LineWave| -> Value {
            json!({
                "impedance": own.impedance,
                "permittivity": own.permittivity,
                "conductor": own.conductor,
                "dielectric": own.dielectric,
                "wavelength": networks::number(own.wavelength),
            })
        };
        let all = json!({
            "version": 1,
            "kind": line.kind(),
            "frequency": at,
            "width": line.width(),
            "gap": line.gap(),
            "open_end": line.open_end(),
            "waves": waves.iter().map(one).collect::<Vec<_>>(),
        });
        print(&format!("{all:#}\n"))?;
        return Ok(Verdict::Good);
    }
    if format != AnswerFormat::Text {
        return refuse("a line has the formats `text` and `json`");
    }
    let mut text = String::new();
    let (unit, factor) = networks::scale(at);
    let _ = writeln!(text, "{} at {} {unit}", line.kind(), trimmed(at / factor));
    for (name, own) in [("width", line.width()), ("gap", line.gap())] {
        if let Some(own) = own {
            let _ = writeln!(text, "  {name:<14}{:.4} mm", 1e3 * own);
        }
    }
    if let Some(own) = line.open_end() {
        let _ = writeln!(text, "  {:<14}{:.4} mm longer than it is", "open end", 1e3 * own);
    }
    let names = if waves.len() == 1 { [""; 2] } else { ["even mode", "odd mode"] };
    for (name, own) in names.iter().zip(&waves) {
        if !name.is_empty() {
            let _ = writeln!(text, "{name}");
        }
        let loss = |own: f64| NEPER * own;
        let _ = writeln!(text, "  {:<14}{:.3} Ohm", "impedance", own.impedance);
        let _ = writeln!(text, "  {:<14}{:.4}, effective", "permittivity", own.permittivity);
        let _ = writeln!(
            text,
            "  {:<14}{:.4} dB/m by the metal, {:.4} dB/m by the dielectric",
            "loss",
            loss(own.conductor),
            loss(own.dielectric)
        );
        let _ = writeln!(text, "  {:<14}{:.4} mm", "wavelength", 1e3 * own.wavelength);
        if let Some(piece) = piece {
            let part = 360.0 * piece / own.wavelength;
            let all = loss((own.conductor + own.dielectric) * piece);
            let _ = writeln!(text, "  {:<14}{part:.3} degrees long, {all:.4} dB", "the piece");
        }
    }
    print(&text)?;
    Ok(Verdict::Good)
}
