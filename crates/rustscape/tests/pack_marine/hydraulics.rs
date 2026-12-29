//! The hydraulic take-off: pressures and flows in a steady cycle, its limits and its start.

use std::f64::consts::PI;

use rustscape::session::{Options, Simulation};

use crate::by_hand::{impedance, power, pumping};
use crate::{W, audit, fine, near, run, stored, value};

const BAR: f64 = 1e5;

fn usual(stop: f64) -> Options {
    Options { rtol: 1e-6, atol: 1e-8, ..fine(stop) }
}

/// The take-off whose rod moves with `v0 cos(2 pi t/period)`, with means over a period.
fn driven(parameters: &str, v0: f64, period: f64, load: f64) -> String {
    let mean = |name: &str| format!("{name}/{{{period}, 's'}}");
    format!(
        "components
           move = SS.sine(amp = {{{v0}, 'm/s'}}, frequency = {{1/{period}, 'Hz'}}, shift = {{pi/2, 'rad'}});
           hand = MS.velocity; x = M.hydraulics.take_off({parameters}); load = EE.resistor(R = {{{load}, 'Ohm'}});
         end
         connections
           connect(move.y, hand.S); connect(hand.R, x.R); connect(hand.C, x.C, *);
           connect(x.p, load.p); connect(x.n, load.n, *);
         end
         variables
           p_mean = {{0, 'Pa'}}; p_low = {{0, 'Pa'}}; w_mean = {{0, 'rad/s'}}; in = {{0, 'J'}}; out = {{0, 'J'}}; warm = {{0, 'J'}};
         end
         equations
           p_mean == {}; p_low == {}; w_mean == {};
           in == integ(x.absorbed); out == integ(x.delivered); warm == integ(x.heat);
         end",
        mean(&format!("integ(x.p_high, {{{period}, 's'}})")),
        mean(&format!("integ(x.p_low, {{{period}, 's'}})")),
        mean(&format!("integ(x.w, {{{period}, 's'}})")),
    )
}

/// The absorbed energy is found again as stored, delivered and lost energy.
#[track_caller]
fn balanced(own: &Simulation) {
    let [taken, given, warm] = ["in", "out", "warm"].map(|name| value(own, name));
    let left = taken - given - warm - stored(own, "x.");
    assert!(left.abs() < 2e-3 * taken, "{left} of {taken}");
}

/// Speed of the motor and pressure difference from the balance of flow and torque.
/// `flow` is what the cylinder pumps on average.
fn cycle(flow: f64, load: f64) -> (f64, f64) {
    let size = 400e-6 / (2.0 * PI);
    let (dp, w) = (200.0 * BAR, 1500.0 * PI / 30.0);
    // Leak and friction of the motor from its efficiencies of 0.95 and 0.88.
    let leak = size * w * (1.0 / 0.95 - 1.0) / dp;
    let rub = 1.0 - 0.88 / 0.95;
    let brake = 9.0 / (0.1 + load) + 0.02 + size * dp * rub * 0.3 / w;
    // size (1 - 0.7 rub) p = brake w and size w + leak p = flow
    let per_speed = brake / (size * (1.0 - 0.7 * rub));
    let speed = flow / (size + leak * per_speed);
    (speed, per_speed * speed)
}

/// Area of the piston on the side of a thin rod of 20 mm and on the other, on average.
const AREA: f64 = PI / 4.0 * (0.04 - 2e-4);

/// Volume that a stroke moves, and the share of it that only presses the oil together: the side
/// that is pressed holds the most then, with 5 l in the cylinder and 5 l in the pipe besides.
fn pumped(v0: f64, period: f64, low: f64, high: f64) -> (f64, f64) {
    let way = v0 * period / PI;
    let most = AREA * (2.0 + way / 2.0) + 0.01;
    // The oil of the package: its bulk modulus, and 0.5 % of air.
    let share =
        |p: f64| (-(p - 101_325.0) / 1.5e9).exp() + 0.005 / 0.995 * (101_325.0 / p).powf(1.0 / 1.4);
    let lost = most * (1.0 - share(high) / share(low));
    (AREA * way, lost / (AREA * way))
}

