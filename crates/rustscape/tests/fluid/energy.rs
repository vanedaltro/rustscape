//! Energy accounts of whole systems, which must close without a word about any part.
//!
//! What a system stores follows from its state alone and what its sources give from their
//! accounts, so that both are found in different ways and must agree.

use rustscape::results::{EnergyMeter, EnergyReport};
use rustscape::solver::Simulator;

use crate::bench::{advance, run as bench, text, try_run_within};
use crate::systems::{ACTUATOR, COOLING, PNEUMATICS, REFRIGERATOR, system, value};

/// Pressure of the environment, against which pistons work.
const ROOM: f64 = 101_325.0;

/// Runs a system and checks its accounts: everything is resolved, nothing is left out, only
/// `givers` bring in energy or lose it, and what they and the thermal references give is
/// what `stored` has gained. Errors are shares of the most that passed one component.
#[track_caller]
fn balanced(
    run: &mut Simulator,
    until: f64,
    givers: &[&str],
    stored: impl Fn(&Simulator) -> f64,
    share: f64,
) -> EnergyReport {
    let meter = EnergyMeter::new(run.model());
    meter.attach(run).unwrap();
    advance(run, 0.0);
    let before = stored(run);
    advance(run, until);
    let report = meter.report(run).unwrap();
    assert!(report.left_out.is_empty(), "{report}");
    assert!(meter.doubts(run).is_empty(), "{}", text(&meter.doubts(run)));
    let moved = report.accounts.iter().map(|own| own.exchanged).fold(0.0, f64::max);
    for own in &report.accounts {
        assert!(own.resolved, "`{}` is not resolved\n{report}", own.component);
        if !givers.contains(&own.component.as_str()) {
            let open = own.gained.max(own.lost);
            assert!(open <= share * moved, "`{}`: {open:e}\n{report}", own.component);
        }
    }
    let given = |name: &&str| report.account(name).unwrap().absorbed;
    let given: f64 = -givers.iter().map(given).sum::<f64>();
    let kept = stored(run) - before;
    println!(
        "{moved:.3e} J moved, {given:.9e} J given, {kept:.9e} J stored, open {:.1e}",
        report.imbalance() / moved
    );
    assert!((given - kept).abs() <= share * moved, "{given} given, {kept} stored\n{report}");
    assert!(report.imbalance().abs() <= share * moved, "{report}");
    // The stops of a cylinder are givers that also hold a little.
    let others = report.accounts.iter().filter(|own| !givers.contains(&own.component.as_str()));
    let others: f64 = others.map(|own| own.stored).sum();
    assert!((others - kept).abs() <= share * moved, "{others} stored, not {kept}\n{report}");
    assert!(report.total().heat.abs() <= share * moved, "{report}");
    report
}

/// The heat that the thermal reference gave, which the bench integrates too.
#[track_caller]
fn heat_agrees(run: &Simulator, report: &EnergyReport, share: f64) {
    let (reference, heat) = (report.account("x.zero").unwrap(), value(run, "x.heat"));
    let moved = report.accounts.iter().map(|own| own.exchanged).fold(0.0, f64::max);
    assert!((reference.heat - heat).abs() <= share * moved, "{heat} J\n{report}");
}

/// The energy of the fluid in some volumes.
fn contents(run: &Simulator, volumes: &[&str]) -> f64 {
    volumes.iter().map(|name| value(run, &format!("{name}.energy"))).sum()
}

/// The same for both sides of a cylinder, with the work against the environment.
fn cylinder(run: &Simulator, areas: [f64; 2]) -> f64 {
    let side = |(name, area): (&str, f64)| {
        contents(run, &[name]) + ROOM * area * value(run, &format!("{name}.x"))
    };
    ["x.cylinder.a", "x.cylinder.b"].into_iter().zip(areas).map(side).sum()
}

#[test]
fn a_hydraulic_actuator_closes() {
    let mut run = system("hydraulic_actuator", ACTUATOR, "{0, 'W'}");
    let givers = ["x.tank", "x.engine", "x.weight", "x.brake", "x.cylinder.ends"];
    let stored = |run: &Simulator| {
        contents(run, &["x.line"])
            + cylinder(run, [12.5e-4, 8.7e-4])
            + 50.0 * value(run, "x.load.v").powi(2)
    };
    let report = balanced(&mut run, 2.6, &givers, stored, 1e-6);
    // The pump hands on all work as energy of the oil; the friction in it stays there.
    let [engine, pump] = ["x.engine", "x.pump"].map(|name| report.account(name).unwrap());
    assert!(engine.supplied > 3e3 && pump.exchanged > engine.supplied, "{report}");
}

#[test]
fn a_cooling_loop_closes() {
    let mut run = system("cooling_loop", COOLING, "machine.Q - fins.Q");
    let volumes = [
        "x.tank",
        "x.jacket.cell",
        "x.radiator.cell(1)",
        "x.radiator.cell(2)",
        "x.radiator.cell(3)",
    ];
    let givers = ["x.engine", "x.expansion", "x.zero"];
    let report = balanced(&mut run, 3600.0, &givers, |run| contents(run, &volumes), 1e-6);
    heat_agrees(&run, &report, 1e-6);
}

#[test]
fn a_pneumatic_cylinder_closes() {
    let mut run = system("pneumatic_cylinder", PNEUMATICS, "walls.Q");
    let givers = ["x.supply", "x.room", "x.weight", "x.brake", "x.cylinder.ends", "x.zero"];
    let stored =
        |run: &Simulator| cylinder(run, [8.04e-4, 6.91e-4]) + 2.5 * value(run, "x.load.v").powi(2);
    let report = balanced(&mut run, 1.0, &givers, stored, 1e-6);
    heat_agrees(&run, &report, 1e-6);
}

