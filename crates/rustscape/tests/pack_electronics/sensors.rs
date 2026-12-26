//! Sensors with their limits.

use std::f64::consts::PI;

use crate::{bench, near, quick};

/// A shaft that turns at a constant speed.
fn turning(w: f64, parts: &str, wires: &str) -> String {
    format!(
        "components
           drive = constant_angular_velocity(w0 = {{{w}, 'rad/s'}});
           {parts}
         end
         connections
           connect(drive.C, *);
           {wires}
         end"
    )
}

const ENCODER: &str =
    "connect(drive.R, e.R); connect(e.C, *); connect(e.a, d.a); connect(e.b, d.b);";

#[test]
fn an_encoder_gives_four_edges_for_each_line_and_the_direction() {
    for way in [1.0, -1.0] {
        let parts = "e = electronics.sensors.quadrature_encoder;
             d = electronics.sensors.quadrature_decoder(T = {10, 'ms'});";
        let mut bench = quick(&turning(way * 2.0 * PI, parts, ENCODER));
        bench.to(1e-4).is("e.z", 1.0, 0.0);
        // The first edge comes after half a step, and then one with every step.
        for time in [0.1034, 0.25031, 0.5, 0.7777, 1.0] {
            let steps = (400.0 * time + 0.5_f64).floor();
            bench.to(time).is("d.count", way * steps, 0.0);
            bench.is("d.angle", way * steps * 2.0 * PI / 400.0, 1e-12);
            // Four edges in every period of 10 ms.
            bench.is("d.speed", way * 2.0 * PI, 1e-9);
            let at_mark = f64::from(u8::from(time > 0.999));
            bench.is("e.z", at_mark, 0.0);
        }
        bench.is("d.missed", 0.0, 0.0);
    }
}

#[test]
fn a_counter_begins_at_zero_wherever_the_shaft_stands() {
    for way in [1.0, -1.0] {
        for start in [0.004, 0.008, 0.02, 0.028, -0.0157, -0.1] {
            let parts = format!(
                "e = electronics.sensors.quadrature_encoder(phi.value = {{{start}, 'rad'}});
                 d = electronics.sensors.quadrature_decoder;"
            );
            let mut bench = quick(&turning(way * 2.0 * PI, &parts, ENCODER));
            bench.to(1e-9).is("d.count", 0.0, 0.0);
            bench.to(1.0 - 1e-6).is("d.count", way * 400.0, 0.0).is("d.missed", 0.0, 0.0);
        }
    }
}

#[test]
fn a_slow_counter_misses_edges() {
    // Edges come every 2.5 ms, but the filter wants 3 ms.
    let parts = "e = electronics.sensors.quadrature_encoder;
         d = electronics.sensors.quadrature_decoder(t_least = {3, 'ms'});";
    let mut bench = quick(&turning(2.0 * PI, parts, ENCODER));
    bench.to(0.1).is("d.count", 1.0, 0.0).is("d.missed", 39.0, 0.0);
}

#[test]
fn a_hall_switch_has_a_gap_and_a_delay() {
    // From 0 to 10 mT in 1 ms, and from there to -10 mT in 2 ms.
    for (part, off) in [("", 1.7e-3), ("B_off = {-3, 'mT'}", 2.3e-3)] {
        let mut bench = quick(&format!(
            "components
               field = foundation.signal.sources.time_table(t_table = {{[0, 1, 3], 'ms'}}, y_table = {{[0, 10, -10], 'mT'}});
               h = electronics.sensors.hall_switch({part});
               r = foundation.electrical.elements.resistor;
               g = foundation.electrical.elements.reference;
             end
             connections
               connect(field.y, h.B); connect(r.p, r.n, g.V);
             end"
        ));
        let (up, down) = (0.5e-3 + 3e-6, off + 3e-6);
        for (time, wanted) in
            [(up - 1e-7, 0.0), (up + 1e-7, 1.0), (down - 1e-7, 1.0), (down + 1e-7, 0.0)]
        {
            bench.to(time).is("h.y", wanted, 0.0);
        }
    }
}

#[test]
fn a_shunt_amplifies_follows_and_ends_at_its_supply() {
    for (amperes, end) in [(1.0, 2.65), (-1.2, 0.45), (3.0, 3.3), (-3.0, 0.0)] {
        let mut bench = bench(&format!(
            "components
               s = foundation.electrical.sources.dc_current(i0 = {{{amperes}, 'A'}});
               m = electronics.sensors.current_shunt;
             end
             connections
               connect(s.n, m.p); connect(s.p, m.n, *);
             end"
        ));
        // 50 mOhm and a gain of 20 make 1 V of an ampere, with the time constant 1/(2 pi 100 kHz).
        let time = 0.4e-6;
        let early = 1.65 + amperes * (1.0 - f64::exp(-2.0 * PI * 1e5 * time));
        bench.to(time).is("m.y", early, 1e-6);
        bench.to(1e-4).is("m.y", end, 1e-6).is("m.v", 0.05 * amperes, 1e-12);
        bench.audit(&["s"]);
    }
}

