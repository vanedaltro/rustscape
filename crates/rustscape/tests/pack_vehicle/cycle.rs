//! The whole urban cycle, run once: the speed, the balance of the energies, and
//! the consumption against [`crate::by_hand`].

use std::sync::Arc;

use rustscape::solver::{Sample, Simulator};

use crate::bench::text;
use crate::{by_hand, car, simulator, trace};

/// A sign and two variables whose product is a power. The second can be missing.
type Term = (f64, &'static str, &'static str);

/// Powers that are integrated along the run, each as a sum.
const POWERS: [(&str, &[Term]); 17] = [
    ("chemical", &[(-1.0, "pack.cells.store.v", "pack.cells.store.i")]),
    ("entropy", &[(1.0, "pack.cells.store.heat", "")]),
    ("cells", &[(1.0, "pack.cells.heat", "")]),
    ("joints", &[(1.0, "pack.joints.v", "pack.joints.i")]),
    ("terminals", &[(1.0, "P", "")]),
    ("aux", &[(1.0, "others.v", "others.i")]),
    ("inverter", &[(1.0, "drive.inverter.loss", "")]),
    ("machine", &[(1.0, "drive.machine.loss", "")]),
    ("gears", &[(1.0, "gear.heat", ""), (1.0, "final.heat", "")]),
    // The torques at the ports of the differential act on it.
    ("wheels", &[(-1.0, "final.t_A", "left.w"), (-1.0, "final.t_B", "right.w")]),
    (
        "brakes",
        &[
            (1.0, "brake_left.heat", ""),
            (1.0, "brake_right.heat", ""),
            (1.0, "brake_rear.heat", ""),
        ],
    ),
    (
        "tyres",
        &[(1.0, "tyre_left.heat", ""), (1.0, "tyre_right.heat", ""), (1.0, "tyre_rear.heat", "")],
    ),
    ("air", &[(1.0, "body.air_drag", "body.v")]),
    (
        "coolant",
        &[(1.0, "pack.wall.Q", ""), (1.0, "drive.wall_i.Q", ""), (1.0, "drive.wall_m.Q", "")],
    ),
    ("forward", &[(1.0, "drive.machine.t", "drive.machine.w")]),
    ("time", &[]),
    ("beyond", &[]),
];

struct Driven {
    run: Simulator,
    warned: bool,
}

impl Driven {
    fn total(&self, name: &str) -> f64 {
        self.run.totals()[POWERS.iter().position(|(power, _)| *power == name).unwrap()]
    }

    fn value(&self, name: &str) -> f64 {
        self.run.value(&format!("car.{name}")).unwrap_or_else(|| panic!("no variable `{name}`"))
    }
}

fn drive() -> Driven {
    let mut run = simulator(&car("vehicle.cycles.urban", ""));
    let model = run.model();
    let names: Vec<String> =
        (0..model.symbol_count()).map(|k| model.name(model.symbol_at(k))).collect();
    let place = |name: &str| {
        let name = format!("car.{name}");
        names.iter().position(|n| *n == name).unwrap_or_else(|| panic!("no variable `{name}`"))
    };
    let powers: Vec<Vec<(f64, usize, Option<usize>)>> = POWERS
        .iter()
        .map(|(_, terms)| {
            let factor = |name: &str| (!name.is_empty()).then(|| place(name));
            terms.iter().map(|(sign, a, b)| (*sign, place(a), factor(b))).collect()
        })
        .collect();
    let (speeds, v) = (trace::speeds(), place("v"));
    let tally = move |samples: &[Sample<'_>], totals: &mut [f64]| {
        let (last, sums) = totals.split_last_mut().unwrap();
        for sample in samples {
            for (total, terms) in sums.iter_mut().zip(&powers) {
                for (sign, a, b) in terms {
                    let power = sample.values[*a] * b.map_or(1.0, |b| sample.values[b]);
                    *total += sample.weight * sign * power;
                }
            }
            sums[POWERS.len() - 2] += sample.weight;
            // How close the speed came to its limits. A total begins at zero, so
            // this counts from 2 mph below, which no speed on the cycle reaches.
            let nearest = trace::beyond(&speeds, sample.time, sample.values[v]) + 0.894_08;
            *last = last.max(nearest);
        }
    };
    run.set_tally(POWERS.len(), Arc::new(tally));
    run.advance(1369.0).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    let warned = !run.warnings().is_empty();
    Driven { run, warned }
}

/// Compares two energies in joules.
#[track_caller]
fn balance(what: &str, one: f64, other: f64, allowed: f64) {
    assert!((one - other).abs() <= allowed, "{what}: {one} J and {other} J");
}

/// Energy between two states of charge of 3456 cells of 5 A*hr, from the area
/// below the table of their voltage at 25 degC.
fn below_the_curve(from: f64, to: f64) -> f64 {
    // The voltage is 4.03 V at 0.8 and 4.09 V at 0.9.
    let volts = 4.03 + 0.06 * (f64::midpoint(from, to) - 0.8) / 0.1;
    3456.0 * 18_000.0 * volts * (from - to)
}

