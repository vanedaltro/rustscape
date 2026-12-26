//! Gears, planetary sets and differentials: speeds, torques and losses in
//! every direction of the power.

use crate::bench::{Bench, account};

/// A gear between two shafts that turn at given speeds or take given torques.
fn pair(gear: &str, torque: f64, speed: f64) -> Bench {
    Bench::new(
        "driveline",
        &format!(
            "components
                gear = driveline.gears.{gear};
                push = constant_torque(t0 = {{{torque}, 'N*m'}});
                hold = constant_angular_velocity(w0 = {{{speed}, 'rad/s'}});
                frame = reference;
              end
              connections
                connect(push.R, gear.S);
                connect(hold.R, gear.O);
                connect(push.C, hold.C, frame.W);
              end"
        ),
    )
}

#[test]
fn a_gear_loses_its_share_in_both_directions() {
    // Power enters at S: 10 N*m less 0.05 * 60 N*m for the bearings, and 95 %.
    let gear = "simple_gear(ratio = 3, efficiency = 0.95, bearing_drag = {0.05, 'N*m*s/rad'})";
    for (torque, speed, share) in
        [(10.0, 20.0, 0.95), (-10.0, 20.0, 1.0 / 0.95), (10.0, -20.0, 1.0 / 0.95)]
    {
        let mut bench = pair(gear, torque, speed);
        let teeth = torque - 0.05 * 3.0 * speed;
        bench.to(1.0).is("gear.w", 3.0 * speed, 1e-9).is("gear.t_O", -3.0 * share * teeth, 1e-9);
        let heat = torque * 3.0 * speed - 3.0 * share * teeth * speed;
        bench.is("gear.heat", heat, 1e-7);
        account(&bench.audit(&["push", "hold"]), "gear", 0.0, heat);
        assert!(heat > 0.0);
    }
    let mut bench = pair("simple_gear(ratio = -2, efficiency = 1)", 5.0, 10.0);
    bench.to(1.0).is("gear.w", -20.0, 1e-9).is("gear.t_O", 10.0, 1e-9);
}

/// A gear of 3 to 1 that keeps 80 %, with an inertia and a torque at its input and a torque of
/// 30 N*m that pulls at its output, after 2 s.
fn loaded(model: &str, torque: f64) -> Bench {
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "components
                push = constant_torque(t0 = {{{torque}, 'N*m'}});
                rotor = inertia(inertia = {{0.1, 'kg*m^2'}});
                gear = driveline.gears.simple_gear(ratio = 3, efficiency = 0.8, friction = foundation.enum.friction_model.{model});
                pull = constant_torque(t0 = {{-30, 'N*m'}});
              end
              connections
                connect(push.R, rotor.I); connect(rotor.J, gear.S); connect(gear.O, pull.R);
                connect(push.C, pull.C, *);
              end"
        ),
    );
    bench.to(2.0);
    if bench.value("gear.w").abs() > 0.0 {
        bench.audit(&["push", "pull"]);
    }
    bench
}

#[test]
fn teeth_with_a_mode_chart_hold_every_torque_within_their_losses() {
    // Without losses 10 N*m would carry the load. With them, 12.5 N*m are needed to lift it, and
    // 8 N*m keep it from falling.
    for (torque, speed) in
        [(12.4, 0.0), (10.0, 0.0), (8.1, 0.0), (13.0, 0.5 / 0.1 * 2.0), (7.0, -1.0 / 0.1 * 2.0)]
    {
        loaded("modechart", torque).is("gear.w", speed, 1e-7);
    }
    // The smooth losses fade out at rest, so the same load creeps.
    let creeping = loaded("smooth", 12.0).value("gear.w");
    assert!(creeping > 0.01 && creeping < 0.5, "{creeping}");
}

#[test]
fn teeth_with_a_mode_chart_lose_the_same_share_while_they_turn() {
    let gear = "simple_gear(ratio = 3, efficiency = 0.95, bearing_drag = {0.05, 'N*m*s/rad'}, friction = foundation.enum.friction_model.modechart)";
    for (torque, speed, share) in
        [(10.0, 20.0, 0.95), (-10.0, 20.0, 1.0 / 0.95), (10.0, -20.0, 1.0 / 0.95)]
    {
        let mut bench = pair(gear, torque, speed);
        let teeth = torque - 0.05 * 3.0 * speed;
        bench.to(1.0).is("gear.w", 3.0 * speed, 1e-9).is("gear.t_O", -3.0 * share * teeth, 1e-9);
        let heat = torque * 3.0 * speed - 3.0 * share * teeth * speed;
        bench.is("gear.heat", heat, 1e-7);
    }
}

/// A planetary set with 30 and 75 teeth, of which one shaft is held, one is
/// driven with 10 N*m and one turns at 7 rad/s.
fn planetary(driven: &str, turning: &str, held: &str) -> Bench {
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "components
                gear = driveline.gears.planetary_gear(efficiency = 0.96);
                push = constant_torque(t0 = {{10, 'N*m'}});
                hold = constant_angular_velocity(w0 = {{7, 'rad/s'}});
                frame = reference;
              end
              connections
                connect(push.R, gear.{driven});
                connect(hold.R, gear.{turning});
                connect(push.C, hold.C, gear.{held}, frame.W);
              end"
        ),
    );
    bench.to(1.0);
    bench
}

