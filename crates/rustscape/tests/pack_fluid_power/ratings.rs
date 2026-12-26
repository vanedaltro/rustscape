//! Pressures above their rating give a warning, and friction with a mode chart holds a rod.

use rustscape::solver::Settings;

use crate::bench::Bench;
use crate::bench::text;
use crate::{ATM, BAR, PACK, bench, full, near, quick};

/// The time of the only warning, whose text must have `words`.
#[track_caller]
fn warned(run: &Bench, words: &str) -> f64 {
    let warnings = run.run.warnings();
    let found = text(&warnings);
    assert!(warnings.len() == 1 && found.contains(words), "{found}");
    let after = found.split("violated at ").nth(1).expect("no time");
    after.split(' ').next().and_then(|time| time.parse().ok()).expect("no time")
}

/// Liquid that comes at a rate into a volume at the port A of a part.
fn pushed(part: &str, rest: &str, joins: &str, litres: f64) -> String {
    format!(
        "components
           oil = F.liquids.oil;
           tank = I.reservoir;
           x = F.{part};
           source = IS.volume_flow;
           flow = SS.constant(c = {{{litres}, 'l/s'}});
           {rest}
         end
         connections
           connect(oil.A, tank.A, source.A); connect(source.B, x.A); connect(flow.y, source.S);
           {joins}
         end"
    )
}

#[test]
fn an_accumulator_warns_above_its_rated_pressure() {
    // The gas behind the bladder follows p V^1.4 but for the heat that it loses to its
    // surroundings, so 90 bar become 330 bar when 4 l have shrunk to 4 l (90/330)^(1/1.4).
    // At a constant temperature they would be 4 l 90/330.
    let quickest = 2.0 * (1.0 - (90.0_f64 / 330.0).powf(1.0 / 1.4));
    let slowest = 2.0 * (1.0 - 90.0 / 330.0);
    let mut run = quick(&pushed("storage.accumulator", "", "", 2.0));
    run.to(1.0);
    assert!(run.run.warnings().is_empty());
    run.to(1.6);
    let time = warned(&run, "accumulator is above p_max");
    // The liquid is up to 2 % denser than at the pressure of the air.
    assert!(time > quickest && time < 1.03 * quickest && time < slowest, "{quickest} {time}");
    // With its own rating, the same part says nothing.
    let mut run = quick(&pushed("storage.accumulator(p_max = {2000, 'bar'})", "", "", 2.0));
    run.to(1.6);
    assert!(run.run.warnings().is_empty());
}

#[test]
fn a_pump_against_a_closed_volume_warns() {
    for (part, oil, chamber) in [
        ("machines.variable_pump", "F.liquids.oil", "I"),
        ("machines.compensated_pump(tau = {100, 's'})", "F.liquids.oil", "I"),
        ("thermal.variable_pump", "F.thermal.oil", "TL"),
    ] {
        let mut run = quick(&format!(
            "components
               oil = {oil};
               tank = {chamber}.reservoir;
               x = F.{part};
               pipe = {chamber}.constant_volume_chamber(volume = {{1, 'l'}});
               shaft = MS.constant_angular_velocity(w0 = {{1500, 'rpm'}});
             end
             connections
               connect(oil.A, tank.A, x.A); connect(x.B, pipe.A);
               connect(shaft.R, x.R); connect(shaft.C, x.C, *);
             end"
        ));
        run.to(5e-3);
        assert!(run.run.warnings().is_empty(), "{part}");
        // The thermal liquid itself ends the run above 500 bar.
        run.to(if chamber == "TL" { 0.025 } else { 0.05 });
        let time = warned(&run, "port of the machine is above p_max");
        // 1.125 l/s less a leak of up to 9 % into 1 l with a bulk modulus of 1 to 2 GPa.
        let bulk = 350.0 * BAR / (time * 1.125);
        assert!((0.9e9..2.2e9).contains(&bulk), "{part}: {time} s, {bulk} Pa");
    }
}

