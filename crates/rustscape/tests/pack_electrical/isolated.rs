//! Full bridges with shifted phases, and dual active bridges, against closed forms.

use rustscape::compiler::{Options, compile};
use rustscape::solver::{Settings, Simulator};

use crate::bench::{Bench, Run, close, text};

fn quick() -> Settings {
    // An edge that is late by 0.1 ns, as with the usual setting, is 2e-5 of half a period.
    Settings {
        relative_tolerance: 1e-7,
        absolute_tolerance: 1e-9,
        event_tolerance: 1e-13,
        ..Settings::default()
    }
}

/// A converter between a source of `v_1` and what `load` puts between `b.o` and
/// `b.m`, with the sums of charge, energy and heat.
fn converter(part: &str, v_1: f64, signal: &str, load: &str) -> Bench {
    joined(part, v_1, signal, load, "*")
}

/// The same with the point `b.m` at ground (`*`) or at any other point of the input.
fn joined(part: &str, v_1: f64, signal: &str, load: &str, point: &str) -> Bench {
    let more =
        if load.contains("drain = ") { "connect(b.o, drain.p); connect(drain.n, *);" } else { "" };
    Bench::new(&format!(
        "components
           s = dc_voltage(v0 = {{{v_1}, 'V'}});
           x = foundation.signal.sources.{signal};
           b = {part};
           h = constant_temperature(T0 = {{25, 'degC'}});
           {load}
         end
         variables
           q_1 = {{value = {{0, 'C'}}, priority = priority.high}};
           q_2 = {{value = {{0, 'C'}}, priority = priority.high}};
           e_1 = {{value = {{0, 'J'}}, priority = priority.high}};
           e_2 = {{value = {{0, 'J'}}, priority = priority.high}};
           heat = {{value = {{0, 'J'}}, priority = priority.high}};
           area = {{value = {{0, 'V*s'}}, priority = priority.high}};
         end
         connections
           connect(x.y, b.d); connect(h.B, b.H); connect(h.A, *);
           connect(s.p, b.p); connect(s.n, b.n, *);
           connect(b.o, load.p); connect(b.m, load.n, {point});{more}
         end
         equations
           der(q_1) == b.i_1;
           der(q_2) == b.i_2;
           der(e_1) == (b.p.v - b.n.v)*b.i_1;
           der(e_2) == (b.o.v - b.m.v)*b.i_2;
           der(heat) == -h.Q;
           der(area) == b.o.v - b.m.v;
         end"
    ))
}

/// All energy is there, and what the part says about its own is right.
#[track_caller]
pub fn audited(run: &Run) {
    let report = run.energy();
    let own = report.account("b").unwrap();
    assert!(own.mismatch.unwrap().abs() <= 1e-6 * own.exchanged, "{report}");
}

/// The message with which a circuit does not start.
#[track_caller]
pub fn refused(bench: &Bench) -> String {
    let compiled = compile(&bench.model, &Options::default());
    let started = compiled
        .and_then(|model| Simulator::new(model.into(), Settings::default()))
        .and_then(|mut simulator| simulator.advance(1e-9));
    started.err().map_or_else(|| panic!("the values were accepted"), |errors| text(&errors))
}

const SUMS: [&str; 6] = ["q_1", "q_2", "e_1", "e_2", "heat", "area"];

/// Means from `start` on over `span`: both currents, both powers, heat and output
/// voltage.
#[track_caller]
fn means(run: &mut Run, start: f64, span: f64) -> [f64; 6] {
    let before = SUMS.map(|name| run.to(start).value(name));
    let after = SUMS.map(|name| run.to(start + span).value(name));
    std::array::from_fn(|k| (after[k] - before[k]) / span)
}

fn source(volts: f64) -> String {
    format!("load = dc_voltage(v0 = {{{volts}, 'V'}});")
}

/// 400 V, 5 to 1 turns, 100 kHz and 10 uH of leakage.
const PRIMARY: f64 = 400.0;
const TURNS: f64 = 0.2;
const LEAKAGE: f64 = 10e-6;
const HALF: f64 = 5e-6;

fn lossless(coil: f64) -> String {
    format!(
        "phase_shifted_full_bridge(L_o = {{{coil}, 'H'}}, R_1 = {{0, 'Ohm'}}, R_2 = {{0, 'Ohm'}}, \
         V_d = {{0, 'V'}})"
    )
}

