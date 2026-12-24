//! Compares compact models with ngspice, which is not part of this project.
//!
//! These tests are ignored in ordinary runs, since they need programs and
//! models that are not stored here. `just validate` fetches them and runs the
//! tests. Three environment variables say where they are: `NGSPICE` and
//! `OPENVAF`, both programs, and `COMPACT_MODELS`, a directory.
//!
//! `OpenVAF` is only ever started as a program: it translates a model into a
//! library that ngspice loads.
#![allow(clippy::unwrap_used, clippy::print_stdout)]

use std::env;
use std::fmt::Write as _;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant};

use rustscape_analysis::{Analysis, Complex, Experiment, small_signal_point, stimulated};
use rustscape_compile::{CompiledModel, Options, compile};
use rustscape_ir::{Diagnostic, Model};
use rustscape_lang::model::Project as Scape;
use rustscape_solve::{Sampling, Settings, Simulator, Start};
use rustscape_vams::{Modules, Project};

/// The largest error that is allowed.
const LIMIT: f64 = 1e-3;

/// Currents below this one in ampere do not count more than it does.
const LEAST_CURRENT: f64 = 1e-12;

/// How long another program may run.
const PATIENCE: Duration = Duration::from_secs(120);

/// Values of a source in the order of a sweep: name, first, last, step.
type Sweep = (&'static str, f64, f64, f64);

/// How ngspice gets the model.
enum Origin {
    /// ngspice has its own.
    Own,
    /// The same source text, translated by `OpenVAF`.
    Translated,
}

/// A device in two circuits: between sources without resistance, whose
/// voltages are swept, and in an amplifier that is given a pulse and a small
/// signal.
struct Bench {
    name: &'static str,
    source: PathBuf,
    /// Module and parameters in Verilog-A.
    device: &'static str,
    /// Device lines of ngspice begin with this letter.
    letter: char,
    /// The model line of ngspice, without `.model`.
    card: &'static str,
    /// What follows the name of the model in a device line.
    size: &'static str,
    origin: Origin,
    /// The nodes of the device beside swept sources, in its order.
    direct: &'static [&'static str],
    sweeps: [Sweep; 2],
    /// Sources that keep their voltage in the sweep.
    fixed: &'static [(&'static str, f64)],
    /// Sources whose currents are compared.
    currents: &'static [&'static str],
    /// The nodes of the device in the amplifier: `x` is behind the resistance
    /// at the input and `y` at the one of the supply.
    amplifier: &'static [&'static str],
    supply: f64,
    input: [f64; 2],
    resistance: [f64; 2],
    load: f64,
    /// The time that the amplifier needs in seconds.
    span: f64,
    frequencies: [f64; 2],
}

/// Largest errors and what they belong to.
struct Errors {
    count: usize,
    largest: f64,
    place: String,
}

impl Errors {
    fn new() -> Self {
        Self { count: 0, largest: 0.0, place: String::new() }
    }

    fn add(&mut self, error: f64, place: impl FnOnce() -> String) {
        self.count += 1;
        // A value that is no number is the worst.
        if error > self.largest || error.is_nan() {
            self.largest = if error.is_nan() { f64::INFINITY } else { error };
            self.place = place();
        }
    }
}

fn wanted(name: &str) -> PathBuf {
    let value =
        env::var_os(name).unwrap_or_else(|| panic!("{name} is not set; use `just validate`"));
    PathBuf::from(value)
}

fn own(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ngspice").join(name)
}

fn show(list: &[Diagnostic]) -> String {
    list.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n")
}

fn good<T>(result: Result<T, Vec<Diagnostic>>) -> T {
    result.unwrap_or_else(|list| panic!("{}", show(&list)))
}

/// Runs a program in a directory, where its output goes too, and gives that. A
/// program that does not end by itself is stopped.
fn run(command: &mut Command, directory: &Path) -> String {
    let log = directory.join("log.txt");
    let file = File::create(&log).unwrap();
    let errors = file.try_clone().unwrap();
    let command = command.current_dir(directory).stdin(Stdio::null()).stdout(file).stderr(errors);
    let mut child = command.spawn().unwrap_or_else(|error| panic!("{command:?}: {error}"));
    let begin = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        if begin.elapsed() > PATIENCE {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("{command:?} took longer than {PATIENCE:?}");
        }
        sleep(Duration::from_millis(20));
    };
    let text = String::from_utf8_lossy(&fs::read(&log).unwrap()).into_owned();
    assert!(status.success(), "{command:?} failed:\n{text}");
    text
}