#[test]
fn each_part_of_a_planetary_set_can_be_held() {
    let g = 2.5;
    // Willis: w_S + g w_R = (1 + g) w_C, and what the ring gets is 96 % of g times
    // the torque of the sun, or that divided by 0.96 if it drives the sun.
    let mut bench = planetary("S", "C", "R");
    bench.is("push.w", -(1.0 + g) * 7.0, 1e-9);
    bench.is("gear.t_R", g * 9.6, 1e-9).is("gear.t_C", -10.0 - g * 9.6, 1e-9);
    // 10 N*m at 24.5 - 7 rad/s relative to the carrier.
    account(&bench.audit(&["push", "hold"]), "gear", 0.0, 0.04 * 10.0 * 17.5);

    let mut bench = planetary("S", "R", "C");
    bench.is("push.w", g * 7.0, 1e-9);
    // The sun turns backward against its torque, so the ring drives.
    bench.is("gear.t_R", g * 10.0 / 0.96, 1e-9);
    account(&bench.audit(&["push", "hold"]), "gear", 0.0, 10.0 * 17.5 * (1.0 / 0.96 - 1.0));

    let mut bench = planetary("C", "R", "S");
    bench.is("push.w", -7.0 * g / (1.0 + g), 1e-9);
    // t_S + t_R = -10 with t_R = g t_S 0.96^k. The sun falls behind the carrier and is
    // pushed backward, so power flows from it to the ring in the frame of the carrier.
    let sun = -10.0 / (1.0 + g * 0.96);
    bench.is("gear.t_S", sun, 1e-9).is("gear.t_R", -10.0 - sun, 1e-9);
    bench.audit(&["push", "hold"]);
}

/// A planetary set between inertias, compared with the equations of motion of
/// the three shafts solved by hand.
#[test]
fn a_free_planetary_set_moves_as_lagrange_says() {
    let mut bench = Bench::new(
        "driveline",
        "components
            gear = driveline.gears.planetary_gear(efficiency = 1);
            push = constant_torque(t0 = {10, 'N*m'});
            sun = inertia(inertia = {0.1, 'kg*m^2'});
            ring = inertia(inertia = {0.4, 'kg*m^2'});
            carrier = inertia(inertia = {0.7, 'kg*m^2'}, w.priority = priority.low);
            frame = reference;
          end
          connections
            connect(push.C, frame.W);
            connect(push.R, sun.I);
            connect(sun.J, gear.S);
            connect(gear.R, ring.I);
            connect(gear.C, carrier.I);
          end",
    );
    // With w_C = (w_S + 2.5 w_R)/3.5, the kinetic energy has the matrix
    // [0.1 + 0.7/12.25, 0.7*2.5/12.25; same, 0.4 + 0.7*6.25/12.25].
    let (a, b, d) = (0.1 + 0.7 / 12.25, 1.75 / 12.25, 0.4 + 4.375 / 12.25);
    let determinant = a * d - b * b;
    let (sun, ring) = (10.0 * d / determinant * 2.0, -10.0 * b / determinant * 2.0);
    bench.to(2.0).is("sun.w", sun, 1e-6).is("ring.w", ring, 1e-6);
    bench.is("carrier.w", (sun + 2.5 * ring) / 3.5, 1e-6);
    account(&bench.audit(&["push"]), "gear", 0.0, 0.0);
}

#[test]
fn a_differential_shares_the_torque() {
    let bench = |locking: f64, a: f64, b: f64| {
        let mut bench = Bench::new(
            "driveline",
            &format!(
                "components
                    gear = driveline.gears.differential(ratio = 4, efficiency = 0.97,
                      locking = {{{locking}, 'N*m'}});
                    push = constant_torque(t0 = {{10, 'N*m'}});
                    left = constant_angular_velocity(w0 = {{{a}, 'rad/s'}});
                    right = constant_angular_velocity(w0 = {{{b}, 'rad/s'}});
                    frame = reference;
                  end
                  connections
                    connect(push.R, gear.D);
                    connect(left.R, gear.A);
                    connect(right.R, gear.B);
                    connect(push.C, left.C, right.C, frame.W);
                  end"
            ),
        );
        bench.to(1.0);
        bench
    };
    let mut open = bench(0.0, 12.0, 8.0);
    open.is("gear.w", 40.0, 1e-9).is("gear.t_A", -19.4, 1e-9).is("gear.t_B", -19.4, 1e-9);
    account(&open.audit(&["push", "left", "right"]), "gear", 0.0, 0.03 * 400.0);
    // A runs 4 rad/s faster, so 6 N*m less arrive there than at B.
    let mut limited = bench(6.0, 12.0, 8.0);
    limited.is("gear.t_A", -16.4, 1e-5).is("gear.t_B", -22.4, 1e-5);
    account(&limited.audit(&["push", "left", "right"]), "gear", 0.0, 12.0 + 3.0 * 4.0);
}
