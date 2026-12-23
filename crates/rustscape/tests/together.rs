//! One model from text, used by results, energy accounts and analyses at the
//! same time.

use rustscape::analysis::{Experiment, linearise, sensitivities};
use rustscape::compiler::{Options, compile};
use rustscape::language::model::Project;
use rustscape::results::{EnergyMeter, Recording, Selection};
use rustscape::solver::{Settings, Simulator};

/// A capacitor is charged; above a level a second load is switched on.
const CHARGER: &str = "
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;

component load < foundation.electrical.branch
  parameters
    level = {2, 'V'};
    R = {1, 'kOhm'};
  end
  variables (Event = true)
    on = 0;
  end
  events
    when edge(v > level)
      on = 1;
    end
  end
  equations
    i == on*v/R;
  end
end
";

const BENCH: &str = "
import foundation.electrical.elements.*;
import foundation.electrical.sources.dc_voltage;

component bench
  parameters
    R = {1, 'kOhm'};
    C = {1, 'uF'};
    level = {2, 'V'};
  end
  outputs
    share = 0;
  end
  components
    source = dc_voltage(v0 = {5, 'V'});
    series = resistor(R = R);
    store = capacitor(c = C, vc = {value = {0, 'V'}, priority = priority.high});
    second = load(level = level);
    ground = reference;
  end
  connections
    connect(source.p, series.p);
    connect(series.n, store.p, second.p);
    connect(source.n, store.n, second.n, ground.V);
  end
  equations
    share == erf(store.vc/{3, 'V'});
  end
end
";

fn experiment() -> Experiment {
    let project = Project::new().source("load.scape", CHARGER).source("bench.scape", BENCH);
    let model = project.model("bench", &[]).unwrap_or_else(|errors| panic!("{errors:#?}"));
    let adjustable = ["R", "C", "level"].map(str::to_owned).to_vec();
    let compiled = compile(&model, &Options { adjustable, ..Options::default() }).unwrap();
    let settings =
        Settings { relative_tolerance: 1e-9, absolute_tolerance: 1e-12, ..Settings::default() };
    Experiment::new(compiled.into()).with_settings(settings).until(2e-3)
}

/// The voltage at the end, by the closed form. After the event, both resistors
/// together charge the capacitor.
fn voltage(r: f64, c: f64, level: f64) -> f64 {
    let event = r * c * (5.0 / (5.0 - level)).ln();
    let parallel = r * 1e3 / (r + 1e3);
    let goal = 5.0 * 1e3 / (r + 1e3);
    goal + (level - goal) * (-(2e-3 - event) / (parallel * c)).exp()
}

#[test]
fn sensitivities_pass_an_event_from_text() {
    let outputs = ["store.vc", "share"];
    let names = ["R", "C", "level"];
    let found = sensitivities(&experiment(), &outputs, &names, &[2e-3]).unwrap();
    let at = [1e3, 1e-6, 2.0];
    let v = voltage(at[0], at[1], at[2]);
    // The derivative of the error function of v / 3.
    let bell = std::f64::consts::FRAC_2_SQRT_PI / 3.0 * (-(v / 3.0).powi(2)).exp();
    for (index, name) in names.into_iter().enumerate() {
        let moved = |part: f64| {
            let mut at = at;
            at[index] *= 1.0 + part;
            voltage(at[0], at[1], at[2])
        };
        let wanted = (moved(1e-5) - moved(-1e-5)) / (2e-5 * at[index]);
        for (output, wanted) in outputs.into_iter().zip([wanted, wanted * bell]) {
            let slope = found.of(output, name)[0];
            let close = (slope - wanted).abs() < 1e-5 * wanted.abs();
            assert!(close, "{output} by {name}: {slope} instead of {wanted}");
        }
    }
}

