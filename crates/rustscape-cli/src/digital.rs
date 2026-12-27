//! `rustscape run` with a program in digital Verilog.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use rustscape::digital::wave::{Format, Writer};
use rustscape::digital::{Engine, Moment, Status};
use rustscape::results::Selection;
use rustscape::session::Error;

use crate::arguments::Arguments;
use crate::quantity::time;
use crate::report::{complain, print};
use crate::run::{fail, overrides, tell};
use crate::{Outcome, Verdict, check, refuse, watch};

/// Options that are about equations.
const OTHERS: [&str; 30] = [
    "--interval",
    "--events",
    "--si",
    "--energy",
    "--summary",
    "--rtol",
    "--atol",
    "--method",
    "--max-step",
    "--conserve-impulses",
    "--discipline",
    "--unit",
    "--unit-kind",
    "--unit-step",
    "--isolate",
    "--unit-timeout",
    "--connect-rules",
    "--discipline-resolution",
    "--converters",
    "--waves",
    "--digital",
    "--link",
    "--phasor",
    "--rotating",
    "--view",
    "--plot",
    "--fault",
    "--threads",
    "--split",
    "--places",
];

/// The name of the file if the program does not choose one.
const USUAL: &str = "dump.vcd";

pub fn work(arguments: &Arguments, path: &OsStr, module: Option<&str>) -> Outcome<Verdict> {
    watch::none(arguments, "a program in digital Verilog")?;
    if let Some(name) = OTHERS.iter().find(|name| arguments.has(name)) {
        return refuse(format!("`{name}` has no meaning for a program in digital Verilog"));
    }
    let overrides = overrides(arguments)?;
    let stop = time(arguments, "--stop")?;
    let output = output(arguments)?;
    let project = check::project(arguments, &[PathBuf::from(path)])?;
    let given: Vec<(&str, &str)> = overrides.iter().map(|(n, v)| (&**n, &**v)).collect();
    let model = match project.digital(module, &given) {
        Ok(model) => model,
        Err(error) => return Ok(fail(&error)),
    };
    tell(model.warnings());
    let mut engine = match model.engine() {
        Ok(engine) => engine,
        Err(error) => return Ok(fail(&error)),
    };
    let stop = stop.map(|stop| ticks(stop, engine.program().tick)).transpose()?;
    let mut waves = Waves::new();
    if let Some((path, format)) = output {
        engine.record(&chosen(arguments, &engine)?);
        waves.open(path, format, &engine)?;
    }
    let end = run(&mut engine, stop, &mut waves)?;
    // Also after an error, up to which the file is complete.
    let last = match (stop, &end) {
        (Some(stop), Ok(Status::Reached | Status::Idle)) => stop,
        _ => engine.time(),
    };
    waves.finish(last)?;
    match end {
        Ok(_) => Ok(Verdict::Good),
        Err(error) => Ok(fail(&model.explain(error))),
    }
}

/// Runs to the end, or until it fails.
fn run(
    engine: &mut Engine,
    stop: Option<u64>,
    waves: &mut Waves,
) -> Outcome<Result<Status, rustscape::Diagnostic>> {
    loop {
        let within = |time| stop.is_none_or(|stop| time <= stop);
        let result = match engine.next_time() {
            Some(time) if within(time) => engine.step(),
            Some(_) => return Ok(Ok(Status::Reached)),
            None => return Ok(Ok(Status::Idle)),
        };
        let text: String = engine.take_messages().into_iter().map(|(_, text)| text).collect();
        if !text.is_empty() {
            print(&text)?;
        }
        let moments = engine.take_moments();
        waves.follow(engine, &moments)?;
        match result {
            Ok(Status::Reached | Status::Idle) => {}
            other => return Ok(other),
        }
    }
}

/// The file with waveforms, if there is one.
pub struct Waves {
    writer: Option<Writer>,
    path: PathBuf,
    /// The program has named a file that it must not write.
    refused: bool,
}

