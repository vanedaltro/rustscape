//! Tests of `propulsion.motors`.

use std::f64::consts::PI;

use rustscape::solver::Settings;

use crate::PACKS;
use crate::bench::{Bench, refuses};
use crate::steps::Steps;

/// The data sheet of most tests: 900 rpm/V, 0.1 Ohm, 0.6 A at 10 V, 18 A, 14 poles, 60 g.
const SHEET: &str = "{900, 'rpm/V'}, {0.1, 'Ohm'}, {10, 'V'}, {0.6, 'A'}, {18, 'A'}, 14, {60, 'g'}";
/// A larger motor, whose current without load is given at two voltages.
const LARGE: &str =
    "{400, 'rpm/V'}, {60, 'mOhm'}, {[12, 24], 'V'}, {[0.9, 1.3], 'A'}, {40, 'A'}, 24, {220, 'g'}";
const K_V: f64 = 900.0 * PI / 30.0;
const R_LINE: f64 = 0.1;
const PAIRS: f64 = 7.0;
/// Inductance of a winding, from the time constant that the filler assumes.
const L_S: f64 = R_LINE / 2.0 * 0.25e-3;
const ALPHA: f64 = 3.93e-3;
const COLD: f64 = 293.15;
const AIR: f64 = 298.15;
const V_DIODE: f64 = 0.8;

/// The parameters of a motor from a data sheet, and a motor `m` with them in air of 25 degC.
fn motor(sheet: &str, options: &str) -> String {
    format!(
        "parameters(Access = protected)
           [pole_pairs, R_s, L_s, K, t_hysteresis, k_eddy, t_bearing, J, C_winding, C_case, R_winding, R_case] = ...
             propulsion.motors.data_sheet({sheet});
         end
         components
           m = propulsion.motors.brushless(pole_pairs = pole_pairs, R_s = R_s, K = K, t_hysteresis = t_hysteresis, ...
             k_eddy = k_eddy, t_bearing = t_bearing, J = J, C_winding = C_winding, C_case = C_case, ...
             R_winding = R_winding, R_case = R_case, {options});
           air = foundation.thermal.sources.constant_temperature(T0 = {{{AIR}, 'K'}});
         end
         connections
           connect(m.C, *); connect(m.H, air.B); connect(air.A, *);
         end
         variables
           charge = {{value = {{0, 'A*s'}}, priority = priority.high}};
           drive = {{value = {{0, 'A*s'}}, priority = priority.high}};
         end
         equations
           der(drive) == m.current;
         end\n"
    )
}

/// An ideal supply `s` of `volts`, and a bridge that is fully on and has nearly no resistance. Averages of the motor
/// need a bridge that knows its numbers and the change of its windings.
fn fed(model: &str, sheet: &str, volts: f64) -> String {
    let bridge = if model == "turns" {
        let numbers: Vec<&str> = sheet.split(", {").collect();
        format!(
            "propulsion.controllers.averaged_bridge(R_on = {{0.001, 'mOhm'}}, V_diode = {{{V_DIODE}, 'V'}}, \
             pole_pairs = pole_pairs, L_line = 2 * L_s, K_v = {}, R_line = {{{})",
            numbers[0], numbers[1]
        )
    } else {
        format!(
            "electronics.drivers.six_step_bridge(R_on = {{0.001, 'mOhm'}}, R_diode = {{3, 'mOhm'}}, \
             V_diode = {{{V_DIODE}, 'V'}})"
        )
    };
    format!(
        "components
           s = foundation.electrical.sources.dc_voltage(v0 = {{{volts}, 'V'}});
           on = foundation.signal.sources.constant(c = 1);
           d = {bridge};
         end
         connections
           connect(s.p, d.p); connect(s.n, d.n, *);
           connect(on.y, d.u); connect(m.h, d.h); connect(d.a, m.s);
         end
         equations
           der(charge) == -s.i;
         end\n"
    )
}

fn held(w: f64) -> String {
    format!(
        "components
           shaft = constant_angular_velocity(w0 = {{{w}, 'rad/s'}});
         end
         connections
           connect(m.R, shaft.R); connect(shaft.C, *);
         end\n"
    )
}

/// A load that brakes with a constant torque.
fn braked(torque: f64) -> String {
    format!(
        "components
           load = constant_torque(t0 = {{-{torque}, 'N*m'}});
         end
         connections
           connect(m.R, load.R); connect(load.C, *);
         end\n"
    )
}