#[test]
fn recording_energy_and_sensitivities_do_not_disturb_each_other() {
    let mut plain = experiment().simulator().unwrap();
    plain.advance(2e-3).unwrap();

    let mut run: Simulator = experiment().simulator().unwrap();
    run.follow_sensitivities(&["C"]).unwrap();
    let mut results = Recording::new(Selection::new(&["store.*"])).attach(&mut run).unwrap();
    let meter = EnergyMeter::new(run.model());
    meter.attach(&mut run).unwrap();
    results.advance(&mut run, 0.3e-3).unwrap();
    let snapshot = run.snapshot();
    results.advance(&mut run, 2e-3).unwrap();

    let last = run.value("store.vc").unwrap();
    assert!((last - plain.value("store.vc").unwrap()).abs() < 1e-7);
    assert!((results.values("store.vc", "V").unwrap().last().unwrap() - last).abs() < 1e-15);
    let energy = meter.report(&run).unwrap();
    let stored = energy.account("store").unwrap().stored;
    assert!(energy.accounts.iter().all(|account| account.resolved), "{energy}");
    assert!((stored - 0.5e-6 * last * last).abs() < 1e-11, "{stored}");
    assert!(energy.imbalance().abs() < 1e-11);
    let slope = run.sensitivity("store.vc", "C").unwrap();

    // Going back restores both the totals and the slopes.
    run.restore(&snapshot).unwrap();
    run.advance(2e-3).unwrap();
    assert_eq!(run.value("store.vc"), Some(last));
    assert_eq!(run.sensitivity("store.vc", "C"), Some(slope));
    assert_eq!(meter.report(&run).unwrap().account("store").unwrap().stored, stored);
}

#[test]
fn a_model_from_text_is_linearised() {
    let mut run = experiment().simulator().unwrap();
    run.advance(1e-4).unwrap();
    let linear = linearise(&run, &["R"], &["share"]).unwrap();
    // The second load is still off.
    let poles = linear.poles().unwrap();
    assert!(poles.len() == 1 && (poles[0].re + 1e3).abs() < 1e-3, "{poles:?}");
}

#[test]
fn a_start_value_without_priority_only_chooses_the_solution() {
    let text = |start: &str| {
        format!(
            "component root
  variables
    x = {{value = {{{start}, '1'}}, priority = priority.none}};
  end
  equations
    x^2 == 4 + time/{{1, 's'}};
  end
end"
        )
    };
    for (start, wanted) in [("-1", -2.0), ("1", 2.0), ("-30", -2.0)] {
        let project = Project::new().source("root.scape", text(start));
        let model = project.model("root", &[]).unwrap_or_else(|errors| panic!("{errors:#?}"));
        let compiled = compile(&model, &Options::default()).unwrap();
        let mut run = Simulator::new(compiled.into(), Settings::default()).unwrap();
        run.advance(1e-3).unwrap();
        let x = run.value("x").unwrap();
        assert!((x - wanted).abs() < 1e-3, "{start}: {x}");
    }
}

/// A capacitor behind two resistors, with one end at the reference. How the
/// reversed current divides is not determined, so no split may be claimed.
#[test]
fn a_grounded_port_does_not_hide_an_open_division() {
    let text = "
component bench
  components
    source = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
    inner = tee;
  end
  connections
    connect(source.p, inner.p);
    connect(source.n, inner.n, *);
  end
end
component tee
  nodes
    p = foundation.electrical.electrical;
    n = foundation.electrical.electrical;
  end
  variables
    a = {0, 'A'};
    b = {0, 'A'};
    u = {value = {0, 'V'}, priority = priority.high};
  end
  branches
    a : p.i -> *;
    b : n.i -> *;
  end
  equations
    p.v - u == {5, 'Ohm'}*a;
    n.v - u == {7, 'Ohm'}*b;
    {1, 'mF'}*der(u) == a + b;
  end
end
";
    let at = text.rfind("component tee").unwrap();
    let project =
        Project::new().source("bench.scape", &text[..at]).source("tee.scape", &text[at..]);
    let model = project.model("bench", &[]).unwrap_or_else(|errors| panic!("{errors:#?}"));
    let compiled = compile(&model, &Options::default()).unwrap();
    let mut run = Simulator::new(compiled.into(), Settings::default()).unwrap();
    let meter = EnergyMeter::new(run.model());
    meter.attach(&mut run).unwrap();
    run.advance(1e-2).unwrap();
    let report = meter.report(&run).unwrap();
    assert!(!report.account("inner").unwrap().resolved, "{report}");
    assert!(report.imbalance().abs() < 1e-9, "{report}");
}