fn values((_, first, last, step): Sweep) -> Vec<f64> {
    let mut found = Vec::new();
    while let Ok(k) = u32::try_from(found.len()) {
        let value = first + f64::from(k) * step;
        if value > last + step / 2.0 {
            break;
        }
        found.push(value);
    }
    found
}

fn compiled(model: &Model, adjustable: &[String]) -> Arc<CompiledModel> {
    let options = Options { adjustable: adjustable.to_vec(), ..Options::default() };
    Arc::new(good(compile(model, &options)))
}

fn frequency_errors(model: &Arc<CompiledModel>, table: &[Vec<f64>]) -> Errors {
    let experiment =
        Experiment::new(Arc::clone(model)).with_settings(settings()).from_start(Start::Steady);
    let run = good(small_signal_point(&experiment, Analysis::Frequency)).run;
    let frequencies: Vec<f64> = table.iter().map(|row| row[0]).collect();
    let found = good(stimulated(&run, "ac", &["x.V", "y.V"], &frequencies));
    let mut errors = Errors::new();
    for (k, row) in table.iter().enumerate() {
        for (node, found) in found.iter().enumerate() {
            let expected = Complex::new(row[1 + 2 * node], row[2 + 2 * node]);
            let found = found[k];
            errors.add((found - expected).abs() / expected.abs(), || {
                format!("node {node}: {found:?}, not {expected:?} at {:e} Hz", row[0])
            });
        }
    }
    errors
}

impl Bench {
    fn delay(&self) -> f64 {
        self.span / 20.0
    }

    fn edge(&self) -> f64 {
        self.span / 100.0
    }

    fn sources(&self) -> impl Iterator<Item = (&'static str, f64)> {
        let swept = self.sweeps.iter().map(|sweep| (sweep.0, sweep.1));
        swept.chain(self.fixed.iter().copied())
    }

    /// The device between sources of the library, whose voltages can change
    /// without compiling again.
    fn sweeper(&self) -> String {
        let (mut parts, mut lines) = (String::new(), String::new());
        for (name, value) in self.sources() {
            writeln!(
                parts,
                "s{name} = foundation.electrical.sources.dc_voltage(v0 = {{{value:e}, 'V'}});"
            )
            .unwrap();
            writeln!(lines, "connect(s{name}.p, x.{name});\nconnect(s{name}.n, g.V);").unwrap();
        }
        format!(
            "component sweeper\ncomponents\nx = direct;\n\
             g = foundation.electrical.elements.reference;\n{parts}end\n\
             connections\nconnect(x.z, g.V);\n{lines}end\nend\n"
        )
    }

    /// Both circuits in Verilog-A, to be read after the model, whose disciplines
    /// they use.
    fn program(&self) -> String {
        let nodes: Vec<&str> = self.sources().map(|(name, _)| name).collect();
        let nodes = nodes.join(", ");
        let mut text = format!(
            "module direct({nodes}, z);\n\
             inout {nodes}, z; electrical {nodes}, z;\n{} device({});\nendmodule\n",
            self.device,
            self.direct.join(", "),
        );
        let [low, high] = self.input;
        let [first, second] = self.resistance;
        let (delay, edge) = (self.delay(), self.edge());
        write!(
            text,
            "module amplifier;\nelectrical z, s, x, y, t; ground z;\n\
             real level;\n{} device({});\nanalog begin\n\
             @(initial_step) level = {low:e};\n@(timer({delay:e})) level = {high:e};\n\
             @(timer({:e})) level = {low:e};\n\
             V(t, z) <+ {:e};\nI(t, y) <+ V(t, y) / {second:e};\n\
             V(s, z) <+ transition(level, 0, {edge:e}) + ac_stim(\"ac\", 1);\n\
             I(s, x) <+ V(s, x) / {first:e};\nI(y, z) <+ {:e} * ddt(V(y, z));\nend\nendmodule\n",
            self.device,
            self.amplifier.join(", "),
            self.span / 2.0,
            self.supply,
            self.load,
        )
        .unwrap();
        text
    }