fn quick(sections: &str) -> Bench {
    let how =
        Settings { relative_tolerance: 1e-7, absolute_tolerance: 1e-9, ..Settings::default() };
    Bench::with(PACKS, sections, how, &[])
}

#[track_caller]
fn near(actual: f64, expected: f64, share: f64) {
    let error = actual / expected - 1.0;
    println!("{actual} for {expected}: {error:.2e}");
    assert!(error.abs() <= share, "{actual} instead of {expected}");
}

/// Mean of the integrals `names` between two times.
fn means<const N: usize>(bench: &mut Bench, names: [&str; N], from: f64, to: f64) -> [f64; N] {
    bench.to(from);
    let before = names.map(|name| bench.value(name));
    bench.to(to);
    let mut means = names.map(|name| bench.value(name));
    for (mean, before) in means.iter_mut().zip(before) {
        *mean = (*mean - before) / (to - from);
    }
    means
}

/// What iron and bearings take, and the constant of the voltage of two windings, from the numbers of the sheet.
struct Drag {
    flux: f64,
    constant: f64,
    line: f64,
}

/// The sheet says the speed and the current of the supply without load at 10 V. The constant of the voltage follows from
/// both: with it, the three windings turn at this speed when they take this current.
fn drag() -> Drag {
    let w = K_V * 10.0;
    let at =
        |flux: f64| Steps { l: L_S, r: R_LINE / 2.0, w, pairs: PAIRS, e: flux * w }.at(10.0, 10.0);
    let flux = root(0.9 * 10.0 / w, 10.0 / w, |flux| at(flux).supply - 0.6);
    let torque = flux * at(flux).torque;
    Drag { flux, constant: torque / 2.0, line: torque / 2.0 / w }
}

/// Root of a falling function.
fn root(mut low: f64, mut high: f64, f: impl Fn(f64) -> f64) -> f64 {
    for _ in 0..40 {
        let middle = f64::midpoint(low, high);
        if f(middle) > 0.0 { low = middle } else { high = middle }
    }
    low
}

/// Speed and current of the supply at a voltage and a torque at the shaft, with the resistance `r` between two terminals.
fn point(volts: f64, load: f64, r: f64, l: f64) -> (f64, f64) {
    let Drag { flux, constant, line } = drag();
    let at = |w: f64| Steps { l, r: r / 2.0, w, pairs: PAIRS, e: flux * w }.at(volts, volts);
    let w = root(300.0, volts / flux, |w| at(w).torque * flux - load - constant - line * w);
    (w, at(w).supply)
}

#[test]
fn without_load_the_motor_has_speed_and_current_of_the_sheet() {
    let cases =
        [(SHEET, vec![(10.0, 900.0, 0.6)]), (LARGE, vec![(12.0, 400.0, 0.9), (24.0, 0.0, 1.3)])];
    for (sheet, points) in cases {
        for (volts, speed, current) in points {
            let mut bench = quick(&(motor(sheet, "L_s = L_s") + &fed("turns", sheet, volts)));
            bench.to(1.0);
            if speed > 0.0 {
                near(bench.value("m.w"), speed * volts * PI / 30.0, 1e-3);
            }
            near(-bench.value("s.i"), current, 1e-3);
            bench.audit(&["s"]);
        }
    }
}

#[test]
fn without_load_the_three_windings_have_speed_and_current_of_the_sheet() {
    let w = K_V * 10.0;
    let options = format!(
        "L_s = L_s, model = propulsion.motors.detail.windings, w_start = {{{}, 'rad/s'}}",
        0.99 * w
    );
    let sections = motor(SHEET, &options)
        + &fed("windings", SHEET, 10.0)
        + "variables
             angle = {value = {0, 'rad'}, priority = priority.high};
           end
           equations
             der(angle) == m.w;
           end";
    let mut bench = quick(&sections);
    let turn = 2.0 * PI / (PAIRS * w);
    let [speed, current] = means(&mut bench, ["angle", "charge"], 30.0 * turn, 42.0 * turn);
    near(speed, w, 0.01);
    near(current, 0.6, 0.01);
    bench.audit(&["s"]);
}