fn check_balance(done: &Driven) {
    let total = |name: &str| done.total(name);
    // A permille of the energy that moved is 5 kJ; this allows a tenth of it.
    let allowed = 1e-4 * total("chemical");
    // Capacitors of the cells: 1 and 50 kF in each cell, in 96 rows of 36.
    let pair = |name: &str, farad: f64| {
        let volts = done.value(&format!("pack.cells.{name}.v")) / 96.0;
        3456.0 * farad * volts * volts / 2.0
    };
    let pairs = pair("fast", 1000.0) + pair("slow", 50_000.0);
    let losses = total("cells") - total("entropy");
    let battery = total("chemical") - losses - pairs - total("joints");
    balance("the battery", battery, total("terminals"), allowed);
    let to_soc = done.value("soc");
    // The entropy adds less than a tenth of a permille.
    balance("the charge", below_the_curve(0.9, to_soc), total("chemical"), 5.0 * allowed);

    // The car stands at both ends, so only the capacitor of the inverter and the
    // currents of the machine could keep something: less than 40 J.
    let electric = total("aux") + total("inverter") + total("machine") + total("gears");
    balance("the drive", total("wheels") + electric, total("terminals"), allowed + 40.0);
    let road = total("brakes") + total("tyres") + total("air");
    balance("the road", total("wheels"), road, allowed);

    // The heat is in the parts or went to the coolant.
    let warm = |name: &str, capacity: f64| capacity * (done.value(name) - 298.15);
    let kept = warm("pack.T", 3456.0 * 70.0)
        + warm("pack.plate.T", 30e3)
        + warm("drive.T_inverter", 3e3)
        + warm("drive.T_machine", 20e3);
    let made = total("cells") + total("inverter") + total("machine");
    balance("the heat", made, kept + total("coolant"), allowed);
    assert!(done.value("drive.T_inverter") > 299.0 && done.value("drive.T_machine") > 299.0);
}

#[test]
fn an_electric_car_completes_the_urban_cycle() {
    let done = drive();
    assert!(!done.warned, "{}", text(done.run.warnings()));
    assert!((done.total("time") - 1369.0).abs() < 1e-6);
    let beyond = done.total("beyond") - 0.894_08;
    assert!(beyond < 0.0, "the car is {beyond} m/s outside of the permitted speeds");
    assert!(done.value("v").abs() < 1e-6, "the car does not stand at the end");
    balance("the meter in the car", done.value("used"), done.total("terminals"), 100.0);
    check_balance(&done);

    let speeds = trace::speeds();
    let hand = by_hand::follow(|time| trace::at(&speeds, time), 1369.0);
    let compared = [
        ("terminals", hand.battery, 0.02),
        ("aux", hand.aux, 0.001),
        ("joints", hand.joints, 0.05),
        ("inverter", hand.inverter, 0.05),
        ("machine", hand.machine, 0.05),
        ("gears", hand.gears, 0.05),
        ("tyres", hand.tyres, 0.05),
        ("air", hand.air, 0.02),
    ];
    let shown: Vec<String> = compared
        .iter()
        .map(|(name, by_hand, _)| {
            format!("{name}: {:.0} J, by hand {by_hand:.0} J", done.total(name))
        })
        .collect();
    println!(
        "{}\nbrakes: {:.0} J, by hand {:.0} J",
        shown.join("\n"),
        done.total("brakes"),
        hand.brakes
    );
    println!("nearest to a limit: {beyond:.3} m/s; {:?}", done.run.statistics());
    for (name, by_hand, allowed) in compared {
        let error = done.total(name) / by_hand - 1.0;
        assert!(error.abs() < allowed, "{name} differs by {error}:\n{}", shown.join("\n"));
    }
}

/// A stop from 15 m/s within 12 s, as in the example `braking`. With the disk
/// brakes alone, the battery only loses energy.
#[test]
fn braking_charges_the_battery() {
    let plan = "foundation.signal.sources.time_table(t_table = {[0, 12], 's'}, y_table = {[15, 0], 'm/s'})";
    let used = |options: &str| {
        let mut run = simulator(&car(plan, &format!("v_start = {{15, 'm/s'}}{options}")));
        run.advance(12.0).unwrap_or_else(|errors| panic!("{}", text(&errors)));
        run.value("car.used").unwrap()
    };
    let hand = by_hand::follow(|time| (15.0 - 1.25 * time, -1.25), 12.0);
    let simulated = used("");
    println!("{simulated} J, by hand {hand:?}");
    assert!(simulated < -100e3, "{simulated} J");
    assert!((simulated / hand.battery - 1.0).abs() < 0.02, "{simulated} J, by hand {hand:?}");
    assert!(used(", regeneration = 0") > 12.0 * 300.0);
}

/// In hard braking, the machine takes `P_charge` at its shaft and no more. The torque
/// follows with a lag of 50 ms, in which the speed changes by some 3 %.
#[test]
fn the_machine_charges_with_the_power_allowed() {
    let plan = "foundation.signal.sources.constant(c = {0, 'm/s'})";
    for kilowatts in [20.0, 50.0] {
        let options = format!("v_start = {{25, 'm/s'}}, P_charge = {{{kilowatts}, 'kW'}}");
        let mut run = simulator(&car(plan, &options));
        run.advance(1.0).unwrap_or_else(|errors| panic!("{}", text(&errors)));
        let value = |name: &str| run.value(&format!("car.{name}")).unwrap();
        let shaft = -value("drive.machine.t_e") * value("drive.machine.w");
        assert!((shaft / 1e3 / kilowatts - 1.0).abs() < 0.04, "{shaft} W, not {kilowatts} kW");
        assert!(-value("P") < 1e3 * kilowatts, "{} W reach the battery", -value("P"));
        assert!(value("blending.p") > 0.0, "the disk brakes do not help");
    }
}
