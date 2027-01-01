//! Sensors against points that manufacturers publish, in the same way as in `published.rs`. Each
//! test says which numbers give the parameters and which ones are compared.

use std::f64::consts::{PI, SQRT_2};

use crate::{Bench, bench, quick};

/// How far a value lies from a published one, relative to this.
fn off(actual: f64, published: f64) -> f64 {
    actual / published - 1.0
}

/// The moment from `start` on at which a run first meets a condition, looked for in `steps`
/// steps up to `end`.
fn first(
    run: &mut Bench,
    (start, end, steps): (f64, f64, u32),
    met: impl Fn(&Bench) -> bool,
) -> f64 {
    for step in 1..=steps {
        let time = start + (end - start) * f64::from(step) / f64::from(steps);
        if met(run.to(time)) {
            return time - start;
        }
    }
    panic!("nothing happened until {end} s");
}

/// A cell of cadmium sulfide with 9 kOhm at 10 lx, 400 Ohm at 1000 lx and 1000 kOhm in the dark. From
/// the dark it reaches 1.1 times its resistance at 10 lx in 18 ms, and ten times this resistance
/// 120 ms after the light is gone. These six numbers give all parameters.
fn cell(light: &str) -> Bench {
    let (dark, bright): (f64, f64) = (1e-6, 1.0 / 9e3 + 1e-6);
    let rise = 18.0 / f64::ln((bright - dark) / (bright - 1.0 / 9.9e3));
    let fall = 120.0 / f64::ln((bright - dark) / (1.0 / 90e3 - dark));
    let gamma = f64::log10(9e3 / 400.0) / 2.0;
    bench(&format!(
        "components
           light = foundation.signal.sources.{light};
           s = foundation.electrical.sources.dc_voltage(v0 = {{1, 'V'}});
           r = electronics.sensors.light_dependent_resistor(R_10 = {{9, 'kOhm'}}, gamma = {gamma}, t_light = {{{rise}, 'ms'}}, t_dark = {{{fall}, 'ms'}});
         end
         connections
           connect(s.p, r.p); connect(s.n, r.n, *); connect(light.y, r.E);
         end"
    ))
}

#[test]
fn a_light_dependent_resistor_is_a_straight_line_only_in_bright_light() {
    // Five points of the published curve, which has foot-candles of 10.764 lx, read to about 5 %.
    let curve = [(0.01, 270e3), (0.1, 50e3), (1.0, 9.8e3), (10.0, 1.7e3), (100.0, 340.0)];
    let errors = curve.map(|(candles, ohms)| {
        let mut run = cell(&format!("constant(c = {{{}, 'lx'}})", 10.764 * candles));
        off(1.0 / run.to(2.0).value("r.i"), ohms)
    });
    assert!(errors[2..].iter().all(|error| error.abs() < 0.15), "{errors:?}");
    // In weak light the line from the two points is too low, and R_dark beside it lowers it more.
    assert!(errors[1] > -0.27 && errors[1] < -0.17, "{errors:?}");
    assert!(errors[0] > -0.45 && errors[0] < -0.35, "{errors:?}");
}

#[test]
fn a_light_dependent_resistor_has_the_same_times_in_all_light() {
    let times = |lux: f64, ohms: f64| {
        let mut run = cell(&format!(
            "pulse_train(high = {{{lux}, 'lx'}}, t_width = {{1, 's'}}, t_period = {{10, 's'}})"
        ));
        let rise = first(&mut run, (0.0, 0.1, 2000), |run| run.value("r.i") > 1.0 / (1.1 * ohms));
        let fall = first(&mut run, (1.0, 1.5, 2000), |run| run.value("r.i") < 0.1 / ohms);
        [rise, fall]
    };
    // At 10 lx the numbers that gave the parameters come back.
    let [rise, fall] = times(10.0, 9e3);
    assert!(off(rise, 18e-3).abs() < 0.03 && off(fall, 120e-3).abs() < 0.03, "{rise} {fall}");
    // A real cell is faster in more light: 2.8 ms and 48 ms at 1000 lx. The part is not.
    let [rise, fall] = times(1000.0, 400.0);
    assert!(rise / 2.8e-3 > 5.5 && rise / 2.8e-3 < 7.0, "{rise}");
    assert!(fall / 48e-3 > 2.2 && fall / 48e-3 < 2.6, "{fall}");
}

