//! Parts against points that manufacturers publish. The points are facts from freely readable data
//! sheets, which `docs/references.md` names. Where a part deviates, the test says by how much,
//! so that a better model shows here as well.

use crate::{bench, quick, supply};

/// Seconds until the fuse of a data sheet melts, if it does within `most`.
fn melting(amperes: f64, most: f64) -> Option<f64> {
    let mut run = quick(&format!(
        "components
           s = foundation.electrical.sources.dc_current(i0 = {{{amperes}, 'A'}});
           beside = foundation.electrical.elements.resistor(R = {{1, 'MOhm'}});
           f = electronics.protection.fuse(I2t = {{5.73, 'A^2*s'}}, I_min = {{3.55, 'A'}}, R = {{41.6, 'mOhm'}});
           clock = foundation.signal.continuous.integrator;
           one = foundation.signal.sources.constant;
           count = foundation.signal.arithmetic.multiply;
         end
         variables
           whole = 0;
         end
         connections
           connect(s.n, f.p, beside.p); connect(f.n, s.p, beside.n, *);
           connect(f.blown, count.u1); connect(one.y, count.u2); connect(count.y, clock.u);
         end
         equations
           whole == 1 - f.blown;
         end"
    ));
    run.to(most);
    // The clock runs from the moment at which the fuse is blown.
    (run.value("whole") < 0.5).then(|| most - run.value("clock.y"))
}

#[test]
fn a_fuse_keeps_the_times_of_its_standard() {
    // A quick fuse for 2 A with a melting integral of 5.73 A^2*s. IEC 60127-2 lets it carry 1.5
    // times its current for an hour, and ends 2.1 times within half an hour, so the smallest
    // current that melts it lies between 3 and 4.2 A; 3.55 A is the geometric mean.
    // After ten seconds the wire has the temperature that it keeps, 20 time constants.
    assert_eq!(melting(3.0, 10.0), None);
    for (share, least, most) in
        [(2.1, 0.0, 1800.0), (2.75, 0.05, 2.0), (4.0, 0.01, 0.3), (10.0, 0.0, 0.02)]
    {
        let time = melting(2.0 * share, 10.0).expect("the fuse did not melt");
        assert!(time > least && time < most, "{share} times the current: {time} s");
    }
}

/// Resistance of a thermistor whose constant follows from 25 and 85 degrees.
fn cold_or_warm(celsius: f64) -> f64 {
    let kelvins = celsius + 273.15;
    let mut run = bench(&format!(
        "parameters
           B = electronics.data_sheets.thermistor_constant({{298.15, 'K'}}, {{10, 'kOhm'}}, {{358.15, 'K'}}, {{1070, 'Ohm'}});
         end
         components
           s = foundation.electrical.sources.dc_voltage(v0 = {{1, 'mV'}});
           m = electronics.sensors.thermistor(B = B, T.value = {{{kelvins}, 'K'}});
           air = foundation.thermal.sources.constant_temperature(T0 = {{{kelvins}, 'K'}});
         end
         connections
           connect(s.p, m.p); connect(s.n, m.n, *); connect(air.B, m.H); connect(air.A, *);
         end"
    ));
    run.to(0.1).value("m.R")
}

#[test]
fn a_thermistor_deviates_by_less_than_a_kelvin_from_freezing_to_boiling() {
    // A bead with 10 kOhm and 3977 K. A difference of the logarithm of R by x is one of x T^2/B kelvins.
    let error = |celsius: f64, ohms: f64| {
        let kelvins: f64 = celsius + 273.15;
        f64::ln(cold_or_warm(celsius) / ohms) * kelvins.powi(2) / 3977.0
    };
    for (celsius, ohms) in
        [(0.0, 32_554.0), (25.0, 10_000.0), (50.0, 3605.0), (85.0, 1070.0), (100.0, 677.3)]
    {
        let kelvins = error(celsius, ohms);
        assert!(kelvins.abs() < 0.85, "{celsius} degrees: {kelvins} K");
    }
    // The constant changes with the temperature, so one constant is wrong by more further out.
    let far = error(-40.0, 332_094.0);
    assert!(far > 2.5 && far < 3.5, "{far}");
    let hot = error(125.0, 338.7);
    assert!(hot > 0.5 && hot < 1.5, "{hot}");
}

/// The voltage of a part of `electronics.protection` that carries a current for 0.1 ms.
fn clamped(part: &str, amperes: f64) -> f64 {
    let mut run = quick(&format!(
        "components
           s = foundation.electrical.sources.dc_current(i0 = {{{amperes}, 'A'}});
           d = electronics.protection.{part};
         end
         connections
           connect(s.n, d.p); connect(s.p, d.n, *);
         end"
    ));
    run.to(1e-4).value("d.v")
}

#[test]
fn one_line_of_a_suppressor_holds_for_one_length_of_the_pulse() {
    // A part of 600 W for 12 V: at most 19.9 V at 31 A in a pulse of 1 ms, and 25.3 V at 157 A in one of
    // 20 us, both from 14.7 V on.
    let part = |volts: f64, amperes: f64| {
        format!(
            "transient_suppressor(V_br = {{14.7, 'V'}}, V_clamp = {{{volts}, 'V'}}, I_pulse = {{{amperes}, 'A'}}, P_max = {{4000, 'W'}})"
        )
    };
    let (long, short) = (part(19.9, 31.0), part(25.3, 157.0));
    let off = |volts: f64, published: f64| volts / published - 1.0;
    assert!(off(clamped(&long, 31.0), 19.9).abs() < 1e-3);
    assert!(off(clamped(&short, 157.0), 25.3).abs() < 1e-3);
    // The numbers of one pulse do not serve for the other: the junction warms up in a long one.
    let (too_much, too_little) =
        (off(clamped(&long, 157.0), 25.3), off(clamped(&short, 31.0), 19.9));
    assert!(too_much > 0.55 && too_much < 0.7, "{too_much}");
    assert!(too_little > -0.2 && too_little < -0.1, "{too_little}");
}

