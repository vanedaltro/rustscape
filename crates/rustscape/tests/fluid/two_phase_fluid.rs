use std::f64::consts::PI;

use rustscape::compiler::{Options, compile};
use rustscape::language::model::Project;
use rustscape::results::FluidMeter;
use rustscape::solver::Simulator;

use crate::bench::{advance, close, run, text, try_run, try_run_within};

const PATH: &str = "foundation.two_phase_fluid";

/// Sections of a bench in which `@` stands for the library of the domain and `#`
/// for the choices of a start.
fn expand(sections: &str) -> String {
    sections.replace('@', PATH).replace('#', "foundation.enum.start_of_fluid")
}

#[track_caller]
fn value(run: &Simulator, name: &str) -> f64 {
    run.value(name).unwrap_or_else(|| panic!("no value of {name}"))
}

/// Says what a component contains, as the sum over its volumes.
fn contents(meter: &mut FluidMeter, parts: &[(&str, &[&str])]) {
    for (component, volumes) in parts {
        for (quantity, content) in [("mdot", "mass"), ("energy", "energy")] {
            let names: Vec<String> = volumes.iter().map(|v| format!("{v}.{content}")).collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            meter.stores(component, quantity, &names, |v| v.iter().sum()).unwrap();
        }
    }
}

/// Temperature, specific volume and quality for a pressure and an energy.
type State = (f64, f64, f64, f64, f64);

/// From `CoolProp` 8.1.0. A quality of -1 means that there is one phase only.
const WATER: [State; 12] = [
    (2e3, 5e4, 285.0527, 1.000_535_9e-3, -1.0),
    (1e5, 3e5, 344.8159, 1.023_745_4e-3, -1.0),
    (5e6, 1e6, 506.4500, 1.212_624_4e-3, -1.0),
    (1.5e7, 1.5e6, 603.7929, 1.544_255_4e-3, -1.0),
    (2e3, 1e6, 290.6447, 2.669_116_2e1, 0.398_445),
    (1e5, 1.5e6, 372.7559, 8.787_161_1e-1, 0.518_448),
    (5e6, 2e6, 537.0907, 2.372_194_6e-2, 0.587_942),
    (1.5e7, 2.2e6, 615.3054, 7.788_416_5e-3, 0.706_275),
    (2e3, 2.5e6, 361.7630, 8.345_175_2e1, -1.0),
    (1e5, 2.8e6, 566.2616, 2.606_829_5, -1.0),
    (5e6, 3e6, 722.8325, 6.328_937_5e-2, -1.0),
    (1.5e7, 3.2e6, 868.5714, 2.474_447_2e-2, -1.0),
];

/// The same with an enthalpy of 200 kJ/kg for the saturated liquid at 0 degC.
const R134A: [State; 12] = [
    (2e4, 1.5e5, 216.7401, 8.931_438_2e-2, 0.101_860),
    (3e5, 1.8e5, 258.1849, 7.445_156_1e-4, -1.0),
    (1e6, 2.2e5, 288.3349, 8.030_262_1e-4, -1.0),
    (3e6, 3e5, 343.0386, 9.858_695_8e-4, -1.0),
    (2e4, 2.5e5, 216.7401, 4.876_985_0e-1, 0.559_705),
    (3e5, 3e5, 273.8221, 3.811_990_4e-2, 0.557_986),
    (1e6, 3.5e5, 312.5376, 1.372_990_0e-2, 0.661_311),
    (3e6, 3.8e5, 359.3533, 3.655_791_0e-3, 0.607_366),
    (2e4, 3.9e5, 282.2138, 1.144_236_5, -1.0),
    (3e5, 4.2e5, 325.3422, 8.439_462_9e-2, -1.0),
    (1e6, 4.5e5, 367.1171, 2.691_676_3e-2, -1.0),
    (3e6, 4.8e5, 413.1060, 8.934_594_7e-3, -1.0),
];

#[test]
fn states_agree_with_an_independent_program() {
    for (fluid, states) in [("water", WATER), ("r134a", R134A)] {
        for (p, u, temperature, volume, quality) in states {
            let mut run = run(
                &[],
                &expand(&format!(
                    "  components
    c = @.elements.constant_volume_chamber(p.value = {{{p}, 'Pa'}}, start = #.energy, ...
        u_start = {{{u}, 'J/kg'}});
    f = @.utilities.{fluid};
  end
  connections
    connect(c.A, f.A);
  end"
                )),
            );
            advance(&mut run, 0.0);
            close(value(&run, "c.v"), volume, 1e-3);
            close(value(&run, "c.T"), temperature, 1e-4);
            let single = value(&run, "c.quality");
            let expected = if quality < 0.0 { single.round() } else { quality };
            assert!((single - expected).abs() < 2e-4, "{fluid} at {p} Pa: {single}");
        }
    }
}