/// Without inductance, the textbook: V = R I + 2 K w, and the torque of the shaft is 2 K I less the drag.
#[test]
fn the_efficiency_over_the_load_is_that_of_the_closed_form() {
    let Drag { constant, line, .. } = drag();
    let flux = (10.0 - R_LINE * 0.6) / (K_V * 10.0);
    let r = R_LINE * (1.0 + ALPHA * (AIR - COLD));
    let slow = "C_winding = {1, 'MJ/K'}";
    for load in [0.005, 0.02, 0.05, 0.1, 0.15, 0.2] {
        let w = (11.0 - r * (load + constant) / flux) / (flux + r * line / flux);
        let i = (load + constant + line * w) / flux;
        let options = format!("K = {{{}, 'V*s/rad'}}, L_s = {{1, 'nH'}}", flux / 2.0);
        let base = motor(SHEET, &options).replacen("K = K, ", "", 1);
        let base = base.replace("C_winding = C_winding", slow);
        let supply = fed("turns", SHEET, 11.0).replace("2 * L_s", "{2, 'nH'}");
        let mut bench = quick(&(base + &supply + &braked(load)));
        bench.to(1.0);
        near(bench.value("m.w"), w, 1e-4);
        near(load * bench.value("m.w") / (-11.0 * bench.value("s.i")), load * w / (11.0 * i), 1e-4);

        // The inductance of the motor makes the change of the windings cost speed, but no energy.
        let (w, i) = point(11.0, load, r, L_S);
        let base = motor(SHEET, "L_s = L_s").replace("C_winding = C_winding", slow);
        let mut bench = quick(&(base + &fed("turns", SHEET, 11.0) + &braked(load)));
        bench.to(1.0);
        // The reference integrates the currents within a step, from which the torque of the averages differs by up to 1 %.
        near(bench.value("m.w"), w, 2e-3);
        near(load * bench.value("m.w") / (-11.0 * bench.value("s.i")), load * w / (11.0 * i), 2e-3);
        let losses = ["m.copper", "m.iron", "m.bearings", "d.heat"].map(|name| bench.value(name));
        near(
            -11.0 * bench.value("s.i"),
            load * bench.value("m.w") + losses.iter().sum::<f64>(),
            1e-5,
        );
        let w = bench.value("m.w");
        near(losses[1], (0.75 * constant + line * w) * w, 1e-4);
        near(losses[2], 0.25 * constant * w, 1e-4);
    }
}

/// Voltage and current of the torque at which the supply gives 18 A at the speed of the sheet, when the winding has 120 degC.
fn largest() -> (f64, f64) {
    let (w, r) = (K_V * 10.0, R_LINE * (1.0 + 100.0 * ALPHA) / 2.0);
    let at = |volts: f64| Steps { l: L_S, r, w, pairs: PAIRS, e: drag().flux * w }.at(volts, volts);
    let volts = root(10.0, 20.0, |volts| 18.0 - at(volts).supply);
    (volts, at(volts).torque)
}

/// At the largest current and the speed of the sheet, the filler promises 120 degC.
#[test]
fn at_the_largest_current_the_winding_has_120_degrees() {
    let volts = largest().0;
    let sections = motor(SHEET, "L_s = L_s") + &held(K_V * 10.0) + &fed("turns", SHEET, volts);
    let mut bench = quick(&sections);
    bench.to(600.0);
    println!("{} A, {} K", -bench.value("s.i"), bench.value("m.T_winding"));
    near(-bench.value("s.i"), 18.0, 0.01);
    bench.is("m.T_winding", 393.15, 1.5).is("m.T_case", 393.15 - 0.25 * 95.0, 1.5);
}

/// A source that drives a current through windings 1 and 2. Winding 3 is open.
fn driven(current: f64) -> String {
    format!(
        "components
           s = foundation.electrical.sources.dc_current(i0 = {{{current}, 'A'}});
           wires = foundation.electrical.elements.phase_splitter;
           open = foundation.electrical.elements.resistor(R = {{1, 'MOhm'}});
         end
         connections
           connect(s.n, wires.a); connect(s.p, wires.b, open.n, *); connect(wires.c, open.p); connect(wires.p, m.s);
         end
         equations
           der(charge) == s.i;
         end\n"
    )
}

