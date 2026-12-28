//! Linear guides and damped stops.

use crate::bench::{Bench, account};
use crate::{circuit, near};

fn sliding(push: f64, speed: f64, load: f64) -> Bench {
    circuit(
        &format!(
            "push = constant_force(f0 = {{{push}, 'N'}}); slide = T.mass(mass = {{10, 'kg'}}, v.value = {{{speed}, 'm/s'}}); \
             across = foundation.signal.sources.constant(c = {{{load}, 'N'}}); \
             guide = M.guides.linear_guide(viscous = {{0, 'N*s/m'}});"
        ),
        "push.R slide.M guide.R; push.C guide.C *; across.y guide.load",
    )
}

#[test]
fn a_guide_holds_up_to_its_friction_at_rest() {
    // 0.006 * (500 N + 1000 N) + 5 N hold, and 0.004 * 1500 N + 5 N brake, whatever way the load points.
    for load in [1000.0, -1000.0] {
        let mut bench = sliding(13.9, 0.0, load);
        bench.to(5.0).is("slide.v", 0.0, 0.0).is("guide.f", 13.9, 1e-12);
        let mut bench = sliding(14.1, 0.0, load);
        bench.to(2.0).is("slide.v", 2.0 * (14.1 - 11.0) / 10.0, 1e-8);
        account(&bench.audit(&["push"]), "guide", 0.0, 11.0 * 0.5 * 0.31 * 4.0);
        bench.to(3.0);
    }
    // Without a load it holds less.
    let mut bench = sliding(8.5, 0.0, 0.0);
    bench.to(1.0);
    assert!(bench.value("slide.v") > 0.0);
}

#[test]
fn a_guide_brakes_and_then_holds() {
    for speed in [1.0, -1.0] {
        let mut bench = sliding(0.0, speed, 0.0);
        bench.to(1.0).is("slide.v", speed * (1.0 - 0.7), 1e-8);
        bench.to(2.0).is("slide.v", 0.0, 0.0);
        account(&bench.audit(&[]), "guide", 0.0, 5.0);
    }
}

/// A mass that rolls against a stop 100 mm away.
fn caught(values: &str, mass: f64, speed: f64) -> Bench {
    circuit(
        &format!(
            "load = T.mass(mass = {{{mass}, 'kg'}}, v.value = {{{speed}, 'm/s'}}); \
             stop = M.guides.damped_stop(x.value = {{-100, 'mm'}}{values});"
        ),
        "load.M stop.R; stop.C *",
    )
}

#[test]
fn a_damped_stop_brakes_evenly() {
    // With damping = mass/(2 stroke) the force is mass * speed^2/(2 stroke) on the whole way.
    let weak =
        ", return_rate = {0, 'N/m'}, return_preload = {1e-6, 'N'}, damping = {400, 'N*s^2/m^2'}";
    let mut bench = caught(weak, 20.0, 1.0);
    bench.to(0.0999).is("stop.f", 0.0, 0.0).is("load.v", 1.0, 1e-12);
    for share in [0.1, 0.3, 0.6, 0.75] {
        // The speed falls by 20 m/s^2, to zero after 50 ms.
        bench.to(0.1 + 0.05 * share);
        near(bench.value("stop.f"), 400.0, 1e-5);
        near(bench.value("load.v"), 1.0 - share, 1e-5);
        near(bench.value("stop.y"), 0.025 * (1.0 - (1.0 - share).powi(2)), 1e-6);
    }
    account(&bench.audit(&[]), "stop", 0.0, 10.0 * (1.0 - 0.0625));
}

#[test]
fn a_damped_stop_from_its_data_sheet_function_uses_its_stroke() {
    // A cylinder pushes with 300 N as well.
    let mut bench = Bench::new(
        crate::PACKS,
        "parameters (Access = private)
            [damping, force] = mechanics.data_sheets.damped_stop({20, 'kg'}, {1, 'm/s'}, {25, 'mm'}, {300, 'N'});
          end
          components
            push = constant_force(f0 = {300, 'N'});
            load = foundation.mechanical.translational.mass(mass = {20, 'kg'}, v.value = {1, 'm/s'});
            stop = mechanics.guides.damped_stop(damping = damping, return_rate = {0, 'N/m'}, return_preload = {1e-6, 'N'});
          end
          outputs
            wanted = {0, 'N'};
          end
          equations
            wanted == force;
          end
          connections
            connect(push.R, load.M, stop.R); connect(push.C, stop.C, *);
          end",
    );
    bench.to(1e-9).is("wanted", 700.0, 1e-9);
    bench.to(0.03);
    near(bench.value("stop.f"), 700.0, 1e-4);
    near(bench.value("load.v"), 0.4, 1e-4);
    bench.audit(&["push"]);
}

#[test]
fn a_plunger_comes_out_by_itself() {
    // It is pressed to 20 mm and then left: 200 N*s/m against 600 N/m and 10 N.
    let mut bench = circuit(
        "move = foundation.signal.sources.step(before = {20, 'mm/s'}, after = {-1, 'm/s'}, t_step = {1, 's'}); \
         hand = velocity; stop = M.guides.damped_stop;",
        "move.y hand.S; hand.R stop.R; hand.C stop.C *",
    );
    bench.to(1.0).is("stop.y", 0.02, 1e-8);
    bench.to(1.1).is("stop.f", 0.0, 0.0).is("stop.x", -0.08, 1e-8);
    let left = (0.02 + 10.0 / 600.0) * f64::exp(-600.0 / 200.0 * 0.1) - 10.0 / 600.0;
    bench.is("stop.y", left, 1e-7);
    bench.to(2.0).is("stop.y", 0.0, 1e-9);
    bench.audit(&["hand"]);
}

#[test]
fn a_stop_that_is_too_weak_meets_its_bottom() {
    let mut bench = caught("", 50.0, 2.0);
    let mut deepest: f64 = 0.0;
    let mut hardest: f64 = 0.0;
    for k in 1..=400 {
        bench.to(0.05 + 1e-4 * f64::from(k));
        deepest = deepest.max(bench.value("stop.y"));
        hardest = hardest.max(bench.value("stop.f"));
    }
    assert!(deepest > 0.025 && deepest < 0.027, "it went {deepest} m deep");
    assert!(hardest > 5e3, "only {hardest} N");
    bench.to(5.0);
    assert!(bench.value("load.v") <= 0.0);
    bench.audit(&[]);
}

#[test]
fn a_plunger_that_is_already_pressed_starts_there() {
    let start = |y: f64| {
        crate::sections(
            &format!(
                "load = T.mass; stop = M.guides.damped_stop(x.value = {{10, 'mm'}}, y.value = {{{y}, 'mm'}});"
            ),
            "load.M stop.R; stop.C *",
        )
    };
    let errors = crate::bench::fails_to_start(crate::PACKS, &start(0.0));
    assert!(errors.contains("beyond the plunger"), "{errors}");
    // Its spring pushes the mass away.
    let mut bench = Bench::new(crate::PACKS, &start(10.0));
    bench.to(1e-6);
    near(bench.value("stop.f"), 16.0, 1e-2);
    bench.to(5.0);
    assert!(bench.value("load.v") < 0.0 && bench.value("stop.y") < 1e-9);
    bench.audit(&[]);
}