    /// Both circuits and the commands for ngspice.
    fn netlist(&self, library: Option<&Path>) -> String {
        let mut text = format!("{}\n.model tested {}\n", self.name, self.card);
        for (name, value) in self.sources() {
            writeln!(text, "V{name} {name} 0 {value:e}").unwrap();
        }
        let line = |name: &str, nodes: &[&str]| {
            let nodes = nodes.join(" ").replace('z', "0");
            format!("{}{name} {nodes} tested {}\n", self.letter, self.size)
        };
        text += &line("direct", self.direct);
        text += &line("amplifier", self.amplifier);
        let ([low, high], [first, second]) = (self.input, self.resistance);
        let (delay, edge, span) = (self.delay(), self.edge(), self.span);
        write!(
            text,
            "Vsupply t 0 {:e}\nR2 t y {second:e}\nR1 s x {first:e}\nC1 y 0 {:e}\n\
             Vinput s 0 DC {low:e} AC 1 PULSE({low:e} {high:e} {delay:e} {edge:e} {edge:e} {:e})\n\
             .options reltol=1e-6 abstol=1e-15 vntol=1e-9 chgtol=1e-16 gmin=1e-12 \
             temp=27 tnom=27\n.control\n",
            self.supply,
            self.load,
            span / 2.0 - delay - edge,
        )
        .unwrap();
        if let Some(library) = library {
            writeln!(text, "pre_osdi {}", library.display()).unwrap();
        }
        let currents: Vec<_> = self.currents.iter().map(|name| format!("i(v{name})")).collect();
        let sweep = |(name, first, last, step): Sweep| format!("V{name} {first} {last} {step}");
        let sweeps = self.sweeps.map(sweep).join(" ");
        let [from, to] = self.frequencies;
        write!(
            text,
            "set numdgt=14\nset wr_singlescale\n\
             dc {sweeps}\nwrdata dc.txt {}\n\
             ac dec 5 {from:e} {to:e}\nwrdata ac.txt v(x) v(y)\n\
             tran {:e} {span:e} 0 {:e}\nwrdata tran.txt v(x) v(y)\nquit\n.endc\n.end\n",
            currents.join(" "),
            span / 1000.0,
            span / 20000.0,
        )
        .unwrap();
        text
    }

