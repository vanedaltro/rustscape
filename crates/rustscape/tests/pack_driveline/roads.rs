//! Tyres and the body of a vehicle.

use std::sync::Arc;

use crate::bench::{Bench, Store, account, tight};

/// The formula of Bakker, Nyborg and Pacejka with the defaults of the tyre,
/// written here a second time.
pub fn grip(k: f64) -> f64 {
    let (b, c, d, e) = (10.0, 1.9, 1.0, 0.97);
    let x = b * k;
    d * (c * (x - e * (x - x.atan())).atan()).sin()
}

fn rolling(speed: f64, turning: f64, load: f64) -> Bench {
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "components
                tyre = driveline.vehicles.tyre;
                weight = foundation.signal.sources.constant(c = {{{load}, 'N'}});
                axle = constant_angular_velocity(w0 = {{{turning}, 'rad/s'}});
                road = constant_velocity(v0 = {{{speed}, 'm/s'}});
                frame = reference;
                ground = foundation.mechanical.translational.reference;
              end
              connections
                connect(weight.y, tyre.load);
                connect(axle.R, tyre.A);
                connect(axle.C, frame.W);
                connect(road.R, tyre.P);
                connect(road.C, ground.V);
              end"
        ),
    );
    bench.to(1.0);
    bench
}

#[test]
fn a_tyre_follows_the_published_formula() {
    for (speed, turning) in [(20.0, 66.0), (20.0, 63.0), (20.0, 100.0), (20.0, 0.0), (-20.0, -70.0)]
    {
        let k = (0.31 * turning - speed) / f64::sqrt(speed * speed + 0.25);
        let mut bench = rolling(speed, turning, 5000.0);
        let force = 5000.0 * grip(k);
        bench.is("tyre.k", k, 1e-12).is("tyre.F", force, 1e-8);
        let roll = 5000.0 * 0.31 * (0.01 + 1.6e-6 * 400.0) * f64::tanh(turning * 0.31 / 0.5);
        bench.is("tyre.t", 0.31 * force + roll, 1e-8);
        let heat = force * (0.31 * turning - speed) + roll * turning;
        account(&bench.audit(&["axle", "road"]), "tyre", 0.0, heat);
    }
    // The largest force is that of the load, near a slip of 0.15 to 0.2.
    let best =
        (1..1000).map(|k| f64::from(k) / 1000.0).max_by(|a, b| grip(*a).total_cmp(&grip(*b)));
    let best = best.unwrap();
    assert!((grip(best) - 1.0).abs() < 1e-4 && (0.1..0.3).contains(&best), "{best}");
    rolling(20.0, 100.0, -300.0).is("tyre.F", 0.0, 0.0).is("tyre.t", 0.0, 0.0);
}

/// A vehicle on a road with the slope `sin`.
fn body(inputs: &str, more: &str, sin: f64) -> Bench {
    let store = Store {
        part: "body".to_owned(),
        variables: vec!["body.v".to_owned(), "body.x".to_owned()],
        energy: Arc::new(move |x| 700.0 * x[0] * x[0] + 1400.0 * 9.81 * sin * x[1]),
    };
    Bench::with(
        "driveline",
        &format!(
            "components
                body = driveline.vehicles.vehicle_body({inputs});
                {more}
              end"
        ),
        tight(),
        &[store],
    )
}

#[test]
fn a_coasting_vehicle_is_slowed_down_by_the_air() {
    let mut bench = body(
        "v.value = {40, 'm/s'}",
        "air = foundation.signal.sources.constant(c = {0, 'm/s'});
         end
         connections
            connect(air.y, body.wind);
         end
         components
            tail = foundation.mechanical.translational.free_end;
         end
         connections
            connect(tail.V, body.H);
         end
         components",
        0.0,
    );
    // 1/v grows evenly by rho A/(2 m).
    let rate = 1.2 * 0.65 / 2.0 / 1400.0;
    let speed = 40.0 / (1.0 + 40.0 * rate * 60.0);
    bench.to(60.0).is("body.v", speed, 1e-6);
    bench.is("body.x", f64::ln(1.0 + 40.0 * rate * 60.0) / rate, 1e-4);
    // Without a force the loads are those at rest.
    bench.is("body.load_front", 1400.0 * 9.81 * 1.5 / 2.6, 1e-6);
}

#[test]
fn slope_wind_and_force_act_on_a_vehicle() {
    let mut bench = body(
        "v.value = {10, 'm/s'}",
        "air = foundation.signal.sources.constant(c = {5, 'm/s'});
         hill = foundation.signal.sources.constant(c = {5, 'deg'});
         pull = constant_force(f0 = {3000, 'N'});
         ground = foundation.mechanical.translational.reference;
         end
         connections
            connect(air.y, body.wind);
            connect(hill.y, body.slope);
            connect(pull.R, body.H);
            connect(pull.C, ground.V);
         end
         components",
        f64::to_radians(5.0).sin(),
    );
    bench.to(0.0);
    let (sin, cos) = f64::to_radians(5.0).sin_cos();
    let weight = 1400.0 * 9.81;
    bench.is("body.air_drag", 0.6 * 0.65 * 225.0, 1e-9);
    // Moments about the points where the wheels touch the road.
    let front = (weight * cos * 1.5 - 0.55 * 3000.0) / 2.6;
    bench.is("body.load_front", front, 1e-7).is("body.load_rear", weight * cos - front, 1e-7);
    let push = 3000.0 - weight * sin;
    // m v' = push - c (v + 5)^2, so v + 5 = end * tanh(...)
    let (c, end) = (0.39, f64::sqrt(push / 0.39));
    let start = f64::atanh(15.0 / end);
    let t = 10.0;
    let speed = end * f64::tanh(start + f64::sqrt(push * c) / 1400.0 * t) - 5.0;
    bench.to(t).is("body.v", speed, 1e-6);
    // What the pull supplied, less the energy of motion and height, went into the air.
    let (v, x) = (bench.value("body.v"), bench.value("body.x"));
    let stored = 700.0 * (v * v - 100.0) + weight * sin * x;
    account(&bench.audit(&["pull"]), "body", stored, 3000.0 * x - stored);
}

/// The tyres hold a car on a slope, apart from a slow creep.
#[test]
fn a_braked_car_stays_on_a_slope() {
    let mut bench = body(
        "",
        "hill = foundation.signal.sources.constant(c = {10, 'deg'});
         front = driveline.vehicles.tyre;
         rear = driveline.vehicles.tyre;
         frame = reference;
         end
         connections
            connect(hill.y, body.slope);
            connect(body.load_front, front.load);
            connect(body.load_rear, rear.load);
            connect(front.P, rear.P, body.H);
            connect(front.A, rear.A, frame.W);
         end
         components",
        f64::to_radians(10.0).sin(),
    );
    bench.to(10.0);
    // The slip that gives sin(10 deg)/cos(10 deg) of the load, times 0.5 m/s.
    let wanted = f64::to_radians(10.0).tan();
    let (mut low, mut high) = (0.0, 0.1);
    for _ in 0..60 {
        let middle: f64 = f64::midpoint(low, high);
        if grip(middle) < wanted { low = middle } else { high = middle }
    }
    let creep = -low * 0.5 / f64::sqrt(1.0 - low * low);
    bench.is("body.v", creep, 1e-6);
}
