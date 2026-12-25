//! Whole systems made of parts of the library: the examples that its pages show, with
//! accounts of mass and energy from the start to the end.

use rustscape::results::FluidMeter;
use rustscape::solver::Simulator;

use crate::bench::{advance, close, try_run_within};

pub const ACTUATOR: &str = include_str!(
    "../../../rustscape-lang/library/examples/thermal_liquid/hydraulic_actuator.scape"
);
pub const COOLING: &str =
    include_str!("../../../rustscape-lang/library/examples/thermal_liquid/cooling_loop.scape");
pub const PNEUMATICS: &str =
    include_str!("../../../rustscape-lang/library/examples/gas/pneumatic_cylinder.scape");
const WATER: &str =
    include_str!("../../../rustscape-lang/library/examples/thermal_liquid/water_at_work.scape");
pub const REFRIGERATOR: &str = include_str!(
    "../../../rustscape-lang/library/examples/two_phase_fluid/refrigeration_cycle.scape"
);

/// An example as the part `x` of a bench. It also sums up the heat that flows into the
/// system from a thermal reference, which the meter sees only where it arrives.
pub fn system(name: &str, source: &str, heat: &str) -> Simulator {
    let file = format!("{name}.scape");
    let whole = source.trim_end().strip_suffix("end").unwrap();
    let source = format!(
        "{whole}  variables
    heat = {{value = {{0, 'J'}}, priority = priority.high, nominal = {{1, 'kJ'}}}};
  end
  equations
    der(heat) == {heat};
  end
end
"
    );
    let sections = format!("  components\n    x = {name};\n  end");
    try_run_within(1e-7, 1e-10, &[(&file, &source)], &sections)
        .unwrap_or_else(|errors| panic!("{errors}"))
}

pub fn value(run: &Simulator, name: &str) -> f64 {
    run.value(name).unwrap_or_else(|| panic!("there is no `{name}`"))
}

/// Declares that a component contains the fluid of these volumes.
fn fluid(meter: &mut FluidMeter, component: &str, volumes: &[&str]) {
    for (quantity, content) in [("mdot", "mass"), ("energy", "energy")] {
        let names: Vec<String> = volumes.iter().map(|v| format!("{v}.{content}")).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        meter.stores(component, quantity, &names, |v| v.iter().sum()).unwrap();
    }
}

/// Declares both sides of a cylinder. The air of the room pushes against the piston, and
/// the work against it is kept like the energy of a weight.
fn cylinder(meter: &mut FluidMeter, areas: [f64; 2]) {
    for (side, area) in [("x.cylinder.a", areas[0]), ("x.cylinder.b", areas[1])] {
        meter.stores(side, "mdot", &[&format!("{side}.mass")], |v| v[0]).unwrap();
        let names = [format!("{side}.energy"), format!("{side}.x")];
        let names = [names[0].as_str(), names[1].as_str()];
        meter.stores(side, "energy", &names, move |v| v[0] + 101_325.0 * area * v[1]).unwrap();
    }
}

/// Checks that only `sources` give or take anything, and that all that they and the heat
/// put into the system is stored in it. Prints the errors as shares of what moved.
#[track_caller]
fn balanced(meter: &FluidMeter, run: &Simulator, sources: &[&str], share: f64) {
    let report = meter.report(run).unwrap();
    // A segment only sees what it gains or loses, which is little. So the errors are larger
    // shares of that than of what moves through the system.
    let open = report.open(sources, 5e-6_f64.max(share));
    assert!(open.is_empty(), "{open:?}\n{report}");
    for (quantity, heat) in [("mdot", 0.0), ("energy", value(run, "x.heat"))] {
        let accounts = || report.accounts.iter().filter(move |a| a.quantity == quantity);
        let moved = accounts().map(|a| a.exchanged).fold(0.0, f64::max);
        let given = accounts().filter(|a| sources.contains(&a.component.as_str()));
        let given: f64 = heat - given.map(|a| a.received).sum::<f64>();
        let stored: f64 = accounts().map(|a| a.stored).sum();
        let junctions = report.at_junctions(quantity) - heat;
        println!(
            "{quantity}: {moved:.3e} moved, given {given:.6e}, stored {stored:.6e}, \
             error {:.1e}, junctions {:.1e}",
            (given - stored) / moved,
            junctions / moved
        );
        assert!(
            (given - stored).abs() <= share * moved,
            "{given} given, {stored} stored\n{report}"
        );
        assert!(junctions.abs() <= share * moved, "{junctions} at junctions\n{report}");
    }
    println!("{:?}", run.statistics());
}

