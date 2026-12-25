//! The scenario of all languages, checked against closed forms.
#![allow(clippy::unwrap_used)]

#[path = "../examples/scenario.rs"]
mod example;

use std::collections::BTreeMap;

/// Items of the file, by section and name.
struct Scenario {
    numbers: BTreeMap<String, Vec<f64>>,
    /// The last one of each name.
    texts: BTreeMap<String, String>,
}

fn read(text: &str) -> Scenario {
    let number = |digits: &str| f64::from_bits(u64::from_str_radix(digits, 16).unwrap());
    let (mut numbers, mut texts) = (BTreeMap::new(), BTreeMap::new());
    let mut section = "";
    let mut lines = text.lines();
    assert_eq!(lines.next(), Some("rustscape-scenario 1"));
    while let Some(line) = lines.next() {
        match line.split(' ').collect::<Vec<_>>()[..] {
            ["section", name] => section = name,
            ["column", name, count] => {
                let rows = lines.by_ref().take(count.parse().unwrap());
                numbers.insert(format!("{section}/{name}"), rows.map(number).collect());
            }
            ["value", name, digits] => {
                numbers.insert(format!("{section}={name}"), vec![number(digits)]);
            }
            ["text", name, text] => {
                texts.insert(format!("{section}={name}"), text.to_owned());
            }
            ["text", name, ref words @ ..] => {
                texts.insert(format!("{section}={name}"), words.join(" "));
            }
            ["end"] => assert_eq!(lines.next(), None),
            _ => panic!("{line}"),
        }
    }
    Scenario { numbers, texts }
}

impl Scenario {
    #[track_caller]
    fn near(&self, name: &str, expected: &[f64], tolerance: f64) {
        let found = &self.numbers[name];
        assert_eq!(found.len(), expected.len(), "{name}");
        for (found, expected) in found.iter().zip(expected) {
            assert!((found - expected).abs() <= tolerance, "{name}: {found} is not {expected}");
        }
    }
}

const ROOM: f64 = 293.15;
const C: f64 = 8000.0;

/// The temperature after some time with the heating on and constant inputs.
fn heated(from: f64, time: f64, g: f64, draw: f64) -> f64 {
    let goal = ROOM + (2000.0 - draw) / g;
    goal + (from - goal) * (-time * g / C).exp()
}

#[test]
fn the_numbers_are_right_and_repeat() {
    let text = example::compute(&example::directory()).unwrap();
    assert_eq!(text, example::compute(&example::directory()).unwrap());
    let found = read(&text);

    // The thermostat switches exactly at its limits.
    let (on, t) = (&found.numbers["run/on"], &found.numbers["run/T"]);
    let changes: Vec<usize> =
        (1..on.len()).filter(|k| on[*k].to_bits() != on[k - 1].to_bits()).collect();
    assert!(changes.len() >= 2, "{changes:?}");
    for (count, row) in changes.into_iter().enumerate() {
        let (limit, state) = if count % 2 == 0 { (340.0, 0.0) } else { (330.0, 1.0_f64) };
        assert!((t[row] - limit).abs() < 1e-4, "{} is not {limit}", t[row]);
        assert_eq!(on[row].to_bits(), state.to_bits());
    }
    // At the end, 8 W/K are lost to a room at 20 degrees.
    let (t, loss) = (t.last().unwrap(), found.numbers["run/loss"].last().unwrap());
    assert!((loss - 8.0 * (t - ROOM)).abs() < 1e-6);
    found.near("run=T", &[t - 273.15], 1e-9);
    let bits = |name: &str| -> Vec<u64> {
        found.numbers[name].iter().map(|value| value.to_bits()).collect()
    };
    assert_eq!(bits("run/T"), bits("again/T"));
    assert_ne!(bits("run/T"), bits("other/T"));

    let (mut times, mut steps, mut last) = (Vec::new(), Vec::new(), 320.0);
    for k in 1..=40 {
        last = heated(last, 0.25, 5.0, if k % 2 == 1 { 500.0 } else { 1500.0 });
        times.push(f64::from(k) * 0.25);
        steps.push(last);
    }
    found.near("steps/time", &times, 0.0);
    found.near("steps/T", &steps, 1e-4);

    // 200 W are left for the walls, 40 K at 5 W/K.
    found.near("rest=T", &[ROOM + 40.0], 1e-6);
    found.near("rest=loss", &[200.0], 1e-5);
    found.near("linear=pole.real", &[-5.0 / C], 1e-12);
    found.near("linear=pole.imaginary", &[0.0], 0.0);
    // -1 / (G + i w C)
    let ratio = [0.0, 1e-4, 1e-3].map(|f: f64| (5.0, std::f64::consts::TAU * f * C));
    let parts = ratio.map(|(g, w)| (-g / (g * g + w * w), w / (g * g + w * w)));
    found.near("linear/real", &parts.map(|part| part.0), 1e-9);
    found.near("linear/imaginary", &parts.map(|part| part.1), 1e-9);
    analyses(&found);
    matrices(&found);
    studies(&found);
    sail(&found);
    bench(&found);
    counter(&found);
    assert_eq!(found.texts["function-error=code"], "host-function-failed");
    assert_eq!(found.texts["function-error=original"], "42");
    found.near("function-error=time", &[30.0], 0.0);
    assert!(*found.numbers["function-error/time"].last().unwrap() <= 30.0);
    let place = ["code", "file", "line"].map(|own| &*found.texts[&format!("model-error={own}")]);
    // `v == R;` is in line 9.
    assert_eq!(place, ["unit-mismatch", "wrong.scape", "9"]);
}

