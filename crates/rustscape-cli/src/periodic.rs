//! `rustscape periodic`: states that repeat, by harmonic balance.

use std::fmt::Write as _;
use std::path::PathBuf;

use rustscape::session::{
    AnswerFormat, CompileOptions, MixedOptions, Netlist, NetlistAnalysis, NetlistOptions, Options,
    Outcome as Found, Simulation, SteadyDrive, SteadyFollowed, SteadyLine, SteadyPower,
    SteadyRequest, SteadyShare, SteadyState, hertz,
};
use serde_json::{Map, Value, json};

use crate::arguments::{Arguments, Command, Flag};
use crate::networks::{aligned, decibels, number, scale, trimmed};
use crate::optimise::{count, format, to_file};
use crate::report::{complain, machine_readable, print};
use crate::run::{fail, model, overrides, tell};
use crate::{Outcome, Verdict, check, files, osdi, quantity, refuse, unit};

pub const COMMAND: Command = Command {
    name: "periodic",
    summary: "Find the state that repeats in an amplifier, a mixer or an oscillator.",
    usage: "PATH [COMPONENT] --tone FREQUENCY [OPTION ...]",
    flags: &[
        Flag::list(
            "--tone",
            "FREQUENCY",
            "with which the sources repeat, as in `1 GHz`; twice for two signals",
        ),
        Flag::with(
            "--oscillation",
            "NAME",
            "for a model that oscillates by itself: a variable that shows it; `--tone` is then\n\
             a guess",
        ),
        Flag::with(
            "--harmonics",
            "NUMBER",
            "to keep, for all tones or for each as in `9,3` (default: 20, or 7 for two tones)",
        ),
        Flag::with(
            "--order",
            "NUMBER",
            "keep the products `a f1 + b f2` with |a| + |b| up to this (default: the harmonics)",
        ),
        Flag::list(
            "--drive",
            "NAME=WAVE",
            "let an input follow a cosine, as in `u = 0.1 at 1 GHz`, `u = 0.1 at 1 GHz, 90 deg`\n\
             or `u = 2 + 0.1 at 1 GHz`, in the SI unit of the input; several\n\
             for one input are added",
        ),
        Flag::list("--show", "NAME", "a variable whose spectrum to show; can be given often"),
        Flag::list(
            "--power",
            "VOLTAGE,CURRENT",
            "the mean power at each frequency, as in `load.v,load.i`",
        ),
        Flag::list(
            "--gain",
            "OUTPUT/INPUT",
            "the ratio of two amplitudes, each as NAME@HARMONIC or NAME@A,B for a product of\n\
             two tones, as in `out.v@1,-1 / in.v@0,1`",
        ),
        Flag::with("--waves", "FILE", "write one period of what `--show` names to a file in CSV"),
        Flag::with("--points", "NUMBER", "with `--waves`: how many moments (default: 200)"),
        Flag::with(
            "--follow",
            "PERIODS",
            "run the model over time from the state, and say how far it moves away",
        ),
        Flag::with("--tolerance", "NUMBER", "for the equations (default: 1e-9)"),
        Flag::with("--iterations", "NUMBER", "the most in one attempt (default: 100)"),
        Flag::with("--format", "NAME", "what to print: `text` (default), `csv` or `json`"),
        Flag {
            name: "--output",
            short: Some("-o"),
            value: Some("FILE"),
            many: false,
            help: "write the answer to a file that ends in `.csv` or `.json`",
        },
        Flag::list("--set", "NAME=VALUE", "change a parameter, as for `rustscape run`"),
        Flag::with("--rtol", "NUMBER", "for the run of `--follow`, as for `rustscape run`"),
        Flag::with("--atol", "NUMBER", "for the run of `--follow`, as for `rustscape run`"),
        check::LIBRARY,
        check::VERILOG,
        check::DISCIPLINE,
        unit::FLAGS[0],
        unit::FLAGS[1],
        unit::FLAGS[2],
        unit::FLAGS[3],
        unit::FLAGS[4],
        osdi::FLAGS[0],
        osdi::FLAGS[1],
        check::DIALECT,
        check::ROBOT,
        check::MESHES,
    ],
    notes: "\
PATH is a model in Scape or Verilog-A, or a SPICE netlist. Amplitudes are peak values: a
signal is the sum of `Re(X exp(j 2 pi f t))`, so a cosine has the phase 0. The product
`0` or `0,0` is the mean.

The text leaves out amplitudes below a millionth of the largest; CSV and JSON have all.

A model whose equations change at events, such as one with a digital part, is refused,
and the message names the part. That a state was found does not say that it is the only
one, or that a real circuit stays in it; `--follow` helps with the latter.
docs/periodic.md explains all of it.

examples:
  rustscape periodic amplifier.scape --tone 1GHz --power load.v,load.i
  rustscape periodic mixer.scape --tone 900MHz --tone 1GHz --harmonics 3,9 \\
      --gain \"load.v@-1,1 / input.v@1,0\"
  rustscape periodic oscillator.scape --tone 5MHz --oscillation tank.v --follow 20
",
    work,
};