/// A constant current without inductance is a constant torque. The heat of the winding is a straight line over its
/// temperature, so the steady temperature is the solution of one linear equation.
#[test]
fn the_steady_temperature_is_that_of_the_closed_form() {
    let w = 800.0;
    let Drag { constant, line, .. } = drag();
    for (i, inside, outside) in [(8.0, 0.5, 1.4), (15.0, 0.5, 1.4), (20.0, 0.4, 1.2)] {
        let options = "L_s = {1, 'nH'}, T_most = {600, 'K'}";
        let base = motor(SHEET, options)
            .replace("R_winding = R_winding", &format!("R_winding = {{{inside}, 'K/W'}}"))
            .replace("R_case = R_case", &format!("R_case = {{{outside}, 'K/W'}}"));
        let mut bench = quick(&(base + &held(w) + &driven(i)));
        bench.to(1000.0);
        let cold = R_LINE * i * i;
        let running = (constant + line * w) * w;
        let path = inside + outside;
        let rise = (path * cold * (1.0 + ALPHA * (AIR - COLD)) + outside * running)
            / (1.0 - path * cold * ALPHA);
        let copper = cold * (1.0 + ALPHA * (AIR + rise - COLD));
        near(bench.value("m.T_winding") - AIR, rise, 1e-4);
        near(bench.value("m.T_case") - AIR, outside * (copper + running), 1e-4);
        near(bench.value("m.copper"), copper, 1e-4);
        near(bench.value("m.current"), i, 1e-6);
        // Without the rise of the resistance, the answer would be another one.
        let fixed = path * cold + outside * running;
        assert!(rise > 1.05 * fixed, "{rise} K, {fixed} K");
        bench.audit(&["s"]);
    }
}

/// The same with a constant torque at the shaft and a constant voltage: the motor becomes slower as it warms up.
#[test]
fn a_constant_torque_warms_the_motor_as_far_as_its_speed_allows() {
    let (volts, load) = (11.0, 0.14);
    let mut bench =
        quick(&(motor(SHEET, "L_s = L_s") + &fed("turns", SHEET, volts) + &braked(load)));
    let start = bench.to(0.5).value("m.w");
    bench.to(1000.0);
    let Drag { flux, constant, line } = drag();
    // The filler allows 95 K at 18 A and the speed of the sheet, a quarter of it inside.
    let (w, hot) = (K_V * 10.0, R_LINE * (1.0 + 100.0 * ALPHA));
    let most = largest().1;
    let copper = hot * most * most;
    let inside = 0.25 * 95.0 / copper;
    let outside = 0.75 * 95.0 / (copper + (constant + line * w) * w);
    let heat = |rise: f64| {
        let r = R_LINE * (1.0 + ALPHA * (AIR + rise - COLD));
        let (w, _) = point(volts, load, r, L_S);
        let running = (constant + line * w) * w;
        let copper = r * ((load + constant + line * w) / flux).powi(2);
        (inside + outside) * copper + outside * running
    };
    let rise = root(0.0, 200.0, |rise| heat(rise) - rise);
    near(bench.value("m.T_winding") - AIR, rise, 5e-3);
    assert!(bench.value("m.w") < 0.99 * start);
    bench.audit(&["s"]);
}

/// Mean current in the windings and from the supply at a fixed speed, with a share of the voltage.
fn at_speed(model: &str, sheet: &str, [volts, share, w]: [f64; 3], pairs: f64) -> [f64; 2] {
    let options = format!(
        "L_s = L_s, model = propulsion.motors.detail.{model}, w_start = {{{w}, 'rad/s'}}, T_most = {{600, 'K'}}"
    );
    let supply = fed(model, sheet, volts).replace("(c = 1)", &format!("(c = {share})"));
    let mut bench = quick(&(motor(sheet, &options) + &supply + &held(w)));
    let turn = 2.0 * PI / (pairs * w);
    let means = means(&mut bench, ["drive", "charge"], 10.0 * turn, 14.0 * turn);
    bench.audit(&["s", "shaft"]);
    means
}

/// Driving from near the speed without load down to more than the largest current, braking with up to the
/// largest current, with all and with a part of the voltage, and with a larger motor.
#[test]
fn averages_and_three_windings_agree() {
    let drives = [
        [700.0, 1.0],
        [800.0, 1.0],
        [900.0, 1.0],
        [980.0, 1.0],
        [600.0, 0.7],
        [400.0, 0.5],
        [300.0, 0.5],
        [400.0, 0.6],
    ];
    let brakes = [[800.0, 0.5], [700.0, 0.4], [1250.0, 1.0], [500.0, 0.25], [1100.0, 0.8]];
    let small = drives.into_iter().chain(brakes).map(|[w, share]| (SHEET, [11.0, share, w], PAIRS));
    let large = [[750.0, 1.0], [900.0, 1.0], [450.0, 0.6], [700.0, 0.5]]
        .map(|[w, share]| (LARGE, [24.0, share, w], 12.0));
    for (sheet, state, pairs) in small.chain(large) {
        let [turns, windings] =
            ["turns", "windings"].map(|model| at_speed(model, sheet, state, pairs));
        println!("{state:?}");
        near(turns[0], windings[0], 0.015);
        near(turns[1], windings[1], 0.02);
    }
}

