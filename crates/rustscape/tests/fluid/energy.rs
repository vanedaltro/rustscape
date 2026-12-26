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

/// What an account of an isothermal liquid must contain. Its flow of energy is the mass
/// flow times the integral of dp/density.
#[track_caller]
fn liquid(sections: &str, until: f64) -> (Simulator, EnergyReport) {
    let mut run = bench(&[], sections);
    let meter = EnergyMeter::new(run.model());
    meter.attach(&mut run).unwrap();
    advance(&mut run, until);
    let (report, doubts) = (meter.report(&run).unwrap(), meter.doubts(&run));
    assert!(doubts.is_empty(), "{}\n{report}", text(&doubts));
    assert!(report.left_out.is_empty(), "{report}");
    assert!(report.accounts.iter().all(|own| own.resolved), "{report}");
    (run, report)
}

/// Water at 20 degC, as the domain describes it.
const WATER: [f64; 2] = [998.21, 2.179e9];

/// A kilogram of pressed water gives back the integral of p dV. Its density grows with
/// exp(p/modulus), so that this is the modulus times the volume times (exp(s) - 1 - s)
/// for the logarithm s of the density.
#[test]
fn a_liquid_is_a_stiff_spring() {
    let (run, report) = liquid(
        "  components
    source = foundation.isothermal_liquid.sources.constant_mass_flow(mdot0 = {1, 'g/s'});
    tank = foundation.isothermal_liquid.elements.reservoir;
    vessel = foundation.isothermal_liquid.elements.constant_volume_chamber(volume = {1, 'l'});
  end
  connections
    connect(tank.A, source.A);
    connect(source.B, vessel.A);
  end",
        2.0,
    );
    let [density, modulus] = WATER;
    let strain = f64::ln_1p(2e-3 / (density * 1e-3));
    assert!((value(&run, "vessel.p") - ROOM - modulus * strain).abs() < 1.0);
    let wanted = modulus * 1e-3 * (strain.exp_m1() - strain);
    // About 4.4 J at 43.6 bar.
    assert!(wanted > 4.0);
    for found in
        [report.account("vessel").unwrap().stored, report.account("source").unwrap().supplied]
    {
        assert!((found / wanted - 1.0).abs() < 1e-6, "{found}, not {wanted}\n{report}");
    }
}

/// Oil whose modulus grows with the pressure, and oil with bubbles: what the source gives
/// is the integral of the pressure over the volume that is lost, here in many small steps.
#[test]
fn oil_with_bubbles_is_a_softer_spring() {
    for (gain, air, index) in
        [(6.0, 0.02, 1.3), (1.0, 0.0, 1.4), (1e-5, 0.0, 1.0), (0.0, 0.1, 1.0), (12.0, 0.005, 1.0)]
    {
        let (run, report) = liquid(
            &format!(
                "  components
    oil = foundation.isothermal_liquid.utilities.properties(rho_L_atm = {{870, 'kg/m^3'}},...
      beta_L_atm = {{1.5e9, 'Pa'}}, beta_gain = {gain}, air_fraction = {air},...
      polytropic_index = {index});
    source = foundation.isothermal_liquid.sources.constant_mass_flow(mdot0 = {{10, 'g/s'}});
    tank = foundation.isothermal_liquid.elements.reservoir;
    vessel = foundation.isothermal_liquid.elements.constant_volume_chamber(volume = {{1, 'l'}});
  end
  connections
    connect(tank.A, source.A, oil.A);
    connect(source.B, vessel.A);
  end"
            ),
            2.0,
        );
        let ratio = air / (1.0 - air);
        // Of a kilogram.
        let volume = |p: f64| {
            let strain = (p - ROOM) / 1.5e9;
            let liquid = if gain == 0.0 {
                f64::exp(-strain)
            } else {
                f64::exp(-f64::ln_1p(gain * strain) / gain)
            };
            (liquid + ratio * (ROOM / p).powf(1.0 / index)) / (870.0 + ratio * 1.2)
        };
        let end = value(&run, "vessel.p");
        let count = 20_000;
        let at = |k: i32| ROOM * (end / ROOM).powf(f64::from(k) / f64::from(count));
        let work: f64 = (0..count)
            .map(|k| {
                let (low, high) = (at(k), at(k + 1));
                (f64::midpoint(low, high) - ROOM) * (volume(low) - volume(high))
            })
            .sum();
        let wanted = value(&run, "vessel.mass") * work;
        assert!(wanted > 0.1, "{wanted}");
        let part = |name: &str| report.account(name).unwrap();
        for found in [part("vessel").stored, part("source").supplied] {
            assert!((found / wanted - 1.0).abs() < 1e-5, "{gain} {air}: {found}, not {wanted}");
        }
    }
}