#[test]
fn a_refrigeration_cycle_closes() {
    let mut run = system("refrigeration_cycle", REFRIGERATOR, "room.Q + outside.Q");
    let parts = ["x.condenser", "x.evaporator"];
    let stored = |run: &Simulator| {
        let part = |part: &str| {
            let cells = [1, 2].map(|k| format!("{part}.tube.cell({k})"));
            contents(run, &cells.each_ref().map(String::as_str))
                + 385.0 * value(run, &format!("{part}.wall.T"))
        };
        parts.map(part).iter().sum()
    };
    // The energy in the fluid follows what enters with a delay, which the accounts see.
    let report = balanced(&mut run, 600.0, &["x.motor", "x.zero"], stored, 1e-5);
    heat_agrees(&run, &report, 1e-5);
}

/// 2 l of air are warmed by 100 W for 10 s in a rigid vessel, and lose heat through a wall to
/// a reference. An ideal gas gains its mass times `c_v` per kelvin.
#[test]
fn a_heated_vessel_stores_what_the_wall_does_not_pass() {
    let mut run = bench(
        &[],
        "  components
    vessel = foundation.gas.elements.constant_volume_chamber(volume = {2, 'l'});
    heater = foundation.thermal.sources.constant_heat_flow(Q0 = {100, 'W'});
    wall = foundation.thermal.elements.resistance(resistance = {1, 'K/W'});
    room = foundation.thermal.sources.constant_temperature(T0 = {293.15, 'K'});
    zero = foundation.thermal.elements.reference;
  end
  connections
    connect(zero.H, heater.A, room.A);
    connect(heater.B, wall.A, vessel.H);
    connect(wall.B, room.B);
  end",
    );
    let meter = EnergyMeter::new(run.model());
    meter.attach(&mut run).unwrap();
    advance(&mut run, 10.0);
    let report = meter.report(&run).unwrap();
    let density = ROOM / (287.117 * 293.15);
    let capacity = density * 2e-3 * (1004.7 - 287.117);
    // The wall and the gas are a lag of first order. The solver starts at 293.15 K.
    let decay = f64::exp(-10.0 / capacity);
    let kept = 100.0 * capacity * (1.0 - decay);
    let account = |name: &str| report.account(name).unwrap();
    let near = |found: f64, wanted: f64| {
        assert!((found - wanted).abs() < 1e-2, "{found} instead of {wanted}\n{report}");
    };
    near(account("vessel").stored, kept);
    near(account("vessel").heat, -kept);
    near(account("vessel").dissipated + account("vessel").supplied, 0.0);
    // Through the reference go the 1000 J of the heater and back what the wall passes.
    near(account("zero").supplied, kept);
    near(account("zero").heat, kept);
    assert!(report.left_out.is_empty() && meter.doubts(&run).is_empty(), "{report}");
}

/// Every part of the library that holds a fluid, driven so that everything in it changes.
#[test]
fn volumes_of_every_domain_say_what_they_store() {
    for domain in ["gas", "thermal_liquid", "two_phase_fluid", "moist_air"] {
        for (kind, port, motion) in [
            ("translational", "translational.reference", "velocity(v0 = {0.01, 'm/s'})"),
            ("rotational", "rotational.reference", "angular_velocity(w0 = {0.1, 'rad/s'})"),
        ] {
            let fixed = if kind == "rotational" { "W" } else { "V" };
            let volume =
                if domain == "two_phase_fluid" { "" } else { "dead_volume = {1e-4, 'm^3'}" };
            let sections = format!(
                "  components
    x = foundation.{domain}.elements.{kind}_mechanical_converter({volume});
    drive = foundation.mechanical.sources.constant_{motion};
    ground = foundation.mechanical.{port};
    supply = foundation.{domain}.elements.reservoir;
    neck = foundation.{domain}.elements.flow_resistance;
    warm = foundation.thermal.sources.constant_temperature(T0 = {{310, 'K'}});
    wall = foundation.thermal.elements.resistance(resistance = {{0.1, 'K/W'}});
    zero = foundation.thermal.elements.reference;
  end
  connections
    connect(drive.R, x.R);
    connect(drive.C, x.C, ground.{fixed});
    connect(supply.A, neck.A);
    connect(neck.B, x.A);
    connect(zero.H, warm.A);
    connect(warm.B, wall.A);
    connect(wall.B, x.H);
  end"
            );
            let mut run = try_run_within(1e-7, 1e-9, &[], &sections)
                .unwrap_or_else(|errors| panic!("{domain} {kind}: {errors}"));
            let meter = EnergyMeter::new(run.model());
            meter.attach(&mut run).unwrap();
            advance(&mut run, 2.0);
            let (report, doubts) = (meter.report(&run).unwrap(), meter.doubts(&run));
            let own = report.account("x").unwrap();
            assert!(doubts.is_empty(), "{domain} {kind}: {}\n{report}", text(&doubts));
            assert!(own.resolved && report.left_out.is_empty(), "{domain} {kind}\n{report}");
            let open = own.gained.max(own.lost) / own.exchanged;
            println!("{domain} {kind}: open {open:.1e} of {:.3e} J", own.exchanged);
            assert!(own.exchanged > 1.0 && open < 1e-4, "{domain} {kind}: {open:e}\n{report}");
        }
    }
}
