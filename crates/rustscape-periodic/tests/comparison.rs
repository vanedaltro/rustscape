//! Circuits in both engines. `compare/ohmic.txt` holds what the program Ohmic 0.1.0
//! found by itself, with its own reader and its own models of the devices: the operating
//! point, the response to small signals, and the periodic state.

mod common;

use std::collections::BTreeMap;

use common::{found, good, precise, settled};
use rustscape_analysis::{
    Complex, Experiment, linearise, operating_point, small_signal_point, stimulated,
};
use rustscape_compile::{InputDerivative, Options, compile};
use rustscape_ir::Library;
use rustscape_periodic::Request;
use rustscape_spice::{Analysis, Netlist, electrical};

const FOUND: &str = include_str!("compare/ohmic.txt");

/// What Ohmic found for a circuit: by analysis and node, one value for each scale.
fn theirs(circuit: &str) -> BTreeMap<(String, String), Vec<(f64, Complex)>> {
    let mut all: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for line in FOUND.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        let [own, analysis, scale, node, re, im] = parts[..] else { panic!("{line}") };
        if own != circuit {
            continue;
        }
        let node = node.trim_start_matches("v(").trim_end_matches(')');
        let [scale, re, im] = [scale, re, im].map(|own| own.parse().unwrap());
        let key = (analysis.to_owned(), node.to_owned());
        all.entry(key).or_default().push((scale, Complex::new(re, im)));
    }
    all
}

/// The largest difference for each analysis, as a share of the largest value that the
/// node has there. A node that hardly moves does not hide behind a supply.
#[derive(Debug, Default)]
struct Differences {
    op: f64,
    ac: f64,
    /// Between the periodic states.
    states: f64,
    /// Between our periodic state and our run over time.
    time: f64,
}

/// A circuit with the names of its nodes and of the source for small signals.
struct Prepared {
    experiment: Experiment,
    nodes: BTreeMap<String, String>,
    signal: Option<String>,
}

fn prepared(netlist: &Netlist, analysis: &Analysis) -> Prepared {
    let mut library = Library::new();
    let domain = electrical(&mut library);
    let circuit = good(netlist.circuit(&mut library, domain, analysis));
    let model = good(library.flatten(circuit.component));
    // The response needs the rate of a signal that reaches a charge.
    let rates = circuit.signals.iter().map(|(name, ..)| (name.clone(), InputDerivative::Supplied));
    let options = Options { input_derivatives: rates.collect(), ..Options::default() };
    let compiled = good(compile(&model, &options));
    Prepared {
        experiment: Experiment::new(compiled.into()).with_settings(precise()),
        nodes: circuit.nodes,
        signal: circuit.signals.first().map(|own| own.0.clone()),
    }
}

/// The largest difference of a node, as a share of its largest value.
fn share(pairs: &[(Complex, Complex)]) -> f64 {
    assert!(!pairs.is_empty(), "nothing to compare");
    let size = pairs.iter().map(|(_, b)| b.abs()).fold(1e-6, f64::max);
    let differences = pairs.iter().map(|(a, b)| (*a - *b).abs() / size);
    differences.fold(0.0, |all, own| if own.is_nan() { f64::INFINITY } else { own.max(all) })
}

/// Where a circuit comes from: the netlist that Ohmic read too, or for models in
/// Verilog-A a module that has the same sources and parts.
enum Source {
    Netlist(Box<Netlist>),
    Module(String),
}

impl Source {
    fn prepare(&self, analysis: &str) -> Prepared {
        match self {
            Self::Netlist(netlist) => {
                let own = netlist.analyses().iter().find(|own| own.name() == analysis);
                prepared(netlist, own.unwrap_or_else(|| panic!("no {analysis}")))
            }
            Self::Module(text) => {
                let nodes =
                    ["in", "out", "a", "g1", "vdd"].map(|own| (own.into(), format!("{own}.V")));
                Prepared { experiment: common::verilog(text), nodes: nodes.into(), signal: None }
            }
        }
    }
}