/// A motor gives the shaft what it takes from the liquid. Only the engine is a source.
#[test]
fn a_hydraulic_motor_is_no_source() {
    let text = include_str!(
        "../../../rustscape-lang/library/examples/isothermal_liquid/hydrostatic_drive.scape"
    );
    let sections = &text[text.find("  components").unwrap()..text.rfind("end").unwrap()];
    let sections = ["reservoir", "fixed_", "constant_volume"].iter().fold(
        sections.to_owned(),
        |text, name| {
            text.replace(
                &format!(" = {name}"),
                &format!(" = foundation.isothermal_liquid.elements.{name}"),
            )
        },
    );
    let (run, report) = liquid(&sections, 10.0);
    let part = |name: &str| report.account(name).unwrap();
    let engine = part("engine").supplied;
    for own in report.accounts.iter().filter(|own| own.component != "engine") {
        assert!(own.supplied < 1e-6 * engine, "`{}`\n{report}", own.component);
    }
    // What the shaft of each machine moved comes from elsewhere: the brake and the wheel
    // got it from the motor.
    let output = part("brake").dissipated + part("wheel").stored;
    let losses = part("pump").dissipated + part("motor").dissipated;
    let missing = engine - output - losses - part("line").stored;
    assert!(output > 0.5 * engine && missing.abs() < 1e-6 * engine, "{missing}\n{report}");
    // The liquid of the line is a spring again.
    let [density, modulus] = WATER;
    let strain = (value(&run, "line.p") - ROOM) / modulus;
    let volume = value(&run, "line.mass") / (density * strain.exp());
    let wanted = modulus * volume * (strain.exp_m1() - strain);
    let found = part("line").stored;
    assert!((found / wanted - 1.0).abs() < 1e-5, "{found}, not {wanted}");
}

/// Water that is let go in a pipe with inertia stores m v^2/2 in each piece, and the
/// friction loses the rest of what enters.
#[test]
fn moving_water_has_kinetic_energy() {
    let (run, report) = liquid(
        "  components
    high = foundation.isothermal_liquid.elements.reservoir(p0 = {3, 'bar'});
    low = foundation.isothermal_liquid.elements.reservoir;
    line = foundation.isothermal_liquid.elements.pipe(length = {10, 'm'}, diameter = {20, 'mm'},
      inertia = true);
  end
  connections
    connect(high.A, line.A);
    connect(line.B, low.A);
  end",
        0.3,
    );
    let area = std::f64::consts::PI * 0.02 * 0.02 / 4.0;
    let kinetic: f64 = ["line.rub(1)", "line.rub(2)"]
        .map(|piece| {
            let flow = value(&run, &format!("{piece}.mdot"));
            let own = 5.0 * flow * flow / (2.0 * area * WATER[0]);
            let found = report.account(piece).unwrap();
            assert!((found.stored - own).abs() < 1e-9 * own, "{piece}: {own}\n{report}");
            assert!(found.dissipated > 0.0 && found.gained < 1e-6 * own, "{piece}\n{report}");
            own
        })
        .iter()
        .sum();
    assert!(kinetic > 1.0, "{kinetic}");
}

/// Chambers with a moving wall, also against another pressure than that of the domain.
#[test]
fn chambers_of_liquid_say_what_they_store() {
    for (kind, port, motion) in [
        ("translational", "translational.reference.V", "velocity(v0 = {0.01, 'm/s'})"),
        ("rotational", "rotational.reference.W", "angular_velocity(w0 = {0.1, 'rad/s'})"),
    ] {
        let (part, node) = port.rsplit_once('.').unwrap();
        let (_, report) = liquid(
            &format!(
                "  components
    x = foundation.isothermal_liquid.elements.{kind}_mechanical_converter(
      p_environment = {{1.5, 'bar'}});
    drive = foundation.mechanical.sources.constant_{motion};
    ground = foundation.mechanical.{part};
    supply = foundation.isothermal_liquid.elements.reservoir(p0 = {{4, 'bar'}});
    neck = foundation.isothermal_liquid.elements.flow_resistance;
  end
  connections
    connect(drive.R, x.R);
    connect(drive.C, x.C, ground.{node});
    connect(supply.A, neck.A);
    connect(neck.B, x.A);
  end"
            )
            .replace("converter(\n", "converter(...\n"),
            2.0,
        );
        let own = report.account("x").unwrap();
        let open = own.gained.max(own.lost) / own.exchanged;
        assert!(own.exchanged > 1.0 && open < 1e-6, "{kind}: {open:e}\n{report}");
    }
}