fn analyses(found: &Scenario) {
    let ends = [(4.0, 1e3), (4.0, 1.5e3), (8.0, 1e3), (8.0, 1.5e3)];
    found.near("sweep/T", &ends.map(|(g, draw)| heated(320.0, 100.0, g, draw)), 1e-4);

    let at = |g, draw, time| heated(320.0, time, g, draw);
    let times = [50.0, 100.0];
    let slope = |f: &dyn Fn(f64) -> f64, step: f64| (f(step) - f(-step)) / (2.0 * step);
    found.near("sensitivities/T", &times.map(|t| at(5.0, 1.8e3, t)), 1e-4);
    let by_g = times.map(|t| slope(&|d| at(5.0 + d, 1.8e3, t), 1e-3));
    let by_draw = times.map(|t| slope(&|d| at(5.0, 1.8e3 + d, t), 1.0));
    found.near("sensitivities/G", &by_g, 1e-4);
    found.near("sensitivities/draw", &by_draw, 1e-7);

    // No value beside the fitted one agrees better with the measurements.
    let points = [(25.0, 320.25), (50.0, 320.5), (75.0, 320.625), (100.0, 320.75)];
    let squares = |g: f64| -> f64 {
        points.iter().map(|(t, value)| ((at(g, 1.8e3, *t) - value) / 320.75).powi(2)).sum()
    };
    let best = found.numbers["fit=G"][0];
    assert!(squares(best) < squares(best - 0.01) && squares(best) < squares(best + 0.01));
    found.near("fit=sum_of_squares", &[squares(best)], 1e-3 * squares(best));
}

#[allow(clippy::many_single_char_names, reason = "these are the usual names")]
fn matrices(found: &Scenario) {
    // 2 kW heat, and 5 W/K leave to the room.
    found.near("trim=draw", &[2000.0 - 5.0 * (330.0 - ROOM)], 1e-6);
    found.near("trim=loss", &[5.0 * (330.0 - ROOM)], 1e-6);
    // C dT/dt = P - G (T - room) - draw and loss = G (T - room)
    found.near("state-space/a", &[-5.0 / C], 1e-15);
    found.near("state-space/b", &[-1.0 / C, 5.0 / C], 1e-15);
    found.near("state-space/c", &[1.0, 5.0], 1e-12);
    found.near("state-space/d", &[0.0, 0.0, 0.0, -5.0], 1e-12);
    // A constant room is matched by the water, so nothing is lost.
    found.near("state-space=zero.real", &[0.0], 1e-12);
    found.near("state-space=zero.imaginary", &[0.0], 0.0);

    // y = (C (s E - A)^-1 B + D) u, for some s.
    let part = |name: &str| &found.numbers[&format!("descriptor/{name}")][..];
    let (e, a, b, c, d) = (part("e"), part("a"), part("b"), part("c"), part("d"));
    let (size, s) = (c.len() / 2, 1e-3);
    assert_eq!((e.len(), a.len(), b.len(), d.len()), (size * size, size * size, size * 2, 4));
    let responses = [[-1.0, 5.0], [-5.0, -(5.0 * s * C)]].map(|row| row.map(|x| x / (s * C + 5.0)));
    for input in 0..2 {
        let rows = (0..size).map(|row| {
            let mut own: Vec<f64> =
                (0..size).map(|k| s * e[row * size + k] - a[row * size + k]).collect();
            own.push(b[row * 2 + input]);
            own
        });
        let x = solve(rows.collect());
        for output in 0..2 {
            let y: f64 = (0..size).map(|k| c[output * size + k] * x[k]).sum();
            let (y, expected) = (y + d[output * 2 + input], responses[output][input]);
            assert!((y - expected).abs() < 1e-9, "{y} is not {expected}");
        }
    }
}

/// Solves linear equations, each with its right side at the end.
fn solve(mut rows: Vec<Vec<f64>>) -> Vec<f64> {
    let size = rows.len();
    for column in 0..size {
        let largest =
            |a: &usize, b: &usize| rows[*a][column].abs().total_cmp(&rows[*b][column].abs());
        let pivot = (column..size).max_by(largest).unwrap();
        rows.swap(column, pivot);
        let own = rows[column].clone();
        for (_, row) in rows.iter_mut().enumerate().filter(|(index, _)| *index != column) {
            let factor = row[column] / own[column];
            row.iter_mut().zip(&own).for_each(|(value, other)| *value -= factor * other);
        }
    }
    rows.iter().enumerate().map(|(k, row)| row[size] / row[k]).collect()
}