#[test]
fn a_varistor_needs_its_series_resistance_for_large_currents() {
    // A disk of 14 mm for 14 V: at most 24 V at 1 mA and 43 V at 10 A, and further points of the
    // largest voltage, read from the published curve to about 2 %.
    let curve = [(1.4, 33.2), (14.0, 46.2), (140.0, 77.4), (900.0, 123.5)];
    let errors = |ohms: f64| {
        let alpha = f64::ln(1e4) / f64::ln((43.0 - 10.0 * ohms) / 24.0);
        let part = format!(
            "varistor(V_1 = {{24, 'V'}}, alpha = {alpha}, R_s = {{{ohms}, 'Ohm'}}, C = {{1, 'nF'}}, W_max = {{1000, 'J'}})"
        );
        assert!((clamped(&part, 10.0) / 43.0 - 1.0).abs() < 1e-3);
        curve.map(|(amperes, volts)| clamped(&part, amperes) / volts - 1.0)
    };
    // From two points alone, the voltage at large currents comes out far too low.
    let bare = errors(0.0);
    assert!(bare[0].abs() < 0.2 && bare[1].abs() < 0.1, "{bare:?}");
    assert!(bare[2] < -0.3 && bare[3] < -0.5, "{bare:?}");
    // A resistance in series that fits the last point brings all of them within a quarter.
    let fitted = errors(0.08);
    assert!(fitted.iter().all(|error| error.abs() < 0.25), "{fitted:?}");
}

#[test]
fn a_relay_pulls_and_drops_at_its_voltages() {
    // A relay for 5 V with 63 Ohm: 79.4 mA; it must close at 75 % of the voltage and open at 10 %, both within 10
    // and 5 ms. Its data sheet has no inductance and no curve, so 0.1 H is a guess.
    let mut run = bench(&format!(
        "parameters
           [I_pull, I_drop, t_close, t_open] = electronics.data_sheets.relay_coil({{5, 'V'}}, {{63, 'Ohm'}}, {{0.1, 'H'}}, {{3.75, 'V'}}, {{0.5, 'V'}}, {{10, 'ms'}}, {{5, 'ms'}});
         end
         components
           u = foundation.electrical.sources.controlled_voltage;
           way = foundation.signal.sources.time_table(t_table = {{[0, 0.1, 0.1001, 0.2, 0.2001, 0.3, 0.3001, 0.4, 0.4001, 0.5], 's'}}, y_table = {{[3.7, 3.7, 3.8, 3.8, 5, 5, 0.55, 0.55, 0.45, 0.45], 'V'}});
           k = electronics.protection.relay(R = {{63, 'Ohm'}}, I_pull = I_pull, I_drop = I_drop, t_close = t_close, t_open = t_open);
           {}
           r = foundation.electrical.elements.resistor(R = {{10, 'Ohm'}});
         end
         connections
           connect(way.y, u.vT); connect(u.p, k.p); connect(s.p, k.c); connect(k.no, r.p);
           connect(u.n, k.n, s.n, r.n, *);
         end",
        supply(12.0)
    ));
    for (time, closed) in [(0.09, 0.0), (0.19, 1.0), (0.29, 1.0), (0.39, 1.0), (0.49, 0.0)] {
        run.to(time).is("k.pulled", closed, 0.0);
        if time > 0.2 && time < 0.3 {
            run.is("k.i", 0.0794, 1e-4);
        }
    }
}

/// The voltage and the current of a diode with light on it and a resistor across it.
fn lit(diode: &str, ohms: f64) -> [f64; 2] {
    let mut run = bench(&format!(
        "components
           light = foundation.signal.sources.constant(c = {{10, 'W/m^2'}});
           d = electronics.sensors.photodiode({diode});
           r = foundation.electrical.elements.resistor(R = {{{ohms}, 'Ohm'}});
         end
         connections
           connect(d.p, r.p); connect(d.n, r.n, *); connect(light.y, d.E);
         end"
    ));
    run.to(0.05);
    [run.value("d.v"), -run.value("d.i")]
}

#[test]
fn a_photodiode_is_close_to_one_of_its_size() {
    // A silicon diode of 7.5 mm^2 at 10 W/m^2 and 950 nm: 47 uA in a short circuit, 350 mV without a
    // load, and 2 nA in the dark.
    let current = lit("", 1.0)[1] / 47e-6 - 1.0;
    assert!(current > -0.06 && current < 0.0, "{current}");
    let volts = lit("", 1e9)[0] / 0.35 - 1.0;
    assert!(volts > -0.15 && volts < -0.1, "{volts}");
    // An emission coefficient of 1.35 and 0.627 A/W meet both.
    let diode = "S = {0.627, 'A/W'}, n_e = 1.35";
    assert!((lit(diode, 1.0)[1] / 47e-6 - 1.0).abs() < 0.01);
    assert!((lit(diode, 1e9)[0] / 0.35 - 1.0).abs() < 0.01);
}
