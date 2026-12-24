//! The same network in every domain, built from parts of the same names, while its flows
//! stop, turn round and stay near zero.

use rustscape::results::FluidMeter;
use rustscape::solver::Simulator;

use crate::bench::{advance, run, try_run_within};

/// Two vessels that all kinds of sources and passages connect. `D` is the domain.
const NETWORK: &str = "  components
    v = D.elements.constant_volume_chamber;
    u = D.elements.constant_volume_chamber;
    q = D.sources.mass_flow;
    r = D.sources.volume_flow;
    lift = D.sources.pressure;
    behind = D.elements.local_restriction;
    pipe = D.elements.pipe(segments = 2);
    hole = D.elements.variable_local_restriction;
    filter = D.elements.flow_resistance(mdot_nominal = {NOMINAL, 'kg/s'}, delta_p_nominal = {1, 'kPa'});
    flow = D.sensors.flow;
    s_q = foundation.signal.sources.sine(amp = {MASS, 'kg/s'}, frequency = {RATE, 'Hz'});
    s_r = foundation.signal.sources.sine(amp = {VOLUME, 'm^3/s'}, frequency = {RATE, 'Hz'});
    s_lift = foundation.signal.sources.sine(amp = {PRESSURE, 'Pa'}, frequency = {RATE, 'Hz'});
    s_hole = foundation.signal.sources.constant(c = {3, 'mm^2'});
  end
  connections
    connect(s_q.y, q.S);
    connect(s_r.y, r.S);
    connect(s_lift.y, lift.S);
    connect(s_hole.y, hole.S);
    connect(v.A, q.A, r.A, lift.A, pipe.A, hole.A, filter.A);
    connect(lift.B, behind.A);
    connect(u.A, q.B, r.B, behind.B, pipe.B, hole.B, flow.B);
    connect(filter.B, flow.A);
  end";

/// Domain, values of the network, flows of mass with what a volume contains of them.
type Case = (&'static str, [&'static str; 3], &'static [(&'static str, &'static str)], bool);

const MASS: &[(&str, &str)] = &[("mdot", "mass")];
/// The trace gas has a test of its own, because the air contains none unless told so.
const GASES: &[(&str, &str)] = &[("mdot", "mass"), ("mdot_w", "mass_w")];

/// The last value says whether the domain carries energy.
const DOMAINS: [Case; 5] = [
    ("isothermal_liquid", ["0.1", "1e-2", "1e-5"], MASS, false),
    ("thermal_liquid", ["0.1", "1e-2", "1e-5"], MASS, true),
    ("gas", ["1e-3", "2e-4", "1e-4"], MASS, true),
    ("moist_air", ["1e-3", "2e-4", "1e-4"], GASES, true),
    ("two_phase_fluid", ["0.1", "1e-2", "1e-5"], MASS, true),
];

const SOURCES: [&str; 3] = ["q", "r", "lift"];

fn network(case: &Case, scale: f64, rate: &str) -> String {
    let (domain, [nominal, mass, volume], ..) = case;
    let scaled = |text: &str| format!("{:e}", text.parse::<f64>().unwrap() * scale);
    let text = NETWORK.replace("NOMINAL", nominal).replace("MASS", &scaled(mass));
    let text = text.replace("VOLUME", &scaled(volume)).replace("PRESSURE", &scaled("1e3"));
    text.replace("RATE", rate).replace("D.", &format!("foundation.{domain}."))
}

fn metered(run: &mut Simulator, case: &Case) -> FluidMeter {
    let mut meter = FluidMeter::new(run.model());
    let cells = if case.0 == "two_phase_fluid" {
        // Its pipe has the accounts, not its segments.
        vec![("v", vec!["v"]), ("u", vec!["u"]), ("pipe", vec!["pipe.cell(1)", "pipe.cell(2)"])]
    } else {
        ["v", "u", "pipe.cell(1)", "pipe.cell(2)"].map(|name| (name, vec![name])).to_vec()
    };
    let energy = [("energy", "energy")];
    for (component, volumes) in cells {
        for (quantity, content) in case.2.iter().chain(energy.iter().filter(|_| case.3)) {
            let names: Vec<String> = volumes.iter().map(|v| format!("{v}.{content}")).collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            meter.stores(component, quantity, &names, |v| v.iter().sum()).unwrap();
        }
    }
    meter.attach(run).unwrap();
    meter
}

