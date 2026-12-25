//! Compares a compiled model with the same one in Verilog-A, each in the same
//! circuits: between sources without resistance, and in an amplifier that is
//! given a pulse and a small signal.

use std::path::Path;

use rustscape_analysis::{Analysis, Complex, noise, small_signal_point, stimulated};
use rustscape_osdi::Devices;
use rustscape_solve::{Sampling, Start};

use super::{Circuit, good, prepared, project_with, settings};

/// A device in its circuits.
pub struct Bench {
    /// The compiled one and the one in Verilog-A, with parameters.
    pub devices: [String; 2],
    /// The names of the nodes that get a voltage, and which: the first two are
    /// swept from the first value to the last in some steps.
    pub sources: Vec<(&'static str, f64, f64, u32)>,
    /// Errors of currents below this one, in ampere, are relative to it.
    pub least: f64,
    /// The node that is grounded, if any, and all that are grounded in the amplifier.
    pub ground: Option<&'static str>,
    pub grounded: &'static [&'static str],
    /// The nodes at the input and the output of the amplifier.
    pub input: &'static str,
    pub output: &'static str,
    pub supply: f64,
    /// The pulse.
    pub levels: [f64; 2],
    pub resistance: [f64; 2],
    pub load: f64,
    pub span: f64,
    pub frequencies: [f64; 2],
}

/// The largest relative errors: of the currents in a sweep, of the response to
/// small signals, of the noise and in time, for the voltages of the resistors.
#[derive(Debug)]
pub struct Errors {
    pub sweep: f64,
    pub response: f64,
    pub noise: f64,
    pub time: f64,
}

/// What was measured of one device.
pub struct Measured {
    sweep: Vec<f64>,
    response: Vec<Complex>,
    noise: Vec<f64>,
    time: [Vec<f64>; 2],
}

impl Bench {
    fn circuit(
        &self,
        devices: &Devices,
        modules: Option<&Path>,
        text: &str,
        open: &[&str],
    ) -> Circuit {
        let model = project_with(devices, text, modules).model("bench", &[]);
        prepared(good(model), devices, open)
    }

    fn direct(&self, device: &str) -> String {
        let mut parts = format!("x = {device}; g = ground;");
        let mut lines = self.ground.map_or(String::new(), |name| format!("x.{name}, g.V;"));
        for (name, value, ..) in &self.sources {
            parts += &format!("s{name} = source({value:e});");
            lines += &format!("s{name}.p, x.{name}; s{name}.n, g.V;");
        }
        super::scape(&parts, &lines)
    }

    fn amplifier(&self, device: &str) -> String {
        let [low, high] = self.levels;
        let span = self.span;
        let parts = format!(
            "x = {device}; g = ground; s = drive(low = {low:e}, high = {high:e}, delay = {:e}, \
             width = {:e}, slope = {:e}); t = source({:e}); r1 = resistor({:e}); \
             r2 = resistor({:e}); c = capacitor({:e});",
            span / 20.0,
            span / 2.0,
            span / 100.0,
            self.supply,
            self.resistance[0],
            self.resistance[1],
            self.load,
        );
        let mut lines = format!(
            "s.p, r1.p; r1.n, x.{}; s.n, g.V; t.p, r2.p; r2.n, x.{}; t.n, g.V; \
             c.p, r2.n; c.n, g.V;",
            self.input, self.output
        );
        for name in self.grounded {
            lines += &format!("x.{name}, g.V;");
        }
        super::scape(&parts, &lines)
    }

    /// The currents of all sources over the sweep.
    fn sweep(&self, circuit: &Circuit) -> Vec<f64> {
        let points = |k: usize| -> Vec<f64> {
            let (_, first, last, steps) = self.sources[k];
            let part = |step: u32| f64::from(step) / f64::from(steps.max(1));
            (0..=steps).map(|step| first + part(step) * (last - first)).collect()
        };
        let name = |k: usize| format!("s{}.v0", self.sources[k].0);
        let mut found = Vec::new();
        for second in points(1) {
            for first in points(0) {
                let experiment = circuit.experiment().from_start(Start::Steady);
                let experiment = experiment.with(&name(0), first).with(&name(1), second);
                let run = good(small_signal_point(&experiment, Analysis::OperatingPoint)).run;
                let read = |(name, ..): &(&str, f64, f64, u32)| run.value(&format!("s{name}.i"));
                found.extend(self.sources.iter().map(|source| read(source).unwrap()));
            }
        }
        found
    }