    /// Runs ngspice and gives the tables of the three analyses.
    fn reference(&self) -> [Vec<Vec<f64>>; 3] {
        let directory =
            env::temp_dir().join(format!("validate-{}-{}", self.letter, std::process::id()));
        fs::create_dir_all(&directory).unwrap();
        let library = matches!(self.origin, Origin::Translated).then(|| {
            let library = directory.join("model.osdi");
            let mut command = Command::new(wanted("OPENVAF"));
            if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
                // The name that the program finds out itself is unknown to it.
                command.args(["--target", "aarch64-apple-darwin"]);
            }
            run(command.args(["-O", "1", "-o"]).arg(&library).arg(&self.source), &directory);
            library
        });
        fs::write(directory.join("circuit.cir"), self.netlist(library.as_deref())).unwrap();
        let mut command = Command::new(wanted("NGSPICE"));
        let text = run(command.args(["-n", "-b", "circuit.cir"]), &directory);
        let tables = ["dc.txt", "ac.txt", "tran.txt"].map(|name| {
            let table = fs::read_to_string(directory.join(name));
            let table = table.unwrap_or_else(|error| panic!("{name}: {error}\n{text}"));
            let numbers =
                |line: &str| line.split_whitespace().map(|n| n.parse().unwrap()).collect();
            table.lines().map(numbers).collect()
        });
        fs::remove_dir_all(&directory).unwrap();
        tables
    }

    fn project(&self) -> Project {
        Project::new()
            .file(&self.source)
            .source("bench.va", self.program())
            .simulator_value("gmin", 1e-12)
    }

    /// The device between sources whose voltages can change, and their names.
    fn swept(&self) -> (Arc<CompiledModel>, [String; 2]) {
        let names = self.sweeps.map(|sweep| format!("s{}.v0", sweep.0));
        let project = Scape::new().foreign(Modules::new(self.project()));
        let project = project.source("sweeper.scape", self.sweeper());
        (compiled(&good(project.model("sweeper", &[])), &names), names)
    }

    /// The compared currents at the operating point for two voltages.
    fn at(&self, (model, names): &(Arc<CompiledModel>, [String; 2]), bias: [f64; 2]) -> Vec<f64> {
        let experiment = Experiment::new(Arc::clone(model))
            .with_settings(settings())
            .from_start(Start::Steady)
            .with(&names[0], bias[0])
            .with(&names[1], bias[1]);
        let point = small_signal_point(&experiment, Analysis::OperatingPoint);
        let run = point.unwrap_or_else(|list| panic!("{bias:?}: {}", show(&list))).run;
        self.currents.iter().map(|name| run.value(&format!("s{name}.i")).unwrap()).collect()
    }

    fn static_errors(&self, table: &[Vec<f64>]) -> Errors {
        let swept = self.swept();
        let [first, second] = self.sweeps;
        let mut errors = Errors::new();
        let mut rows = table.iter();
        for outer in values(second) {
            for inner in values(first) {
                let row = rows.next().expect("ngspice has as many points");
                assert!((row[0] - inner).abs() < 1e-9, "{} is not {inner}", row[0]);
                let found = self.at(&swept, [inner, outer]);
                for ((name, found), expected) in self.currents.iter().zip(found).zip(&row[1..]) {
                    let error = (found - expected).abs() / expected.abs().max(LEAST_CURRENT);
                    errors.add(error, || {
                        let place = format!("{} = {inner}, {} = {outer}", first.0, second.0);
                        format!("i{name} = {found:e}, not {expected:e} at {place}")
                    });
                }
            }
        }
        assert!(rows.next().is_none(), "ngspice has more points");
        errors
    }

    /// Errors relative to the range of values of each node.
    fn transient_errors(&self, model: &Arc<CompiledModel>, table: &[Vec<f64>]) -> Errors {
        let mut run = good(Simulator::new(Arc::clone(model), settings()));
        good(run.record(&["x.V", "y.V"], Sampling::Every(self.span / 500.0)));
        good(run.start(&Start::Steady));
        good(run.advance(self.span));
        let trace = run.trace();
        let mut errors = Errors::new();
        for (node, found) in trace.values.iter().enumerate() {
            let column = table.iter().map(|row| row[1 + node]);
            let range = column.clone().fold(f64::NEG_INFINITY, f64::max)
                - column.fold(f64::INFINITY, f64::min);
            for (time, found) in trace.times.iter().zip(found) {
                let after = table.partition_point(|row| row[0] < *time).clamp(1, table.len() - 1);
                let (a, b) = (&table[after - 1], &table[after]);
                let part = (time - a[0]) / (b[0] - a[0]);
                let expected = a[1 + node] + part * (b[1 + node] - a[1 + node]);
                errors.add((found - expected).abs() / range, || {
                    format!("node {node}: {found}, not {expected} at {time:e} s, range {range}")
                });
            }
        }
        errors
    }

    /// Compares all three analyses.
    fn compare(&self) {
        let [sweep, response, pulse] = self.reference();
        assert!(response.len() > 10 && pulse.len() > 1000, "ngspice wrote too little");
        let amplifier = compiled(&good(self.project().model("amplifier", &[])), &[]);
        let all = [
            ("dc", self.static_errors(&sweep)),
            ("ac", frequency_errors(&amplifier, &response)),
            ("transient", self.transient_errors(&amplifier, &pulse)),
        ];
        for (analysis, errors) in &all {
            let Errors { count, largest, place } = errors;
            println!(
                "{}, {analysis}: {count} values, largest error {largest:.2e}: {place}",
                self.name
            );
        }
        for (analysis, errors) in all {
            assert!(errors.largest <= LIMIT, "{}, {analysis}: {}", self.name, errors.place);
        }
    }
}

fn settings() -> Settings {
    Settings { relative_tolerance: 1e-6, ..Settings::default() }
}