/// Checks and prints the errors of all quantities as shares of what moved.
#[track_caller]
fn accounts(meter: &FluidMeter, run: &Simulator, case: &Case, share: f64) {
    let report = meter.report(run).unwrap();
    let energy = [("energy", "energy")];
    for (quantity, _) in case.2.iter().chain(energy.iter().filter(|_| case.3)) {
        let accounts = || report.accounts.iter().filter(|a| a.quantity == *quantity);
        let moved = accounts().map(|a| a.exchanged).fold(0.0, f64::max);
        let stored: f64 = accounts().map(|a| a.stored).sum();
        let given = accounts().filter(|a| SOURCES.contains(&a.component.as_str()));
        let given: f64 = given.map(|a| if *quantity == "energy" { a.created() } else { 0.0 }).sum();
        let junctions = report.at_junctions(quantity);
        println!(
            "{} {quantity}: {moved:.2e} moved, error {:.1e}, junctions {:.1e}",
            case.0,
            (stored - given) / moved,
            junctions / moved
        );
        assert!(moved > 0.0, "nothing moved\n{report}");
        assert!(
            (stored - given).abs() <= share * moved,
            "{stored} stored, {given} given\n{report}"
        );
        assert!(junctions.abs() <= share * moved, "{junctions} at junctions\n{report}");
    }
}

/// Every flow turns round every second.
#[test]
fn accounts_close_in_every_domain_while_flows_reverse() {
    for case in &DOMAINS {
        let mut run = try_run_within(1e-7, 1e-10, &[], &network(case, 1.0, "0.5")).unwrap();
        let meter = metered(&mut run, case);
        advance(&mut run, 0.5);
        let forward = run.value("flow.mdot").unwrap();
        advance(&mut run, 1.5);
        let back = run.value("flow.mdot").unwrap();
        assert!(forward * back < 0.0, "{}: {forward} {back}", case.0);
        advance(&mut run, 6.0);
        println!("{} {:?}", case.0, run.statistics());
        accounts(&meter, &run, case, 1e-6);
        assert_eq!(run.statistics().events, 0, "{}", case.0);
    }
}

/// Flows that hover around zero, a millionth of the usual ones and 50 times faster, and
/// then no flow at all.
#[test]
fn flows_near_zero_cause_no_events_in_any_domain() {
    for case in &DOMAINS {
        for scale in [1e-6, 0.0] {
            let mut run = try_run_within(1e-7, 1e-10, &[], &network(case, scale, "25")).unwrap();
            let meter = metered(&mut run, case);
            advance(&mut run, 0.0);
            let before = run.value("v.mass").unwrap() + run.value("u.mass").unwrap();
            advance(&mut run, 1.0);
            let after = run.value("v.mass").unwrap() + run.value("u.mass").unwrap();
            println!("{} {scale} {:?}", case.0, run.statistics());
            println!("mass {:.1e}", after / before - 1.0);
            assert!((after / before - 1.0).abs() < 1e-9, "{}: {before} {after}", case.0);
            for account in &meter.report(&run).unwrap().accounts {
                let near = if account.quantity == "energy" { 1e-3 } else { 1e-9 };
                let source = SOURCES.contains(&account.component.as_str());
                assert!(source || account.created().abs() < near, "{} {account:?}", case.0);
            }
            assert_eq!(run.statistics().events, 0, "{}", case.0);
            assert!(run.statistics().steps < 3_000, "{}: {:?}", case.0, run.statistics());
        }
    }
}

/// Water vapour and a trace gas from sources whose signals turn round and hover near zero.
#[test]
fn sources_of_moisture_and_trace_gas_can_turn_round() {
    for (amplitude, rate) in [("1e-6", "0.5"), ("1e-12", "25")] {
        let mut run = run(
            &[],
            &format!(
                "  components
    room = foundation.moist_air.elements.constant_volume_chamber(RH0 = 0.4, x_g0 = 0.01);
    steam = foundation.moist_air.sources.moisture;
    gas = foundation.moist_air.sources.trace_gas;
    s = foundation.signal.sources.sine(amp = {{{amplitude}, 'kg/s'}}, frequency = {{{rate}, 'Hz'}});
    air = foundation.moist_air.utilities.properties(...
        trace_gas_model = foundation.enum.trace_gas_model.track_properties);
  end
  connections
    connect(s.y, steam.S, gas.S);
    connect(room.A, steam.A, gas.A, air.A);
  end"
            ),
        );
        advance(&mut run, 0.0);
        let value = |run: &Simulator, name: &str| run.value(name).unwrap();
        let before = ["room.mass_w", "room.mass_g"].map(|name| value(&run, name));
        let (amplitude, rate) = (
            amplitude.parse::<f64>().unwrap(),
            rate.parse::<f64>().unwrap() * std::f64::consts::TAU,
        );
        // The integral of the sine, at a time when it is largest and after whole periods
        for time in [std::f64::consts::PI / rate, 4.0] {
            advance(&mut run, time);
            let added = amplitude / rate * (1.0 - (rate * time).cos());
            for (name, before) in ["room.mass_w", "room.mass_g"].iter().zip(before) {
                let error = value(&run, name) - before - added;
                println!("{name} {time}: error {error:.1e} kg of {before:.1e} kg");
                assert!(error.abs() < 1e-8 * before, "{name} at {time}: {error} of {added}");
            }
        }
        assert_eq!(run.statistics().events, 0);
    }
}
