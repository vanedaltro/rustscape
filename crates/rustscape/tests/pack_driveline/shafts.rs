//! Belts, flexible shafts and the engine.

use std::f64::consts::PI;

use crate::bench::{Bench, account};

#[test]
fn a_belt_slips_when_the_load_is_too_large() {
    // Both rims are driven at given speeds, 3 m/s and 2 m/s.
    let mut bench = Bench::new(
        "driveline",
        "components
            belt = driveline.belts.belt_drive;
            a = constant_angular_velocity(w0 = {60, 'rad/s'});
            b = constant_angular_velocity(w0 = {20, 'rad/s'});
            frame = reference;
          end
          connections
            connect(a.R, belt.A);
            connect(b.R, belt.B);
            connect(a.C, b.C, frame.W);
          end",
    );
    let wrap = PI - 2.0 * f64::asin(50.0 / 400.0);
    // The ratio of the tensions T1 and T2 is at most exp(mu wrap / sin(19 deg)), and
    // T1 + T2 = 2 (300 N - 0.1 kg/m * v^2).
    let ratio = f64::exp(0.4 * wrap / f64::to_radians(19.0).sin());
    let sum = 2.0 * (300.0 - 0.1 * 2.5 * 2.5);
    let force = sum * (ratio - 1.0) / (ratio + 1.0);
    bench.to(1.0).is("belt.F", force, 1e-6);
    bench.is("belt.t_A", 0.05 * force, 1e-6).is("belt.t_B", -0.1 * force, 1e-6);
    account(&bench.audit(&["a", "b"]), "belt", 0.0, force);
}

#[test]
fn a_toothed_belt_swings_like_a_spring() {
    let mut bench = Bench::new(
        "driveline",
        "components
            belt = driveline.belts.toothed_belt(stiffness = {1e4, 'N/m'}, damping = {5, 'N*s/m'});
            a = inertia(inertia = {0.01, 'kg*m^2'}, w.value = {10, 'rad/s'});
            b = inertia(inertia = {0.02, 'kg*m^2'});
          end
          connections
            connect(a.J, belt.A);
            connect(b.J, belt.B);
          end",
    );
    // x'' = -(0.02^2/0.01 + 0.04^2/0.02) (k x + d x') with x'(0) = 0.2 m/s
    let mobility = 0.0004 / 0.01 + 0.0016 / 0.02;
    let (rate, decay): (f64, f64) = (mobility * 1e4, mobility * 5.0 / 2.0);
    let ring = (rate - decay * decay).sqrt();
    let t = 0.4;
    let x = 0.2 / ring * f64::exp(-decay * t) * f64::sin(ring * t);
    bench.to(t).is("belt.x", x, 1e-8);
    bench.is(
        "belt.F",
        bench.value("belt.x") * 1e4 + 5.0 * bench.value("a.w") * 0.02
            - 5.0 * bench.value("b.w") * 0.04,
        1e-6,
    );
    // The spin that does not stretch the belt stays: 0.01 w_a/0.02 + 0.02 w_b/0.04.
    let kept = bench.value("a.w") * 0.5 + bench.value("b.w") * 0.5;
    assert!((kept - 5.0).abs() < 1e-7, "{kept}");
    bench.audit(&[]);
}

