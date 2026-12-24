//! Makes units whose behaviour is known. `library.rs` describes them.

use std::fmt::Write as _;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use zip::write::SimpleFileOptions;

/// The compiled library, once for each program.
fn library(target: &Path, source: &Path) -> &'static [u8] {
    static LIBRARY: OnceLock<Vec<u8>> = OnceLock::new();
    LIBRARY.get_or_init(|| {
        let output = target.join(format!("unit-{}", std::process::id()));
        let compiler = std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into());
        let done = Command::new(compiler)
            .args(["--edition=2024", "--crate-type=cdylib", "--crate-name=unit", "-o"])
            .args([&output, source])
            .output()
            .unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
        let contents = std::fs::read(&output).unwrap();
        std::fs::remove_file(&output).unwrap();
        contents
    })
}

/// What a unit of the tests says about itself.
#[derive(Debug, Clone, Copy)]
pub struct Kind {
    pub version: u8,
    pub token: &'static str,
    pub can_save: bool,
    pub once: bool,
}

pub const fn unit(version: u8, token: &'static str) -> Kind {
    Kind { version, token, can_save: true, once: false }
}

/// Number, name, attributes and value at the start.
type Row = (u32, &'static str, &'static str, &'static str, &'static str, &'static str);

const ROWS: [Row; 11] = [
    (1, "u", "Float64", "input", "continuous", "start=\"0\""),
    (2, "x", "Float64", "local", "continuous", "start=\"1\" initial=\"exact\""),
    (3, "v", "Float64", "local", "continuous", "start=\"0\" initial=\"exact\""),
    (4, "der(x)", "Float64", "local", "continuous", "derivative=\"2\""),
    (5, "der(v)", "Float64", "local", "continuous", "derivative=\"3\""),
    (6, "p", "Float64", "parameter", "tunable", "start=\"0.5\""),
    (7, "n", "Int32", "output", "discrete", ""),
    (8, "y", "Float64", "output", "continuous", ""),
    (9, "d", "Int32", "input", "discrete", "start=\"0\""),
    (10, "q", "Float64", "parameter", "fixed", "start=\"9.81\""),
    (11, "steps", "Int32", "output", "discrete", ""),
];

fn flags(kind: Kind) -> String {
    let save = if kind.version == 2 { "canGetAndSetFMUstate" } else { "canGetAndSetFMUState" };
    let once = "canBeInstantiatedOnlyOncePerProcess";
    format!("modelIdentifier=\"unit\" {save}=\"{}\" {once}=\"{}\"", kind.can_save, kind.once)
}

/// The description. The states of `library.rs` have no `exact` value here,
/// because it does not let anyone set them.
pub fn description(kind: Kind) -> String {
    let (flags, token) = (flags(kind), kind.token);
    let mut text = String::new();
    let needed = token == "meter";
    let indicators = u32::from(token == "ball");
    if kind.version == 2 {
        let _ = write!(
            text,
            "<fmiModelDescription fmiVersion=\"2.0\" modelName=\"{token}\" guid=\"{token}\" \
             numberOfEventIndicators=\"{indicators}\">\n\
             <ModelExchange {flags} completedIntegratorStepNotNeeded=\"{}\"/>\n\
             <CoSimulation {flags}/>\n<DefaultExperiment stepSize=\"0.125\"/>\n<ModelVariables>\n",
            !needed
        );
    } else {
        let _ = write!(
            text,
            "<fmiModelDescription fmiVersion=\"3.0\" modelName=\"{token}\" \
             instantiationToken=\"{token}\">\n\
             <ModelExchange {flags} needsCompletedIntegratorStep=\"{needed}\"/>\n\
             <CoSimulation {flags}/>\n<DefaultExperiment stepSize=\"0.125\"/>\n<ModelVariables>\n\
             <Float64 name=\"time\" valueReference=\"0\" causality=\"independent\" \
             variability=\"continuous\"/>\n"
        );
    }
    for (number, name, tag, role, change, more) in ROWS {
        let more = more.replace("start=\"1\" initial=\"exact\"", "initial=\"calculated\"");
        let more = more.replace("start=\"0\" initial=\"exact\"", "initial=\"calculated\"");
        let _ = if kind.version == 2 {
            let (tag, (of, own)) = (
                if tag == "Int32" { "Integer" } else { "Real" },
                if more.starts_with("initial") { (&*more, "") } else { ("", &*more) },
            );
            writeln!(
                text,
                "<ScalarVariable name=\"{name}\" valueReference=\"{number}\" causality=\"{role}\" \
                 variability=\"{change}\" {of}><{tag} {own}/></ScalarVariable>"
            )
        } else {
            writeln!(
                text,
                "<{tag} name=\"{name}\" valueReference=\"{number}\" causality=\"{role}\" \
                 variability=\"{change}\" {more}/>"
            )
        };
    }
    text.push_str("</ModelVariables>\n<ModelStructure>\n");
    if kind.version == 2 {
        text.push_str(
            "<Outputs><Unknown index=\"7\"/><Unknown index=\"8\" dependencies=\"1 2\"/>\
             <Unknown index=\"11\"/></Outputs>\n\
             <Derivatives><Unknown index=\"4\"/><Unknown index=\"5\"/></Derivatives>\n",
        );
    } else {
        text.push_str(
            "<Output valueReference=\"7\"/><Output valueReference=\"8\" dependencies=\"1 2\"/>\
             <Output valueReference=\"11\"/><ContinuousStateDerivative valueReference=\"4\"/>\
             <ContinuousStateDerivative valueReference=\"5\"/>\n",
        );
        if indicators > 0 {
            text.push_str("<EventIndicator valueReference=\"2\"/>\n");
        }
    }
    text + "</ModelStructure>\n</fmiModelDescription>\n"
}

/// A file that is removed at the end of a test.
#[derive(Debug)]
pub struct File(pub PathBuf);

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Writes an archive with a description and the library for this system.
pub fn archive(target: &Path, source: &Path, description: &str) -> File {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    let number = COUNT.fetch_add(1, Ordering::Relaxed);
    let path = target.join(format!("unit_{}_{number}.fmu", std::process::id()));
    let mut writer = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let system = if cfg!(target_os = "macos") { "darwin" } else { std::env::consts::OS };
    let place = format!("binaries/{}-{system}", std::env::consts::ARCH);
    let name = format!("{place}/unit{}", std::env::consts::DLL_SUFFIX);
    for (name, contents) in
        [("modelDescription.xml", description.as_bytes()), (&*name, library(target, source))]
    {
        writer.start_file(name, SimpleFileOptions::default()).unwrap();
        writer.write_all(contents).unwrap();
    }
    writer.finish().unwrap();
    File(path)
}