#[test]
fn a_thermistor_follows_its_curve_and_warms_itself() {
    let around = |volts: f64| {
        format!(
            "components
               s = foundation.electrical.sources.dc_voltage(v0 = {{{volts}, 'V'}});
               m = electronics.sensors.thermistor;
               warm = foundation.thermal.sources.constant_temperature(T0 = {{323.15, 'K'}});
             end
             connections
               connect(s.p, m.p); connect(s.n, m.n, *); connect(warm.B, m.H); connect(warm.A, *);
             end"
        )
    };
    let ohms = |kelvins: f64| 1e4 * f64::exp(3950.0 * (1.0 / kelvins - 1.0 / 298.15));
    // Almost no current: 25 K are followed with the time constant 10 s.
    let mut cool = bench(&around(1e-3));
    cool.to(10.0).is("m.T", 323.15 - 25.0 * f64::exp(-1.0), 1e-5);
    cool.to(300.0).is("m.R", ohms(323.15), 1e-2);
    // 5 V: the power leaves through 2 mW/K. The balance is found by halving.
    let (mut low, mut high) = (323.15, 340.0);
    for _ in 0..60 {
        let middle = f64::midpoint(low, high);
        if 25.0 / ohms(middle) > 2e-3 * (middle - 323.15) {
            low = middle;
        } else {
            high = middle;
        }
    }
    assert!(low > 326.0, "{low}");
    let mut hot = bench(&around(5.0));
    hot.to(600.0).is("m.T", low, 1e-5).is("m.i", 5.0 / ohms(low), 1e-9);
    // The room first warms the cold body, with less than 2 mW/K * 25 K * 10 s = 0.5 J.
    // This heat comes from the reference, whose account has the name of the model.
    let report = hot.audit(&["s", "bench"]);
    let gained = report.account("bench").unwrap().gained;
    assert!(gained > 0.3 && gained < 0.5, "{report}");
}

/// A photodiode with 5 V against it, a resistor of 10 kOhm and light.
#[test]
fn a_photodiode_turns_light_into_current() {
    let mut run = bench(
        "components
           s = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
           r = foundation.electrical.elements.resistor(R = {10, 'kOhm'});
           light = foundation.signal.sources.step(after = {10, 'W/m^2'}, t_step = {100, 'us'});
           d = electronics.sensors.photodiode;
         end
         connections
           connect(s.p, r.p); connect(r.n, d.n); connect(d.p, s.n, *); connect(light.y, d.E);
         end",
    );
    // In the dark: 2 nA, and 5 V at 1 GOhm.
    run.to(99e-6).is("r.i", 7e-9, 1e-12);
    // 0.6 A/W times 75 uW, with the time constant 10 kOhm times 70 pF.
    run.to(100.7e-6).is("r.i", 7e-9 + 45e-6 * (1.0 - f64::exp(-1.0)), 2e-9);
    run.to(200e-6).is("r.i", 45.007e-6, 1e-9);
    run.audit(&["s", "d"]);
}

#[test]
fn a_photodiode_without_load_shows_the_voltage_of_a_solar_cell() {
    let mut run = bench(
        "components
           light = foundation.signal.sources.constant(c = {10, 'W/m^2'});
           d = electronics.sensors.photodiode;
           r = foundation.electrical.elements.resistor(R = {1e6, 'MOhm'});
         end
         connections
           connect(d.p, r.p); connect(d.n, r.n, *); connect(light.y, d.E);
         end",
    );
    // n_e k T/q log(1 + 45 uA/2 nA) with k T/q = 25.6926 mV at 298.15 K.
    run.to(0.01).is("d.v", 1.2 * 0.025_692_6 * f64::ln(22_501.0), 2e-6);
}

#[test]
fn a_light_dependent_resistor_wakes_faster_than_it_falls_asleep() {
    let mut run = bench(
        "components
           light = foundation.signal.sources.pulse_train(high = {100, 'lx'}, t_width = {0.5, 's'}, t_period = {10, 's'});
           s = foundation.electrical.sources.dc_voltage(v0 = {1, 'V'});
           r = electronics.sensors.light_dependent_resistor;
         end
         connections
           connect(s.p, r.p); connect(s.n, r.n, *); connect(light.y, r.E);
         end",
    );
    let bright = 1e-6 + 10_f64.powf(0.7) / 15e3;
    let climb = |time: f64| bright + (1e-6 - bright) * f64::exp(-time / 0.03);
    run.to(0.03).is("r.i", climb(0.03), 1e-9).to(0.5).is("r.i", climb(0.5), 1e-9);
    // Darkness counts as 1e-6 lx, which adds less than a thousandth of the 1 uA.
    run.to(0.56).is("r.i", 1e-6 + (bright - 1e-6) * f64::exp(-1.0), 2e-9);
    run.to(3.0).is("r.i", 1e-6, 1e-9);
    run.audit(&["s"]);
}