/// Fluid under a free piston, which holds the pressure, takes up heat at a
/// constant rate from `cold` to `warm`.
fn isobar(fluid: &str, pressure: f64, (cold, warm): (f64, f64), heat: f64) -> Simulator {
    let (start, sign) = if heat > 0.0 { (cold, "") } else { (warm, "-") };
    run(
        &[],
        &expand(&format!(
            "  components
    c = @.elements.translational_converter(p_env = {{{pressure}, 'Pa'}}, dead_volume = {{1e-6, 'm^3'}}, ...
        p.value = {{{pressure}, 'Pa'}}, T_start = {{{start}, 'K'}});
    f = @.utilities.{fluid};
    q = foundation.thermal.sources.constant_heat_flow(Q0 = {{{sign}1, 'W'}});
    zero = foundation.thermal.elements.reference;
    rod = foundation.mechanical.translational.free_end;
    wall = foundation.mechanical.translational.reference;
  end
  connections
    connect(c.A, f.A);
    connect(c.R, rod.V);
    connect(c.C, wall.V);
    connect(zero.H, q.A);
    connect(q.B, c.H);
  end"
        )),
    )
}

/// The heat from liquid to vapour and back is the mass times the difference of the
/// enthalpies, 2339.436 kJ/kg for water from 90 to 120 degC at 1 atm and
/// 209.3219 kJ/kg for R134a at 5 bar from 10 K below to 10 K above saturation,
/// both from `CoolProp` 8.1.0. Nothing jumps on the way.
#[test]
fn evaporation_and_condensation_take_the_heat_of_the_tables() {
    let saturated = 288.884_64;
    for (fluid, pressure, ends, boiling, difference) in [
        ("water", 101_325.0, (363.15, 393.15), 373.1243, 2_339_436.4),
        ("r134a", 5e5, (saturated - 10.0, saturated + 10.0), saturated, 209_321.9),
    ] {
        for heat in [1.0, -1.0] {
            let mut run = isobar(fluid, pressure, ends, heat);
            advance(&mut run, 0.0);
            let duration = value(&run, "c.mass") * difference;
            let (mut last, mut flat) = (value(&run, "c.T"), 0);
            for step in 1..=200 {
                advance(&mut run, duration * f64::from(step) / 200.0);
                let now = value(&run, "c.T");
                // Smooth passages may bend the temperature, but never turn it back.
                assert!((now - last) * heat > -1e-6, "{fluid}: from {last} to {now}");
                assert!((now - last).abs() < 0.25 * (ends.1 - ends.0), "{fluid}: jump to {now}");
                flat += i32::from((now - boiling).abs() < 0.01);
                last = now;
            }
            let end = if heat > 0.0 { ends.1 } else { ends.0 };
            assert!((last - end).abs() < 0.05, "{fluid}: ends at {last}, not {end}");
            // Evaporation takes 96 % of the heat for water and 87 % for R134a.
            assert!(flat > 160, "{fluid}: {flat} of 200 points at saturation");
            close(value(&run, "c.p"), pressure, 1e-9);
        }
    }
}

/// A fluid whose volume grew with the pressure would be unstable. The sweep crosses
/// both ranges in which properties are smoothed, over most of the pressures.
#[test]
fn volume_always_falls_with_pressure() {
    let sweep = |side: &str, fluid: &str, pressure: f64| {
        expand(&format!(
            "  nodes
    A = @.two_phase_fluid;
  end
  components
    f = @.utilities.{fluid};
  end
  connections
    connect(A, f.A);
  end
  variables
    slope = 0; mdot = {{0, 'kg/s'}}; Phi = {{0, 'W'}};
  end
  branches
    mdot : A.mdot -> *;
    Phi : A.Phi -> *;
  end
  intermediates
    [v, T, q, u_l, u_v] = @.state(A.p, A.u, A.log_p, A.x_liquid, A.x_vapour, A.u_liquid, ...
        A.u_vapour, A.u_curve, A.v_curve, A.log_p_curve, A.c_liquid, ...
        A.pv_vapour, A.T_liquid, A.T_vapour, A.u_min, A.u_max, A.smoothing);
    v_p = @.slopes(A.p, A.u, A.log_p, A.x_liquid, A.x_vapour, A.u_liquid, A.u_vapour, ...
        A.u_curve, A.v_curve, A.log_p_curve, A.c_liquid, ...
        A.pv_vapour, A.T_liquid, A.T_vapour, A.u_min, A.u_max, A.smoothing);
  end
  equations
    A.p == {{{pressure}, 'Pa'}};
    A.u == {side} + (time/{{1, 's'}} - 0.5)*4*A.smoothing*(u_v - u_l);
    slope == v_p*A.p/v;
  end"
        ))
    };
    for (fluid, pressures) in
        [("water", [2e3, 1e5, 2e6, 1e7, 1.9e7]), ("r134a", [2e4, 2e5, 1e6, 2.5e6, 3.5e6])]
    {
        // Around both phase changes, and in the middle of the liquid.
        for side in ["u_l", "u_v", "(u_l + A.u_min)/2"] {
            for pressure in pressures {
                // The slope has kinks where the tables have points.
                let sections = sweep(side, fluid, pressure);
                let mut run = try_run_within(1e-3, 1e-3, &[], &sections).unwrap();
                for step in 0..=100 {
                    advance(&mut run, f64::from(step) / 100.0);
                    let slope = value(&run, "slope");
                    assert!(slope < 0.0, "{fluid} at {pressure} Pa near {side}: {slope}");
                }
            }
        }
    }
}