/// A variable and a product of the tones.
type Place = (String, [i32; 2]);

/// What to show of a state.
struct Wishes {
    show: Vec<String>,
    power: Vec<(String, String)>,
    gain: Vec<(String, Place, Place)>,
    waves: Option<PathBuf>,
    points: u32,
    follow: Option<u32>,
}

/// What a state has of it.
struct Answer {
    spectra: Vec<(String, String, Vec<SteadyLine>)>,
    powers: Vec<(String, Vec<SteadyPower>)>,
    gains: Vec<(String, f64, f64)>,
    waves: Option<String>,
    followed: Option<SteadyFollowed>,
}

/// A place such as `out.v@1` or `out.v@1,-1`.
fn place(text: &str) -> Outcome<Place> {
    let read = || -> Option<Place> {
        let (name, product) = text.trim().rsplit_once('@')?;
        let mut parts = product.split(',').map(|own| own.trim().parse::<i32>());
        let first = parts.next()?.ok()?;
        let second = parts.next().map_or(Some(0), Result::ok)?;
        (parts.next().is_none() && !name.is_empty()).then(|| (name.to_owned(), [first, second]))
    };
    match read() {
        Some(place) => Ok(place),
        None => refuse(format!("`{text}` is not like `out.v@1` or `out.v@1,-1`")),
    }
}

fn wishes(arguments: &Arguments) -> Outcome<Wishes> {
    let mut own = Wishes {
        show: arguments.texts("--show")?.into_iter().map(str::to_owned).collect(),
        power: Vec::new(),
        gain: Vec::new(),
        waves: arguments.raw("--waves").map(PathBuf::from),
        points: count(arguments, "--points")?.unwrap_or(200),
        follow: count(arguments, "--follow")?,
    };
    for text in arguments.texts("--power")? {
        let Some((across, through)) = text.split_once(',') else {
            return refuse(format!("`--power` needs VOLTAGE,CURRENT, not `{text}`"));
        };
        own.power.push((across.trim().to_owned(), through.trim().to_owned()));
    }
    for text in arguments.texts("--gain")? {
        let Some((output, input)) = text.split_once('/') else {
            return refuse(format!("`--gain` needs OUTPUT/INPUT, not `{text}`"));
        };
        own.gain.push((text.trim().to_owned(), place(output)?, place(input)?));
    }
    if own.waves.is_some() && own.show.is_empty() {
        return refuse("`--waves` needs `--show`, which names the variables");
    }
    if arguments.has("--points") && own.waves.is_none() {
        return refuse("`--points` has a meaning only with `--waves`");
    }
    Ok(own)
}

/// A wave such as `u = 2 + 0.1 at 1 GHz, 90 deg`.
fn drive(text: &str) -> Outcome<SteadyDrive> {
    let read = || -> Option<SteadyDrive> {
        let (input, wave) = text.split_once('=')?;
        let (size, rest) = wave.split_once(" at ")?;
        let (frequency, phase) = rest.split_once(',').unwrap_or((rest, "0"));
        // The first number can have an exponent such as `1e+3`.
        let (mean, amplitude) = size.split_once(" + ").unwrap_or(("0", size));
        Some(SteadyDrive {
            input: input.trim().to_owned(),
            amplitude: amplitude.trim().parse().ok()?,
            frequency: hertz(frequency).ok()?,
            phase: rustscape::session::quantity(phase, "rad").ok()?,
            mean: mean.trim().parse().ok()?,
        })
    };
    match read() {
        Some(own) => Ok(own),
        None => {
            refuse(format!("`{text}` is not like `u = 0.1 at 1 GHz` or `u = 2 + 0.1 at 1 GHz`"))
        }
    }
}