#[test]
fn a_strain_gauge_bridge_has_the_textbook_voltages() {
    // 0.1 is far beyond what metal can bear, and shows the curve of a single gauge.
    for strain in [1e-3, -2e-3, 0.1] {
        let x: f64 = 2.0 * strain;
        for (active, share) in [(4, x), (2, x / 2.0), (1, x / (4.0 + 2.0 * x))] {
            let mut run = bench(&format!(
                "components
                   s = foundation.electrical.sources.dc_voltage(v0 = {{5, 'V'}});
                   bent = foundation.signal.sources.constant(c = {strain});
                   m = electronics.sensors.strain_gauge_bridge(active = {active});
                   v = foundation.electrical.elements.resistor(R = {{1e6, 'MOhm'}});
                 end
                 connections
                   connect(s.p, m.p); connect(s.n, m.n, *); connect(bent.y, m.strain);
                   connect(m.a, v.p); connect(m.b, v.n);
                 end"
            ));
            run.to(1e-3).is("v.v", 5.0 * share, 1e-8);
            run.audit(&["s"]);
        }
    }
}

/// A mass of 1 kg that is pushed with 5 N, and an accelerometer on it.
fn pushed(sensor: &str, more: &str) -> String {
    format!(
        "components
           m = foundation.mechanical.translational.mass(mass = {{1, 'kg'}});
           f = foundation.mechanical.sources.constant_force(f0 = {{5, 'N'}});
           s = electronics.sensors.accelerometer({sensor});
           up = foundation.signal.sources.constant(c = {more});
         end
         connections
           connect(f.R, m.M, s.V); connect(f.C, *); connect(up.y, s.up);
         end"
    )
}

#[test]
fn an_accelerometer_answers_as_a_mass_on_a_spring() {
    let mut run = bench(&pushed("noise = {0, 'm/s^2'}, T = {10, 'ms'}", "0"));
    let omega = 2.0 * PI * 1000.0;
    let damped = omega * f64::sqrt(1.0 - 0.49);
    for step in 1..=10_u32 {
        let time = 1e-4 * f64::from(step);
        let fade = f64::exp(-0.7 * omega * time);
        let wave = f64::cos(damped * time) + 0.7 / f64::sqrt(0.51) * f64::sin(damped * time);
        // The sensor itself weighs 1 mg, a millionth of the load.
        run.to(time).is("s.mass.q", 5.0 * (1.0 - fade * wave), 2e-5);
    }
    // 5 m/s^2 are 8333.3 steps of 6e-4 m/s^2.
    run.to(0.025).is("s.A", 8333.0 * 6e-4, 1e-9);
    run.audit(&["f"]);
}

#[test]
fn an_accelerometer_feels_gravity_and_has_a_range() {
    let mut run = bench(&pushed("noise = {0, 'm/s^2'}", "1"));
    run.to(0.0105).is("s.A", 14.806_65, 3.1e-4);
    let mut run = bench(&pushed("noise = {0, 'm/s^2'}, most = {10, 'm/s^2'}", "1"));
    run.to(0.0105).is("s.A", 10.0, 0.0);
}

#[test]
fn a_gyroscope_passes_half_of_the_power_at_its_bandwidth() {
    let sections = "components
           wave = foundation.signal.sources.sine(amp = {2, 'rad/s'}, frequency = {100, 'Hz'});
           drive = angular_velocity;
           s = electronics.sensors.gyroscope(noise = {0, 'deg/s'});
         end
         connections
           connect(wave.y, drive.S); connect(drive.R, s.R); connect(drive.C, s.C, *);
         end";
    let mut run = bench(sections);
    // At this frequency the filter is late by a quarter of a period.
    for step in 0..8_u32 {
        let time = 0.1 + 1.3e-3 * f64::from(step);
        let wanted = -2.0 / f64::sqrt(2.0) * f64::cos(2.0 * PI * 100.0 * time);
        run.to(time).is("s.delay_part.y", wanted, 1e-6);
    }
    // A constant speed is shown with the offset, within half a step.
    let still = sections.replace(
        "sine(amp = {2, 'rad/s'}, frequency = {100, 'Hz'})",
        "constant(c = {90, 'deg/s'})",
    );
    let step = 0.0076 * PI / 180.0;
    bench(&still).to(0.05).is("s.W", 90.5 * PI / 180.0, step / 2.0 + 1e-9);
    let fast = still.replace("{90, 'deg/s'}", "{-400, 'deg/s'}");
    bench(&fast).to(0.05).is("s.W", -250.0 * PI / 180.0, 1e-12);
}