/// A pump that turns back every second between two vessels with a heated pipe.
const REVERSING: &str = "  components
    a = @.elements.constant_volume_chamber(p.value = {3e5, 'Pa'}, start = #.quality, quality_start = 0.01);
    b = @.elements.constant_volume_chamber(p.value = {3e5, 'Pa'}, start = #.quality, quality_start = 0.02);
    m = @.elements.pump(displacement = {2e-6, 'm^3/rad'});
    r = @.elements.pipe(segments = 2, p_start = {3e5, 'Pa'}, start = #.quality, quality_start = 0.3);
    w = foundation.signal.sources.sine(amp = {10, 'rad/s'}, frequency = {0.5, 'Hz'});
    motor = foundation.mechanical.sources.angular_velocity;
    frame = foundation.mechanical.rotational.reference;
    q = foundation.thermal.sources.constant_heat_flow(Q0 = {200, 'W'});
    zero = foundation.thermal.elements.reference;
  end
  connections
    connect(a.A, m.A, r.A);
    connect(m.B, b.A, r.B);
    connect(w.y, motor.S);
    connect(motor.R, m.R);
    connect(motor.C, m.C, frame.W);
    connect(zero.H, q.A);
    connect(q.B, r.H);
  end";

#[test]
fn mass_and_energy_close_while_a_pump_reverses_every_second() {
    let mut run = try_run_within(1e-8, 1e-10, &[], &expand(REVERSING)).unwrap();
    let mut meter = FluidMeter::new(run.model());
    contents(&mut meter, &[("a", &["a"]), ("b", &["b"]), ("r", &["r.s(1)", "r.s(2)"])]);
    meter.attach(&mut run).unwrap();
    advance(&mut run, 0.5);
    assert!(value(&run, "m.mdot") > 1e-3);
    advance(&mut run, 1.5);
    assert!(value(&run, "m.mdot") < -1e-3);
    advance(&mut run, 6.0);
    closes_with_heat(&meter, &run, 200.0 * 6.0, 1e-6);
}

/// Closes the accounts of a model that takes in `heat` from a thermal reference. The
/// meter sees that heat only where it leaves the source, at a junction.
#[track_caller]
fn closes_with_heat(meter: &FluidMeter, run: &Simulator, heat: f64, share: f64) {
    let report = meter.report(run).unwrap();
    assert!(report.open(&["motor", "q", "cold"], share).is_empty(), "{report}");
    let exchanged = |quantity: &str| {
        let accounts = report.accounts.iter().filter(|a| a.quantity == quantity);
        accounts.map(|a| a.exchanged).fold(0.0, f64::max)
    };
    let (mass, energy) = (report.at_junctions("mdot"), report.at_junctions("energy") - heat);
    assert!(mass.abs() <= share * exchanged("mdot"), "{mass} kg\n{report}");
    assert!(energy.abs() <= share * exchanged("energy"), "{energy} J\n{report}");
}

/// Connected vessels at rest, from the same state: nothing may flow or drift.
#[test]
fn a_network_at_rest_stays_at_rest() {
    let mut run = run(
        &[],
        &expand(
            "  components
    a = @.elements.constant_volume_chamber(start = #.quality);
    b = @.elements.constant_volume_chamber(volume = {3e-3, 'm^3'}, start = #.quality);
    r = @.elements.local_restriction;
    s = @.elements.flow_resistance;
  end
  connections
    connect(a.A, r.A);
    connect(r.B, s.A);
    connect(s.B, b.A);
  end",
        ),
    );
    advance(&mut run, 0.0);
    let before = value(&run, "a.mass");
    advance(&mut run, 1000.0);
    close(value(&run, "a.mass"), before, 1e-9);
    assert!(value(&run, "s.mdot").abs() < 1e-9);
}

/// A sealed loop of a boiler, a pipe and a cooler that a pump drives.
const SEALED: &str = "  components
    boiler = @.elements.constant_volume_chamber(p.value = {2e5, 'Pa'}, start = #.quality, quality_start = 0.02);
    cooler = @.elements.constant_volume_chamber(p.value = {2e5, 'Pa'}, start = #.quality, quality_start = 0.01, ...
        conductance = {20, 'W/K'});
    m = @.elements.pump(displacement = {1e-7, 'm^3/rad'});
    r = @.elements.pipe(p_start = {2e5, 'Pa'}, start = #.quality, quality_start = 0.3);
    motor = foundation.mechanical.sources.constant_angular_velocity(w0 = {10, 'rad/s'});
    frame = foundation.mechanical.rotational.reference;
    q = foundation.thermal.sources.constant_heat_flow(Q0 = {500, 'W'});
    cold = foundation.thermal.sources.constant_temperature(T0 = {330, 'K'});
    zero = foundation.thermal.elements.reference;
  end
  connections
    connect(cooler.A, m.A, r.B);
    connect(m.B, boiler.A, r.A);
    connect(motor.R, m.R);
    connect(motor.C, m.C, frame.W);
    connect(zero.H, q.A, cold.A);
    connect(q.B, boiler.H);
    connect(cold.B, cooler.H);
  end";

fn mass_of_the_loop(run: &Simulator) -> f64 {
    ["boiler", "cooler", "r.s"].iter().map(|v| value(run, &format!("{v}.mass"))).sum()
}

/// The same with the tolerances that every user gets.
#[test]
fn a_sealed_loop_keeps_its_mass_with_the_usual_tolerances() {
    let mut run = try_run_within(1e-6, 1e-9, &[], &expand(SEALED)).unwrap();
    advance(&mut run, 0.0);
    let before = mass_of_the_loop(&run);
    advance(&mut run, 3600.0);
    close(mass_of_the_loop(&run), before, 1e-6);
}

#[test]
fn a_sealed_loop_keeps_its_mass_for_an_hour() {
    let mut run = run(&[], &expand(SEALED));
    let mut meter = FluidMeter::new(run.model());
    contents(&mut meter, &[("boiler", &["boiler"]), ("cooler", &["cooler"]), ("r", &["r.s"])]);
    meter.attach(&mut run).unwrap();
    advance(&mut run, 0.0);
    let before = mass_of_the_loop(&run);
    advance(&mut run, 3600.0);
    close(mass_of_the_loop(&run), before, 1e-6);
    // At last the cooler gives off all heat and the work of the pump.
    let work = value(&run, "m.power");
    close(-value(&run, "cooler.Q"), 500.0 + work, 1e-4);
    let report = meter.report(&run).unwrap();
    assert!(report.open(&["motor", "q", "cold"], 1e-6).is_empty(), "{report}");
    assert!(report.at_junctions("mdot").abs() < 1e-8, "{report}");
}

#[test]
fn separate_circuits_use_their_own_fluids() {
    let mut run = run(
        &[],
        &expand(
            "  components
    a = @.elements.constant_volume_chamber(p.value = {3e5, 'Pa'}, start = #.quality);
    b = @.elements.constant_volume_chamber(p.value = {3e5, 'Pa'}, start = #.quality);
    pipe = @.elements.pipe(p_start = {3e5, 'Pa'}, start = #.quality);
    behind = @.elements.constant_volume_chamber(p.value = {3e5, 'Pa'}, start = #.quality);
    f = @.utilities.r134a;
  end
  connections
    connect(a.A, f.A, pipe.A);
    connect(pipe.B, behind.A);
  end",
        ),
    );
    advance(&mut run, 0.0);
    // Boiling temperatures at 3 bar from CoolProp 8.1.0. A pipe hands the fluid on.
    close(value(&run, "a.T"), 273.8221, 1e-5);
    close(value(&run, "behind.T"), 273.8221, 1e-5);
    close(value(&run, "b.T"), 406.6724, 1e-5);
}

/// A vessel with much liquid that is heated until something leaves the range.
fn heated(policy: &str) -> String {
    expand(&format!(
        "  components
    tank = @.elements.constant_volume_chamber(p.value = {{3e6, 'Pa'}}, start = #.quality);
    fire = foundation.thermal.sources.constant_heat_flow(Q0 = {{100, 'W'}});
    zero = foundation.thermal.elements.reference;
    f = @.utilities.r134a(range_check = foundation.enum.range_check.{policy});
  end
  connections
    connect(tank.A, f.A);
    connect(fire.A, zero.H);
    connect(fire.B, tank.H);
  end"
    ))
}

#[test]
fn leaving_the_range_names_component_value_and_limit() {
    let mut stopped = run(&[], &heated("error"));
    let message = text(&stopped.advance(1000.0).unwrap_err());
    for part in ["error", "pressure is above the range", "`tank", "3600000 Pa", "limit"] {
        assert!(message.contains(part), "`{part}` is not in {message}");
    }
    let end = stopped.time() * 1.2;
    let mut warned = run(&[], &heated("warn"));
    advance(&mut warned, end);
    assert!(text(warned.warnings()).contains("above the range"), "{}", text(warned.warnings()));
    let mut silent = run(&[], &heated("limit"));
    advance(&mut silent, end);
    assert!(silent.warnings().is_empty(), "{}", text(silent.warnings()));

    // A reservoir is checked as well.
    let sections = expand(
        "  components
    r = @.elements.reservoir(reservoir_pressure = {30, 'MPa'});
    v = @.elements.constant_volume_chamber;
    s = @.elements.flow_resistance;
  end
  connections
    connect(r.A, s.A);
    connect(s.B, v.A);
  end",
    );
    let message = match try_run(&[], &sections) {
        Err(message) => message,
        Ok(mut run) => text(&run.advance(1.0).unwrap_err()),
    };
    assert!(message.contains("`r") && message.contains("above the range"), "{message}");
}

#[test]
fn a_network_without_a_volume_is_explained() {
    let sections = expand(
        "  components
    r = @.elements.flow_resistance;
    s = @.elements.flow_resistance;
  end
  connections
    connect(r.A, s.A);
    connect(r.B, s.B);
  end",
    );
    let errors = try_run(&[], &sections).err().unwrap();
    for part in ["network has no volume", "two_phase_fluid.elements.constant_volume_chamber"] {
        assert!(errors.contains(part), "{errors}");
    }
}

/// Tables that contradict themselves are refused.
#[test]
fn inconsistent_tables_are_refused() {
    for (change, part) in [
        ("p_max = {30, 'MPa'}", "p_max must be below p_critical"),
        ("p_min = {2e3, 'Pa'}", "log_p must begin with the logarithm of p_min"),
        ("u_max = {2.5e6, 'J/kg'}", "u_vapour must be below u_max"),
    ] {
        let sections = expand(&format!(
            "  components
    v = @.elements.constant_volume_chamber;
    f = @.utilities.properties({change});
  end
  connections
    connect(v.A, f.A);
  end"
        ));
        let message = match try_run(&[], &sections) {
            Err(message) => message,
            Ok(mut run) => text(&run.advance(1.0).unwrap_err()),
        };
        assert!(message.contains(part), "`{part}` is not in {message}");
    }
}

/// A piston on a spring: the pressure follows from the force, and the energy meter
/// closes with the work against the environment.
#[test]
fn a_piston_lifts_a_spring_with_steam() {
    let sections = expand(
        "  components
    c = @.elements.translational_converter(p.value = {101325, 'Pa'}, start = #.quality, quality_start = 0.05);
    s = foundation.mechanical.translational.spring(spr_rate = {2000, 'N/m'});
    d = foundation.mechanical.translational.damper;
    wall = foundation.mechanical.translational.reference;
    q = foundation.thermal.sources.constant_heat_flow(Q0 = {20, 'W'});
    zero = foundation.thermal.elements.reference;
  end
  connections
    connect(c.R, s.R, d.R);
    connect(c.C, s.C, d.C, wall.V);
    connect(zero.H, q.A);
    connect(q.B, c.H);
  end",
    );
    let mut run = run(&[], &sections);
    advance(&mut run, 0.0);
    let (mass, energy) = (value(&run, "c.mass"), value(&run, "c.energy"));
    advance(&mut run, 20.0);
    let x = value(&run, "c.x");
    assert!(x > 0.05, "{x}");
    let velocity = 1e-6; // It moves so slowly that the damper takes next to nothing.
    close(value(&run, "c.p"), 101_325.0 + 2000.0 * x / 1e-3, 2e-2);
    close(value(&run, "c.mass"), mass, 1e-7);
    // First law: heat = energy gained + work on the environment, spring and damper.
    let work = 101_325.0 * 1e-3 * x + 1000.0 * x * x;
    let rest = 20.0 * 20.0 - (value(&run, "c.energy") - energy) - work;
    assert!(rest > -velocity && rest < 0.02 * work, "{rest} J of {work} J are left");
}

/// The compressor against the closed form, forwards and backwards, and at rest.
#[test]
fn a_compressor_pumps_one_way_in_both_directions() {
    let sections = |speed: f64| {
        expand(&format!(
            "  components
    a = @.elements.reservoir(reservoir_pressure = {{3e5, 'Pa'}}, given = #.superheat, reservoir_superheat = {{10, 'K'}});
    b = @.elements.reservoir(reservoir_pressure = {{8e5, 'Pa'}}, given = #.superheat, reservoir_superheat = {{30, 'K'}});
    f = @.utilities.r134a;
    c = @.elements.compressor;
    motor = foundation.mechanical.sources.constant_angular_velocity(w0 = {{{speed}, 'rad/s'}});
    frame = foundation.mechanical.rotational.reference;
  end
  connections
    connect(a.A, f.A, c.A);
    connect(c.B, b.A);
    connect(motor.R, c.R);
    connect(motor.C, c.C, frame.W);
  end"
        ))
    };
    // 14.0531 kg/m^3 is the density at 3 bar and 10 K of superheat.
    let ratio = 8.0_f64 / 3.0;
    let filled = 1.0 - 0.04 * (ratio.powf(1.0 / 1.1) - 1.0);
    let flow = filled * 5e-6 * 150.0 * 14.0531;
    let power = filled * 5e-6 * 150.0 * 3e5 * 11.0 * (ratio.powf(0.1 / 1.1) - 1.0) / 0.8;
    for speed in [150.0, -150.0] {
        let mut run = run(&[], &sections(speed));
        advance(&mut run, 1.0);
        close(value(&run, "c.mdot"), flow, 1e-4);
        close(value(&run, "c.power"), power, 1e-5);
        close(value(&run, "c.Phi_B") - value(&run, "c.Phi_A"), power, 1e-5);
    }
    let mut rest = run(&[], &sections(0.0));
    advance(&mut rest, 1.0);
    assert!(value(&rest, "c.mdot").abs() < 1e-12 && value(&rest, "c.power").abs() < 1e-12);
}

/// A complete circuit: compressor, condenser, thermostatic valve and evaporator.
#[test]
fn a_refrigeration_circuit_closes_its_accounts() {
    let sections = expand(
        "  components
    comp = @.elements.compressor(displacement = {3e-6, 'm^3/rad'});
    cond = @.elements.condenser(segments = 2, outside_conductance = {150, 'W/K'}, T_wall_start = {305, 'K'}, ...
        p_start = {8e5, 'Pa'}, start = #.quality, quality_start = 0.3);
    valve = @.elements.thermostatic_expansion_valve;
    evap = @.elements.evaporator(segments = 2, outside_conductance = {150, 'W/K'}, T_wall_start = {285, 'K'}, ...
        p_start = {3.5e5, 'Pa'}, start = #.quality);
    f = @.utilities.r134a;
    motor = foundation.mechanical.sources.constant_angular_velocity(w0 = {150, 'rad/s'});
    frame = foundation.mechanical.rotational.reference;
    room = foundation.thermal.sources.constant_temperature(T0 = {293, 'K'});
    air = foundation.thermal.sources.constant_temperature(T0 = {303, 'K'});
    zero = foundation.thermal.elements.reference;
  end
  connections
    connect(comp.B, cond.A);
    connect(cond.B, valve.A);
    connect(valve.B, evap.A);
    connect(evap.B, comp.A, valve.S, f.A);
    connect(motor.R, comp.R);
    connect(motor.C, comp.C, frame.W);
    connect(room.A, air.A, zero.H);
    connect(room.B, evap.H);
    connect(air.B, cond.H);
  end",
    );
    let mut run = try_run_within(1e-6, 1e-8, &[], &sections).unwrap();
    let cells = ["cond.tube.s(1)", "cond.tube.s(2)", "evap.tube.s(1)", "evap.tube.s(2)"];
    let mass =
        |run: &Simulator| cells.iter().map(|c| value(run, &format!("{c}.mass"))).sum::<f64>();
    advance(&mut run, 0.0);
    let before = mass(&run);
    advance(&mut run, 400.0);
    close(mass(&run), before, 1e-5);
    let (given, taken) = (-value(&run, "cond.tube.Q"), value(&run, "evap.tube.Q"));
    let work = value(&run, "comp.power");
    close(given, taken + work, 1e-4);
    assert!(work > 100.0 && taken > 500.0, "{taken} W with {work} W");
    // Heat flows only downwards: the refrigerant is colder than the room and warmer
    // than the outside, and no machine beats the Carnot process between its walls.
    let (cold, warm) = (value(&run, "evap.wall.T"), value(&run, "cond.wall.T"));
    assert!(cold < 293.0 && warm > 303.0, "{cold} K, {warm} K");
    assert!(taken / work < cold / (warm - cold));
    // The valve settles inside its range.
    let superheat = value(&run, "valve.superheat");
    assert!(superheat > 3.0 && superheat < 9.0, "{superheat} K");
}

/// Laminar and turbulent pressure loss of water, against Hagen and Poiseuille and
/// against the equation of Colebrook and White, solved by hand for a smooth pipe.
#[test]
fn a_pipe_loses_the_pressure_that_the_books_say() {
    let loss = |flow: f64| {
        let mut run = run(
            &[],
            &expand(&format!(
                "  components
    a = @.elements.reservoir(reservoir_pressure = {{5e5, 'Pa'}});
    m = @.sources.constant_mass_flow(mdot0 = {{{flow}, 'kg/s'}});
    r = @.elements.pipe(p_start = {{5e5, 'Pa'}}, roughness = {{0, 'm'}});
    b = @.elements.reservoir(reservoir_pressure = {{5e5, 'Pa'}});
    h = foundation.thermal.elements.perfect_insulator;
  end
  connections
    connect(a.A, m.A);
    connect(m.B, r.A);
    connect(r.B, b.A);
    connect(r.H, h.H);
  end"
            )),
        );
        advance(&mut run, 100.0);
        value(&run, "m.B.p") - 5e5
    };
    // Water at 293.15 K and 5 bar: 998.3897 kg/m^3 and 1.001_47 mPa*s.
    let (density, viscosity) = (998.3897_f64, 1.001_47e-3_f64);
    let laminar = |flow: f64| 128.0 * viscosity * 5.0 * flow / (PI * density * 1e-8);
    close(loss(5e-3), laminar(5e-3), 3e-3);
    let (flow, area) = (0.2_f64, PI * 1e-4 / 4.0);
    let reynolds = flow * 0.01 / (area * viscosity);
    let mut factor = 0.02_f64;
    for _ in 0..50 {
        factor = (-2.0 * (2.51 / (reynolds * factor.sqrt())).log10()).powi(-2);
    }
    let turbulent = factor * 5.0 / 0.01 * (flow / area).powi(2) / (2.0 * density);
    close(loss(flow), turbulent, 3e-2);
}

/// A number of segments that makes no sense is explained instead of tried.
#[test]
fn a_pipe_without_segments_is_refused() {
    for segments in ["0", "-3", "1e6"] {
        let sections = expand(&format!(
            "  components
    r = @.elements.pipe(segments = {segments});
  end"
        ));
        let message = match try_run(&[], &sections) {
            Err(message) => message,
            Ok(mut run) => text(&run.advance(1.0).unwrap_err()),
        };
        assert!(message.contains("segments must be from 1 to 1000"), "{message}");
    }
}

/// Nusselt numbers worked out by hand with a conductivity of 1 for both phases.
#[test]
fn heat_transfer_agrees_with_the_books() {
    let nusselt = |arguments: &str| {
        let sections = format!(
            "  variables
    x = {{0, 'W/(m*K)'}};
  end
  equations
    x == foundation.two_phase_fluid.heat_transfer({arguments});
  end"
        );
        let mut run = run(&[], &sections);
        advance(&mut run, 0.0);
        value(&run, "x")
    };
    let units = "{1, 'W/(m*K)'}, {1, 'W/(m*K)'}";
    close(nusselt(&format!("500, 500, 0, 100, 0.128, 0.128, {units}, 2, 1")), 3.66, 1e-9);
    // Petukhov: f/8 * Re * Pr / (1.07 + 12.7 * sqrt(f/8) * (Pr^(2/3) - 1)) = 504.7.
    close(nusselt(&format!("1e5, 1e5, 0, 100, 0.018, 0.018, {units}, 5, 1")), 504.7, 0.05);
    // Cavallini and Zecchin: 0.05 * (1e4 * (0.5 + 0.5 * 10))^0.8 * 2^0.33 = 389.6.
    close(nusselt(&format!("1e4, 1e5, 0.5, 100, 0.03, 0.02, {units}, 2, 1")), 389.6, 1e-3);
}

/// With the tolerances that every user gets, the charge does not drift while the
/// refrigerant boils and condenses completely ten times. Without a hold on the balance
/// it gained 2.5e-5 of its mass here.
#[test]
fn nothing_drifts_over_many_phase_changes() {
    let sections = expand(
        "  components
    c = @.elements.translational_converter(p_env = {3.2e6, 'Pa'}, dead_volume = {1e-5, 'm^3'}, ...
        interface_area = {0.01, 'm^2'}, p.value = {3.2e6, 'Pa'}, start = #.superheat, superheat_start = {-8, 'K'});
    f = @.utilities.r134a;
    w = foundation.signal.sources.sine(amp = {194, 'W'}, frequency = {0.05, 'Hz'});
    q = foundation.thermal.sources.heat_flow;
    zero = foundation.thermal.elements.reference;
    d = foundation.mechanical.translational.damper(D = {100, 'N*s/m'});
    wall = foundation.mechanical.translational.reference;
  end
  connections
    connect(c.A, f.A);
    connect(c.R, d.R);
    connect(c.C, d.C, wall.V);
    connect(w.y, q.S);
    connect(zero.H, q.A);
    connect(q.B, c.H);
  end",
    );
    let mut run = try_run_within(1e-6, 1e-9, &[], &sections).unwrap();
    advance(&mut run, 0.0);
    let (mass, energy) = (value(&run, "c.mass"), value(&run, "c.energy"));
    for cycle in 0..10 {
        advance(&mut run, f64::from(cycle) * 20.0 + 10.0);
        assert!(value(&run, "c.quality") > 0.999, "all of it is vapour after half a cycle");
        advance(&mut run, f64::from(cycle) * 20.0 + 20.0);
        assert!(value(&run, "c.quality") < 0.001, "and liquid after a whole one");
        close(value(&run, "c.mass"), mass, 1e-6);
        close(value(&run, "c.energy"), energy, 1e-5);
    }
}

/// A point between a source and a valve belongs to no volume, but has to stay within the
/// range as well. At 30.5 MPa there is no boiling, and the tables must not break down.
#[test]
fn leaving_the_range_between_two_elements_is_reported() {
    let sections = |rise: f64, policy: &str| {
        expand(&format!(
            "  components
    a = @.elements.reservoir(reservoir_pressure = {{5e5, 'Pa'}});
    s = @.sources.constant_pressure(p0 = {{{rise}, 'Pa'}});
    r = @.elements.local_restriction;
    b = @.elements.reservoir(reservoir_pressure = {{2e5, 'Pa'}});
    f = @.utilities.water(range_check = foundation.enum.range_check.{policy});
  end
  connections
    connect(a.A, s.A, f.A);
    connect(s.B, r.A);
    connect(r.B, b.A);
  end"
        ))
    };
    for rise in [2e7, 3e7] {
        let message = match try_run(&[], &sections(rise, "error")) {
            Err(message) => message,
            Ok(mut run) => text(&run.advance(1.0).unwrap_err()),
        };
        let found = format!("{} Pa", rise + 5e5);
        for part in ["pressure at B is above the range", "`s`", &found, "20000000 Pa"] {
            assert!(message.contains(part), "`{part}` is not in {message}");
        }
        let mut warned = run(&[], &sections(rise, "warn"));
        advance(&mut warned, 1.0);
        assert!(text(warned.warnings()).contains("above the range"));
        let mut silent = run(&[], &sections(rise, "limit"));
        advance(&mut silent, 1.0);
        assert!(silent.warnings().is_empty(), "{}", text(silent.warnings()));
    }
    let mut inside = run(&[], &sections(1.9e7, "error"));
    advance(&mut inside, 1.0);
}

/// Smoothing must not fill a pump with vapour. The liquid that boils at 1 bar has
/// 958.63 kg/m^3 according to `CoolProp` 8.1.0.
#[test]
fn a_pump_moves_boiling_water_as_a_liquid() {
    let mut run = run(
        &[],
        &expand(
            "  components
    a = @.elements.reservoir(reservoir_pressure = {1e5, 'Pa'}, given = #.quality, reservoir_quality = 0);
    b = @.elements.reservoir(reservoir_pressure = {5e5, 'Pa'});
    m = @.elements.pump(displacement = {1e-5, 'm^3/rad'});
    motor = foundation.mechanical.sources.constant_angular_velocity(w0 = {100, 'rad/s'});
    frame = foundation.mechanical.rotational.reference;
  end
  connections
    connect(a.A, m.A);
    connect(m.B, b.A);
    connect(motor.R, m.R);
    connect(motor.C, m.C, frame.W);
  end",
        ),
    );
    advance(&mut run, 1.0);
    close(value(&run, "m.mdot"), 0.958_63, 2e-2);
}

/// Cold liquid under high pressure, where the viscosity changes fastest along the tables,
/// against `CoolProp` 8.1.0.
#[test]
fn the_viscosity_of_cold_liquids_is_right() {
    for (fluid, p, u, viscosity) in [
        ("water", 19.8e6, 9e4, 9.557_793e-4),
        ("water", 5e6, 6e4, 1.154_985e-3),
        ("r134a", 3.4e6, 1.1e5, 8.444_091e-4),
    ] {
        let mut run = run(
            &[],
            &expand(&format!(
                "  nodes
    A = @.two_phase_fluid;
  end
  components
    f = @.utilities.{fluid};
    r = @.elements.reservoir(reservoir_pressure = {{{p}, 'Pa'}}, given = #.energy, reservoir_energy = {{{u}, 'J/kg'}});
  end
  connections
    connect(A, f.A, r.A);
  end
  variables
    mu = {{1e-3, 'Pa*s'}};
  end
  equations
    mu == @.transport(A.p, A.u, A.log_p, A.x_liquid, A.x_vapour, A.u_liquid, A.u_vapour, ...
        A.mu_liquid, A.mu_vapour, A.k_liquid, A.k_vapour, A.Pr_liquid, A.Pr_vapour, ...
        A.u_min, A.u_max, A.smoothing);
  end"
            )),
        );
        advance(&mut run, 0.0);
        close(value(&run, "mu"), viscosity, 1e-2);
    }
}

/// Each contradiction in a table is reported with the row that has it.
#[test]
fn contradictions_in_tables_show_their_row() {
    let example =
        include_str!("../../../rustscape-lang/library/examples/two_phase_fluid/own_fluid.scape");
    let attempt = |old: &str, new: &str| {
        assert!(example.contains(old), "{old}");
        let project = Project::new().source("own_fluid.scape", example.replace(old, new));
        let model = project.model("own_fluid", &[]).map_err(|errors| text(&errors))?;
        compile(&model, &Options::default()).map(|_| ()).map_err(|errors| text(&errors))
    };
    attempt("1 litre", "1 litre").unwrap();
    for (old, new, row, part) in [
        ("290, 320, 350", "290, 400, 350", "row(2)", "T_liquid must rise"),
        ("[330, 380, 430", "[330, 320, 430", "row(1)", "T_vapour must rise"),
        ("{ones(3, 3)*5e4", "{[1; 1; 3]*[1, 1, 1]*5e4", "row(3)", "must be less than in the row"),
        ("mu_vapour = {ones", "mu_vapour = {-ones", "row(1)", "above 0 Pa*s"),
        ("k_liquid = {ones", "k_liquid = {-ones", "row(1)", "above 0 W/(m*K)"),
        ("log([1e4, 1e5, 2e5", "log([1e4, 3e5, 2e5", "fluid", "log_p_curve must rise"),
    ] {
        let message = attempt(old, new).unwrap_err();
        assert!(message.contains(part) && message.contains(row), "{new}: {message}");
    }
}

/// A pressure without a logarithm is refused by name, not by a failed start.
#[test]
fn pressures_of_zero_or_less_are_refused() {
    for (part, reason) in [
        ("reservoir(reservoir_pressure = {0, 'Pa'})", "reservoir_pressure must be greater"),
        ("pipe(p_start = {-1, 'bar'})", "p_start must be greater"),
    ] {
        let sections = expand(&format!(
            "  components
    a = @.elements.{part};
    r = @.elements.flow_resistance;
    b = @.elements.constant_volume_chamber;
  end
  connections
    connect(a.A, r.A);
    connect(r.B, b.A);
  end"
        ));
        let message = try_run(&[], &sections).err().unwrap();
        assert!(message.contains(reason) && message.contains("`a`"), "{message}");
    }
}
