//! Cam, ratchet and Geneva drive.

use std::f64::consts::PI;

use rustscape::solver::Settings;

use crate::bench::{Bench, account, tight};
use crate::{PACKS, circuit, near, sections};

/// A cam that turns at a speed under a mass of 0.5 kg and a spring that is pressed by 10 mm.
fn lifting(values: &str, speed: f64) -> Bench {
    circuit(
        &format!(
            "drive = constant_angular_velocity(w0 = {{{speed}, 'rad/s'}}); cam = M.linkages.cam({values}); \
             tappet = T.mass(mass = {{0.5, 'kg'}}); spring = M.springs.coil_spring(x.value = {{10, 'mm'}});"
        ),
        "drive.R cam.S; drive.C *; cam.P tappet.M spring.R; cam.G spring.C *",
    )
}

#[test]
fn a_follower_takes_the_way_of_its_cam() {
    // Shares of the lift after 0.3 of the rise
    let s: f64 = 0.3;
    for (law, share) in [
        ("cycloidal", s - (2.0 * PI * s).sin() / (2.0 * PI)),
        ("harmonic", (1.0 - (PI * s).cos()) / 2.0),
        ("polynomial", 10.0 * s.powi(3) - 15.0 * s.powi(4) + 6.0 * s.powi(5)),
    ] {
        let mut bench = lifting(&format!("law = mechanics.linkages.motion.{law}"), 1.0);
        // The spring presses with 65 N to 130 N, which enters the contact by at most 30 um.
        let hidden = |x: f64| 6480.0 * (0.01 + x) / 5e6;
        let x = 0.01 * share;
        bench.to(s * PI / 2.0).is("cam.x", x - hidden(x), 2e-7);
        // 90 degrees up, 30 degrees of dwell and 90 degrees down
        bench.to(105.0 * PI / 180.0).is("cam.x", 0.01 - hidden(0.01), 1e-7);
        bench.to((120.0 + 90.0 * (1.0 - s)) * PI / 180.0).is("cam.x", x - hidden(x), 2e-7);
        bench.to(300.0 * PI / 180.0).is("cam.x", -hidden(0.0), 1e-7);
        // In the next turn too
        bench.to(2.0 * PI + s * PI / 2.0).is("cam.x", x - hidden(x), 2e-7);
        bench.audit(&["drive"]);
    }
}

#[test]
fn a_cam_gives_the_work_that_the_spring_takes() {
    let mut bench = lifting("", 1.0);
    bench.to(105.0 * PI / 180.0);
    let report = bench.audit(&["drive"]);
    let work = 6480.0 * (0.02_f64.powi(2) - 0.01_f64.powi(2)) / 2.0;
    near(report.account("spring").unwrap().stored, work, 5e-3);
    near(-report.account("drive").unwrap().absorbed, work, 5e-3);
}

#[test]
fn a_fast_cam_loses_its_follower() {
    // The follower must fall with lift * 2 pi (w/rise)^2 sin(2 pi s) in the second half of the rise. Its spring can do that
    // only up to the speed at which the force that is left becomes zero somewhere.
    let rise = PI / 2.0;
    let speed = (1..1000)
        .map(|k| 0.5 + 0.5 * f64::from(k) / 1000.0)
        .map(|s| {
            let x = 0.01 * (s - (2.0 * PI * s).sin() / (2.0 * PI));
            let fall = -0.01 * 2.0 * PI / (rise * rise) * (2.0 * PI * s).sin();
            (6480.0 * (0.01 + x) / 0.5 / fall).sqrt()
        })
        .fold(f64::INFINITY, f64::min);
    for (share, leaves) in [(0.95, false), (1.05, true)] {
        // Very stiff, so that the contact itself hardly swings
        let stiff = "stiffness = {1e9, 'N/m'}, damping = {2e4, 'N*s/m'}, soft = {0.1, 'um'}, \
                     law = mechanics.linkages.motion.cycloidal";
        let mut bench = lifting(stiff, share * speed);
        let mut least = f64::INFINITY;
        for k in 1..200 {
            bench.to(rise * f64::from(k) / 200.0 / (share * speed));
            if k > 60 {
                least = least.min(-bench.value("cam.f"));
            }
        }
        assert_eq!(
            least <= 0.0,
            leaves,
            "at {share} of {speed} rad/s the least force is {least} N"
        );
    }
}