/// Whether the output of a Hall switch still follows a strong field that alternates.
fn follows(hertz: f64, microseconds: f64) -> bool {
    let mut run = quick(&format!(
        "components
           field = foundation.signal.sources.sine(amp = {{50, 'mT'}}, frequency = {{{hertz}, 'Hz'}});
           h = electronics.sensors.hall_switch(B_on = {{6.9, 'mT'}}, B_off = {{3.2, 'mT'}}, t_delay = {{{microseconds}, 'us'}});
           r = foundation.electrical.elements.resistor;
           g = foundation.electrical.elements.reference;
         end
         connections
           connect(field.y, h.B); connect(r.p, r.n, g.V);
         end"
    ));
    let shown: Vec<f64> =
        (1..=400_u32).map(|step| run.to(f64::from(step) / 40.0 / hertz).value("h.y")).collect();
    let changes = shown.windows(2).filter(|pair| (pair[0] - pair[1]).abs() > 0.5).count();
    // Ten periods have two changes each, of which the last may still be on its way.
    assert!(!(2..18).contains(&changes), "{changes} changes at {hertz} Hz");
    changes >= 18
}

#[test]
fn a_hall_switch_follows_fields_up_to_its_published_bandwidth() {
    // A switch with 6.9 and 3.2 mT and a delay of 13 us, at most 25 us. Its bandwidth is given
    // separately: 30 kHz, at least 20 kHz. The part loses what is shorter than the delay, and a field
    // of 50 mT counts as strong for 46.8 % of its period. So the limits are 36 kHz, 20 % more, and
    // 18.7 kHz, 6 % less. A stronger field brings them closer to half of the inverse delay.
    for (limit, delay) in [(36.0e3, 13.0), (18.7e3, 25.0)] {
        assert!(follows(0.99 * limit, delay), "{limit}");
        assert!(!follows(1.01 * limit, delay), "{limit}");
    }
}

/// An amplifier with a gain of 200 and 400 kHz at 5 V, whose input jumps from nothing to some
/// millivolts.
fn amplifier(millivolts: f64, zero: f64) -> Bench {
    bench(&format!(
        "components
           s = foundation.electrical.sources.dc_current(i0 = {{{millivolts}, 'A'}});
           m = electronics.sensors.current_shunt(R = {{1, 'mOhm'}}, gain = 200, V_zero = {{{zero}, 'V'}}, V_supply = {{5, 'V'}}, bandwidth = {{400, 'kHz'}});
         end
         connections
           connect(s.n, m.p); connect(s.p, m.n, *);
         end"
    ))
}

#[test]
fn a_shunt_amplifier_settles_sooner_than_a_real_one() {
    // A step of 10 mV makes 2 V. Published are 9.8 us until 0.5 % are left, and at most 2 V/us.
    let mut run = amplifier(10.0, 0.0);
    let slope = run.to(1e-8).value("m.y") / 1e-8;
    assert!(slope / 2e6 > 2.3 && slope / 2e6 < 2.6, "{slope}");
    let time = first(&mut run, (0.0, 10e-6, 1000), |run| (run.value("m.y") - 2.0).abs() < 0.01);
    let error = off(time, 9.8e-6);
    assert!(error > -0.82 && error < -0.75, "{error}");
    // The output comes up to 50 mV to the supply and to 1 mV to the ground; the part reaches both.
    let high = amplifier(20.0, 2.5).to(1e-4).value("m.y");
    assert!((high - 4.95 - 0.05).abs() < 1e-6, "{high}");
    let low = amplifier(-20.0, 2.5).to(1e-4).value("m.y");
    assert!(low.abs() < 1e-6, "{low}");
}

#[test]
fn a_bridge_with_one_gauge_reads_what_its_maker_calculates() {
    // With a gauge factor of 2, strains that an instrument without correction shows as 15000, -15000
    // and -12500 millionths, and rules of thumb of 0.1, 1 and 10 % for the error.
    let shown = |strain: f64| {
        let mut run = bench(&format!(
            "components
               s = foundation.electrical.sources.dc_voltage(v0 = {{1, 'V'}});
               bent = foundation.signal.sources.constant(c = {strain});
               m = electronics.sensors.strain_gauge_bridge(active = 1);
               v = foundation.electrical.elements.resistor(R = {{1e6, 'MOhm'}});
             end
             connections
               connect(s.p, m.p); connect(s.n, m.n, *); connect(bent.y, m.strain);
               connect(m.a, v.p); connect(m.b, v.n);
             end"
        ));
        2.0 * run.to(1e-3).value("v.v")
    };
    for (strain, published) in
        [(15_228e-6, 15_000e-6), (-14_778e-6, -15_000e-6), (-12_346e-6, -12_500e-6)]
    {
        let error = off(shown(strain), published);
        assert!(error.abs() < 1e-4, "{strain}: {error}");
    }
    for (strain, published) in [(1e-3, 0.001), (1e-2, 0.01), (1e-1, 0.1)] {
        let missing = -off(shown(strain), strain);
        assert!(off(missing, published).abs() < 0.1, "{strain}: {missing}");
    }
}

