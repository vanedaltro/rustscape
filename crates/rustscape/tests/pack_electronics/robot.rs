//! A robot that uses most of the parts.

use crate::bench::text;
use crate::quick;

const ROBOT: &str = "components
       r = electronics.robots.wheeled_robot;
     end";

#[test]
fn the_robot_drives_to_the_wall_and_stops() {
    let mut run = quick(ROBOT);
    // The relay closes, and the regulator then supplies 5 V.
    run.to(0.1).is("r.regulator.v_o", 5.0, 0.01);
    let mut fastest: f64 = 0.0;
    for step in 4..=32_u32 {
        run.to(0.05 * f64::from(step));
        fastest = fastest.max(run.value("r.body.v"));
    }
    // On its way it has the largest speed of the control, 0.4 m/s, with some ripple.
    assert!((0.38..0.46).contains(&fastest), "{fastest}");
    run.to(5.0);
    // It should stand 0.3 m from the wall. The control rests within 5 mm, and the
    // distance is rounded to 3 mm.
    let left = 1.5 - run.value("r.x");
    assert!((left - 0.3).abs() < 0.0085, "{left}");
    assert!(run.value("r.body.v").abs() < 1e-3);
    // The servo went to 45 degrees after a second.
    run.is("r.servo.angle", 45_f64.to_radians(), 0.31_f64.to_radians());
    run.is("r.fuse.blown", 0.0, 0.0).is("r.master.pulled", 1.0, 0.0);
    // The encoder counted the way within an edge: 80 for each turn of a wheel.
    let turns = run.value("r.x") / 0.033 / (2.0 * std::f64::consts::PI);
    assert!((run.value("r.left.counter.count") - 80.0 * turns).abs() <= 1.0);
    // The cells hold two times 2.5 A*hr at about 3.7 V, of which the robot takes 9 J.
    let held = 2.0 * 2.5 * 3600.0 * 3.7;
    // Its thermistor stays as warm as the air, so all that it takes is the solver's noise.
    let report = run.audit_beside(&["r.cells.row.store", "r.warmth"], held);
    assert!(report.total().exchanged > 1.0, "{report}");
    assert!(text(run.run.warnings()).is_empty(), "{}", text(run.run.warnings()));
}

#[test]
fn a_closer_wall_shortens_the_way() {
    let mut run = quick(&ROBOT.replace("wheeled_robot", "wheeled_robot(wall = {0.8, 'm'})"));
    run.to(3.0);
    let left = 0.8 - run.value("r.x");
    assert!((left - 0.3).abs() < 0.0085, "{left}");
}