fn request(arguments: &Arguments) -> Outcome<SteadyRequest> {
    let tones = arguments.texts("--tone")?;
    let tones = tones.into_iter().map(hertz).collect::<Result<Vec<_>, _>>()?;
    if !(1..=2).contains(&tones.len()) {
        return refuse("name one `--tone` or two, as in `--tone \"1 GHz\"`");
    }
    let mut own = SteadyRequest::new(&tones);
    if let Some(text) = arguments.text("--harmonics")? {
        for part in text.split(',') {
            match part.trim().parse() {
                Ok(count) => own.harmonics.push(count),
                Err(_) => {
                    return refuse(format!("`--harmonics` needs whole numbers, not `{text}`"));
                }
            }
        }
    }
    own.order = count(arguments, "--order")?;
    own.oscillation = arguments.text("--oscillation")?.map(str::to_owned);
    own.drives = arguments.texts("--drive")?.into_iter().map(drive).collect::<Outcome<Vec<_>>>()?;
    own.tolerance = quantity::number(arguments, "--tolerance")?.unwrap_or(own.tolerance);
    own.iterations = count(arguments, "--iterations")?.unwrap_or(own.iterations);
    Ok(own)
}

/// The model as a simulation. `None` if it has mistakes, which are told already.
fn simulation(arguments: &Arguments, options: &Options) -> Outcome<Option<Simulation>> {
    let told = |found: Found<Simulation>| match found {
        Ok(run) => Some(run),
        Err(error) => {
            fail(&error);
            None
        }
    };
    let Some(path) = arguments.free.first() else {
        return refuse("name a model file or a directory");
    };
    if files::is_digital(path.as_ref()) {
        return refuse("a program in digital Verilog has no equations that repeat");
    }
    if Netlist::is_netlist(path) {
        if arguments.free.len() > 1 {
            return refuse("a netlist has no components to choose from");
        }
        if !std::path::Path::new(path).exists() {
            return refuse(format!("there is no file `{}`", path.to_string_lossy()));
        }
        let own = NetlistOptions {
            dialect: check::dialect(arguments)?,
            libraries: arguments.texts("--library")?.into_iter().map(PathBuf::from).collect(),
            parameters: overrides(arguments)?,
        };
        let run = Netlist::open(path, &own).and_then(|netlist| {
            tell(&netlist.warnings());
            // Any analysis has the same circuit; that over time has its sources too.
            let over_time = |own: &&NetlistAnalysis| own.name() == "tran";
            let analysis = netlist.analyses().iter().find(over_time).cloned();
            let analysis = analysis.unwrap_or(NetlistAnalysis::OperatingPoint);
            netlist.model(&analysis)?.compile(&CompileOptions::default())?.simulate(options)
        });
        return Ok(told(run));
    }
    if files::is_mixed(path.as_ref()) {
        let overrides = overrides(arguments)?;
        let given: Vec<(&str, &str)> = overrides.iter().map(|(n, v)| (&**n, &**v)).collect();
        let module = arguments.free.get(1).map(|own| own.to_string_lossy());
        let project = check::project(arguments, &[PathBuf::from(path)])?;
        let mixed = project.mixed(module.as_deref(), &given, &MixedOptions::default());
        return Ok(told(mixed.and_then(|own| own.without_digital(options))));
    }
    let Some(model) = model(arguments)? else { return Ok(None) };
    let compiled = model.compile(&CompileOptions::default());
    Ok(told(compiled.and_then(|own| own.simulate(options))))
}

fn work(arguments: &Arguments) -> Outcome<Verdict> {
    let shown = format(arguments.text("--format")?)?;
    let output = arguments.raw("--output").map(|own| to_file(own.as_ref())).transpose()?;
    let (request, wishes) = (request(arguments)?, wishes(arguments)?);
    let mut options = Options::default();
    options.rtol = quantity::number(arguments, "--rtol")?.unwrap_or(options.rtol);
    options.atol = quantity::number(arguments, "--atol")?.unwrap_or(options.atol);
    if let Some(periods) = wishes.follow {
        let slowest = request.tones.iter().copied().fold(f64::INFINITY, f64::min);
        options.stop = f64::from(periods.max(1)) / slowest;
    }
    let Some(run) = simulation(arguments, &options)? else { return Ok(Verdict::Bad) };
    let found = run.steady_state(&request).and_then(|state| {
        let answer = answer(&run, &state, &wishes)?;
        Ok((state, answer))
    });
    let (state, answer) = match found {
        Ok(found) => found,
        Err(error) => return Ok(fail(&error)),
    };
    tell(&state.warnings());
    if let (Some(path), Some(text)) = (&wishes.waves, &answer.waves) {
        write(path, text)?;
    }
    let of = |format: AnswerFormat| match format {
        AnswerFormat::Csv => csv(&answer),
        AnswerFormat::Json => json(&state, &answer),
        _ => text(&state, &answer),
    };
    match output {
        Some((path, format)) => write(&path, &of(format))?,
        None => print(&of(shown))?,
    }
    if wishes.show.is_empty() && wishes.power.is_empty() && wishes.gain.is_empty() {
        complain("note: `--show`, `--power` and `--gain` name what to show of the state");
    }
    Ok(Verdict::Good)
}