fn diode() -> Bench {
    Bench {
        name: "diode",
        source: own("diode.va"),
        device: "junction #(.is(2e-14), .n(1.05), .rs(5), .cj0(2p), .vj(0.8), .m(0.4), .tt(5n))",
        letter: 'D',
        card: "D(is=2e-14 n=1.05 rs=5 cjo=2p vj=0.8 m=0.4 tt=5n)",
        size: "",
        origin: Origin::Own,
        direct: &["a", "k"],
        sweeps: [("a", -4.0, 0.9, 0.05), ("k", 0.0, 0.4, 0.2)],
        fixed: &[],
        currents: &["a", "k"],
        amplifier: &["x", "y"],
        supply: 0.0,
        input: [1.5, -2.0],
        resistance: [1e3, 1e3],
        load: 1e-12,
        span: 400e-9,
        frequencies: [1e3, 1e10],
    }
}

fn bipolar() -> Bench {
    Bench {
        name: "bipolar transistor",
        source: own("bipolar.va"),
        device: "bipolar #(.is(1e-15), .bf(120), .br(3), .vaf(60), .var(20), .ikf(20m), .ikr(10m), \
                 .ise(1e-13), .ne(1.8), .isc(1e-13), .nc(1.9), .rb(50), .rc(5), .re(1), .cje(2p), \
                 .vje(0.8), .mje(0.35), .cjc(1p), .vjc(0.7), .mjc(0.4), .tf(100p), .tr(5n))",
        letter: 'Q',
        card: "NPN(is=1e-15 bf=120 br=3 vaf=60 var=20 ikf=20m ikr=10m ise=1e-13 ne=1.8 isc=1e-13 \
               nc=1.9 rb=50 rc=5 re=1 cje=2p vje=0.8 mje=0.35 cjc=1p vjc=0.7 mjc=0.4 tf=100p tr=5n)",
        size: "",
        origin: Origin::Own,
        direct: &["c", "b", "z"],
        sweeps: [("c", 0.0, 5.0, 0.1), ("b", 0.4, 0.9, 0.1)],
        fixed: &[],
        currents: &["c", "b"],
        amplifier: &["y", "x", "z"],
        supply: 5.0,
        input: [0.8, 2.0],
        resistance: [10e3, 1e3],
        load: 1e-12,
        span: 1e-6,
        frequencies: [1e3, 1e10],
    }
}

/// A field-effect transistor.
fn field_effect() -> Bench {
    Bench {
        name: "",
        source: PathBuf::new(),
        device: "",
        letter: 'N',
        card: "",
        size: "",
        origin: Origin::Translated,
        direct: &["d", "g", "z", "b"],
        sweeps: [("d", 0.0, 1.2, 0.1), ("g", 0.0, 1.2, 0.1)],
        fixed: &[("b", -0.2)],
        currents: &["d", "g", "b"],
        amplifier: &["y", "x", "z", "z"],
        supply: 1.2,
        input: [0.6, 1.2],
        resistance: [1e3, 2e3],
        load: 10e-15,
        span: 2e-9,
        frequencies: [1e6, 1e12],
    }
}

fn psp() -> Bench {
    Bench {
        name: "PSP 104",
        source: wanted("COMPACT_MODELS").join("psp/vacode/psp104.va"),
        device: "PSP104VA #(.L(100n), .W(2u))",
        card: "PSP104VA",
        size: "L=100n W=2u",
        ..field_effect()
    }
}

/// ngspice contains the C code of Berkeley, to which the Verilog-A is compared.
fn bsim4() -> Bench {
    Bench {
        name: "BSIM4",
        source: wanted("COMPACT_MODELS").join("bsim4/bsim4.va"),
        device: "bsim4va #(.l(100n), .w(2u), .tnom(27), .vth0(0.4), .k1(0.5), .k2(-0.02), \
                 .rdsw(150), .igcmod(1), .igbmod(1), .capmod(2), .cvchargemod(1))",
        letter: 'M',
        card: "nmos(level=14 version=4.8.2 vth0=0.4 k1=0.5 k2=-0.02 rdsw=150 igcmod=1 igbmod=1 \
               capmod=2 cvchargemod=1)",
        size: "L=100n W=2u",
        origin: Origin::Own,
        ..field_effect()
    }
}