#[test]
fn a_flexible_shaft_twists_and_swings() {
    let shaft = "driveline.shafts.flexible_shaft(len = {2, 'm'}, outer = {40, 'mm'},
        inner = {20, 'mm'}, damping_time = {TIME, 's'})";
    // At rest: angle = T L/(G Ip), stress = T r/Ip.
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "components
                shaft = {};
                push = constant_torque(t0 = {{300, 'N*m'}});
                angle = foundation.mechanical.sensors.rotational_motion;
                frame = reference;
              end
              connections
                connect(push.R, shaft.R, angle.R);
                connect(push.C, shaft.C, angle.C, frame.W);
              end",
            shaft.replace("TIME", "1e-3")
        ),
    );
    let section = PI / 32.0 * (0.04_f64.powi(4) - 0.02_f64.powi(4));
    bench.to(1.0).is("angle.A", 300.0 * 2.0 / (80e9 * section), 1e-8);
    bench.is("shaft.stress", 300.0 * 0.02 / section, 1e2);
    bench.audit(&["push"]);

    // One end held, the other free: the first shape is a quarter of a sine. For four
    // equal masses between springs, w = 2 sqrt(k/m) sin(pi/16), which is 0.6 % below
    // that of the real shaft, pi/2 sqrt(G/rho)/L.
    let shape = |k: u32| 100.0 * f64::sin(f64::from(2 * k - 1) * PI / 16.0);
    let values: Vec<(String, String)> =
        (1..=4).map(|k| (format!("shaft.piece({k}).w"), format!("{} rad/s", shape(k)))).collect();
    let values: Vec<(&str, &str)> = values.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let start = shaft.replace("TIME", "0");
    let mut bench = Bench::set(
        "driveline",
        &format!(
            "components
                shaft = {start};
                tip = free_end;
                frame = reference;
              end
              connections
                connect(frame.W, shaft.R);
                connect(tip.W, shaft.C);
              end"
        ),
        &values,
    );
    let speed = f64::sqrt(80e9 / 7850.0);
    let lumped = 8.0 * f64::sin(PI / 16.0) * speed / 2.0;
    let exact = PI / 2.0 * speed / 2.0;
    assert!((lumped / exact - 1.0).abs() < 0.007);
    let t = 7.3 / lumped;
    bench.to(t);
    for k in 1..=4 {
        bench.is(&format!("shaft.piece({k}).w"), shape(k) * f64::cos(7.3), 1e-5);
    }
    bench.audit(&[]);
}

#[test]
fn an_engine_follows_its_maps() {
    let bench = |rpm: f64, throttle: f64| {
        let mut bench = Bench::new(
            "driveline",
            &format!(
                "components
                    engine = driveline.engines.engine;
                    pedal = foundation.signal.sources.constant(c = {throttle});
                    hold = constant_angular_velocity(w0 = {{{rpm}, 'rpm'}});
                    frame = reference;
                  end
                  connections
                    connect(pedal.y, engine.throttle);
                    connect(engine.R, hold.R);
                    connect(engine.C, hold.C, frame.W);
                  end"
            ),
        );
        bench.to(1.0);
        bench
    };
    // Points of the map, the middle between four of them, and beyond the range.
    for (rpm, throttle, torque) in [
        (3500.0, 1.0, 148.0),
        (2500.0, 0.25, 28.0),
        (3000.0, 0.625, (84.0 + 122.0 + 80.0 + 128.0) / 4.0),
        (3500.0, 7.0, 148.0),
        (3500.0, -1.0, -21.0),
        (6600.0, 1.0, (114.0 - 36.0) / 2.0),
        (9000.0, 1.0, -36.0),
    ] {
        bench(rpm, throttle).is("engine.t", torque, 1e-9);
    }
    // The fuel for 138 N*m at 2500 rpm: friction of 18 N*m is added, 38 % become work.
    let w = 2500.0 * PI / 30.0;
    let flow = 156.0 * w / (0.38 * 42.5e6);
    let mut full = bench(2500.0, 1.0);
    // `fuel_flow` is declared in g/s, and values are in SI units.
    full.is("engine.fuel_flow", flow, 1e-12);
    account(&full.audit(&["engine", "hold"]), "engine", 0.0, -138.0 * w);
    // 7.0e-8 kg/J are 252 g/(kW*hr), usual for such an engine.
    let specific: f64 = flow / (138.0 * w) * 3.6e9;
    assert!((specific - 252.0).abs() < 1.0, "{specific}");
    bench(5500.0, 0.0).is("engine.fuel_flow", 0.0, 0.0);
    bench(9000.0, 1.0).is("engine.fuel_flow", 0.0, 0.0);
}
