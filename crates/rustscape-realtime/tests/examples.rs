//! Every example of the library runs at a fixed cost like it does with variable
//! steps, or says which part cannot.
#![allow(clippy::unwrap_used)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::Arc;

use rustscape_realtime::{
    Initial, Method, Role, Settings, SplitSettings, Stepper, compare, prepare,
};
use rustscape_solve::Simulator;

/// Steps in a run. The pulses of the filter rise within a microsecond of its
/// 40 ms, the motor starts within a second of its 300 s, and the pressures behind
/// valves settle within a thousandth of a run.
fn steps(name: &str) -> u32 {
    match name {
        "ripple_filter" => 160_000,
        "motor_drive" => 200_000,
        "hydrostatic_drive" | "pneumatic_cylinder" | "water_at_work" => 100_000,
        _ => 20_000,
    }
}

/// Examples with delays, moving windows and scattered points.
const REFUSED: [&str; 7] = [
    "three_couplers",
    "split_circuit",
    "split_drives",
    "conveyor_belt",
    "effective_value",
    "measured_tables",
    "split_wall",
];

/// Fluids that are too stiff for the few iterations of a step. Such a run has to
/// say so, because its values can be far off.
const TOO_STIFF: [&str; 6] = [
    "cooling_loop",
    "water_through_valves_warms",
    "cooled_condenser",
    "heated_evaporator",
    "refrigeration_cycle",
    "steam_pipe",
];

/// Largest difference relative to the typical size of the variable plus its
/// largest value so far. The first-order method makes errors in proportion to the step.
const TOLERANCE: f64 = 5e-3;

fn files() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../rustscape-lang/library/examples");
    let list = |path: &Path| std::fs::read_dir(path).unwrap().map(|entry| entry.unwrap().path());
    let mut files: Vec<PathBuf> = list(&root).flat_map(|path| list(&path)).collect();
    files.sort();
    files
}

/// The duration that an example gives, as in `% Run: 5 ms`.
fn duration(text: &str) -> f64 {
    let line = text.lines().find_map(|line| line.trim().strip_prefix("% Run:")).unwrap();
    let (number, unit) = line.trim().split_once(' ').unwrap();
    let factor = match unit {
        "s" => 1.0,
        "ms" => 1e-3,
        "us" => 1e-6,
        "min" => 60.0,
        "h" => 3600.0,
        other => panic!("unknown unit {other}"),
    };
    number.parse::<f64>().unwrap() * factor
}

/// In parts, no example differs by more than this. Those without continued values
/// differ only by rounding errors, which switches can make larger.
const ADDED: f64 = 3e-3;

#[test]
fn examples_run_in_parts_as_without_a_split() {
    let mut continued = Vec::new();
    for file in files() {
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&file).unwrap();
        if REFUSED.contains(&&*name) || TOO_STIFF.contains(&&*name) {
            continue;
        }
        let model = common::model(&text);
        for method in [Method::BackwardEuler, Method::Trapezoidal] {
            let step = duration(&text) / f64::from(steps(&name));
            let settings = Settings { method, ..Settings::new(step) };
            let split = common::split(&model, &settings, &SplitSettings::default());
            let found = compare(&split, 4_000);
            let limit = if split.continued.is_empty() { 1e-6 } else { ADDED };
            assert!(found.largest <= limit, "{name}: {found:?}\n{split}");
            // Only the jump of the wanted value at the start is flagged.
            let marked = if split.continued.is_empty() { 0 } else { 2 };
            assert!(found.flagged.1 <= found.flagged.0 + marked, "{name}: {found:?}");
            // A model that stays in one part has a little more to do.
            let whole = split.effort.whole + split.effort.whole / 100;
            assert!(split.effort.usual <= whole, "{name}: {split}");
            if !split.continued.is_empty() && !continued.contains(&name) {
                continued.push(name.clone());
            }
        }
    }
    let expected = [
        "pneumatic_drives",
        "hydrostatic_drive",
        "moved_by_water",
        "motor_drive",
        "air_supply",
        "misty_vessel",
        "moist_drives",
        "people_in_a_room",
        "position_control",
        "speed_control",
        "water_at_work",
        "boiling_water",
        "condensing_refrigerant",
        "heated_vessel",
        "own_fluid",
    ];
    assert_eq!(continued, expected);
}

#[test]
fn examples_run_as_with_variable_steps() {
    let mut refused = Vec::new();
    for file in files() {
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        let text = std::fs::read_to_string(&file).unwrap();
        let model = common::model(&text);
        let steps = steps(&name);
        let settings = Settings::new(duration(&text) / f64::from(steps));
        let Ok(plan) = prepare(&model, &settings, &Initial::default()) else {
            refused.push(name);
            continue;
        };
        let mut run = Stepper::new(Arc::new(plan));
        if TOO_STIFF.contains(&&*name) {
            let marked = (0..steps).any(|_| !run.step().is_good());
            assert!(marked, "{name} is not marked");
            continue;
        }
        let mut reference = Simulator::new(model, common::tight(1e-8)).unwrap();
        // Early, while things still move, and at the end.
        for part in [steps / 50, steps / 7, steps] {
            // How long each cycle of the thermostat takes depends on when it
            // switches, so that the runs drift apart. This is documented.
            if name == "thermostat" && part == steps {
                continue;
            }
            while run.time() < settings.step * (f64::from(part) - 0.5) {
                let status = run.step();
                assert!(status.is_good(), "{name}: {status:?} at {}", run.time());
            }
            reference.advance(run.time()).unwrap();
            for (symbol, value) in run.plan().symbols.iter().zip(run.values()) {
                let Some(wanted) = reference.value(&symbol.name) else { continue };
                if matches!(symbol.role, Role::Rate | Role::Unused) || symbol.name.contains("der(")
                {
                    continue;
                }
                let values = reference.trace().get(&symbol.name).unwrap();
                let largest = values.iter().fold(0.0_f64, |largest, x| largest.max(x.abs()));
                let error = (value - wanted).abs() / (largest + symbol.nominal);
                let place = format!("{name}: {} at {}", symbol.name, run.time());
                assert!(error <= TOLERANCE, "{place} is {value} instead of {wanted}");
            }
        }
    }
    assert_eq!(refused, REFUSED);
}
