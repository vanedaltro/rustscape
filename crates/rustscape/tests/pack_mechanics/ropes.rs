//! Ropes: slack, friction on a drum, pulley blocks and counterweights.

use std::f64::consts::PI;

use crate::bench::{Bench, account};
use crate::{circuit, near};

const GRAVITY: f64 = 9.81;

#[test]
fn a_rope_pulls_but_does_not_push() {
    // 10 kg fly away with 2 m/s, and the rope catches them after 50 mm.
    let mut bench = circuit(
        "load = T.mass(mass = {10, 'kg'}, v.value = {2, 'm/s'}); \
         rope = M.ropes.rope(x.value = {-50, 'mm'}, damping_time = {0, 's'});",
        "rope.R load.M; rope.C *",
    );
    bench.to(0.0249).is("rope.f", 0.0, 0.0).is("load.v", 2.0, 1e-12);
    let w = (1.4e6_f64 / 5.0 / 10.0).sqrt();
    bench.to(0.025 + PI / 2.0 / w).is("rope.x", 2.0 / w, 1e-8).is("load.v", 0.0, 1e-5);
    account(&bench.audit(&[]), "rope", 20.0, 0.0);
    // After half of a swing it is loose again.
    bench.to(0.1).is("load.v", -2.0, 1e-6).is("rope.f", 0.0, 0.0);
    bench.audit(&[]);
}

/// A drum with a rope between a mass that is held back by a damper, and a force.
fn winding(speed: f64, pull: f64, drag: f64) -> Bench {
    circuit(
        &format!(
            "drive = constant_angular_velocity(w0 = {{{speed}, 'rad/s'}}); drum = M.ropes.capstan; \
             first = M.ropes.rope; last = M.ropes.rope; load = T.mass(mass = {{100, 'kg'}}); \
             back = T.damper(D = {{{drag}, 'N*s/m'}}); hand = constant_force(f0 = {{{pull}, 'N'}}); end_mass = T.mass;"
        ),
        "drive.R drum.S; drive.C *; load.M back.R first.C; first.R drum.A; drum.B last.C; \
         last.R end_mass.M hand.R; hand.C back.C *",
    )
}

#[test]
fn a_rope_slips_at_the_ratio_of_euler() {
    let ratio = f64::exp(0.12 * 3.0 * PI);
    // 10 N at the end draw 31 N at the load, while the drum slips.
    let mut bench = winding(1.0, 10.0, 5000.0);
    bench.to(5.0);
    near(bench.value("drum.F_A") / bench.value("drum.F_B"), ratio, 1e-7);
    near(bench.value("load.v"), 10.0 * ratio / 5000.0, 1e-6);
    near(bench.value("drum.slip"), 0.1 - 10.0 * ratio / 5000.0, 1e-6);
    near(bench.value("drum.heat"), 10.0 * (ratio - 1.0) * bench.value("drum.slip"), 1e-6);
    bench.audit(&["drive", "hand"]);
    // With less resistance the rope sticks and goes with the drum.
    let mut bench = winding(1.0, 10.0, 200.0);
    bench.to(20.0).is("load.v", 0.1, 1e-7).is("drum.F_A", 20.0, 1e-5).is("drum.slip", 0.0, 1e-12);
    bench.audit(&["drive", "hand"]);
}

#[test]
fn a_rope_around_a_post_holds_until_it_slips() {
    // The pull at one end grows slowly. The rope holds until exp(0.15 * 3 pi) = 4.11 times the 50 N at the other,
    // whichever end that is.
    for (strong, weak, way) in [("A", "B", -1.0), ("B", "A", 1.0)] {
        // The rope arrives at A, so a pull there is against its direction.
        let rope = |name: &str, end: &str| match end {
            "A" => format!("{name}.R drum.A; {name}.C {name}_mass.M"),
            _ => format!("{name}.C drum.B; {name}.R {name}_mass.M"),
        };
        let source = |name: &str, end: &str| match end {
            "A" => format!("{name}_pull.C {name}_mass.N; {name}_pull.R *"),
            _ => format!("{name}_pull.R {name}_mass.N; {name}_pull.C *"),
        };
        let mut bench = circuit(
            "post = reference; drum = M.ropes.capstan; first = M.ropes.rope; last = M.ropes.rope; \
             grow = foundation.signal.sources.ramp(slope = {2, 'N/s'}, start = {60, 'N'}); first_pull = force; \
             last_pull = constant_force(f0 = {50, 'N'}); first_mass = T.mass; last_mass = T.mass;",
            &format!(
                "post.W drum.S; grow.y first_pull.S; {}; {}; {}; {}",
                rope("first", strong),
                source("first", strong),
                rope("last", weak),
                source("last", weak)
            ),
        );
        let slips = (50.0 * f64::exp(0.15 * 3.0 * PI) - 60.0) / 2.0;
        bench.to(0.995 * slips).is("drum.v", 0.0, 0.0);
        let held = bench.value("first_mass.v").abs();
        assert!(held < 1e-4, "the load moves with {held} m/s");
        bench.to(1.02 * slips);
        assert!(way * bench.value("drum.v") > 1e-2, "the rope still holds");
        // While it slips, only 3.10 times the force resist.
        let grip = f64::exp(0.12 * 3.0 * PI) - 1.0;
        let weaker = bench.value(&format!("drum.F_{weak}"));
        near(bench.value("drum.grip.t"), -way * 0.1 * grip * weaker, 1e-6);
        bench.audit(&["first_pull", "last_pull"]);
    }
}