fn write(path: &std::path::Path, text: &str) -> Outcome<()> {
    std::fs::write(path, text)
        .or_else(|problem| refuse(format!("cannot write `{}`: {problem}", path.display())))
}

fn answer(run: &Simulation, state: &SteadyState, wishes: &Wishes) -> Found<Answer> {
    let mut spectra = Vec::new();
    for name in &wishes.show {
        spectra.push((name.clone(), state.unit(name)?, state.spectrum(name, None)?));
    }
    let mut powers = Vec::new();
    for (across, through) in &wishes.power {
        powers.push((format!("{across},{through}"), state.power(across, through)?));
    }
    let mut gains = Vec::new();
    for (text, output, input) in &wishes.gain {
        let own = state.gain((&output.0, output.1), (&input.0, input.1))?;
        gains.push((text.clone(), own.re, own.im));
    }
    let waves = match wishes.waves {
        Some(_) => {
            let (mut titles, mut table) = (vec!["time [s]".to_owned()], Vec::new());
            for (name, unit, _) in &spectra {
                let (times, values) = state.waveform(name, wishes.points, None)?;
                if table.is_empty() {
                    table.push(times);
                }
                titles.push(format!("{name} [{unit}]"));
                table.push(values);
            }
            Some(crate::networks::rows(&titles, &table))
        }
        None => None,
    };
    let followed = wishes.follow.map(|own| run.follow_steady(state, own)).transpose()?;
    Ok(Answer { spectra, powers, gains, waves, followed })
}

/// The name of a product, with one tone or two.
fn product(own: [i32; 2], tones: usize) -> String {
    if tones == 1 { own[0].to_string() } else { format!("{},{}", own[0], own[1]) }
}

/// A frequency for people.
fn shown(own: f64) -> String {
    let (unit, factor) = scale(own);
    format!("{} {unit}", trimmed(own / factor))
}

fn text(state: &SteadyState, answer: &Answer) -> String {
    let tones = state.tones();
    let mut text = String::new();
    let names: Vec<String> = tones.iter().map(|own| shown(*own)).collect();
    let count = state.products().len();
    let _ = writeln!(text, "repeats with {}, {count} frequencies kept", names.join(" and "));
    for (name, unit, lines) in &answer.spectra {
        let size = |own: &SteadyLine| own.amplitude.re.hypot(own.amplitude.im);
        let largest = lines.iter().map(size).fold(0.0, f64::max);
        // Of a variable that is always zero, its mean says so.
        let is_shown = |own: &&SteadyLine| {
            size(own) > 1e-6 * largest || (largest == 0.0 && own.product == [0, 0])
        };
        let kept: Vec<&SteadyLine> = lines.iter().filter(is_shown).collect();
        let _ = writeln!(text, "\n{name}");
        let titles =
            ["product", "frequency", &format!("peak in {unit}"), "phase in deg"].map(str::to_owned);
        let phase = |own: &SteadyLine| {
            if own.product == [0, 0] {
                return String::new();
            }
            // Not `-0.00`.
            let own = own.amplitude.im.atan2(own.amplitude.re).to_degrees();
            format!("{:.2}", (own * 100.0).round() / 100.0 + 0.0)
        };
        let peak = |own: &SteadyLine| {
            let own = if own.product == [0, 0] { own.amplitude.re } else { size(own) };
            // Not `-0`.
            format!("{:.6e}", own + 0.0)
        };
        let table = [
            kept.iter().map(|own| product(own.product, tones.len())).collect(),
            kept.iter().map(|own| shown(own.frequency)).collect(),
            kept.iter().map(|own| peak(own)).collect(),
            kept.iter().map(|own| phase(own)).collect(),
        ];
        text += &aligned(&titles, &table);
    }
    for (name, lines) in &answer.powers {
        let largest = lines.iter().map(|own| own.power.abs()).fold(0.0, f64::max);
        let is_shown = |own: &&SteadyPower| {
            own.power.abs() > 1e-12 * largest || (largest == 0.0 && own.product == [0, 0])
        };
        let kept: Vec<&SteadyPower> = lines.iter().filter(is_shown).collect();
        let _ = writeln!(text, "\npower of {name}");
        let titles = ["product", "frequency", "power in W", "in dBm"].map(str::to_owned);
        let dbm = |own: f64| {
            if own > 0.0 { format!("{:.3}", decibels(own / 1e-3)) } else { "-".to_owned() }
        };
        let table = [
            kept.iter().map(|own| product(own.product, tones.len())).collect(),
            kept.iter().map(|own| shown(own.frequency)).collect(),
            kept.iter().map(|own| format!("{:.6e}", own.power)).collect(),
            kept.iter().map(|own| dbm(own.power)).collect(),
        ];
        text += &aligned(&titles, &table);
    }
    if !answer.gains.is_empty() {
        text += "\n";
    }
    for (name, re, im) in &answer.gains {
        let size = re.hypot(*im);
        let angle = im.atan2(*re).to_degrees();
        let _ =
            writeln!(text, "gain {name}: {size:.6}, {:.3} dB, {angle:.2} deg", 20.0 * size.log10());
    }
    let own = state.accuracy();
    let error = match own.residual {
        0.0 => "below the tolerance".to_owned(),
        error => format!("{error:.1e}"),
    };
    let _ = writeln!(
        text,
        "\nhighest harmonics: {:.1e} of the largest; error of the equations: {error}",
        own.highest.value
    );
    if let Some(own) = &answer.followed {
        let _ = writeln!(
            text,
            "a run over time moves away by {:.1e} in the first period and {:.1e} in the last",
            own.first.value, own.last.value
        );
    }
    text
}