#[test]
fn a_ratchet_holds_behind_its_last_tooth() {
    // 24 teeth of 15 degrees. A shaft goes 52 degrees forward, and is then pushed back.
    let mut bench = circuit(
        "turn = foundation.signal.sources.step(before = {5, 'N*m'}, after = {-10, 'N*m'}, t_step = {1, 's'}); \
         push = torque; wheel = inertia(inertia = {0.1, 'kg*m^2'}); drag = damper(D = {5, 'N*m*s/rad'}); \
         ratchet = M.linkages.ratchet;",
        "turn.y push.S; push.R wheel.I drag.R ratchet.R; push.C drag.C ratchet.C *",
    );
    bench.to(1.0);
    let farthest = bench.value("ratchet.angle");
    let tooth = 15.0 * PI / 180.0;
    let passed = (farthest / tooth).floor();
    assert!(passed >= 3.0, "only {passed} teeth");
    bench.is("ratchet.seat", passed, 0.0);
    // Steady: 5 N*m less 0.02 J for each tooth
    bench.is("wheel.w", (5.0 - 0.02 / tooth) / 5.0, 1e-6);
    let lost = bench.audit(&["push"]).account("ratchet").unwrap().dissipated;
    near(lost, 0.02 * farthest / tooth, 1e-2);
    bench.to(3.0).is("ratchet.seat", passed, 0.0).is("wheel.w", 0.0, 1e-6);
    // It rests against the tooth, which gives way by 10 N*m/2e4 N*m/rad.
    bench.is("ratchet.angle", passed * tooth - 5e-4, 1e-7);
    bench.audit(&["push"]);
}

#[test]
fn a_ratchet_begins_behind_the_tooth_below() {
    let mut bench = circuit(
        "push = constant_torque(t0 = {-10, 'N*m'}); wheel = inertia; ratchet = M.linkages.ratchet(teeth = 10, \
         angle.value = {100, 'deg'}); drag = damper(D = {1, 'N*m*s/rad'});",
        "push.R wheel.I ratchet.R drag.R; push.C ratchet.C drag.C *",
    );
    bench.to(2.0).is("ratchet.angle", 72.0 * PI / 180.0 - 5e-4, 1e-7);
}

/// What leaves a contact quickly must not be held back by its damping.
#[test]
fn a_cam_never_pulls_its_follower() {
    let mut bench = lifting("damping = {5000, 'N*s/m'}", 300.0);
    let mut left = false;
    for k in 1..=4000 {
        bench.to(f64::from(k) * 2e-5);
        let force = -bench.value("cam.f");
        assert!(force >= 0.0, "it pulls with {force} N");
        left |= force == 0.0;
    }
    assert!(left, "the follower never left the cam");
    bench.audit(&["drive"]);
}

#[test]
fn a_pawl_does_not_hold_a_wheel_that_leaves_it() {
    // The wheel rests with -100 N*m against the pawl, and is then drawn away with 1000 N*m.
    let mut bench = circuit(
        "turn = foundation.signal.sources.step(before = {-100, 'N*m'}, after = {1000, 'N*m'}, t_step = {1, 's'}); \
         push = torque; wheel = inertia(inertia = {0.01, 'kg*m^2'}); \
         ratchet = M.linkages.ratchet(damping = {200, 'N*m*s/rad'});",
        "turn.y push.S; push.R wheel.I ratchet.R; push.C ratchet.C *",
    );
    bench.to(0.999).is("ratchet.t", -100.0, 1e-3);
    for k in 0..=500 {
        bench.to(1.0 + f64::from(k) * 1e-5);
        // Only the clicks may brake it: 0.02 J for 15 degrees.
        let torque = bench.value("ratchet.t");
        assert!(torque <= 0.08, "the pawl holds with {torque} N*m");
    }
    bench.audit(&["push"]);
}

