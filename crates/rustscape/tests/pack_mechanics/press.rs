//! The press, which uses most of the parts.

use std::f64::consts::PI;

use crate::bench::Bench;
use crate::{PACKS, integral, near};

fn press(values: &str) -> Bench {
    Bench::new(
        PACKS,
        &format!("components\npress = mechanics.systems.press({values});\nframe = reference;\nend"),
    )
}

/// Force of the tool: two discs that lie in each other, for a way of one group in mm.
fn tool(way: f64) -> f64 {
    let q: f64 = 50.0 / 25.4;
    let k = ((q - 1.0) / q).powi(2) / ((q + 1.0) / (q - 1.0) - 2.0 / q.ln()) / PI;
    2.0 * 4.0 * 206e3 / 0.91 * 2.0 / (k * 2500.0)
        * way
        * ((1.4 - way) * (1.4 - way / 2.0) + 4.0)
}

#[test]
fn the_press_presses_feeds_and_keeps_its_energy() {
    let mut bench = press("");
    let mut most: f64 = 0.0;
    let mut strokes = 0;
    let mut turned = -PI / 2.0;
    let mut time = 0.0;
    while strokes < 3 {
        time += 2e-3;
        bench.to(time);
        let angle = bench.value("press.crank_angle");
        let force = bench.value("press.press_force");
        most = most.max(force);
        // The table must stand while the tool is pressed.
        if force > 0.0 {
            bench.is("press.turntable.w", 0.0, 1e-9);
        }
        // Each time the ram has passed the lowest point by 90 degrees, the table has made one more step.
        let quarter = |a: f64| ((a + 3.5 * PI) / (2.0 * PI)).floor();
        if quarter(angle) > quarter(turned) {
            strokes += 1;
        }
        turned = angle;
    }
    // At its lowest point the ram has pressed the tool by 12 mm, 1 mm for each group. Just before, the friction
    // of the discs adds 3 %.
    near(most, 1.03 * tool(1.0), 2e-3);
    let report = bench.audit(&["press.motor", "press.slip"]);
    let total = report.total();
    let motor = -report.account("press.motor").unwrap().absorbed;
    near(total.stored + total.dissipated, motor, 1e-5);
}

#[test]
fn each_stroke_loses_the_friction_of_the_tool() {
    // 90 strokes in a minute. The tool loses 2 * 3 % of its work in each.
    let mut bench = press("");
    bench.to(0.65);
    let lost = |b: &mut Bench| {
        b.audit(&["press.motor", "press.slip"]).account("press.tool").unwrap().dissipated
    };
    let one = lost(&mut bench);
    bench.to(1.33);
    let two = lost(&mut bench);
    let work = 12.0 * integral(0.0, 1.0, tool) / 1e3;
    near(two - one, 2.0 * 0.03 * work, 2e-2);
}

#[test]
fn the_table_makes_a_step_for_each_turn() {
    let mut bench = press("slots = 8");
    for step in 1..=3 {
        // Time for a full turn is about 0.67 s; the ram is lowest near these times.
        bench.to(0.167 + 0.667 * f64::from(step));
        let angle = bench.value("press.crank_angle").to_degrees() - 360.0 * f64::from(step);
        assert!(angle.abs() < 40.0, "the crank is at {angle} degrees");
        bench.is("press.table_angle", PI / 4.0 * f64::from(step), 1e-8);
    }
}