#[test]
fn a_blocked_cylinder_warns() {
    // A force of 60 kN on 19.6 cm^2 of closed liquid makes 306 bar.
    let force = "push = MS.constant_force(f0 = {-60, 'kN'}); weight = MT.mass(mass = {10, 'kg'}); room = I.reservoir;";
    let joins = "connect(x.R, weight.M, push.R); connect(x.C, push.C, *); connect(room.A, x.B);";
    for (rating, warns) in [("", true), (", p_max = {400, 'bar'}", false)] {
        let part = format!(
            "cylinders.cylinder(x_start = {{0.2, 'm'}}, p_A_start = {{200, 'bar'}}, F_static = {{1, 'N'}}, F_sliding = {{0, 'N'}}, viscous = {{5e4, 'N*s/m'}}{rating})"
        );
        let mut run = quick(&pushed(&part, force, joins, 0.0));
        run.to(0.5);
        let area = std::f64::consts::PI * 0.05 * 0.05 / 4.0;
        near(run.value("x.body.a.p"), ATM + 60e3 / area, 1e-3);
        if warns {
            warned(&run, "cylinder is above p_max");
        } else {
            assert!(run.run.warnings().is_empty());
        }
    }
}

#[test]
fn air_above_the_rating_of_a_cylinder_warns() {
    for (bar, warns) in [(10.0, false), (12.0, true)] {
        let mut run = quick(&format!(
            "components
               air = foundation.gas.elements.reservoir(p0 = {{{bar}, 'bar'}});
               room = foundation.gas.elements.reservoir;
               x = F.pneumatics.cylinder;
               load = MT.mass(mass = {{5, 'kg'}});
               walls = foundation.thermal.sources.constant_temperature;
             end
             connections
               connect(air.A, x.A); connect(room.A, x.B); connect(x.R, load.M); connect(x.C, *);
               connect(x.H, walls.B); connect(walls.A, *);
             end"
        ));
        run.to(1.0);
        // The pressure may cross the rating more than once.
        assert_eq!(!run.run.warnings().is_empty(), warns, "{bar} bar");
    }
}

/// How far a rod moves in a second under 100 N, with both chambers open to the air.
fn creep(model: &str) -> f64 {
    let mut run = bench(&format!(
        "components
           oil = F.liquids.oil;
           room = I.reservoir;
           x = F.cylinders.cylinder(x_start = {{0.1, 'm'}}, model = foundation.enum.friction_model.{model});
           load = MT.mass(mass = {{100, 'kg'}});
           push = MS.constant_force(f0 = {{100, 'N'}});
         end
         connections
           connect(oil.A, room.A, x.A, x.B);
           connect(x.R, load.M, push.R); connect(x.C, push.C, *);
         end"
    ));
    run.to(1.0);
    run.value("x.x") - 0.1
}

#[test]
fn the_mode_chart_holds_a_loaded_rod() {
    // Both frictions hold 150 N at rest, and the smooth one needs a speed for that.
    let (smooth, chart) = (creep("smooth"), creep("modechart"));
    assert!(smooth > 1e-5, "{smooth}");
    assert!(chart.abs() < 1e-12, "{chart}");
}

/// With the smooth friction, the same run took more than 35,000 steps.
#[test]
fn a_clamp_at_rest_takes_few_steps() {
    let settings =
        Settings { relative_tolerance: 1e-9, absolute_tolerance: 1e-11, ..Settings::default() };
    let mut run = Bench::with(
        PACK,
        &full(
            "components
               u = SS.pulse_train(t_width = {0.7, 's'}, t_period = {3, 's'}, t_delay = {0.1, 's'});
               x = F.systems.clamping_cycle;
             end
             connections
               connect(u.y, x.u);
             end",
        ),
        settings,
        &[],
    );
    run.to(1.5);
    let steps = run.run.statistics().steps;
    assert!(steps < 15_000, "{steps} steps");
}