#[test]
fn a_load_cell_has_one_resistance_where_a_real_one_has_two() {
    // A cell for 10 kg with 2 mV/V and 350 Ohm between its outputs. Between the wires of its supply
    // there are 413 Ohm, because of resistors in series that the part does not have.
    let mut run = bench(
        "components
           s = foundation.electrical.sources.dc_voltage(v0 = {10, 'V'});
           load = foundation.mechanical.sources.constant_force(f0 = {98.07, 'N'});
           m = electronics.sensors.load_cell(F_rated = {98.07, 'N'}, sensitivity = 0.002, R_0 = {350, 'Ohm'}, damping = {500, 'N*s/m'});
           v = foundation.electrical.elements.resistor(R = {350, 'Ohm'});
         end
         connections
           connect(s.p, m.p); connect(s.n, m.n, *); connect(load.R, m.R); connect(load.C, m.C, *);
           connect(m.a, v.p); connect(m.b, v.n);
         end",
    );
    run.to(0.1);
    // A load of 350 Ohm takes half of the 20 mV, so this is the resistance between the outputs.
    assert!((run.value("v.v").abs() - 0.01).abs() < 1e-5, "{}", run.value("v.v"));
    let ohms = 10.0 / (run.value("m.i_1") + run.value("m.i_3"));
    let error = off(ohms, 413.0);
    assert!(error > -0.16 && error < -0.14, "{error}");
}

/// How much more an accelerometer shows of a vibration than of a constant acceleration. It has
/// 21 kHz and a resonance of 11.3 dB, which needs a damping of 0.137.
fn gain(hertz: f64) -> f64 {
    let mut run = bench(&format!(
        "components
           m = foundation.mechanical.translational.mass(mass = {{1, 'kg'}});
           wave = foundation.signal.sources.sine(amp = {{10, 'N'}}, frequency = {{{hertz}, 'Hz'}});
           f = foundation.mechanical.sources.force;
           s = electronics.sensors.accelerometer(f_n = {{21, 'kHz'}}, damping = 0.137, most = {{490, 'm/s^2'}}, T = {{1, 's'}}, noise = {{0, 'm/s^2'}});
         end
         connections
           connect(wave.y, f.S); connect(f.R, m.M, s.V); connect(f.C, *);
         end"
    ));
    // After whole periods and more than a millisecond, 18 time constants, the start has faded.
    let start = (1e-3 * hertz).ceil() / hertz;
    let (mut sine, mut cosine) = (0.0, 0.0);
    for step in 0..40_u32 {
        let angle = 2.0 * PI * f64::from(step) / 40.0;
        let value = run.to(start + angle / (2.0 * PI * hertz)).value("s.mass.q");
        sine += value * angle.sin() / 20.0;
        cosine += value * angle.cos() / 20.0;
    }
    f64::hypot(sine, cosine) / 10.0
}

#[test]
fn an_accelerometer_rises_towards_its_resonance_as_published() {
    let decibels = |hertz: f64| 20.0 * gain(hertz).log10();
    // The height of the resonance gave the damping.
    assert!((decibels(21e3) - 11.3).abs() < 0.1, "{}", decibels(21e3));
    // Published limits that gave nothing: 5 % more at 4.7 kHz, and 3 dB more at 11 kHz.
    let five = gain(4.7e3) - 1.0;
    assert!((five - 0.05).abs() < 0.003, "{five}");
    let three = decibels(11e3);
    assert!(three > 2.5 && three < 2.75, "{three}");
    // Two points of the published curve, read to about 0.3 dB.
    for (hertz, published) in [(10e3, 2.3), (35e3, -6.2)] {
        let error = decibels(hertz) - published;
        assert!(error.abs() < 1.1, "{hertz} Hz: {error} dB");
    }
}

/// A gyroscope on a shaft whose speed follows a source.
fn gyroscope(speed: &str, part: &str) -> Bench {
    quick(&format!(
        "components
           way = foundation.signal.sources.{speed};
           drive = angular_velocity;
           s = electronics.sensors.gyroscope(offset = {{0, 'deg/s'}}, resolution = {{{}, 'deg/s'}}, {part});
         end
         connections
           connect(way.y, drive.S); connect(drive.R, s.R); connect(drive.C, s.C, *);
         end",
        1.0 / 131.0
    ))
}