#[test]
fn a_pulley_block_divides_the_load() {
    let sheave: f64 = 0.96;
    for (falls, leads) in [(4, 1), (5, 0), (1, 1)] {
        for (speed, power) in [(0.2, 1), (-0.2, -1)] {
            let mut bench = circuit(
                &format!(
                    "hand = constant_velocity(v0 = {{{speed}, 'm/s'}}); load = T.weighted_mass(mass = {{100, 'kg'}}); \
                     block = M.ropes.pulley_block(falls = {falls}, leads = {leads}, damping_time = {{100, 'ms'}});"
                ),
                "hand.R block.P; hand.C *; block.L load.M",
            );
            bench.to(5.0).is("load.v", speed / f64::from(falls), 1e-6);
            // Each sheave takes 4 % of the force of the rope, one after the other.
            let mut force = 1.0;
            let mut sum = 0.0;
            for sheaves in 0..falls + leads {
                if sheaves >= leads {
                    sum += force;
                }
                force *= sheave.powi(power);
            }
            near(bench.value("block.F"), 100.0 * GRAVITY / sum, 1e-6);
            bench.audit(&["hand"]);
        }
    }
}

#[test]
fn a_loose_pulley_block_does_not_push() {
    // Something else lifts the load, and the end of the rope stays where it is.
    let mut bench = circuit(
        "lift = constant_velocity(v0 = {0.1, 'm/s'}); block = M.ropes.pulley_block(x.value = {5, 'mm'});",
        "lift.R block.L; lift.C block.P *",
    );
    bench.to(1.0).is("block.F", 0.0, 0.0).is("block.f_L", 0.0, 0.0);
    bench.is("block.x", 0.005 - 0.4, 1e-9);
    bench.audit(&["lift"]);
}

#[test]
fn a_counterweight_makes_a_load_light() {
    // G. Atwood: 60 kg against 50 kg fall with 10/110 of gravity.
    let mut bench = circuit(
        "cabin = T.weighted_mass(mass = {60, 'kg'}); weight = M.ropes.counterweight(damping_time = {20, 'ms'});",
        "cabin.M weight.P",
    );
    bench.to(2.0);
    let fall = GRAVITY * 10.0 / 110.0;
    near(bench.value("cabin.v"), -2.0 * fall, 1e-4);
    near(bench.value("weight.F"), 50.0 * (GRAVITY + fall), 1e-4);
    near(bench.value("weight.height"), 2.0 * fall, 1e-3);
    bench.audit(&[]);
}

#[test]
fn a_counterweight_falls_freely_if_its_rope_is_loose() {
    // P goes up with 20 m/s^2, which the weight cannot follow.
    let mut bench = circuit(
        "faster = foundation.signal.sources.ramp(slope = {20, 'm/s^2'}, start = {0, 'm/s'}); lift = velocity; \
         weight = M.ropes.counterweight(stiffness = {1e7, 'N'});",
        "faster.y lift.S; lift.R weight.P; lift.C *",
    );
    bench.to(0.5).is("weight.F", 0.0, 0.0).is("weight.u", -0.5 * GRAVITY, 0.03);
    bench.audit(&["lift"]);
}

/// The damping of a rope must not pull before the rope is tight.
#[test]
fn a_slack_rope_does_not_pull_while_it_becomes_tight() {
    // 5 mm are slack, and 1 m/s with a damping time of 10 ms would already count as 10 mm of stretch.
    for (part, nets, slack) in [
        (
            "ropes.rope(x.value = {-5, 'mm'}, damping_time = {10, 'ms'})",
            "hand.R rope.R; hand.C rope.C *",
            "f",
        ),
        (
            "ropes.pulley_block(x.value = {-5, 'mm'}, damping_time = {10, 'ms'})",
            "hand.R rope.P; hand.C rope.L *",
            "F",
        ),
        (
            "ropes.counterweight(x.value = {-5, 'mm'}, damping_time = {10, 'ms'}, gravity = {0, 'm/s^2'})",
            "hand.C rope.P; hand.R *",
            "F",
        ),
    ] {
        let mut bench = circuit(
            &format!("hand = constant_velocity(v0 = {{1, 'm/s'}}); rope = M.{part};"),
            nets,
        );
        let force = format!("rope.{slack}");
        bench.to(4e-3).is("rope.x", -1e-3, 1e-9).is(&force, 0.0, 0.0);
        bench.to(5.5e-3);
        assert!(bench.value(&force) > 0.0, "{part} does not pull at all");
        bench.audit(&["hand"]);
    }
}