#[test]
fn a_wheel_that_starts_at_a_tooth_rests_behind_it() {
    // The division of these angles by the pitch can give slightly less than a whole number.
    for (teeth, tooth) in [(45, 15), (45, 19), (40, 23), (60, 47), (24, 5)] {
        let angle = f64::from(360 * tooth) / f64::from(teeth);
        let parts = format!(
            "push = constant_torque(t0 = {{-1, 'N*m'}}); w = inertia; d = damper; \
             r = M.linkages.ratchet(teeth = {teeth}, angle.value = {{{angle}, 'deg'}});"
        );
        let nets = "push.R w.I r.R d.R; push.C r.C d.C *";
        for settings in [tight(), Settings::default()] {
            let mut bench = Bench::with(PACKS, &sections(&parts, nets), settings, &[]);
            bench.to(5.0).is("r.seat", f64::from(tooth), 0.0);
            bench.is("r.angle", angle.to_radians(), 1e-3);
        }
    }
}

#[test]
fn a_geneva_wheel_goes_on_by_one_slot() {
    for slots in [4.0, 6.0] {
        let mut bench = circuit(
            &format!(
                "drive = constant_angular_velocity(w0 = {{1, 'rad/s'}}); feed = M.linkages.geneva(slots = {slots}); \
                 load = damper(D = {{2, 'N*m*s/rad'}}); far = foundation.mechanical.sensors.rotational_motion;"
            ),
            "drive.R feed.S; feed.O load.R far.R; drive.C load.C far.C *",
        );
        let (step, crank) = (2.0 * PI / slots, (PI / slots).sin());
        // The pin and the axis of the wheel are a triangle. The slot points to the pin.
        let slot = |near: f64| f64::atan2(crank * near.sin(), 1.0 - crank * near.cos());
        // It rests until the pin enters, 180 degrees less 90 - 180/slots after the start.
        let half = PI / 2.0 - PI / slots;
        bench.to(PI - half - 1e-3).is("far.A", 0.0, 0.0);
        for share in [-0.9, -0.4, 0.0, 0.5, 0.95] {
            let near_angle = share * half;
            bench.to(PI + near_angle);
            bench.is("far.A", -(step / 2.0 + slot(near_angle)), 1e-8);
            let power = bench.value("feed.t_S") + bench.value("feed.t_O") * bench.value("feed.w_O");
            assert!(power.abs() < 1e-9, "{power} W are missing");
        }
        bench.to(2.0 * PI).is("far.A", -step, 1e-8).is("feed.w_O", 0.0, 0.0);
        // The largest speed is that in the middle, sin/(1 - sin) of 180 degrees/slots.
        bench.to(3.0 * PI).is("feed.w_O", -crank / (1.0 - crank), 1e-7);
        bench.to(4.0 * PI * slots).is("far.A", -4.0 * PI, 1e-6);
        bench.audit(&["drive"]);
    }
}

#[test]
fn a_geneva_wheel_gives_its_energy_back() {
    let mut bench = circuit(
        "wheel = inertia(inertia = {0.1, 'kg*m^2'}, w.value = {2, 'rad/s'}); feed = M.linkages.geneva(slots = 4); \
         table = inertia(inertia = {0.2, 'kg*m^2'});",
        "wheel.I feed.S; feed.O table.I",
    );
    // In the middle of a step, the speeds are in the ratio 1 to 2.414.
    let ratio = 0.5_f64.sqrt() / (1.0 - 0.5_f64.sqrt());
    let middle = (0.4 / (0.1 + 0.2 * ratio * ratio)).sqrt();
    let mut slowest = f64::INFINITY;
    for k in 1..=400 {
        bench.to(f64::from(k) * 0.01);
        slowest = slowest.min(bench.value("wheel.w"));
    }
    near(slowest, middle, 2e-3);
    bench.to(4.6);
    bench.is("table.w", 0.0, 0.0).is("wheel.w", 2.0, 1e-6);
    account(&bench.audit(&[]), "wheel", 0.0, 0.0);
}
