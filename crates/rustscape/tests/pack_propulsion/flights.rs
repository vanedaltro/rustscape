//! Whole drives over flights from a table, against a calculation that goes backwards from the thrust to the battery.

use std::f64::consts::PI;
use std::path::Path;
use std::sync::OnceLock;

use rustscape::session::{CompileOptions, Options, Project, Simulation};

use crate::PACKS;
use crate::bench::refuses;
use crate::steps::{Averages, Steps};

/// Density of the air at sea level and at 3000 m in the table of the U.S. Standard Atmosphere, 1976.
pub const SEA: f64 = 1.2250;
const HIGH: f64 = 0.909_25;

/// The default propeller.
pub const DIAMETER: f64 = 0.254;
const C_T: [f64; 10] = [0.110, 0.104, 0.095, 0.082, 0.066, 0.047, 0.025, 0.0, -0.027, -0.055];
const C_P: [f64; 10] = [0.045, 0.046, 0.046, 0.044, 0.040, 0.033, 0.023, 0.010, -0.005, -0.022];

/// Speed without load at 10 V.
const W_0: f64 = 900.0 * PI / 30.0 * 10.0;
pub const R_ON: f64 = 3e-3;

/// What follows from the default data sheet: 0.6 A without load at 10 V, and a winding of 120 degC in air of 25 degC
/// at 18 A and the same speed. All of it is found with the currents within a step.
pub struct Sheet {
    /// Torque for each ampere in two windings.
    pub k: f64,
    /// Torque of iron and bearings at `W_0`.
    still: f64,
    /// Thermal resistance from the winding to the case, and from there to the air.
    inside: f64,
    outside: f64,
}

pub fn sheet() -> &'static Sheet {
    static SHEET: OnceLock<Sheet> = OnceLock::new();
    SHEET.get_or_init(|| {
        // The supply is connected at any time, without a bridge.
        let at = |r: f64, e: f64, volts: f64| {
            Steps { l: 12.5e-6, r, w: W_0, pairs: 7.0, e }.at(volts, volts)
        };
        let e = root(9.0, 10.0, |e| 0.6 - at(0.05, e, 10.0).supply);
        let (k, still) = (e / W_0, e / W_0 * at(0.05, e, 10.0).torque);
        let hot = resistance(393.15) / 2.0;
        let volts = root(e, 2.0 * e, |volts| at(hot, e, volts).supply - 18.0);
        let copper = hot * at(hot, e, volts).squares;
        let outside = 0.75 * 95.0 / (copper + still * W_0);
        Sheet { k, still, inside: 0.25 * 95.0 / copper, outside }
    })
}

/// A table with steps of 0.1 from 0 on.
fn table(values: &[f64; 10], j: f64) -> f64 {
    let mut place = j * 10.0;
    for pair in values.windows(2) {
        if place <= 1.0 {
            return pair[0] + place * (pair[1] - pair[0]);
        }
        place -= 1.0;
    }
    values[9]
}

/// Thrust and torque at the shaft of the propeller.
pub fn propeller(w: f64, air_speed: f64, density: f64) -> (f64, f64) {
    let n = w / (2.0 * PI);
    let j = air_speed / (n * DIAMETER);
    let push = density * n * n * DIAMETER.powi(4);
    (push * table(&C_T, j), push * DIAMETER / (2.0 * PI) * table(&C_P, j))
}

/// Finds where a function that rises passes zero.
pub fn root(mut low: f64, mut high: f64, f: impl Fn(f64) -> f64) -> f64 {
    for _ in 0..50 {
        let middle = f64::midpoint(low, high);
        if f(middle) < 0.0 { low = middle } else { high = middle }
    }
    f64::midpoint(low, high)
}

/// Torque of the iron and the bearings: half of that without load grows with the speed.
pub fn running(w: f64) -> f64 {
    sheet().still / 2.0 * (1.0 + w / W_0)
}

/// Resistance between two terminals at a temperature in K.
pub fn resistance(winding: f64) -> f64 {
    0.1 * (1.0 + 3.93e-3 * (winding - 293.15))
}

/// A drive with the default parts in steady state.
#[derive(Debug, Clone, Copy)]
pub struct Steady {
    pub w: f64,
    pub thrust: f64,
    /// Power from the capacitor of the controller.
    pub power: f64,
    /// Temperature of the winding in K.
    pub winding: f64,
}

/// The currents within a step at a speed and with an average voltage, from a supply.
fn steps(w: f64, winding: f64, given: f64, volts: f64) -> Averages {
    let r = resistance(winding) / 2.0 + R_ON;
    Steps { l: 12.5e-6, r, w, pairs: 7.0, e: sheet().k * w }.at(given, volts)
}

