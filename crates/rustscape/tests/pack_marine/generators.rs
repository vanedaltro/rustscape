//! Linear and rotary generators between a given motion and a load.

use std::f64::consts::PI;

use rustscape::session::Options;

use crate::by_hand::{force, impedance, largest};
use crate::{W, audit, fine, near, run, value};

/// A generator whose rod moves with `v0 cos(w t)`.
fn driven(parameters: &str, load: &str, v0: f64, w: f64) -> String {
    format!(
        "components
           move = SS.sine(amp = {{{v0}, 'm/s'}}, frequency = {{{}, 'Hz'}}, shift = {{pi/2, 'rad'}});
           hand = MS.velocity;
           x = M.generators.linear_generator({parameters});
           load = EE.resistor(R = {{{load}, 'Ohm'}});
         end
         connections
           connect(move.y, hand.S); connect(hand.R, x.R); connect(hand.C, x.C, *);
           connect(x.p, load.p); connect(x.n, load.n, *);
         end
         variables
           taken = {{0, 'W'}}; given = {{0, 'W'}}; warm = {{0, 'W'}};
         end
         equations
           taken == integ(x.absorbed, {{{p}, 's'}})/{{{p}, 's'}};
           given == integ(load.v*load.i, {{{p}, 's'}})/{{{p}, 's'}};
           warm == integ(x.heat, {{{p}, 's'}})/{{{p}, 's'}};
         end",
        w / (2.0 * PI),
        p = 2.0 * PI / w,
    )
}

/// The circuit of the default generator: conductance and susceptance seen by the motion as
/// damping and spring, and the share of the damping that reaches the load.
fn circuit(k: f64, load: f64, w: f64) -> (f64, f64, f64) {
    let (r, x) = (0.1 + load, w * 10e-3);
    let size = r * r + x * x;
    (k * k * (1.0 / 300.0 + r / size), k * k * x * w / size, k * k * load / size)
}

#[test]
fn a_resistor_makes_the_generator_a_damper() {
    // Slow, as in waves, and so fast that the inductance counts.
    for (w, share) in [(W, 1e-5), (60.0, 1e-5)] {
        let own = run(&driven("", "8", 0.5, w), &fine(6.0 * 2.0 * PI / w));
        let (damping, _, useful) = circuit(2000.0, 8.0, w);
        near(value(&own, "taken"), 0.5 * damping * 0.25, share);
        near(value(&own, "given"), 0.5 * useful * 0.25, share);
        near(value(&own, "warm"), 0.5 * (damping - useful) * 0.25, 10.0 * share);
        audit(&own, &["hand"]);
        assert!(own.warnings().is_empty(), "{:?}", own.warnings());
    }
    // In slow waves the closed form of `load_resistance` holds.
    let (damping, ..) = circuit(2000.0, 8.0, W);
    near(4e6 * (1.0 / 300.0 + 1.0 / 8.1), damping, 1e-5);
}

/// The resistor that gets the most from a float: searched in the model, and in the
/// equations of circuit and float.
#[test]
fn the_best_resistor_for_a_float_follows_from_its_impedance() {
    let given = |load: f64| {
        let (r, x) = impedance(W);
        let (damping, spring, useful) = circuit(2000.0, load, W);
        let speed = 0.3 * force(W) / (r + damping).hypot(x - spring / W);
        0.5 * useful * speed * speed
    };
    let best = largest(0.5, 50.0, given);
    let text = "parameters
           R_load = {8, 'Ohm'};
         end
         components
           float = M.bodies.round_float(heights = {0.3, 'm'}, soft_start = {16, 's'});
           x = M.generators.linear_generator;
           load = EE.resistor(R = R_load);
         end
         connections
           connect(float.R, x.R); connect(x.C, *);
           connect(x.p, load.p); connect(x.n, load.n, *);
         end
         variables
           given = {0, 'W'};
         end
         equations
           given == integ(load.v*load.i, {8, 's'})/{8, 's'};
         end";
    let found = crate::control::search(text, &["R_load = 1 .. 40 Ohm"], "largest given", 72.0);
    near(found.0[0], best, 1e-2);
    near(found.1, given(best), 1e-3);
}

