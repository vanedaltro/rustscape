//! The drive cycle, and how far a car may be off it.

use std::path::Path;

use crate::PACKS;
use crate::bench::Bench;

const MPH: f64 = 0.447_04;

/// The speeds that the package has, in metres per second, one for each second.
pub fn speeds() -> Vec<f64> {
    let path = "../../packs/vehicle/models/vehicle/cycles/urban.scape";
    let text = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap();
    let (_, rest) = text.split_once("speeds = {[").unwrap();
    let (list, _) = rest.split_once("], 'mph'}").unwrap();
    let numbers = list.split([',', ' ', '\n', '\r']).filter(|n| !matches!(*n, "" | "..."));
    numbers.map(|number| number.parse::<f64>().unwrap() * MPH).collect()
}

/// The speed and the acceleration at a time, on straight lines between the seconds.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
pub fn at(speeds: &[f64], time: f64) -> (f64, f64) {
    let time = time.max(0.0);
    let second = (time as usize).min(speeds.len() - 2);
    let slope = speeds[second + 1] - speeds[second];
    let along = (time - second as f64).min(1.0);
    (speeds[second] + slope * along, slope)
}

/// By how much a speed leaves the range of 40 CFR 1066.425 (b): 2 mph above the
/// highest and below the lowest point of the cycle within one second of the time.
/// Within that second, the extremes lie at its ends or at a full second.
pub fn beyond(speeds: &[f64], time: f64, speed: f64) -> f64 {
    let ends = [time - 1.0, time + 1.0, time.floor(), time.ceil()];
    let near = ends.map(|t| at(speeds, t).0);
    let highest = near.iter().copied().fold(f64::NEG_INFINITY, f64::max) + 2.0 * MPH;
    let lowest = near.iter().copied().fold(f64::INFINITY, f64::min) - 2.0 * MPH;
    (speed - highest).max(lowest - speed)
}

/// The cycle is known for 1369 s, 7.45 miles, 19.59 mph on average and 56.7 mph at most.
#[test]
fn the_cycle_is_the_published_one() {
    let speeds = speeds();
    assert_eq!(speeds.len(), 1370);
    let miles =
        speeds.windows(2).map(|pair| f64::midpoint(pair[0], pair[1])).sum::<f64>() / 1609.344;
    assert!((miles - 7.45).abs() < 0.005, "{miles} miles");
    assert!((miles / 1369.0 * 3600.0 - 19.59).abs() < 0.01, "{miles} miles");
    let highest = speeds.iter().copied().fold(0.0, f64::max);
    assert!((highest / MPH - 56.7).abs() < 1e-9, "{highest} m/s");
}

/// A run can begin within the cycle, also between two seconds, and stands after its end.
#[test]
fn a_run_can_show_a_part_of_the_cycle() {
    let speeds = speeds();
    for (start, times) in [(163.7, [0.0, 0.5, 17.25]), (1340.0, [0.0, 10.5, 100.0])] {
        let part =
            format!("components\nplan = vehicle.cycles.urban(t_from = {{{start}, 's'}});\nend");
        let mut bench = Bench::new(PACKS, &part);
        for time in times {
            bench.to(time).is("plan.v", at(&speeds, start + time).0, 1e-6);
        }
    }
}

#[test]
fn the_permitted_range_follows_the_extremes_of_two_seconds() {
    let speeds = [0.0, 0.0, 4.0, 4.0];
    let margin = 2.0 * MPH;
    // Between 1.2 s and 3.2 s the cycle lies between 0.8 and 4 m/s.
    assert!((beyond(&speeds, 2.2, 5.0) - (1.0 - margin)).abs() < 1e-12);
    assert!((beyond(&speeds, 2.2, -0.5) - (1.3 - margin)).abs() < 1e-12);
    assert!(beyond(&speeds, 2.2, 2.0) < 0.0);
}