fn studies(found: &Scenario) {
    let (g, draw) = (&found.numbers["random/G"], &found.numbers["random/draw"]);
    assert_eq!((g.len(), draw.len()), (6, 6));
    assert!(g.iter().all(|own| (4.0..=6.0).contains(own)));
    assert!(draw.iter().all(|own| (1000.0..=1500.0).contains(own)));
    let ends = g.iter().zip(draw).map(|(g, draw)| heated(320.0, 100.0, *g, *draw));
    found.near("random/T", &ends.collect::<Vec<_>>(), 1e-4);
    // What the shower leaves, 200 W and 400 W, goes through 5 W/K and 10 W/K.
    found.near("study/T", &[ROOM + 40.0, ROOM + 40.0], 1e-6);
    found.near("study/loss", &[200.0, 400.0], 1e-5);
    assert_eq!(found.texts["study=original"], "42");
}

/// 2 dv/dt = 3 v - t - v, from 1.
fn sail(found: &Scenario) {
    let speed = |t: f64| f64::midpoint(t + 1.0, t.exp());
    found.near("equation-function=v", &[speed(2.0)], 1e-5);
    let times = &found.numbers["equation-function/time"];
    let speeds: Vec<f64> = times.iter().map(|time| speed(*time)).collect();
    // An error of a step grows with the solution, twentyfold until 3 s.
    found.near("equation-function/v", &speeds, 1e-4);
    let (last, time) = (*times.last().unwrap(), found.numbers["equation-function=time"][0]);
    assert!(last <= 3.0 && 3.0 < time && time < 3.2, "{last} {time}");
    assert_eq!(found.texts["equation-function=code"], "host-function-failed");
    assert_eq!(found.texts["equation-function=original"], "42");
}

/// 2 V at 1 uF behind 1 kOhm.
fn bench(found: &Scenario) {
    use std::f64::consts::PI;
    assert_eq!(found.texts["verilog-a=ended"], "finished");
    assert_eq!(found.texts["verilog-a=message"], "output ends after 4 ms");
    found.near("verilog-a=time", &[4e-3], 1e-15);
    // A run begins at the operating point, where no current flows.
    let count = found.numbers["verilog-a/time"].len();
    assert!(count > 10);
    found.near("verilog-a/stage.b.v", &vec![2.0; count], 1e-9);

    // Currents of 4e-24 A^2/Hz and 1e-21/f A^2/Hz flow through the resistor.
    let gain = |f: f64| 1e6 / (1.0 + (2e-3 * PI * f).powi(2));
    let relative = |name: &str, expected: &[f64]| {
        for (found, expected) in found.numbers[name].iter().zip(expected) {
            assert!((found / expected - 1.0).abs() < 1e-6, "{name}: {found} is not {expected}");
        }
        assert_eq!(found.numbers[name].len(), expected.len());
    };
    let frequencies = [1.0, 100.0, 1e4];
    relative("noise/thermal", &frequencies.map(|f| 4e-24 * gain(f)));
    relative("noise/flicker", &frequencies.map(|f| 1e-21 / f * gain(f)));
    relative("noise/density", &frequencies.map(|f| (4e-24 + 1e-21 / f) * gain(f)));
    // The integrals of both from 1 Hz to 1 kHz.
    let (low, high) = (2e-3 * PI, 2.0 * PI);
    let thermal = 4e-18 * (high.atan() - low.atan()) / (2e-3 * PI);
    let flicker = 5e-16 * ((1e6 / (1.0 + high * high)).ln() + (1.0 + low * low).ln());
    relative("noise/powers", &[thermal, flicker]);
    relative("noise=rms", &[(thermal + flicker).sqrt()]);

    // 1 mA through 1 kOhm beside 1 uF.
    let w = 0.2 * PI;
    found.near("stimulated/real", &[1.0, 1.0 / (1.0 + w * w)], 1e-9);
    found.near("stimulated/imaginary", &[0.0, -w / (1.0 + w * w)], 1e-9);
}

/// The clock rises at 2.5 ns and every 5 ns after it.
fn counter(found: &Scenario) {
    let times: Vec<f64> =
        (0..13_i32).map(|k| if k == 0 { 0.0 } else { (5.0 * f64::from(k) - 2.5) * 1e-9 }).collect();
    found.near("digital/time", &times, 1e-22);
    found.near("digital/count", &(0..13).map(f64::from).collect::<Vec<_>>(), 0.0);
    found.near("digital=time", &[60e-9], 1e-22);
    found.near("digital=message.time", &[32.5e-9], 1e-22);
    let texts = ["ended", "message", "count", "bus", "level"];
    let texts = texts.map(|own| &*found.texts[&format!("digital={own}")]);
    // `level` has fallen from -3 to -15.
    assert_eq!(texts, ["reached", "output full at 6", "1100", "01xz", "11110001"]);
}