/// Before the output gets a voltage, the current of the transformer has to go from
/// -N i to N i, which takes `2 N i L_s/v_1` of each half period.
#[test]
fn leakage_takes_a_share_of_the_duty() {
    for (share, ohms) in [(0.9, 0.8), (0.7, 0.8), (0.7, 2.0), (0.4, 0.8), (1.0, 0.4)] {
        let signal = format!("constant(c = {share})");
        let load = format!("load = resistor(R = {{{ohms}, 'Ohm'}});");
        let bench = converter(&lossless(200e-6), PRIMARY, &signal, &load);
        let mut run = bench.start_metered(quick());
        let [_, amperes, input, output, heat, volts] =
            means(&mut run, 8.0 * 200e-6 / ohms, 2.0 * HALF);
        let lost = 2.0 * TURNS * amperes * LEAKAGE / PRIMARY / HALF;
        let ideal = TURNS * PRIMARY * share;
        // Without knowing the current: v (1 + 2 N^2 L_s/(R T/2)) = N v_1 d.
        let wanted = ideal / (1.0 + 2.0 * TURNS * TURNS * LEAKAGE / (ohms * HALF));
        close(volts, wanted, 0.005);
        close(share - volts / (TURNS * PRIMARY), lost, 0.02);
        close(output, input, 1e-3);
        assert!(heat.abs() < 1e-6 * output);
        audited(&run);
    }
}

/// The same with the ripple of a small coil, at a fixed output voltage. The coil
/// has -v, then `N v_1 - v` with the leakage in series, then -v with it. Its current
/// is the same after half a period.
#[test]
fn a_bridge_with_ripple_follows_its_straight_lines() {
    for (share, volts, coil) in [(0.7, 46.0, 10e-6), (0.5, 30.0, 5e-6), (0.9, 60.0, 10e-6)] {
        let seen = TURNS * PRIMARY;
        let both = coil + TURNS * TURNS * LEAKAGE;
        let lost = (seen * share - volts) / (seen + volts * (both / coil - 1.0));
        let first =
            f64::midpoint(PRIMARY * lost * HALF / (TURNS * LEAKAGE), volts * lost * HALF / coil);
        let low = first - volts * lost * HALF / coil;
        let high = low + (seen - volts) * (share - lost) * HALF / both;
        let wanted = f64::midpoint(first, low) * lost
            + f64::midpoint(low, high) * (share - lost)
            + f64::midpoint(high, first) * (1.0 - share);
        assert!(low > 0.0 && lost > 0.0);
        let bench =
            converter(&lossless(coil), PRIMARY, &format!("constant(c = {share})"), &source(volts));
        let mut run = bench.start(quick());
        let [_, amperes, ..] = means(&mut run, 2e-3, 2.0 * HALF);
        close(amperes, wanted, 1e-4);
    }
}

/// With a small current the coil is empty before the next half period. Then
/// nothing is lost, and its current is a triangle of the width `d N v_1/v`.
#[test]
fn a_coil_that_empties_loses_no_share() {
    let (share, volts, coil) = (0.3, 50.0, 10e-6);
    let seen = TURNS * PRIMARY;
    let peak = (seen - volts) * share * HALF / (coil + TURNS * TURNS * LEAKAGE);
    let wanted = peak * share * seen / volts / 2.0;
    let signal = format!("constant(c = {share})");
    let bench = converter(&lossless(coil), PRIMARY, &signal, &source(volts));
    let mut run = bench.start_metered(quick());
    let [_, amperes, ..] = means(&mut run, 50e-6, 2.0 * HALF);
    close(amperes, wanted, 1e-5);
    assert!(run.value("b.i_o").abs() < 1e-6);
    audited(&run);
}

#[test]
fn losses_of_a_shifted_bridge_leave_as_heat() {
    for share in [0.0, 0.1, 0.8] {
        let bench = converter(
            "phase_shifted_full_bridge(L_o = {100, 'uH'})",
            PRIMARY,
            &format!("constant(c = {share})"),
            "load = resistor(R = {0.8, 'Ohm'});",
        );
        let mut run = bench.start_metered(quick());
        let [_, amperes, input, output, heat, _] = means(&mut run, 1.5e-3, 2.0 * HALF);
        if share == 0.0 {
            assert!(amperes.abs() < 1e-9 && input.abs() < 1e-9 && heat.abs() < 1e-9);
            continue;
        }
        close(heat, input - output, 1e-3);
        // The current of the coil goes through the diodes all the time.
        assert!(heat > amperes * 1.0 + 2e-3 * amperes * amperes);
        audited(&run);
    }
}

/// A dual active bridge with 400 V, 2 to 1 turns, 50 kHz and 30 uH.
const PERIOD: f64 = 20e-6;
const COIL: f64 = 30e-6;
const RATIO: f64 = 0.5;