/// The steady temperature of the winding with these losses in it.
fn warm(copper: f64, w: f64, air: f64) -> f64 {
    let Sheet { inside, outside, .. } = sheet();
    air + copper * (inside + outside) + running(w) * w * outside
}

fn finish(w: f64, thrust: f64, now: &Averages, volts: f64, winding: f64) -> Steady {
    // Edges of 0.1 us and twice 0.5 us of dead time at 24 kHz.
    let edges = 24e3 * now.measured * (volts * 0.1e-6 + 2.0 * 0.5e-6 * 0.8);
    let current = now.supply + edges / volts;
    Steady { w, thrust, power: current * volts, winding }
}

/// Backwards from a thrust to the battery. Without `settled`, the winding still has the temperature of the air.
pub fn backwards(
    thrust: f64,
    air_speed: f64,
    density: f64,
    volts: f64,
    air: f64,
    settled: bool,
) -> Steady {
    let w = root(100.0, 1400.0, |w| propeller(w, air_speed, density).0 - thrust);
    let load = (propeller(w, air_speed, density).1 + running(w)) / sheet().k;
    let (mut winding, mut now) = (air, Averages::default());
    for _ in 0..if settled { 6 } else { 1 } {
        let given = root(0.0, volts, |given| steps(w, winding, given, volts).torque - load);
        now = steps(w, winding, given, volts);
        winding = warm(resistance(winding) / 2.0 * now.squares, w, air);
    }
    finish(w, thrust, &now, volts, winding)
}

/// Forwards from a throttle to the thrust, with a winding of this temperature.
pub fn forwards(throttle: f64, air_speed: f64, density: f64, volts: f64, winding: f64) -> Steady {
    let w = root(100.0, 1400.0, |w| {
        (propeller(w, air_speed, density).1 + running(w)) / sheet().k
            - steps(w, winding, throttle * volts, volts).torque
    });
    let now = steps(w, winding, throttle * volts, volts);
    finish(w, propeller(w, air_speed, density).0, &now, volts, winding)
}