#[test]
fn pressure_and_flow_of_a_steady_cycle_follow_from_the_balance_of_the_motor() {
    // With a thin rod, both strokes pump the same.
    let parameters =
        "rod = {20, 'mm'}, friction = {0, 'N'}, leak = {0, 'ml/(s*bar)'}, w_start = {120, 'rad/s'}";
    let (v0, period, load) = (0.45, 8.0, 2.0);
    let own = run(&driven(parameters, v0, period, load), &usual(240.0));
    let (stroke, lost) = pumped(v0, period, value(&own, "p_low"), value(&own, "p_mean"));
    let flow = stroke * (1.0 - lost) / (period / 2.0);
    let (speed, dp) = cycle(flow, load);
    let found = value(&own, "p_mean") - value(&own, "p_low");
    println!("{speed} rad/s, {dp} Pa; found {}, {found}", value(&own, "w_mean"));
    near(value(&own, "w_mean"), speed, 5e-3);
    near(found, dp, 5e-3);
    // The force on the rod is the pressure difference on the piston, and that of the valves.
    let force = value(&own, "x.push.F").abs();
    assert!(force > 0.0315 * found && force < 0.0315 * found * 1.2, "{force}");
    let events = own.summary().work.events;
    assert!(events < 10, "{events} events in 30 periods");
    balanced(&own);
    audit(&own, &["hand", "x.low", "x.high"]);
}

/// On the float, the take-off gets what a separate model of cylinder, valves and gas gets. That is
/// more than the best damper, because the float waits at each end of its way.
#[test]
fn the_float_gives_the_power_of_a_separate_model() {
    let mean = |name: &str| format!("integ({name}, {{8, 's'}})/{{8, 's'}}");
    let text = format!(
        "components
           float = M.bodies.round_float(soft_start = {{8, 's'}});
           x = M.hydraulics.take_off; load = EE.resistor(R = {{2, 'Ohm'}});
         end
         connections
           connect(float.R, x.R); connect(x.C, *); connect(x.p, load.p); connect(x.n, load.n, *);
         end
         variables
           taken = {{0, 'W'}}; high = {{0, 'Pa'}}; low = {{0, 'Pa'}}; speed = {{0, 'rad/s'}};
         end
         equations
           taken == {}; high == {}; low == {}; speed == {};
         end",
        mean("x.absorbed"),
        mean("x.p_high"),
        mean("x.p_low"),
        mean("x.w"),
    );
    let own = run(&text, &usual(200.0));
    let [taken, high, low, speed] = ["taken", "high", "low", "speed"].map(|name| value(&own, name));
    let flow = speed * 400e-6 / (2.0 * PI);
    let expected = pumping(W, high, low, flow);
    let (r, x) = impedance(W);
    let damper = power(W, 1.0, r.hypot(x), 0.0);
    println!("{taken} instead of {expected}, and {damper} with the best damper");
    near(taken, expected, 1e-2);
    assert!(taken > 1.2 * damper, "{taken} {damper}");
}

/// A low accumulator with little oil cannot fill the high one, and the run says so. With more
/// of the same oil, nothing is said.
#[test]
fn an_empty_low_accumulator_gives_a_warning() {
    for (volume, empty) in [(300, true), (1200, false)] {
        let parameters = format!(
            "p_low_start = {{5.5, 'bar'}}, V_high = {{1000, 'l'}}, V_low = {{{volume}, 'l'}}"
        );
        let text = driven(&parameters, 0.45, 8.0, 2.0)
            .replace("components", "components\n off = SS.constant(c = 0);")
            .replace("connections", "connections\n connect(off.y, x.u);");
        let own = run(&text, &usual(8.0));
        let warnings = own.warnings();
        let said = warnings.iter().any(|own| own.message.contains("low accumulator is empty"));
        assert_eq!(said, empty, "{warnings:?}");
        assert_eq!(value(&own, "x.low.V_liquid") <= 0.0, empty);
    }
}

