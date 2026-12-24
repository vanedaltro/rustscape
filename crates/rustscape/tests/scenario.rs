//! The scenario of all languages, checked against closed forms.
#![allow(clippy::unwrap_used)]

#[path = "../examples/scenario.rs"]
mod example;

use std::collections::BTreeMap;

/// Items of the file, by section and name.
struct Scenario {
    numbers: BTreeMap<String, Vec<f64>>,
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