const SOC: [f64; 12] = [0.0, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];
const OCV: [f64; 12] = [3.00, 3.50, 3.65, 3.72, 3.76, 3.80, 3.85, 3.91, 3.98, 4.05, 4.11, 4.19];
const ENTROPY: [f64; 12] = [-0.30, -0.25, -0.20, -0.15, -0.10, -0.05, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
const GROWN: [f64; 12] = [2.2, 1.6, 1.3, 1.1, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0];

fn between(values: &[f64; 12], soc: f64) -> f64 {
    let k = (1..11).find(|k| soc < SOC[*k]).unwrap_or(11);
    values[k - 1] + (soc - SOC[k - 1]) / (SOC[k] - SOC[k - 1]) * (values[k] - values[k - 1])
}

/// Four cells in series of 5 A h, whose slow parts have always settled.
pub struct Cells {
    pub soc: [f64; 4],
    pub capacity: [f64; 4],
    pub factor: [f64; 4],
    pub warmth: [f64; 4],
    pub air: f64,
}

impl Cells {
    pub fn full(soc: f64) -> Self {
        Self {
            soc: [soc; 4],
            capacity: [18_000.0; 4],
            factor: [1.0; 4],
            warmth: [288.15; 4],
            air: 288.15,
        }
    }

    pub fn volts(&self, current: f64) -> [f64; 4] {
        std::array::from_fn(|k| {
            let warm = self.warmth[k];
            let r = 0.4 / 150.0
                * self.factor[k]
                * between(&GROWN, self.soc[k])
                * (0.3 + 0.7 * f64::exp(3000.0 * (1.0 / warm - 1.0 / 298.15)));
            between(&OCV, self.soc[k]) + 1e-3 * between(&ENTROPY, self.soc[k]) * (warm - 298.15)
                - r * current
        })
    }

    pub fn terminals(&self, current: f64) -> f64 {
        self.volts(current).iter().sum::<f64>() - 1.5e-3 * current
    }

    /// Current for the power that `load` takes at a voltage.
    pub fn current(&self, load: impl Fn(f64) -> f64) -> f64 {
        (0..30).fold(10.0, |current, _| {
            let volts = self.terminals(current);
            load(volts) / volts
        })
    }

    pub fn step(&mut self, current: f64, dt: f64) {
        let volts = self.volts(current);
        let each: f64 = 5.0 * 3.7 / 150.0;
        let outside = 4.0 / (30.0 * 0.042 * (4.0 * each).powf(2.0 / 3.0));
        for k in 0..4 {
            // Heat is what the cell does not give of its voltage at 0 A, and that of its entropy.
            let entropy = 1e-3 * between(&ENTROPY, self.soc[k]);
            let open = between(&OCV, self.soc[k]) + entropy * (self.warmth[k] - 298.15);
            let heat = (open - volts[k] - entropy * self.warmth[k]) * current;
            self.warmth[k] += dt * (heat - (self.warmth[k] - self.air) / outside) / (1000.0 * each);
            self.soc[k] -= dt * current / self.capacity[k];
        }
    }
}

/// Time in s until the battery or a cell of a hovering quadcopter is empty, and the charge of the emptiest cell then.
pub fn hover_time(cells: &mut Cells, thrust: f64) -> (f64, f64) {
    // The power hardly depends on the voltage, so two points are enough for it.
    let at = |volts: f64| backwards(thrust / 4.0, 0.0, SEA, volts, 288.15, true);
    let (low, high) = (at(13.2), at(16.6));
    let load = |volts: f64| {
        let each = low.power + (volts - 13.2) / 3.4 * (high.power - low.power);
        4.0 * (each + R_ON * (each / volts).powi(2)) + 5.0
    };
    let mut time = 0.0;
    loop {
        let current = cells.current(load);
        let least = cells.volts(current).into_iter().fold(f64::INFINITY, f64::min);
        if cells.terminals(current) < 13.2 || least < 3.3 {
            return (time, cells.soc.into_iter().fold(f64::INFINITY, f64::min));
        }
        cells.step(current, 1.0);
        time += 1.0;
    }
}

/// Starts a model with the packages, perhaps with faults.
#[track_caller]
pub fn open(text: &str, faults: &[&str], stop: f64) -> Simulation {
    try_open(text, faults, stop).unwrap_or_else(|errors| panic!("{errors}"))
}

pub fn try_open(text: &str, faults: &[&str], stop: f64) -> Result<Simulation, String> {
    let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
    let name = text.split_whitespace().nth(1).unwrap();
    let mut project = Project::from_text(&format!("{name}.scape"), text);
    for pack in PACKS.split_whitespace() {
        project.add_library(packs.join(pack).join("models")).map_err(|e| e.to_string())?;
    }
    let model = project.model_with_faults(None, &[], faults).map_err(|e| e.to_string())?;
    let options = Options { energy: true, interval: Some(stop), ..Options::until(stop) };
    let compiled = model.compile(&CompileOptions::default()).map_err(|e| e.to_string())?;
    compiled.simulate(&options).map_err(|e| e.to_string())
}

pub fn to(run: &mut Simulation, time: f64) {
    run.advance_to(time).unwrap_or_else(|errors| panic!("{errors}"));
}

pub fn value(run: &Simulation, name: &str) -> f64 {
    run.value(name, None).unwrap_or_else(|errors| panic!("{errors}"))
}

pub fn warnings(run: &Simulation) -> Vec<String> {
    run.warnings().iter().map(ToString::to_string).collect()
}

#[track_caller]
pub fn close(what: &str, actual: f64, expected: f64, tolerance: f64) {
    let error = actual / expected - 1.0;
    println!("{what}: {actual} and {expected}, {:.3} %", 100.0 * error);
    assert!(error.abs() < tolerance, "{what}: {actual} instead of {expected}");
}

/// A quadcopter with these options over a flight with these.
pub fn quadcopter(flight: &str, options: &str) -> String {
    let goal = if options.contains("goal.throttle") { "throttle" } else { "thrust" };
    let input = if goal == "thrust" { "demand" } else { "throttle" };
    format!(
        "component bench
         components
           plan = propulsion.flights.flight({flight});
           quad = propulsion.drives.quadcopter({options});
         end
         connections
           connect(plan.{goal}, quad.{input}); connect(plan.speed, quad.speed); connect(plan.height, quad.height);
         end
         end"
    )
}

/// The energies of the account in J, by the name after `E_`.
fn energy(run: &Simulation, craft: &str, name: &str) -> f64 {
    value(run, &format!("{craft}.E_{name}"))
}

const KINDS: [&str; 11] = [
    "battery",
    "equipment",
    "wires",
    "conduction",
    "switching",
    "buffer",
    "winding",
    "iron",
    "bearings",
    "pull",
    "wake",
];

/// Energy between two states of charge of `cells` cells with a charge in C, from the area below the table of their voltage.
fn from_store(cells: f64, charge: f64, soc: f64) -> f64 {
    let pieces = 20_000;
    let width = (1.0 - soc) / f64::from(pieces);
    let height = |soc: f64| between(&OCV, soc) - 298.15e-3 * between(&ENTROPY, soc);
    let area: f64 = (0..pieces).map(|k| height(soc + (f64::from(k) + 0.5) * width) * width).sum();
    cells * charge * area
}

/// The account of each aircraft closes, and agrees with the store of the cells and with what the engine finds from the
/// equations of each part.
#[test]
fn each_aircraft_accounts_for_its_energy() {
    let flights = [
        (
            include_str!("../../../../packs/propulsion/examples/flight_quadcopter.scape"),
            "quad",
            1210.0,
            18_000.0,
        ),
        (
            include_str!("../../../../packs/propulsion/examples/flight_aeroplane.scape"),
            "plane",
            1320.0,
            18_000.0,
        ),
        (
            include_str!("../../../../packs/propulsion/examples/flight_vtol.scape"),
            "craft",
            660.0,
            28_800.0,
        ),
    ];
    for (text, craft, stop, charge) in flights {
        let mut run = open(text, &[], stop);
        for time in [stop / 2.0, stop] {
            to(&mut run, time);
            let cells = energy(&run, craft, "cells");
            let sum: f64 = KINDS.iter().map(|kind| energy(&run, craft, kind)).sum();
            println!("{craft} at {time} s: {cells} J, {:.1e} open", (cells - sum) / cells);
            assert!((cells - sum).abs() < 1e-3 * cells, "{craft}: {cells} J and {sum} J");
            let store = from_store(4.0, charge, value(&run, &format!("{craft}.soc")));
            close("from the store of the cells", cells, store, 1e-3);
        }
        assert!(warnings(&run).is_empty(), "{craft}: {:?}", warnings(&run));
        // The same from the ports and equations of each part. Drives that lift are computed once and count four times.
        let report = run.energy().unwrap();
        let own = |ends: &[&str]| -> f64 {
            let all = report
                .accounts
                .iter()
                .filter(|own| ends.iter().any(|end| own.component.ends_with(end)));
            all.map(|own| {
                let count =
                    if own.component.contains("quad.drive") || own.component.contains("lift") {
                        4.0
                    } else {
                        1.0
                    };
                count * (own.dissipated + own.heat - own.supplied)
            })
            .sum()
        };
        let cells = energy(&run, craft, "cells");
        let pairs: [(&[&str], &[&str]); 7] = [
            (&["wires"], &[".wire"]),
            (&["conduction"], &[".leg_1", ".leg_2", ".leg_3", ".change"]),
            (&["switching"], &[".edges"]),
            (&["winding"], &[".motor.machine"]),
            (&["iron", "bearings"], &[".motor.running"]),
            (&["pull", "wake"], &[".propeller"]),
            (&["equipment"], &[".others"]),
        ];
        for (kinds, ends) in pairs {
            let (stated, found) =
                (kinds.iter().map(|kind| energy(&run, craft, kind)).sum::<f64>(), own(ends));
            println!("{craft} {kinds:?}: {stated} J and {found} J");
            assert!(
                found > 0.0 && (stated - found).abs() < 1e-4 * cells,
                "{craft} {kinds:?}: {stated} {found}"
            );
        }
        assert!(report.imbalance().abs() < 1e-3 * cells, "{report}");
    }
}

#[test]
fn a_hover_lasts_as_long_as_a_calculation_backwards_says() {
    let (time, soc) = hover_time(&mut Cells::full(1.0), 14.7);
    let text = quadcopter("times = {[0, 2], 's'}, thrust_points = {[14.7, 14.7], 'N'}", "");
    let mut run = open(&text, &[], 1800.0);
    to(&mut run, 300.0);
    // The forecast holds the charge that the present current can take. The current still rises as the voltage falls.
    let forecast = 300.0 + value(&run, "quad.time_left");
    let separate = backwards(14.7 / 4.0, 0.0, SEA, value(&run, "quad.voltage"), 288.15, true);
    close("power", value(&run, "quad.drive.power"), 4.0 * separate.power, 5e-3);
    close("speed", value(&run, "quad.drive.w"), separate.w, 1e-3);
    to(&mut run, 1600.0);
    assert!(warnings(&run).is_empty(), "{:?}", warnings(&run));
    to(&mut run, 1800.0);
    let flown = value(&run, "quad.flight_time");
    println!("soc at the end of the calculation {soc}, forecast after 300 s {forecast} s");
    close("time of flight", flown, time, 0.01);
    assert!(forecast > flown && forecast < 1.06 * flown, "{forecast}");
    // Afterwards the controllers take power away, and the run says what is missing.
    assert!(value(&run, "quad.missing") > 5.0);
    assert!(warnings(&run).iter().any(|text| text.contains("cannot give the wanted thrust")));
}

/// Demands within reach are followed, also while they change, and one beyond it gives a warning with its time and amount.
#[test]
fn a_thrust_that_is_not_possible_is_reported() {
    let text = quadcopter("times = {[0, 2, 47.3], 's'}, thrust_points = {[0, 14.7, 60], 'N'}", "");
    let mut run = open(&text, &[], 50.0);
    for second in 4..40 {
        to(&mut run, f64::from(second));
        let (wanted, thrust) = (value(&run, "quad.demand"), value(&run, "quad.thrust"));
        assert!((thrust / wanted - 1.0).abs() < 0.01, "{thrust} of {wanted} N after {second} s");
    }
    assert!(warnings(&run).is_empty() && value(&run, "quad.missing") == 0.0);
    to(&mut run, 50.0);
    let most = |run: &Simulation| {
        // Less what the wire of each drive takes.
        let volts = value(run, "quad.voltage") - 3e-3 * value(run, "quad.current") / 4.0;
        4.0 * forwards(1.0, 0.0, SEA, volts, value(run, "quad.T_motor")).thrust
    };
    let (thrust, missing) = (value(&run, "quad.thrust"), value(&run, "quad.missing"));
    close("largest thrust", thrust, most(&run), 5e-3);
    println!("missing {missing} N, {} N by the calculation", 60.0 - most(&run));
    assert!((missing - (60.0 - most(&run))).abs() < 5e-3 * thrust, "{missing} N");
    // The ramp of 1 N each second passes the largest thrust at this time. 1 % has to be missing, which takes 0.6 s more.
    let began = value(&run, "quad.drive.check.began");
    let mut before = open(&text, &[], 50.0);
    to(&mut before, began);
    let passed = 2.0 + (most(&before) - 14.7);
    println!("began {began} s, the largest thrust is passed at {passed} s");
    assert!((began - passed - 0.6).abs() < 0.3, "{began} s and {passed} s");
    let seen = value(&run, "quad.drive.check.seen");
    let found = warnings(&run);
    let text = found.iter().find(|text| text.contains("cannot give the wanted thrust")).unwrap();
    println!("{text}");
    let at: f64 = text.split(" at ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    let amount: f64 =
        text.split("reached ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!((at - began - 1.0).abs() < 1e-6, "{at} s and {began} s");
    assert!((amount - seen).abs() < 1e-5 && seen > 0.5 && seen < 3.0, "{amount} N and {seen} N");
}

/// A constant thrust beyond reach has no moment at which it gets out of reach. The warning comes all the same, 1 s after the start.
#[test]
fn a_thrust_out_of_reach_from_the_start_is_reported() {
    for (craft, wanted, count) in [("quadcopter", 150.0, 4.0), ("aeroplane", 30.0, 1.0)] {
        let flight =
            format!("times = {{[0, 2], 's'}}, thrust_points = {{[{wanted}, {wanted}], 'N'}}");
        let text = quadcopter(&flight, "").replace("drives.quadcopter", &format!("drives.{craft}"));
        let mut run = open(&text, &[], 20.0);
        let most = |run: &Simulation| {
            let volts = value(run, "quad.voltage");
            let wire = 3e-3 * value(run, "quad.drive.power") / volts / count;
            count * forwards(1.0, 0.0, SEA, volts - wire, value(run, "quad.T_motor")).thrust
        };
        to(&mut run, 1.0);
        let first = wanted - most(&run);
        to(&mut run, 20.0);
        assert_eq!(value(&run, "quad.drive.check.began"), 0.0);
        close(&format!("{craft}, missing"), value(&run, "quad.missing"), wanted - most(&run), 5e-3);
        // After 1 s the motors nearly have their speed.
        let seen = value(&run, "quad.drive.check.seen");
        close(&format!("{craft}, missing after 1 s"), seen, first, 0.01);
        let found = warnings(&run);
        let text = found.iter().find(|text| text.contains("cannot give the wanted thrust"));
        let text = text.unwrap_or_else(|| panic!("{craft}: {found:?}"));
        println!("{text}");
        let at: f64 =
            text.split(" at ").nth(1).unwrap().split(' ').next().unwrap().parse().unwrap();
        assert!((at - 1.0).abs() < 1e-6, "{at} s");
    }
}

/// A propeller in the wind brakes a little without throttle. A demand above that is followed, and one below it is reported.
#[test]
fn a_demand_below_zero_is_followed_as_far_as_the_wind_brakes() {
    let fly = |wanted: f64, speed: f64| {
        let flight = format!(
            "times = {{[0, 1, 10, 11], 's'}}, thrust_points = {{[3, 3, 3, {wanted}], 'N'}}, \
             speed_points = {{{speed} * ones(1, 4), 'm/s'}}"
        );
        let text = quadcopter(&flight, "").replace("drives.quadcopter", "drives.aeroplane");
        let mut run = open(&text, &[], 40.0);
        to(&mut run, 40.0);
        let warned = warnings(&run).iter().any(|text| text.contains("the demand is below 0 N"));
        (value(&run, "quad.thrust"), warned)
    };
    let (thrust, warned) = fly(-0.3, 16.0);
    close("within reach", thrust, -0.3, 1e-3);
    assert!(!warned);
    let w = root(300.0, 700.0, |w| propeller(w, 16.0, SEA).1 + running(w));
    let (thrust, warned) = fly(-5.0, 16.0);
    close("beyond it", thrust, propeller(w, 16.0, SEA).0, 5e-3);
    assert!(warned);
    // Without wind nothing brakes, and no thrust at all is no demand below zero.
    let (thrust, warned) = fly(-5.0, 0.0);
    assert!(thrust.abs() < 1e-3 && warned, "{thrust} N");
    let (thrust, warned) = fly(0.0, 0.0);
    assert!(thrust.abs() < 1e-3 && !warned, "{thrust} N");
}

/// At 2 % of the charge, four cells have 12.8 V without current, which is less than the 13.2 V that count as empty.
#[test]
fn a_battery_can_be_empty_from_the_start() {
    let run = |thrust: f64, soc: f64| {
        let flight =
            format!("times = {{[0, 2], 's'}}, thrust_points = {{[{thrust}, {thrust}], 'N'}}");
        let mut run = open(&quadcopter(&flight, &format!("soc_start = {soc}")), &[], 30.0);
        to(&mut run, 30.0);
        (value(&run, "quad.empty"), value(&run, "quad.flight_time"))
    };
    assert_eq!(run(14.7, 0.02), (1.0, 0.0));
    // A strong start from rest does not count.
    assert_eq!(run(40.0, 0.5), (0.0, 30.0));
}

/// At the same thrust, the speed and the power at the shaft grow with the root of the ratio of the densities.
#[test]
fn a_height_profile_changes_speed_and_power_as_the_density_says() {
    let text = include_str!("../../../../packs/propulsion/examples/flight_to_3000_m.scape");
    let mut run = open(text, &[], 700.0);
    let mut at = |time: f64| {
        to(&mut run, time);
        let wake = -value(&run, "quad.E_wake");
        to(&mut run, time + 5.0);
        let air = (value(&run, "quad.E_wake") + wake) / 5.0;
        (
            value(&run, "quad.drive.w"),
            air,
            value(&run, "quad.drive.power"),
            value(&run, "quad.voltage"),
        )
    };
    let (low, high) = (at(44.0), at(690.0));
    let ratio = (SEA / HIGH).sqrt();
    close("speed", high.0 / low.0, ratio, 1e-3);
    close("power of the air", high.1 / low.1, ratio, 1e-3);
    // The air at 3000 m has 268.67 K.
    let separate = backwards(14.7 / 4.0, 0.0, HIGH, high.3, 268.67, true);
    close("power from the battery", high.2, 4.0 * separate.power, 5e-3);
}

/// One drive that counts four times is the same as four drives.
#[test]
fn four_equal_drives_need_to_be_computed_only_once() {
    let flight = "times = {[0, 2, 20, 21, 40], 's'}, thrust_points = {[0, 14.7, 14.7, 30, 30], 'N'}, \
        speed_points = {[0, 0, 0, 3, 3], 'm/s'}";
    let [one, four] = ["", "separate = true"].map(|options| {
        let mut run = open(&quadcopter(flight, options), &[], 40.0);
        to(&mut run, 40.0);
        run
    });
    for name in [
        "soc",
        "voltage",
        "thrust",
        "E_winding",
        "E_wake",
        "E_pull",
        "E_switching",
        "T_motor",
        "T_controller",
    ] {
        let name = format!("quad.{name}");
        close(&name, value(&one, &name), value(&four, &name), 1e-5);
    }
}

/// The default flight of the VTOL aircraft until 60 s with these options, by thrust or by throttle.
fn vtol(goal: &str, options: &str) -> String {
    let (plan, ends) = if goal == "thrust" {
        ("", ["lift", "cruise", "lift_demand", "cruise_demand"])
    } else {
        (
            "times = {[0, 2, 400], 's'}, lift_points = {[0, 0, 0], 'N'}, cruise_points = {[0, 0, 0], 'N'}, \
             speed_points = {[0, 0, 0], 'm/s'}, height_points = {[0, 0, 0], 'm'}, \
             lift_throttle_points = [0, 0.6, 0.6], cruise_throttle_points = [0, 0.4, 0.4]",
            ["lift_throttle", "cruise_throttle", "lift_throttle", "cruise_throttle"],
        )
    };
    let [lift, cruise, lifts, cruises] = ends;
    format!(
        "component bench
         components
           plan = propulsion.flights.vtol_flight({plan});
           craft = propulsion.drives.vtol(follows = propulsion.drives.goal.{goal}{options});
         end
         connections
           connect(plan.{lift}, craft.{lifts}); connect(plan.{cruise}, craft.{cruises});
           connect(plan.climb, craft.climb); connect(plan.speed, craft.speed); connect(plan.height, craft.height);
         end
         end"
    )
}

/// The same for the drives that lift a VTOL aircraft, and one of them fails.
#[test]
fn the_drives_that_lift_can_be_computed_one_by_one() {
    let fly = |options: &str, faults: &[&str]| {
        let mut run = open(&vtol("thrust", options), faults, 60.0);
        to(&mut run, 25.0);
        let hover = value(&run, "craft.lift");
        let missing = value(&run, "craft.missing");
        to(&mut run, 60.0);
        (run, hover, missing)
    };
    let (one, ..) = fly("", &[]);
    let (four, ..) = fly(", separate = true", &[]);
    for name in [
        "soc",
        "voltage",
        "cruise",
        "E_winding",
        "E_wake",
        "E_pull",
        "E_switching",
        "E_cells",
        "T_motor",
        "T_controller",
        "P_cruise",
    ] {
        let name = format!("craft.{name}");
        close(&name, value(&one, &name), value(&four, &name), 1e-5);
    }
    let fault = "craft.lift_drive(2).controller.off(from = 15 s)";
    let (failed, hover, missing) = fly(", separate = true", &[fault]);
    close("lift of three drives", hover, 0.75 * 24.5, 1e-3);
    close("missing", missing, 0.25 * 24.5, 1e-3);
    assert!(warnings(&failed).iter().any(|text| text.contains("lift_drive(2)")));
    close("cruise goes on", value(&failed, "craft.cruise"), value(&four, "craft.cruise"), 1e-3);
}

/// Both kinds of drives with a throttle from a table, on one battery.
#[test]
fn a_vtol_flight_can_give_the_throttles() {
    let mut run = open(&vtol("throttle", ""), &[], 400.0);
    to(&mut run, 400.0);
    let volts = value(&run, "craft.voltage");
    for (kind, throttle, count, drive) in
        [("lift", 0.6, 4.0, "lift_drive"), ("cruise", 0.4, 1.0, "cruise_drive")]
    {
        let power = value(&run, &format!("craft.P_{kind}"));
        let own = volts - 3e-3 * power / volts / count;
        let winding = value(&run, &format!("craft.{drive}.T_motor"));
        let separate = forwards(throttle, 0.0, SEA, own, winding);
        close(kind, value(&run, &format!("craft.{kind}")), count * separate.thrust, 5e-3);
        close("its power", power, count * separate.power, 5e-3);
    }
}

/// Cruise and lift of the other aircraft against the calculation backwards.
#[test]
fn cruise_takes_the_power_that_a_calculation_backwards_says() {
    let text = include_str!("../../../../packs/propulsion/examples/flight_aeroplane.scape");
    let mut plane = open(text, &[], 1320.0);
    to(&mut plane, 1000.0);
    // At 300 m the standard atmosphere has 1.1901 kg/m^3 and 286.2 K.
    let separate = backwards(3.0, 16.0, 1.1901, value(&plane, "plane.voltage"), 286.2, true);
    close("aeroplane, power", value(&plane, "plane.drive.power"), separate.power, 5e-3);
    close("aeroplane, speed", value(&plane, "plane.drive.w"), separate.w, 1e-3);
    close("aeroplane, winding", value(&plane, "plane.T_motor"), separate.winding, 2e-3);

    let text = include_str!("../../../../packs/propulsion/examples/flight_vtol.scape");
    let mut craft = open(text, &[], 660.0);
    to(&mut craft, 28.0);
    let hover = (value(&craft, "craft.P_lift"), value(&craft, "craft.voltage"));
    assert!(value(&craft, "craft.cruise").abs() < 1e-3 && value(&craft, "craft.P_cruise") < 0.1);
    // The motor is not warm yet: between the two temperatures the power differs by 2 %.
    let [cold, settled] = [false, true]
        .map(|settled| 4.0 * backwards(24.5 / 4.0, 0.0, 1.2195, hover.1, 288.0, settled).power);
    println!("lift: {} W, between {cold} W and {settled} W", hover.0);
    assert!(hover.0 > 0.997 * cold && hover.0 < 1.003 * settled);
    to(&mut craft, 590.0);
    let separate = backwards(3.5, 18.0, 1.2191, value(&craft, "craft.voltage"), 287.8, true);
    close("cruise, power", value(&craft, "craft.P_cruise"), separate.power, 5e-3);
    assert!(value(&craft, "craft.lift") < 1e-3 && value(&craft, "craft.P_lift") < 0.1);
}

/// A throttle from a table instead of a thrust.
#[test]
fn a_flight_can_give_the_throttle() {
    let flight = "times = {[0, 2, 400], 's'}, thrust_points = {[0, 0, 0], 'N'}, throttle_points = [0, 0.6, 0.6]";
    let text = quadcopter(flight, "follows = propulsion.drives.goal.throttle");
    let mut run = open(&text, &[], 400.0);
    to(&mut run, 400.0);
    let volts = value(&run, "quad.voltage") - 3e-3 * value(&run, "quad.current") / 4.0;
    let separate = forwards(0.6, 0.0, SEA, volts, value(&run, "quad.T_motor"));
    close("thrust", value(&run, "quad.thrust"), 4.0 * separate.thrust, 5e-3);
    close("power", value(&run, "quad.drive.power"), 4.0 * separate.power, 5e-3);
}

/// No step of the solver passes a short climb after a long quiet time, whatever was before it, and two times that the solver
/// cannot tell apart do not stop the count of the rows. The area below the thrust is that of the table.
#[test]
fn a_short_climb_after_a_long_rest_is_not_missed() {
    let jumps = |gap: &str| {
        (
            format!("0, 1000, 1000 + {gap}, 1010, 1010 + {gap}, 30000, 30000.5, 30001"),
            "0, 0, 1, 1, 0, 0, 20, 0",
            20.0,
            2e-4,
        )
    };
    for (times, thrusts, area, tolerance) in [
        ("0, 30000, 30000.5, 30001".to_owned(), "0, 0, 20, 0", 10.0, 1e-4),
        ("0, 1, 2, 3000, 3000.5, 3001".to_owned(), "0, 1, 0, 0, 20, 0", 11.0, 2e-4),
        (
            "0, 1000, 1001, 1010, 1011, 30000, 30000.5, 30001".to_owned(),
            "0, 0, 1, 1, 0, 0, 20, 0",
            20.0,
            2e-4,
        ),
        jumps("1e-9"),
        jumps("1e-11"),
        jumps("1e-12"),
    ] {
        let text = format!(
            "component bench
            components
              plan = propulsion.flights.flight(times = {{[{times}], 's'}}, thrust_points = {{[{thrusts}], 'N'}});
            end
            variables
              area = {{value = {{0, 'N*s'}}, priority = priority.high}};
            end
            equations
              der(area) == plan.thrust;
            end
            end"
        );
        let mut run = open(&text, &[], 40_000.0);
        to(&mut run, 40_000.0);
        close(&format!("area with {times}"), value(&run, "area"), area, tolerance);
    }
}

#[test]
fn wrong_flights_and_aircraft_are_refused() {
    let flight = |options: &str| format!("propulsion.flights.flight({options})");
    let rising = "times must have two or more values that rise";
    refuses(PACKS, &flight("times = {[0, 2, 2], 's'}"), "", rising);
    let length = "thrust_points and throttle_points must have one value for each time";
    refuses(PACKS, &flight("thrust_points = {[0, 1], 'N'}"), "", length);
    refuses(
        PACKS,
        &flight("height_points = {[0, 1], 'm'}"),
        "",
        "height_points must have one value",
    );
    refuses(PACKS, &flight("throttle_points = [0, 2, 0]"), "", "between 0 and 1");
    refuses(
        PACKS,
        "propulsion.flights.vtol_flight(climb_points = {[0, 1], 'm/s'})",
        "",
        "climb_points",
    );
    refuses(PACKS, "propulsion.drives.quadcopter(count = 2.5)", "", "count must be a whole number");
    let cells = "propulsion.drives.quadcopter(cell_factors = [1, 1, 2, 1])";
    refuses(PACKS, cells, "", "separate_cells");
}