#[test]
fn the_delay_of_a_gyroscope_fits_its_bandwidth_only_roughly() {
    // Bandwidths that can be selected in one chip, in Hz, its delays in ms, and the ratio of the delay
    // of the part to them. Behind a speed that grows evenly the part is late by sqrt(2)/(2 pi bandwidth).
    for (hertz, published, ratio) in [
        (188.0, 1.9, 0.63),
        (98.0, 2.8, 0.82),
        (42.0, 4.8, 1.12),
        (20.0, 8.3, 1.36),
        (10.0, 13.4, 1.68),
        (5.0, 18.6, 2.42),
    ] {
        let mut run = gyroscope(
            "time_table(t_table = {[0, 1], 's'}, y_table = {[0, 1], 'rad/s'})",
            &format!("bandwidth = {{{hertz}, 'Hz'}}, T = {{1, 's'}}, noise = {{0, 'deg/s'}}"),
        );
        let late = 0.9 - run.to(0.9).value("s.delay_part.y");
        assert!((late - SQRT_2 / (2.0 * PI * hertz)).abs() < 1e-5, "{hertz} Hz: {late}");
        assert!((late / (1e-3 * published) - ratio).abs() < 0.01, "{hertz} Hz: {late}");
    }
}

#[test]
fn the_noise_of_a_gyroscope_has_the_published_density_only_for_one_time() {
    // The same chip has 0.05 deg/s of noise at 98 Hz, which gives the parameter, and a density of
    // 0.005 deg/s for the root of 1 Hz. The mean of white noise over a time t scatters by the density
    // divided by the root of 2 t.
    let density = |milliseconds: f64, each: u32| {
        let mut run = gyroscope(
            "constant(c = {0, 'rad/s'})",
            &format!(
                "bandwidth = {{98, 'Hz'}}, T = {{{milliseconds}, 'ms'}}, noise = {{0.05, 'deg/s'}}"
            ),
        );
        let time = 1e-3 * milliseconds;
        let means: Vec<f64> = (0..200_u32)
            .map(|block| {
                let readings = (0..each).map(|k| {
                    run.to((f64::from(block * each + k) + 0.5) * time).value("s.W").to_degrees()
                });
                readings.sum::<f64>() / f64::from(each)
            })
            .collect();
        let power = means.iter().map(|mean| mean * mean).sum::<f64>() / 200.0;
        f64::sqrt(2.0 * f64::from(each) * time * power)
    };
    // The estimate itself is good to 5 %. A reading each millisecond, as in the chip, spreads the
    // noise up to 500 Hz and leaves less than half of the density.
    let fast = off(density(1.0, 20), 0.005);
    assert!(fast > -0.65 && fast < -0.45, "{fast}");
    // The closed form is -55 %. With 4.6 ms, where it is -4 %, the readings reach
    // as far as the noise of a filter of second order, 1.11 times 98 Hz.
    let slow = off(density(4.6, 20), 0.005);
    assert!(slow.abs() < 0.2, "{slow}");
}

/// An ultrasonic sensor with published limits of 2 cm, 4 m and 3 mm in air of 20 degrees.
fn echo(metres: f64, assumed: f64) -> [f64; 2] {
    let mut run = quick(&format!(
        "components
           d = foundation.signal.sources.constant(c = {{{metres}, 'm'}});
           call = foundation.signal.sources.step(t_step = {{1, 'ms'}});
           s = electronics.sensors.ultrasonic_distance(T_assumed = {{{assumed}, 'K'}});
           r = foundation.electrical.elements.resistor;
           g = foundation.electrical.elements.reference;
         end
         connections
           connect(d.y, s.d); connect(call.y, s.trigger); connect(r.p, r.n, g.V);
         end"
    ));
    run.to(1e-3 + 1e-6).is("s.echo", 1.0, 0.0);
    let time = first(&mut run, (1e-3, 31e-3, 30_000), |run| run.value("s.echo") < 0.5);
    [time, run.value("s.distance")]
}

#[test]
fn an_echo_has_the_published_length_for_each_centimetre_and_inch() {
    // 58 us for each centimetre, 148 us for each inch.
    for metres in [0.1, 0.5, 1.0, 3.9] {
        let [time, _] = echo(metres, 293.15);
        let (centimetre, inch) = (off(time, 58e-4 * metres), off(time, 148e-6 / 0.0254 * metres));
        assert!(centimetre > 0.002 && centimetre < 0.007, "{metres} m: {centimetre}");
        assert!(inch.abs() < 0.003, "{metres} m: {inch}");
    }
    // The sheet also reckons with 340 m/s, the speed at 14.5 degrees. At 20 degrees this makes 1 m
    // too short by 9 mm, three times the published error of 3 mm.
    let assumed = 273.15 * f64::powi(340.0 / 331.3, 2);
    let [_, distance] = echo(1.0, assumed);
    assert!((distance - 0.990).abs() < 1e-9, "{distance}");
}