/// The function itself against currents that are integrated within the step, from rest to above the speed without load,
/// with both signs of the current and the speed.
#[test]
fn the_change_of_the_windings_follows_its_integral() {
    let (r, volts) = (0.054, 14.8);
    let mut largest = [0.0_f64; 4];
    for w in [100.0, 300.0, 600.0, 900.0, 1200.0, 1500.0] {
        for share in [0.1, 0.3, 0.5, 0.7, 0.9, 1.0] {
            let given = share * volts;
            let e = 0.01048 * w;
            let steps = Steps { l: L_S, r, w, pairs: PAIRS, e }.at(given, volts);
            if steps.torque.abs() < 1.0 || steps.torque.abs() > 40.0 || steps.torque < -22.0 {
                continue;
            }
            // Turned around, current, speed and voltages change their signs together.
            let results = [1.0, -1.0].map(|way| {
                let sections = format!(
                    "parameters(Access = protected)
                       [lost, tail, late, squares] = propulsion.motors.commutation(7, {{{L_S}, 'H'}}, {{{r}, 'Ohm'}}, \
                         {{{}, 'rad/s'}}, {{{}, 'A'}}, {{{}, 'V'}}, {{{}, 'V'}}, {{{volts}, 'V'}}, {{{V_DIODE}, 'V'}});
                     end
                     outputs
                       o = [0, 0, 0, 0];
                     end
                     equations
                       o == [lost / {{1, 'V'}}, tail / {{1, 'A'}}, late / {{1, 'A'}}, squares / {{1, 'A^2'}}];
                     end",
                    way * w,
                    way * steps.torque,
                    way * e,
                    way * given
                );
                let mut bench = Bench::new(PACKS, &sections);
                bench.to(0.0);
                [1, 2, 3, 4].map(|k| bench.value(&format!("o({k})")))
            });
            assert!((results[0][0] + results[1][0]).abs() < 1e-9, "{results:?}");
            assert_eq!(results[0][1..], results[1][1..]);
            let [lost, tail, late, squares] = results[0];
            let i = steps.torque;
            // Voltage, as a share of what the resistance takes, and currents as a share of i.
            let errors = [
                (lost - (given - e - 2.0 * r * i)) / (2.0 * r * i),
                (tail - steps.diodes) / i,
                (late + i.abs() - steps.measured) / i,
                (squares + 2.0 * i * i - steps.squares) / (2.0 * i * i),
            ];
            println!("{w} rad/s, {share}: {i} A, {errors:.4?}");
            for (most, error) in largest.iter_mut().zip(errors) {
                *most = most.max(error.abs());
            }
        }
    }
    println!("{largest:.4?}");
    assert!(largest.iter().zip([0.03, 0.02, 0.02, 0.03]).all(|(error, allowed)| *error < allowed));
}

/// A motor that is held at rest, with a constant current in windings 1 and 2 of its three: the resistance that grows with the
/// temperature is in a part of its own there.
#[test]
fn three_windings_warm_up_like_the_closed_form() {
    let options = "L_s = L_s, model = propulsion.motors.detail.windings, T_most = {600, 'K'}";
    for (i, inside, outside) in [(10.0, 0.5, 1.4), (20.0, 0.4, 1.2)] {
        let base = motor(SHEET, options)
            .replace("R_winding = R_winding", &format!("R_winding = {{{inside}, 'K/W'}}"))
            .replace("R_case = R_case", &format!("R_case = {{{outside}, 'K/W'}}"));
        let mut bench = quick(&(base + &held(0.0) + &driven(i)));
        bench.to(1000.0);
        let (path, cold) = (inside + outside, R_LINE * i * i);
        let rise = path * cold * (1.0 + ALPHA * (AIR - COLD)) / (1.0 - path * cold * ALPHA);
        near(bench.value("m.T_winding") - AIR, rise, 1e-4);
        near(bench.value("m.copper"), cold * (1.0 + ALPHA * (AIR + rise - COLD)), 1e-4);
    }
}