impl Waves {
    pub const fn new() -> Self {
        Self { writer: None, path: PathBuf::new(), refused: false }
    }

    pub fn open(&mut self, path: PathBuf, format: Format, engine: &Engine) -> Outcome<()> {
        self.path = path;
        self.writer = Some(self.good(Writer::create(&self.path, format, engine))?);
        Ok(())
    }

    fn good<T>(&self, result: std::io::Result<T>) -> Outcome<T> {
        result
            .or_else(|problem| refuse(format!("cannot write `{}`: {problem}", self.path.display())))
    }

    /// Writes what was recorded, to the file that the program wants if there is
    /// no other.
    pub fn follow(&mut self, engine: &Engine, moments: &[Moment]) -> Outcome<()> {
        if self.writer.is_none() && engine.is_recording() && !self.refused {
            let name = engine.dump().file.clone().unwrap_or_else(|| USUAL.to_owned());
            if let Some(format) = permitted(&name) {
                self.open(PathBuf::from(name), format, engine)?;
            } else {
                self.refused = true;
                complain(&format!(
                    "warning: `$dumpfile` names `{name}`, which is not written: it must end \
                     in `.vcd` or `.fst` and be in the current directory or below; \
                     `--output` can name any file"
                ));
            }
        }
        let Some(mut writer) = self.writer.take() else { return Ok(()) };
        self.good(writer.write(moments))?;
        self.writer = Some(writer);
        Ok(())
    }

    pub fn finish(&mut self, time: u64) -> Outcome<()> {
        let Some(writer) = self.writer.take() else { return Ok(()) };
        self.good(writer.finish(time))
    }
}

/// The format of a file that the program itself may write. Programs come from
/// others, so they get no say about files elsewhere.
fn permitted(name: &str) -> Option<Format> {
    let path = Path::new(name);
    let inside =
        path.components().all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
    Format::of(path).filter(|_| inside)
}

fn output(arguments: &Arguments) -> Outcome<Option<(PathBuf, Format)>> {
    let Some(output) = arguments.raw("--output") else {
        for name in ["--record", "--without"] {
            if arguments.has(name) {
                return refuse(format!("`{name}` needs `--output` with digital Verilog"));
            }
        }
        return Ok(None);
    };
    let path = PathBuf::from(output);
    match Format::of(&path) {
        Some(format) => Ok(Some((path, format))),
        None => refuse(format!(
            "`{}` must end in `.vcd` or `.fst`, the formats for waveforms",
            path.display()
        )),
    }
}

/// The nets and variables to record.
fn chosen(arguments: &Arguments, engine: &Engine) -> Outcome<Vec<u32>> {
    let wanted = arguments.texts("--record")?;
    let wanted = if wanted.is_empty() { vec!["**"] } else { wanted };
    let selection = Selection::new(&wanted).without(&arguments.texts("--without")?);
    let paths = paths(engine);
    let names: Vec<&str> = paths.iter().map(String::as_str).collect();
    if !names.is_empty() {
        selection.choose(&names).map_err(Error::from)?;
    }
    Ok((0..).zip(&names).filter(|(_, name)| selection.contains(name)).map(|(n, _)| n).collect())
}

/// The paths of all nets and variables.
pub fn paths(engine: &Engine) -> Vec<String> {
    let count = engine.program().items.len();
    (0..).take(count).filter_map(|item| engine.path(item)).collect()
}

/// A time in seconds as a number of ticks, to the nearest one.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "the range is checked before"
)]
pub fn ticks(seconds: f64, tick: i32) -> Outcome<u64> {
    // Both factors are exact, unlike a negative power of ten.
    let count = (seconds * 10_f64.powi(-tick)).round();
    if count >= 2_f64.powi(63) {
        return refuse("`--stop` is too long for the time precision of the program");
    }
    Ok(count as u64)
}