fn compare(name: &str, source: &Source, tone: f64, harmonics: u32, settle: f64) -> Differences {
    let theirs = theirs(name);
    let of = |wanted: &str| -> Vec<(&str, &Vec<(f64, Complex)>)> {
        let own = theirs.iter().filter(|((analysis, _), _)| analysis == wanted);
        let own: Vec<_> = own.map(|((_, node), values)| (node.as_str(), values)).collect();
        assert!(own.len() > 1, "Ohmic has no `.{wanted}` of {name}");
        own
    };
    let mut result = Differences::default();

    let own = source.prepare("op");
    let point = good(operating_point(&own.experiment));
    for (node, values) in of("op") {
        let value = common::value(&point.run, &own.nodes[node]);
        result.op = result.op.max(share(&[(Complex::new(value, 0.0), values[0].1)]));
    }

    let own = source.prepare("ac");
    let point = good(small_signal_point(&own.experiment, rustscape_analysis::Analysis::Frequency));
    let nodes = of("ac");
    let outputs: Vec<&str> = nodes.iter().map(|(node, _)| own.nodes[*node].as_str()).collect();
    let frequencies: Vec<f64> = nodes[0].1.iter().map(|own| own.0).collect();
    let responses: Vec<Vec<Complex>> = match &own.signal {
        Some(input) => {
            let linear = good(linearise(&point.run, &[input], &outputs));
            let response = good(linear.frequency_response(&frequencies));
            (0..outputs.len()).map(|k| response.values(k, 0)).collect()
        }
        None => good(stimulated(&point.run, "ac", &outputs, &frequencies)),
    };
    for ((_, values), own) in nodes.iter().zip(responses) {
        let pairs: Vec<_> = own.into_iter().zip(values.iter().map(|own| own.1)).collect();
        assert_eq!(pairs.len(), 3);
        result.ac = result.ac.max(share(&pairs));
    }

    let own = source.prepare("tran");
    let state = found(&own.experiment, &Request::one_tone(tone).with_harmonics(harmonics));
    let amplitude = |name: &str, k: i32| state.amplitude(name, [k, 0]).unwrap();
    let mut names = Vec::new();
    for (node, values) in of("hb") {
        let name = own.nodes[node].as_str();
        let pairs: Vec<_> = (0..).zip(values).map(|(k, own)| (amplitude(name, k), own.1)).collect();
        assert_eq!(pairs.len(), 4);
        result.states = result.states.max(share(&pairs));
        names.push(name);
    }
    let run = settled(&own.experiment, &names, tone, settle, &[0, 1, 2, 3]);
    for (name, values) in names.iter().zip(&run) {
        let pairs: Vec<_> = (0..).zip(values).map(|(k, own)| (amplitude(name, k), *own)).collect();
        result.time = result.time.max(share(&pairs));
    }
    result
}

/// Compares a circuit, whose second line has the tone and the harmonics, and refuses
/// differences above the limits.
fn check(name: &str, text: &str, module: Option<String>, settle: f64, limits: [f64; 4]) {
    let words: Vec<&str> = text.lines().nth(1).unwrap().split_whitespace().collect();
    let (tone, harmonics) = (words[2].parse().unwrap(), words[4].parse().unwrap());
    let source = module.map_or_else(
        || {
            let options = rustscape_spice::Options::default();
            Source::Netlist(good(Netlist::parse("t.cir", text, &options)).into())
        },
        Source::Module,
    );
    let own = compare(name, &source, tone, harmonics, settle);
    println!("{name} {:.1e} {:.1e} {:.1e} {:.1e}", own.op, own.ac, own.states, own.time);
    for (value, limit) in [own.op, own.ac, own.states, own.time].into_iter().zip(limits) {
        assert!(value <= limit, "{name}: {own:?}");
    }
}

/// Limits for the operating point, the response, the periodic state, and a run over time.
/// Ohmic stops its search for an operating point at a relative change of 1e-3, which is
/// what most of the first two are. The last is what harmonics that were left out change.
const USUAL: [f64; 4] = [1e-7, 1e-5, 1e-7, 1e-4];
/// In `.hb`, Ohmic takes another model for the charge of the channel than over time. The
/// difference is gone without `tox`, and grows with the frequency.
const GATE: [f64; 4] = [1e-7, 1e-5, 2e-5, 1e-4];

macro_rules! circuits {
    ($($name:ident $settle:literal $limits:ident;)*) => {$(
        #[test]
        fn $name() {
            let text = include_str!(concat!("compare/", stringify!($name), ".cir"));
            check(stringify!($name), text, None, $settle, $limits);
        }
    )*};
}

circuits! {
    divider 20.0 USUAL;
    resonator 40.0 USUAL;
    coupled_coils 60.0 USUAL;
    controlled_sources 20.0 USUAL;
    rectifier 20.0 USUAL;
    bridge 20.0 USUAL;
    clipper 20.0 USUAL;
    zener 20.0 USUAL;
    varactor 60.0 USUAL;
    common_emitter 200.0 USUAL;
    difference_pair 40.0 USUAL;
    push_pull 20.0 USUAL;
    nmos_amplifier 20.0 GATE;
    cmos_inverter 40.0 USUAL;
    mos_level_3 20.0 USUAL;
    jfet_buffer 20.0 USUAL;
    multiplier 40.0 USUAL;
    colpitts_driven 200.0 USUAL;
}

macro_rules! modules {
    ($($name:ident $settle:literal;)*) => {$(
        #[test]
        fn $name() {
            let text = include_str!(concat!("compare/", stringify!($name), ".cir"));
            let part = include_str!(concat!("compare/", stringify!($name), ".va"));
            let top = include_str!(concat!("compare/", stringify!($name), "_top.va"));
            check(stringify!($name), text, Some(format!("{part}\n{top}")), $settle, USUAL);
        }
    )*};
}

// The same model in Verilog-A, read by each engine.
modules! {
    va_diode 20.0;
    va_cubic 20.0;
    va_transistor 40.0;
}