/// The values come from the balances of volume, force and energy with the equations of
/// openings and pump, solved in another program.
#[test]
fn a_hydraulic_actuator_moves_as_calculated() {
    let mut run = system("hydraulic_actuator", ACTUATOR, "{0, 'W'}");
    let mut meter = FluidMeter::new(run.model());
    fluid(&mut meter, "x.line", &["x.line"]);
    cylinder(&mut meter, [12.5e-4, 8.7e-4]);
    meter.stores("x.load", "energy", &["x.load.v"], |v| 50.0 * v[0] * v[0]).unwrap();
    meter.attach(&mut run).unwrap();
    advance(&mut run, 0.95);
    close(value(&run, "x.rod.v"), 0.197_969, 1e-5);
    close(value(&run, "x.line.p"), 2.0798e6, 1e-4);
    close(value(&run, "x.cylinder.a.p"), 1.7907e6, 1e-4);
    close(value(&run, "x.cylinder.b.p"), 2.4136e5, 1e-4);
    // With the valve closed the rod only creeps by the leaks, and the relief valve takes the
    // whole flow of the pump.
    advance(&mut run, 1.5);
    let held = value(&run, "x.rod.x");
    close(value(&run, "x.relief.mdot"), value(&run, "x.pump.mdot"), 1e-3);
    advance(&mut run, 1.9);
    assert!((value(&run, "x.rod.x") - held).abs() < 1e-4, "{}", value(&run, "x.rod.x") - held);
    advance(&mut run, 2.6);
    close(value(&run, "x.rod.v"), -0.284_954, 1e-4);
    close(value(&run, "x.line.p"), 1.7400e6, 1e-4);
    close(value(&run, "x.cylinder.a.p"), 7.0009e5, 1e-4);
    close(value(&run, "x.cylinder.b.p"), 1.4499e6, 1e-4);
    balanced(&meter, &run, &["x.tank", "x.engine", "x.weight", "x.brake", "x.cylinder.ends"], 1e-6);
    assert!(run.statistics().events < 10, "{:?}", run.statistics());
}

#[test]
fn a_cooling_loop_gives_off_what_enters() {
    let mut run = system("cooling_loop", COOLING, "machine.Q - fins.Q");
    let mut meter = FluidMeter::new(run.model());
    let volumes = [
        "x.tank",
        "x.jacket.cell",
        "x.radiator.cell(1)",
        "x.radiator.cell(2)",
        "x.radiator.cell(3)",
    ];
    for volume in volumes {
        fluid(&mut meter, volume, &[volume]);
    }
    meter.attach(&mut run).unwrap();
    advance(&mut run, 3600.0);
    balanced(&meter, &run, &["x.engine", "x.expansion"], 1e-6);
    // The water takes up 1 kW in the jacket: 1 kW over mass flow and specific heat, which is
    // 4179 J/(kg*K) at 30 degC. It enters as it left the tank.
    let warmer = 1000.0 / (value(&run, "x.pump.mdot") * 4179.0);
    let found = value(&run, "x.hot.S") - value(&run, "x.tank.T");
    close(found, warmer, 5e-3);
    // Fins of 100 W/K to air of 20 degC
    let work = value(&run, "x.pump.t") * 1500.0 * std::f64::consts::PI / 30.0;
    assert!(work > 1.0 && work < 20.0, "{work} W");
    close(value(&run, "x.radiator.H.T") - 293.15, (1000.0 + work) / 100.0, 1e-4);
    // 2.54 l of water, which IAPWS-95 gives 998.2 kg/m^3 at 20 degC and 995.65 at 30 degC
    let lost = meter.report(&run).unwrap();
    let lost = lost.account("x.expansion", "mdot").unwrap().received;
    assert!(lost > 0.004 && lost < 0.012, "{lost} kg");
}