/// Readings of the constant 2 with noise.
fn readings(seed: u32) -> Vec<f64> {
    let mut run = quick(&format!(
        "components
           c = foundation.signal.sources.constant(c = {{2, 'V'}});
           s = electronics.sensors.readout(T = {{1, 'ms'}}, resolution = {{1, 'uV'}}, lowest = {{0, 'V'}}, highest = {{5, 'V'}}, noise = {{0.1, 'V'}}, offset = {{0.5, 'V'}}, seed = {seed});
           r = foundation.electrical.elements.resistor;
           g = foundation.electrical.elements.reference;
         end
         connections
           connect(c.y, s.u); connect(r.p, r.n, g.V);
         end"
    ));
    (0..4000_u32).map(|k| run.to((f64::from(k) + 0.5) * 1e-3).value("s.y")).collect()
}

#[test]
fn noise_has_its_mean_and_spread_and_follows_from_the_seed() {
    let values = readings(7);
    let count = 4000.0;
    let mean = values.iter().sum::<f64>() / count;
    let spread = f64::sqrt(values.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / count);
    // Four standard deviations of the estimates.
    assert!((mean - 2.5).abs() < 4.0 * 0.1 / f64::sqrt(count), "{mean}");
    assert!((spread - 0.1).abs() < 4.0 * 0.1 / f64::sqrt(2.0 * count), "{spread}");
    // For a normal distribution, 68.27 % lie within one standard deviation.
    let inside = values.iter().filter(|x| (**x - 2.5).abs() < 0.1).count();
    assert!((2613..=2849).contains(&inside), "{inside}");
    assert_eq!(values, readings(7));
    assert_ne!(values, readings(8));
}

/// An ultrasonic sensor that is triggered after 1 ms, 1 m from the wall at first.
fn sonar(part: &str, distance: &str) -> String {
    format!(
        "components
           d = {distance};
           call = foundation.signal.sources.step(t_step = {{1, 'ms'}});
           s = electronics.sensors.ultrasonic_distance({part});
           r = foundation.electrical.elements.resistor;
           g = foundation.electrical.elements.reference;
         end
         connections
           connect(d.y, s.d); connect(call.y, s.trigger); connect(r.p, r.n, g.V);
         end"
    )
}

#[test]
fn an_echo_takes_the_time_of_the_way_there_and_back() {
    let still = "foundation.signal.sources.constant(c = {1, 'm'})";
    let sound = |kelvins: f64| 331.3 * f64::sqrt(kelvins / 273.15);
    // At 40 degrees the sensor, which reckons with 20, finds the wall too close.
    for (part, kelvins) in [("", 293.15), ("T_air = {313.15, 'K'}", 313.15)] {
        let mut run = quick(&sonar(part, still));
        let end = 1e-3 + 2.0 / sound(kelvins);
        run.to(end - 1e-6).is("s.echo", 1.0, 0.0).is("s.distance", 4.0, 0.0);
        let metres = sound(293.15) / sound(kelvins);
        let wanted = (metres / 3e-3).round() * 3e-3;
        run.to(end + 1e-6).is("s.echo", 0.0, 0.0).is("s.distance", wanted, 1e-12);
    }
    // A wall that comes with 30 m/s and is 0.97 m away when the sound starts.
    let mut run = quick(&sonar(
        "",
        "foundation.signal.sources.time_table(t_table = {[0, 30], 'ms'}, y_table = {[1, 0.1], 'm'})",
    ));
    let end = 1e-3 + 2.0 * 0.97 / (sound(293.15) + 30.0);
    run.to(end - 1e-6).is("s.echo", 1.0, 0.0);
    run.to(end + 1e-6).is("s.echo", 0.0, 0.0);
}

#[test]
fn a_wall_that_is_too_far_or_too_close_is_noticed() {
    let mut run = quick(&sonar("", "foundation.signal.sources.constant(c = {5, 'm'})"));
    run.to(0.02).is("s.lost", 0.0, 0.0);
    run.to(0.03).is("s.lost", 1.0, 0.0).is("s.distance", 4.0, 0.0).is("s.echo", 0.0, 0.0);
    let mut run = quick(&sonar("", "foundation.signal.sources.constant(c = {5, 'mm'})"));
    run.to(0.01).is("s.lost", 0.0, 0.0).is("s.distance", 0.02, 0.0);
    near(run.value("s.distance"), 0.02, 0.0);
}