/// Near rest the constant torques fade as tanh(w/slow), with slow = 1 rad/s. The inertia of the filler is
/// 0.07 mass diameter^2, with 28 mm for 55 g.
#[test]
fn small_numbers_of_the_motor_are_those_of_its_page() {
    for w in [0.5, 1.0, 3.0] {
        let mut bench = quick(&(motor(SHEET, "L_s = L_s") + &held(w) + &driven(0.0)));
        bench.to(0.1);
        let Drag { constant, .. } = drag();
        near(bench.value("m.bearings"), 0.25 * constant * w * f64::tanh(w), 1e-3);
    }
    let diameter = 0.028 * f64::cbrt(60.0 / 55.0);
    let mut bench = quick(&(motor(SHEET, "L_s = L_s") + &braked(0.01) + &driven(0.0)));
    // Without a supply, the load turns the rotor backward: J dw/dt = -0.01 N m at rest.
    bench.to(1e-6);
    near(bench.value("m.w"), -0.01 * 1e-6 / (0.07 * 0.06 * diameter * diameter), 2e-2);
}

#[test]
fn both_depths_turn_either_way_and_close_their_energy() {
    for model in ["turns", "windings"] {
        let options = format!("L_s = L_s, model = propulsion.motors.detail.{model}");
        let ahead = fed(model, SHEET, 8.0);
        let back = ahead.replace("(c = 1)", "(c = -1)");
        for (way, sections) in [(1.0, ahead), (-1.0, back)] {
            let mut bench = quick(&(motor(SHEET, &options) + &sections));
            bench.to(0.02);
            assert!(way * bench.value("m.w") > 500.0, "{}", bench.value("m.w"));
            bench.audit(&["s"]);
        }
    }
}

#[test]
fn a_hot_winding_warns() {
    for (most, warnings) in [(600, 0), (320, 1)] {
        let options = format!("L_s = L_s, T_most = {{{most}, 'K'}}");
        let mut bench =
            quick(&(motor(SHEET, &options) + &fed("turns", SHEET, 11.0) + &braked(0.14)));
        bench.to(100.0);
        let seen = bench.run.warnings().iter().filter(|w| w.to_string().contains("T_most")).count();
        assert_eq!(seen, warnings, "{:?}", bench.run.warnings());
    }
}

#[test]
fn wrong_numbers_are_refused() {
    for (options, message) in [
        ("pole_pairs = 1.5", "pole_pairs must be a whole number"),
        ("R_s = {0, 'Ohm'}", "R_s must be greater than 0"),
        ("L_s = {0, 'H'}", "L_s must be greater than 0"),
        ("K = {0, 'V*s/rad'}", "K must be greater than 0"),
        ("alpha = {0.02, '1/K'}", "alpha is too large"),
        ("t_hysteresis = {-1, 'N*m'}", "t_hysteresis must be 0"),
        ("k_eddy = {-1, 'N*m*s/rad'}", "k_eddy must be 0"),
        ("t_bearing = {-1, 'N*m'}", "t_bearing must be 0"),
        ("C_case = {0, 'J/K'}", "C_winding and C_case must be greater"),
        ("T_start = {200, 'K'}", "T_start must be"),
    ] {
        refuses(PACKS, &format!("propulsion.motors.brushless({options})"), "C H", message);
    }
    for (sheet, message) in [
        (SHEET.replace("0.1", "0"), "must be greater than 0"),
        (SHEET.replace("14", "13"), "even number"),
        (SHEET.replace("{18, 'A'}", "{0.5, 'A'}"), "I_most must be greater than I_0"),
        (SHEET.replace("{10, 'V'}", "{[10, 15], 'V'}"), "both have one value"),
        (SHEET.replace("{0.6, 'A'}", "{60, 'A'}"), "more than half of V_0"),
        (
            SHEET
                .replace("{10, 'V'}", "{[10, 15], 'V'}")
                .replace("{0.6, 'A'}", "{[0.6, 0.5], 'A'}"),
            "I_0 must grow with V_0",
        ),
    ] {
        let errors = crate::bench::try_compile(PACKS, &motor(&sheet, "L_s = L_s")).err().unwrap();
        assert!(errors.contains(message), "{sheet}: {errors}");
    }
}