/// The table is that of another program, which integrates the ideal nozzles, the ideal gas
/// of constant temperature and the motion with steps of 1 us.
#[test]
fn a_pneumatic_cylinder_moves_as_calculated() {
    let mut run = system("pneumatic_cylinder", PNEUMATICS, "walls.Q");
    let mut meter = FluidMeter::new(run.model());
    cylinder(&mut meter, [8.04e-4, 6.91e-4]);
    meter.stores("x.load", "energy", &["x.load.v"], |v| 2.5 * v[0] * v[0]).unwrap();
    meter.attach(&mut run).unwrap();
    for (time, x, v, p_a, p_b) in [
        (0.05, 0.027_508, 1.078_204, 533_141.8, 116_022.3),
        (0.1, 0.080_667, 1.004_838, 499_249.8, 146_746.2),
        (0.55, 0.092_631, -0.435_678, 545_389.0, 671_147.8),
        (0.6, 0.062_904, -0.690_964, 491_119.9, 626_396.5),
        (0.65, 0.026_328, -0.761_706, 467_124.0, 609_391.8),
    ] {
        advance(&mut run, time);
        close(value(&run, "x.rod.x"), x, 1e-3);
        close(value(&run, "x.rod.v"), v, 1e-3);
        close(value(&run, "x.cylinder.a.p"), p_a, 1e-3);
        close(value(&run, "x.cylinder.b.p"), p_b, 1e-3);
    }
    advance(&mut run, 1.0);
    let sources = ["x.supply", "x.room", "x.weight", "x.brake", "x.cylinder.ends"];
    balanced(&meter, &run, &sources, 1e-6);
    assert!(run.statistics().events < 100, "{:?}", run.statistics());
}

/// The steady state is that of another program, from `CoolProp` 8.1.0 with the
/// correlations that the pages name and the same mass in the circuit.
#[test]
fn a_refrigeration_cycle_runs_as_calculated() {
    let mut run = system("refrigeration_cycle", REFRIGERATOR, "room.Q + outside.Q");
    let mut meter = FluidMeter::new(run.model());
    let parts = ["condenser", "evaporator"];
    for part in parts {
        let cells = [1, 2].map(|k| format!("x.{part}.tube.cell({k})"));
        fluid(&mut meter, &format!("x.{part}.tube"), &cells.each_ref().map(String::as_str));
        let wall = format!("x.{part}.wall");
        meter.stores(&wall, "energy", &[&format!("{wall}.T")], |v| 385.0 * v[0]).unwrap();
    }
    meter.attach(&mut run).unwrap();
    let mass = |run: &Simulator| -> f64 {
        let cells =
            parts.iter().flat_map(|part| [1, 2].map(|k| format!("x.{part}.tube.cell({k}).mass")));
        cells.map(|name| value(run, &name)).sum()
    };
    advance(&mut run, 0.0);
    let before = mass(&run);
    close(before, 0.148_619_29, 2e-4);
    advance(&mut run, 600.0);
    println!("mass changed by {:.1e}", mass(&run) / before - 1.0);
    close(mass(&run), before, 1e-6);
    for (name, expected) in [
        ("x.evaporator.tube.Q", 1018.689),
        ("x.condenser.tube.Q", -1234.376),
        ("x.compressor.work", 215.687),
        ("x.compressor.mdot", 7.512_006e-3),
        ("x.compressor.A.p", 373_144.9),
        ("x.compressor.B.p", 1_062_012.7),
        ("x.valve.superheat", 4.442_456),
        ("x.condenser.wall.T", 311.379_2),
        ("x.evaporator.wall.T", 286.358_7),
    ] {
        close(value(&run, name), expected, 1e-3);
    }
    balanced(&meter, &run, &["x.motor"], 1e-5);
    assert_eq!(run.statistics().events, 0);
}

/// The oil in front of the piston swings 1200 times in each second by less than
/// anybody can see. That once took 14900 steps in the first second.
#[test]
fn a_tiny_oscillation_of_oil_does_not_keep_the_steps_short() {
    let sections = "  components\n    x = water_at_work;\n  end";
    let mut run = try_run_within(1e-6, 1e-9, &[("water_at_work.scape", WATER)], sections)
        .unwrap_or_else(|errors| panic!("{errors}"));
    advance(&mut run, 1.0);
    let steps = run.statistics().steps;
    assert!(steps < 8000, "{steps}");
}