/// The current of the diode of the tests at a voltage behind its resistance.
fn diode_law(v: f64) -> f64 {
    let thermal = 1.05 * 1.380_649e-23 / 1.602_176_634e-19 * 300.15;
    let power = (3.0 * thermal / (v * std::f64::consts::E)).powi(3);
    let own = if v >= -3.0 * thermal { (v / thermal).exp_m1() } else { -1.0 - power };
    2e-14 * own + 1e-12 * v
}

/// The current of the diode behind a resistance, found by halving.
fn diode_current(supply: f64, resistance: f64) -> f64 {
    let (mut low, mut high) = (supply.min(0.0), supply.max(0.0));
    for _ in 0..100 {
        let middle = f64::midpoint(low, high);
        let more = middle + resistance * diode_law(middle) > supply;
        *(if more { &mut high } else { &mut low }) = middle;
    }
    diode_law(low)
}

/// This needs no other program, nor does the next one.
#[test]
fn a_diode_rests_at_every_voltage() {
    let bench = diode();
    let swept = bench.swept();
    for cathode in values(bench.sweeps[1]) {
        for anode in values(bench.sweeps[0]) {
            // The current out of the source at the anode is negative.
            let found = bench.at(&swept, [anode, cathode])[0];
            let expected = -diode_current(anode - cathode, 5.0);
            let within = 1e-5 * expected.abs() + 1e-15;
            let place = format!("{anode} V, {cathode} V");
            assert!((found - expected).abs() <= within, "{place}: {found:e}, not {expected:e}");
        }
    }
}

/// While the diode blocks, the current into its charge can only be known to the
/// last digit of the voltages at its resistance, which is more than the current
/// itself. The run must go on, and end where it began.
#[test]
fn a_diode_switches_off_and_on() {
    let bench = diode();
    let model = compiled(&good(bench.project().model("amplifier", &[])), &[]);
    let mut run = good(Simulator::new(model, settings()));
    good(run.start(&Start::Steady));
    // Two resistances of 1 kOhm and that of the diode.
    for (time, supply) in [(0.0, 1.5), (0.499 * bench.span, -2.0), (bench.span, 1.5)] {
        good(run.advance(time));
        let (found, expected) = (run.value("y.V").unwrap(), 1e3 * diode_current(supply, 2005.0));
        assert!((found - expected).abs() < 1e-5, "{time:e} s: {found}, not {expected}");
    }
}

#[test]
#[ignore = "needs ngspice"]
fn diode_agrees() {
    diode().compare();
}

#[test]
#[ignore = "needs ngspice"]
fn bipolar_transistor_agrees() {
    bipolar().compare();
}

#[test]
#[ignore = "needs ngspice, OpenVAF and the model"]
fn psp_agrees() {
    psp().compare();
}

#[test]
#[ignore = "needs ngspice and the model"]
fn bsim4_agrees() {
    bsim4().compare();
}

/// How long the steps before a simulation of a model may take together, and how
/// many entries the graph of its expressions may have. The time is generous,
/// since other programs may use the computer; the size does not depend on it.
fn stays_small(bench: &Bench, entries: usize) {
    let begin = Instant::now();
    let model = good(bench.project().model("amplifier", &[]));
    let read = begin.elapsed();
    let compiled = compiled(&model, &[]);
    let ready = begin.elapsed();
    good(good(Simulator::new(Arc::clone(&compiled), settings())).start(&Start::Steady));
    let started = begin.elapsed();
    let sizes = (model.graph.len(), compiled.graph().len());
    println!(
        "{}: read in {:.2} s, compiled in {:.2} s, started in {:.2} s; {} equations; graphs of {} \
         and {} entries",
        bench.name,
        read.as_secs_f64(),
        ready.saturating_sub(read).as_secs_f64(),
        started.saturating_sub(ready).as_secs_f64(),
        model.equations.len(),
        sizes.0,
        sizes.1,
    );
    assert!(sizes.0.max(sizes.1) <= entries, "{sizes:?} entries, {entries} allowed");
    assert!(started < Duration::from_secs(60), "ready only after {started:?}");
}

#[test]
#[ignore = "needs the model"]
fn psp_stays_small() {
    stays_small(&psp(), 10_000);
}

#[test]
#[ignore = "needs the model"]
fn bsim4_stays_small() {
    stays_small(&bsim4(), 2_000);
}