fn active(part: &str, ohms: f64, share: f64, volts: f64) -> Bench {
    converter(
        &format!("{part}_dual_active_bridge(ratio = {RATIO}, R = {{{ohms}, 'Ohm'}})"),
        PRIMARY,
        &format!("constant(c = {share})"),
        &source(volts),
    )
}

/// The current of the coil at the edges of both bridges and its mean product with
/// the first square wave, from straight lines. The second bridge follows after
/// `share` of half a period. It is the same with the other sign half a period later.
fn lines(share: f64, lead: f64, lag: f64) -> (f64, f64, f64) {
    let half = PERIOD / 2.0;
    // From the leading edge to the lagging one, and on to the next leading one.
    let (rise, rest) =
        ((lead + lag) / COIL * share * half, (lead - lag) / COIL * (1.0 - share) * half);
    let start = -(rise + rest) / 2.0;
    let middle = start + rise;
    let mean = f64::midpoint(start, middle) * share + (middle - start) / 2.0 * (1.0 - share);
    (-start, middle, lead * mean)
}

#[test]
fn a_dual_active_bridge_gives_power_in_both_directions() {
    for volts in [200.0, 150.0, 260.0] {
        for share in [0.05, 0.25, 0.5, 0.8, -0.05, -0.3, -0.5, -0.9] {
            let seen = volts / RATIO;
            let size = f64::abs(share);
            // The closed form, and the same by adding up straight lines.
            let wanted = PRIMARY * seen * size * (1.0 - size) * PERIOD / (2.0 * COIL);
            let (lead, lag) = if share > 0.0 { (PRIMARY, seen) } else { (seen, PRIMARY) };
            let (leading, lagging, power) = lines(size, lead, lag);
            close(power, wanted, 1e-12);
            let edges = if share > 0.0 { [leading, lagging] } else { [lagging, leading] };
            for part in ["switching", "averaged"] {
                let bench = active(part, 0.0, share, volts);
                let mut run = bench.start_metered(quick());
                let [_, _, input, output, heat, _] = means(&mut run, PERIOD, PERIOD);
                close(input, wanted * share.signum(), 1e-5);
                close(output, input, 1e-5);
                assert!(heat.abs() < 1e-6 * wanted);
                for (name, edge) in ["b.I_1", "b.I_2"].into_iter().zip(edges) {
                    let value = run.value(name);
                    assert!(
                        (value - edge).abs() < 1e-4 * leading.abs().max(lagging.abs()),
                        "{name} {value} {edge}"
                    );
                }
                audited(&run);
            }
        }
    }
}

/// The bridge with the higher voltage is always soft. The other one is from
/// d = (1 - m)/2 on, where m is the smaller voltage relative to the larger.
#[test]
fn edges_become_soft_at_the_limit() {
    for (volts, weak, strong) in [(150.0, "b.I_2", "b.I_1"), (250.0, "b.I_1", "b.I_2")] {
        let m = f64::min(volts / 200.0, 200.0 / volts);
        let limit = (1.0 - m) / 2.0;
        for sign in [1.0, -1.0] {
            for (share, soft) in [(limit - 0.005, false), (limit + 0.005, true)] {
                for part in ["switching", "averaged"] {
                    let mut run = active(part, 0.0, sign * share, volts).start(quick());
                    run.to(1.9 * PERIOD);
                    assert_eq!(run.value(weak) > 0.0, soft, "{part} {volts} {share}");
                    assert!(run.value(strong) > 0.0);
                }
            }
        }
    }
}

/// The averages take the whole current with its ripple and its resistance, also if
/// this is large.
#[test]
fn averages_of_a_dual_active_bridge_know_its_resistance() {
    for ohms in [1e-4, 0.02, 0.029, 0.031, 0.2, 5.0] {
        for share in [0.0, 0.2, 0.7, 1.0, -0.3, -1.0] {
            let all = |part: &str, start: f64| {
                means(&mut active(part, ohms, share, 170.0).start(quick()), start, PERIOD)
            };
            // What is left of the start fades with L/R, and does not change means.
            let pulsed = all("switching", 50.0 * PERIOD);
            let smooth = all("averaged", 0.0);
            let scale = pulsed[0].abs().max(pulsed[1].abs()).max(1e-3);
            for k in [0, 1] {
                assert!(
                    (pulsed[k] - smooth[k]).abs() < 1e-4 * scale.max(1.0),
                    "{ohms} {share} {k}: {} {}",
                    pulsed[k],
                    smooth[k]
                );
            }
        }
    }
}

