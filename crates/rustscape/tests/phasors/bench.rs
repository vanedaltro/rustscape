//! Networks from text that run with and without phasors.

use std::f64::consts::TAU;

use rustscape::session::{
    CompileOptions, CompiledModel, Model, Options, Phasor, Project, Results, Simulation,
};

const IMPORTS: &str = "
import foundation.electrical.elements.*;
import foundation.electrical.sources.*;
import foundation.electrical.sensors.*;
";

/// Small parts of three phases, and a signal.
const PARTS: [(&str, &str); 6] = [
    (
        "step",
        "component step
           parameters
             at = {0.1, 's'};
             before = 0;
             after = 1;
           end
           outputs
             y = {0, 'V'};
           end
           equations
             if time >= at
               y == after*{1, 'V'};
             else
               y == before*{1, 'V'};
             end
           end
         end",
    ),
    (
        "line3",
        // Resistance and inductance in each phase, with coupling.
        "component line3
           parameters
             R = {0.1, 'Ohm'};
             L = {1, 'mH'};
             M = {0, 'mH'};
           end
           nodes
             a = foundation.electrical.three_phase;
             b = foundation.electrical.three_phase;
           end
           variables
             I = {value = {[0, 0, 0], 'A'}, priority = priority.high};
           end
           branches
             I : a.I -> b.I;
           end
           equations
             a.V - b.V == R*I + (L - M)*der(I) + M*sum(der(I));
           end
         end",
    ),
    (
        "breaker3",
        "component breaker3
           parameters
             R = {1, 'mOhm'};
             G = {1e-8, '1/Ohm'};
           end
           inputs
             u = {0, 'V'};
           end
           nodes
             a = foundation.electrical.three_phase;
             b = foundation.electrical.three_phase;
           end
           variables
             I = {[0, 0, 0], 'A'};
           end
           branches
             I : a.I -> b.I;
           end
           equations
             if u > {0.5, 'V'}
               a.V - b.V == R*I;
             else
               I == G*(a.V - b.V);
             end
           end
         end",
    ),
    (
        "fault3",
        // Resistances to the ground that a signal inserts, one for each phase.
        "component fault3
           parameters
             R = {[0.01, 0.01, 0.01], 'Ohm'};
             G = {1e-6, '1/Ohm'};
           end
           inputs
             u = {0, 'V'};
           end
           nodes
             a = foundation.electrical.three_phase;
           end
           variables
             I = {[0, 0, 0], 'A'};
           end
           branches
             I : a.I -> *;
           end
           equations
             if u > {0.5, 'V'}
               a.V == R.*I;
             else
               I == G*a.V;
             end
           end
         end",
    ),
    (
        "shunt3",
        "component shunt3
           parameters
             C = {10, 'uF'};
           end
           nodes
             a = foundation.electrical.three_phase;
           end
           variables
             I = {[0, 0, 0], 'A'};
             V = {value = {[0, 0, 0], 'V'}, priority = priority.high};
           end
           branches
             I : a.I -> *;
           end
           equations
             V == a.V;
             I == C*der(V);
           end
         end",
    ),
    (
        "wattmeter",
        "component wattmeter < foundation.electrical.branch
           outputs
             p_mean = {0, 'W'};
           end
           nodes
             c = foundation.electrical.electrical;
           end
           equations
             v == {0, 'V'};
             p_mean == i*(p.v - c.v);
           end
         end",
    ),
];

/// A model from the sections of its component.
pub fn build(sections: &str, more: &[(&str, &str)]) -> Model {
    let main = format!("{IMPORTS}component bench\n{sections}\nend\n");
    let mut project = Project::from_text("bench.scape", &main);
    for (name, body) in PARTS.iter().chain(more) {
        project.add_text(format!("{name}.scape"), *body);
    }
    project.model(Some("bench"), &[]).unwrap_or_else(|error| panic!("{error}"))
}