/// One table with a line for each frequency of each spectrum and power.
fn csv(answer: &Answer) -> String {
    let mut text = "kind,name,a,b,frequency [Hz],re,im\n".to_owned();
    // Names can have commas, as `x(1,2)`.
    let quoted = |own: &str| format!("\"{}\"", own.replace('"', "\"\""));
    for (name, unit, lines) in &answer.spectra {
        for own in lines {
            let ([a, b], x) = (own.product, own.amplitude);
            let name = quoted(&format!("{name} [{unit}]"));
            let _ = writeln!(
                text,
                "amplitude,{name},{a},{b},{:?},{:?},{:?}",
                own.frequency, x.re, x.im
            );
        }
    }
    for (name, lines) in &answer.powers {
        for own in lines {
            let [a, b] = own.product;
            let name = quoted(&format!("{name} [W]"));
            let _ = writeln!(text, "power,{name},{a},{b},{:?},{:?},", own.frequency, own.power);
        }
    }
    for (name, re, im) in &answer.gains {
        let _ = writeln!(text, "gain,{},,,,{re:?},{im:?}", quoted(name));
    }
    text
}

fn json(state: &SteadyState, answer: &Answer) -> String {
    let share = |own: &SteadyShare| json!({ "value": number(own.value), "variable": own.variable });
    let mut spectra = Map::new();
    for (name, unit, lines) in &answer.spectra {
        let one = |own: &SteadyLine| {
            json!({
                "product": own.product,
                "frequency": own.frequency,
                "amplitude": [own.amplitude.re, own.amplitude.im],
            })
        };
        let lines: Vec<Value> = lines.iter().map(one).collect();
        spectra.insert(name.clone(), json!({ "unit": unit, "lines": lines }));
    }
    let mut powers = Map::new();
    for (name, lines) in &answer.powers {
        let one = |own: &SteadyPower| json!({ "product": own.product, "frequency": own.frequency, "power": own.power });
        powers.insert(name.clone(), lines.iter().map(one).collect());
    }
    let gains: Map<String, Value> =
        answer.gains.iter().map(|(name, re, im)| (name.clone(), json!([re, im]))).collect();
    let own = state.accuracy();
    let all = json!({
        "version": 1,
        "tones": state.tones(),
        "products": state.products().iter().map(|own| own.0).collect::<Vec<_>>(),
        "spectra": spectra,
        "powers": powers,
        "gains": gains,
        "accuracy": {
            "omitted": own.omitted.as_ref().map(share),
            "truncation": own.truncation.as_ref().map(share),
            "aliasing": own.aliasing.as_ref().map(share),
            "highest": share(&own.highest),
            "residual": own.residual,
        },
        "followed": answer.followed.as_ref().map(|own| {
            json!({ "first": share(&own.first), "last": share(&own.last) })
        }),
        "warnings": state.warnings().iter().map(machine_readable).collect::<Vec<_>>(),
    });
    format!("{all:#}\n")
}
