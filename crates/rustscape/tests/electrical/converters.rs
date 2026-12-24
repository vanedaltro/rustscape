//! Machines: between electrical and mechanical energy.

use crate::bench::{Bench, balanced, close};

#[test]
fn a_motor_runs_up_to_the_speed_that_balances_the_supply() {
    let bench = Bench::new(
        "components
           s = dc_voltage(v0 = {12, 'V'});
           r = resistor(R = {2, 'Ohm'});
           m = rotational_converter(K = {0.1, 'V*s/rad'});
           j = inertia(J = {0.01, 'kg*m^2'});
         end
         connections
           connect(s.p, r.p);
           connect(r.n, m.p);
           connect(s.n, m.n, *);
           connect(m.R, j.I);
           connect(m.C, *);
         end",
    );
    // The time constant is R J/K^2 = 2 s.
    let wanted = 120.0 * (1.0 - f64::exp(-0.5));
    let [w, t] = bench.at(1.0, ["j.w", "m.t"]);
    close(w, wanted, 120.0);
    close(t, -0.1 * (12.0 - 0.1 * wanted) / 2.0, 1.0);
    let report = balanced(&bench.audit().source("s").lossless("m").lossless("j"), 1.0);
    close(report.account("j").unwrap().stored, 0.005 * wanted * wanted, 50.0);
}

#[test]
fn a_turning_shaft_generates() {
    let bench = Bench::new(
        "components
           r = resistor(R = {2, 'Ohm'});
           m = rotational_converter(K = {0.5, 'V*s/rad'});
           j = inertia(J = {0.1, 'kg*m^2'}, w.value = {40, 'rad/s'});
           b = shaft_damper(b = {0.075, 'N*m*s/rad'});
         end
         connections
           connect(m.p, r.p);
           connect(m.n, r.n, *);
           connect(m.R, j.I, b.R);
           connect(m.C, b.C, *);
         end",
    );
    // The load brakes like a damper with K^2/R = 0.125 N m s.
    let wanted = 40.0 * f64::exp(-1.0);
    close(bench.at(0.5, ["r.v"])[0], 0.5 * wanted, 20.0);
    balanced(&bench.audit().lossless("m").charged("j", 80.0), 0.5);
}

#[test]
fn a_voice_coil_swings_a_mass() {
    let bench = Bench::new(
        "components
           s = dc_current(i0 = {2, 'A'});
           m = translational_converter(K = {5, 'N/A'});
           b = mass(m = {0.1, 'kg'});
           k = spring(k = {1000, 'N/m'});
         end
         connections
           connect(s.n, m.p);
           connect(s.p, m.n, *);
           connect(m.R, b.M, k.R);
           connect(m.C, k.C, *);
         end",
    );
    // 10 N against the spring: 10 mm and an oscillation of the same size.
    let (time, omega) = (0.02_f64, 100.0);
    let [s, v] = bench.at(time, ["k.s", "m.v"]);
    close(s, 0.01 * (1.0 - (omega * time).cos()), 0.01);
    close(v, 5.0 * 0.01 * omega * (omega * time).sin(), 5.0);
    balanced(&bench.audit().source("s").lossless("m").lossless("b").lossless("k"), time);
}