pub fn phasor(frequency: f64, rotating: &[&str]) -> CompileOptions {
    let rotating = rotating.iter().map(ToString::to_string).collect();
    CompileOptions { phasor: Some(Phasor { frequency, rotating }), ..CompileOptions::default() }
}

pub fn compiled(model: &Model, options: &CompileOptions) -> CompiledModel {
    model.compile(options).unwrap_or_else(|error| panic!("{error}"))
}

/// The messages of a model that has no amplitudes.
pub fn refused(sections: &str, more: &[(&str, &str)], frequency: f64) -> String {
    let model = build(sections, more);
    let error = model.compile(&phasor(frequency, &[])).unwrap_err();
    format!("{error}")
}

pub fn run(model: &CompiledModel, options: &Options) -> Simulation {
    let mut run = model.simulate(options).unwrap_or_else(|error| panic!("{error}"));
    run.run().unwrap_or_else(|error| panic!("{error}"));
    run
}

/// Narrow tolerances, with steps as long as the solver finds good.
pub fn narrow(stop: f64) -> Options {
    Options { rtol: 1e-8, atol: 1e-10, max_step: Some(stop), ..Options::until(stop) }
}

/// The same model both ways.
pub struct Both {
    pub full: Simulation,
    pub phasor: Simulation,
}

impl Both {
    pub fn new(model: &Model, frequency: f64, rotating: &[&str], stop: f64) -> Self {
        // Both at the same moments, which no event shares.
        let options = Options { interval: Some(stop / 1997.0), ..narrow(stop) };
        let full = run(&compiled(model, &CompileOptions::default()), &options);
        let phasor = run(&compiled(model, &phasor(frequency, rotating)), &options);
        Self { full, phasor }
    }

    /// Compares waveforms from some time on. `share` is the error allowed
    /// relative to the largest value.
    #[track_caller]
    pub fn same_waves(&self, names: &[&str], from: f64, share: f64) {
        let (full, phasor) = (self.full.results(), self.phasor.results());
        let times = full.times().unwrap();
        assert_eq!(times, phasor.times().unwrap());
        for name in names {
            let values = full.column(name).unwrap();
            let size = values.iter().fold(0.0, |size: f64, value| size.max(value.abs()));
            assert!(times.len() > 1000 && size > 0.0, "`{name}` shows nothing");
            let waves = phasor.waveform(name, times, None).unwrap();
            for ((time, value), wave) in times.iter().zip(values).zip(&waves) {
                let same = *time < from || (value - wave).abs() <= share * size;
                assert!(same, "{name} at {time}: {wave}, not {value}");
            }
        }
    }
}

/// The amplitude and phase of an ordinary run at a frequency, from the last
/// period before `end`, found by a Fourier integral over the recorded steps.
pub fn fourier(results: &Results, name: &str, frequency: f64, end: f64) -> (f64, f64) {
    let (times, values) = (results.times().unwrap(), results.column(name).unwrap());
    let begin = end - 1.0 / frequency;
    let at = |time: f64| {
        let row = times.partition_point(|own| *own <= time).clamp(1, times.len() - 1);
        let share = (time - times[row - 1]) / (times[row] - times[row - 1]).max(1e-300);
        values[row - 1] + share.clamp(0.0, 1.0) * (values[row] - values[row - 1])
    };
    let count = 2000_u32;
    let (mut sine, mut cosine) = (0.0, 0.0);
    for k in 0..count {
        let time = begin + (f64::from(k) + 0.5) / f64::from(count) / frequency;
        let (s, c) = (TAU * frequency * time).sin_cos();
        sine += at(time) * s;
        cosine += at(time) * c;
    }
    let scale = 2.0 / f64::from(count);
    (f64::hypot(sine, cosine) * scale, f64::atan2(cosine, sine))
}

#[track_caller]
pub fn close(value: f64, wanted: f64, allowed: f64) {
    assert!((value - wanted).abs() <= allowed, "{value} instead of {wanted}");
}