/// The oil that flows in unevenly makes the pressure swing as the gas demands.
#[test]
fn the_accumulator_evens_out_the_strokes() {
    let parameters = "rod = {20, 'mm'}, friction = {0, 'N'}, leak = {0, 'ml/(s*bar)'}, w_start = {120, 'rad/s'}, V_high = {1000, 'l'}";
    let options = Options { interval: Some(0.02), record: vec!["x.p_high".into()], ..usual(240.0) };
    let own = run(&driven(parameters, 0.45, 8.0, 2.0), &options);
    let results = own.results();
    let (times, p) = (results.times().unwrap(), results.column("x.p_high").unwrap());
    let period = times.iter().zip(p.iter()).filter(|own| *own.0 > 232.0).map(|own| *own.1);
    let (low, high) = period.fold((f64::MAX, 0.0_f64), |a, p| (a.0.min(p), a.1.max(p)));
    let mean = f64::midpoint(low, high);
    let (stroke, lost) = pumped(0.45, 8.0, value(&own, "p_low"), mean);
    // The flow is a half wave of a sine, and the motor takes its mean evenly: this share of a
    // stroke arrives while more flows in than out.
    let start = (2.0 / PI * (1.0 - lost)).asin();
    let volume = stroke * (start.cos() - (1.0 - lost) * (1.0 - 2.0 * start / PI));
    // The gas: 1000 l at 50 bar, warm on average, so p V is that at rest.
    let gas = 50.0 * BAR / mean;
    let swing = 1.4 * mean * volume / gas;
    println!("{} bar between {low} and {high}, expected {swing}", (high - low) / BAR);
    near(high - low, swing, 3e-2);
}

/// With a motor that stands still, all oil has to pass the relief valve.
#[test]
fn the_relief_valve_limits_the_pressure() {
    let text = driven("p_relief = {120, 'bar'}, w_start = {0, 'rpm'}", 0.45, 8.0, 2.0)
        .replace("components", "components\n off = SS.constant(c = 0);")
        .replace("connections", "connections\n connect(off.y, x.u);");
    let own = run(&text, &usual(80.0));
    let found = value(&own, "x.high.p") - value(&own, "x.low.p");
    assert!(found > 118.0 * BAR && found < 140.0 * BAR, "{found}");
    let report = own.energy().unwrap();
    let relief = report.account("x.relief").unwrap().dissipated;
    assert!(relief > 0.5 * value(&own, "in"), "{relief}\n{report}");
    balanced(&own);
    audit(&own, &["hand", "x.low", "x.high"]);
}

/// The cylinder has an end that holds, and the pressures at the start need no guess.
#[test]
fn it_starts_anywhere_and_ends_at_the_stop() {
    for (place, high, low) in [(0.0, 80, 10), (1.5, 51, 6), (-1.9, 180, 30), (0.3, 200, 20)] {
        let parameters = format!(
            "x_start = {{{place}, 'm'}}, p_high_start = {{{high}, 'bar'}}, p_low_start = {{{low}, 'bar'}}"
        );
        let own = run(&driven(&parameters, 0.05, 8.0, 2.0), &usual(0.01));
        near(value(&own, "x.p_high"), f64::from(high) * BAR, 2e-3);
        near(value(&own, "x.low.p"), f64::from(low) * BAR, 2e-3);
        assert!((value(&own, "x.x") - place).abs() < 1e-3);
        assert!(own.warnings().is_empty(), "{:?}", own.warnings());
    }
    let own = run(
        "components
           push = MS.constant_force(f0 = {1000, 'kN'}); rod = MT.mass(mass = {50, 't'});
           x = M.hydraulics.take_off(x_start = {1, 'm'}); load = EE.resistor(R = {2, 'Ohm'});
         end
         connections
           connect(push.R, rod.M, x.R); connect(push.C, x.C, *); connect(x.p, load.p); connect(x.n, load.n, *);
         end",
        &usual(20.0),
    );
    let place = value(&own, "x.x");
    assert!(place > 2.0 && place < 2.03, "{place}");
    assert!(own.warnings().iter().any(|own| own.message.contains("meets an end")));
    audit(&own, &["push", "x.low", "x.high"]);
}