/// With a resistance that is large for the coil, its current settles to V/R soon after
/// each edge. Each edge in the way from -V/R to V/R lacks twice the time L/R of it,
/// which is the share `late` of half a period. The rest are rectangles.
#[test]
fn averages_know_half_periods_much_longer_than_the_coil() {
    let (ohms, coil, hertz, seen) = (3.0, 1e-6, 1e3, 340.0);
    let late = 2.0 * coil / ohms * 2.0 * hertz;
    // Mean product of the first square wave and the current of the second one.
    for (share, other) in [
        (0.0, 1.0 - late),
        (0.3, 1.0 - 0.6 - late),
        (-0.3, 1.0 - 0.6 + late),
        (1.0, late - 1.0),
        (-1.0, late - 1.0),
    ] {
        let part = format!(
            "averaged_dual_active_bridge(ratio = {RATIO}, f = {{{hertz}, 'Hz'}}, \
             L = {{{coil}, 'H'}}, R = {{{ohms}, 'Ohm'}})"
        );
        let signal = format!("constant(c = {share})");
        let bench = converter(&part, PRIMARY, &signal, &source(seen * RATIO));
        let mut run = bench.start(quick());
        run.to(1e-4);
        close(run.value("b.i_1"), (PRIMARY * (1.0 - late) - seen * other) / ohms, 1e-9);
    }
}

/// A capacitor of 200 uF with a load, charged from 100 V on. Then the power turns
/// round at once, and the pulses need up to half a period for it: some 30 A more in
/// the coil for 5 us are a charge of 0.3 mC behind the transformer, or 1.5 V.
#[test]
fn averages_and_pulses_charge_a_capacitor_alike() {
    let end = |part: &str| {
        let part = format!("{part}_dual_active_bridge(ratio = {RATIO})");
        let load = "load = capacitor(c = {200, 'uF'}, vc = {value = {100, 'V'}, priority = priority.high});
                    drain = resistor(R = {8, 'Ohm'});";
        let bench = converter(
            &part,
            PRIMARY,
            "step(before = 0.2, after = -0.1, t_step = {1.005, 'ms'})",
            load,
        );
        let mut run = bench.start_metered(quick());
        let volts = [0.3e-3, 1e-3, 1.3e-3].map(|time| run.to(time).value("load.vc"));
        audited(&run);
        volts
    };
    let (pulsed, smooth) = (end("switching"), end("averaged"));
    for ((pulsed, smooth), share) in pulsed.into_iter().zip(smooth).zip([2e-3, 2e-3, 1e-2]) {
        close(pulsed, smooth, share);
    }
}

/// The output is isolated: it can lie on top of the input, and nothing else changes.
#[test]
fn an_output_can_have_any_potential() {
    for (part, volts) in [
        ("phase_shifted_full_bridge", 48.0),
        ("switching_dual_active_bridge", 350.0),
        ("averaged_dual_active_bridge", 350.0),
    ] {
        let [low, high] = ["*", "s.p"].map(|point| {
            let bench = joined(part, PRIMARY, "constant(c = 0.8)", &source(volts), point);
            let mut run = bench.start_metered(quick());
            let found = means(&mut run, 10.0 * PERIOD, PERIOD);
            audited(&run);
            (run.value("b.o.v"), found)
        });
        close(high.0 - low.0, PRIMARY, 1e-9);
        assert!(low.1[1].abs() > 1.0, "{part}: {low:?}");
        // Both currents, both powers and the heat.
        for (low, high) in low.1.into_iter().zip(high.1) {
            close(high, low, 1e-6);
        }
    }
}

#[test]
fn impossible_values_are_refused() {
    for (part, message) in [
        ("phase_shifted_full_bridge(L_s = {0, 'H'})", "L_s and L_o must be greater than 0 H"),
        ("phase_shifted_full_bridge(R_2 = {-1, 'Ohm'})", "V_d must be 0 or more"),
        (
            "phase_shifted_full_bridge(i_o = {value = {-10, 'A'}, priority = priority.high})",
            "i_p must start between -N i_o and N i_o",
        ),
        ("switching_dual_active_bridge(ratio = 0)", "f, ratio and L must be greater than 0"),
        ("averaged_dual_active_bridge(R = {-1, 'Ohm'})", "R must be 0 Ohm or more"),
    ] {
        let error = refused(&converter(part, PRIMARY, "constant(c = 0.5)", &source(48.0)));
        assert!(error.contains(message), "{error}");
    }
    // The diodes carry no more than the current of the coil at the output. With 200 V
    // there, none conducts at the start.
    let part = "phase_shifted_full_bridge(i_p = {value = {5, 'A'}, priority = priority.high})";
    let error = refused(&converter(part, PRIMARY, "constant(c = 0.5)", &source(200.0)));
    assert!(error.contains("i_p must start between -N i_o and N i_o"), "{error}");
}