/// Pressed with a steady force, the rod rests in the spring of the stop.
#[test]
fn a_stop_holds_the_rod() {
    let own = run(
        "components
           push = MS.constant_force(f0 = {1000, 'kN'});
           rod = MT.mass(mass = {20, 't'});
           x = M.generators.linear_generator(x_start = {2, 'm'});
           load = EE.resistor(R = {5, 'Ohm'});
         end
         connections
           connect(push.R, rod.M, x.R); connect(push.C, x.C, *);
           connect(x.p, load.p); connect(x.n, load.n, *);
         end",
        &fine(8.0),
    );
    near(value(&own, "x.x"), 2.5 + 1e6 / 5e6, 1e-6);
    assert!(own.warnings().iter().any(|own| own.message.contains("meets a stop")));
    audit(&own, &["push"]);
}

/// A rotary generator with an arm of 1 m between it and the rod is the linear one.
#[test]
fn a_rotary_generator_is_a_linear_one_on_an_arm() {
    let own = run(
        "components
           move = SS.sine(amp = {0.4, 'm/s'}, frequency = {0.2, 'Hz'}, shift = {pi/2, 'rad'});
           hand = MS.velocity; arm = foundation.mechanical.mechanisms.wheel_axle(radius = {1, 'm'});
           x = M.generators.rotary_generator(K = {2000, 'V*s/rad'}, x_start = {-0.3, 'rad'});
           twin = M.generators.linear_generator(x_start = {-0.3, 'm'});
           one = EE.resistor(R = {5, 'Ohm'}); two = EE.resistor(R = {5, 'Ohm'});
         end
         connections
           connect(move.y, hand.S); connect(hand.R, twin.R, arm.P); connect(hand.C, twin.C, *);
           connect(arm.A, x.R); connect(x.C, *);
           connect(x.p, one.p); connect(x.n, one.n, twin.n, two.n, *); connect(twin.p, two.p);
         end",
        &fine(7.3),
    );
    for name in ["x", "absorbed", "heat"] {
        near(value(&own, &format!("x.{name}")), value(&own, &format!("twin.{name}")), 1e-6);
    }
    near(value(&own, "one.v"), value(&own, "two.v"), 1e-6);
    audit(&own, &["hand"]);
    // Its stop, too.
    let own = run(
        "components
           push = MS.constant_torque(t0 = {5e6, 'N*m'}); flap = MR.inertia(inertia = {1e6, 'kg*m^2'});
           x = M.generators.rotary_generator(x_start = {50, 'deg'}); load = EE.resistor(R = {5, 'Ohm'});
         end
         connections
           connect(push.R, flap.I, x.R); connect(push.C, x.C, *); connect(x.p, load.p); connect(x.n, load.n, *);
         end",
        &fine(12.0),
    );
    near(value(&own, "x.x"), PI / 3.0 + 0.05, 1e-6);
    audit(&own, &["push"]);
}

/// The meter shows the mean of a line with a known power.
#[test]
fn the_meter_shows_the_mean_power() {
    let own = run(
        "components
           feed = ES.ac_voltage(amp = {10, 'V'}, frequency = {1, 'Hz'}); load = EE.resistor(R = {2, 'Ohm'});
           meter = M.sensors.power_meter(window = {2, 's'});
         end
         connections
           connect(feed.p, meter.p); connect(meter.n, load.p); connect(feed.n, load.n, meter.M, *);
         end",
        &Options { rtol: 1e-9, ..fine(3.25) },
    );
    near(value(&own, "meter.mean"), 25.0, 1e-6);
    near(value(&own, "meter.power"), 50.0, 1e-6);
    near(value(&own, "meter.energy"), 25.0 * 3.25, 1e-6);
    audit(&own, &["feed"]);
}