    fn response(&self, circuit: &Circuit) -> Vec<Complex> {
        let experiment = circuit.experiment().from_start(Start::Steady);
        let run = good(small_signal_point(&experiment, Analysis::Frequency)).run;
        let found = good(stimulated(&run, "ac", &["r1.v", "r2.v"], &self.band(30)));
        found.into_iter().flatten().collect()
    }

    fn band(&self, count: u32) -> Vec<f64> {
        let [from, to] = self.frequencies;
        let part = |k: u32| f64::from(k) / f64::from(count - 1);
        (0..count).map(|k| from * (to / from).powf(part(k))).collect()
    }

    fn noise(&self, circuit: &Circuit) -> Vec<f64> {
        let experiment = circuit.experiment().from_start(Start::Steady);
        let run = good(small_signal_point(&experiment, Analysis::Noise)).run;
        good(noise(&run, "r2.v", None, &self.band(10))).density()
    }

    fn time(&self, circuit: &Circuit) -> [Vec<f64>; 2] {
        let mut settings = settings();
        settings.relative_tolerance = 1e-7;
        let mut run = circuit.run_with(settings);
        good(run.record(&["r1.v", "r2.v"], Sampling::Every(self.span / 300.0)));
        good(run.start(&Start::Steady));
        good(run.advance(self.span));
        let trace = run.trace();
        [trace.values[0].clone(), trace.values[1].clone()]
    }

    /// All analyses of a device, either a compiled one or one from a file in
    /// Verilog-A.
    pub fn measure(&self, devices: &Devices, modules: Option<&Path>, device: &str) -> Measured {
        let open = [0, 1].map(|k| format!("s{}.v0", self.sources[k].0));
        let open = open.each_ref().map(String::as_str);
        let direct = self.circuit(devices, modules, &self.direct(device), &open);
        assert_eq!(direct.parts.is_empty(), modules.is_some());
        let amplifier = self.circuit(devices, modules, &self.amplifier(device), &[]);
        Measured {
            sweep: self.sweep(&direct),
            response: self.response(&amplifier),
            noise: self.noise(&amplifier),
            time: self.time(&amplifier),
        }
    }

    /// The device in Verilog-A.
    pub fn native(&self, modules: &Path) -> Measured {
        self.measure(&Devices::default(), Some(modules), &self.devices[1])
    }

    /// Compares the compiled device with the other one.
    pub fn compare(&self, devices: &Devices, native: &Measured) -> Errors {
        let own = self.measure(devices, None, &self.devices[0]);
        let currents = own.sweep.iter().zip(&native.sweep);
        let sweep = currents.map(|(a, b)| (a - b).abs() / b.abs().max(self.least));
        let response = own.response.iter().zip(&native.response);
        let response = response.map(|(a, b)| (*a - *b).abs() / b.abs());
        let noise = own.noise.iter().zip(&native.noise);
        let noise = noise.map(|(a, b)| (a - b).abs() / b.max(f64::MIN_POSITIVE));
        let time = own.time.iter().zip(&native.time).flat_map(|(own, native)| {
            let most = native.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            let range = most - native.iter().copied().fold(f64::INFINITY, f64::min);
            assert!(own.len() == native.len() && range > 0.1);
            own.iter().zip(native).map(move |(a, b)| (a - b).abs() / range)
        });
        Errors {
            sweep: worst(sweep),
            response: worst(response),
            noise: worst(noise),
            time: worst(time),
        }
    }
}

fn worst(list: impl Iterator<Item = f64>) -> f64 {
    list.reduce(|worst, own| if own.is_nan() { own } else { worst.max(own) }).unwrap()
}
