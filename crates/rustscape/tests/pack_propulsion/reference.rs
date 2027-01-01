//! Tables and simple models of a drive for flight simulators, and the same flight in one of them.
//!
//! The references are closed forms of the simple motor and battery, written out here, and what the flight
//! simulator rustaerial computed. Its numbers are in `packs/propulsion/data/rustaerial`, whose files name the version and the
//! program, so it need not be there. The numbers of the page `docs/simple-models.md` are looked up in it.

use std::f64::consts::PI;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use rustscape::analysis::FitOptions;
use rustscape::results::ExportUnits;
use rustscape::session::{
    AnswerFormat, CompileOptions, FitError, FitTexts, Format, FoundFit, MeasuredTable, Model,
    Options, Project, Results, TableReading, TrialTexts,
};

use crate::PACKS;
use crate::bench::Bench;

fn packs() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs")
}

fn read(path: &str) -> String {
    std::fs::read_to_string(packs().join("propulsion").join(path)).unwrap()
}

/// Fails if the page does not have a text with numbers that were computed here.
#[track_caller]
fn says(text: &str) {
    assert!(read("docs/simple-models.md").contains(text), "the page does not say `{text}`");
}

fn example(name: &str) -> Model {
    let mut project =
        Project::from_text(&format!("{name}.scape"), &read(&format!("examples/{name}.scape")));
    for pack in PACKS.split_whitespace() {
        project.add_path(packs().join(pack).join("models")).unwrap();
    }
    project.model(Some(name), &[]).unwrap_or_else(|own| panic!("{own}"))
}

/// Runs an example as the command in its comment does.
fn run(name: &str, stop: f64, interval: f64) -> Results {
    let options = Options { interval: Some(interval), ..Options::until(stop) };
    let model = example(name).compile(&CompileOptions::default()).unwrap();
    let mut run = model.simulate(&options).unwrap_or_else(|own| panic!("{own}"));
    run.run().unwrap_or_else(|own| panic!("{name}: {own}"));
    assert!(run.warnings().is_empty(), "{name}: {:?}", run.warnings());
    run.results()
}

fn csv(results: &Results) -> String {
    let mut text = Vec::new();
    results.write(&mut text, Format::Csv, ExportUnits::Declared).unwrap();
    String::from_utf8(text).unwrap()
}

fn table(text: &str) -> MeasuredTable {
    MeasuredTable::read("own.csv", text.as_bytes(), &TableReading::default()).unwrap()
}

/// Tables of a battery, of a motor with its controller and of a propeller have names and units in their first line, and
/// reading them gives the bits of the run.
#[test]
fn tables_have_the_bits_of_the_run() {
    let battery = ["current [A]", "voltage [V]", "soc [1]"];
    let motor = ["throttle [1]", "voltage [V]", "speed [rad/s]", "current [A]", "torque [N*m]"];
    for (name, stop, interval, rows, columns) in [
        ("table_battery", 1296.0, 6.0, 217, &battery[..]),
        ("table_motor", 54.0, 1.0, 55, &motor[..]),
        ("table_propeller", 9.0, 1.0, 10, &["J [1]", "CT [1]", "CP [1]"][..]),
    ] {
        let results = run(name, stop, interval);
        let text = csv(&results);
        let heads: Vec<&str> = text.lines().next().unwrap().split(',').collect();
        assert!(columns.iter().all(|own| heads.contains(own)), "{name}: {heads:?}");
        let found = table(&text);
        for column in columns {
            let short = column.split(' ').next().unwrap();
            let own = results.values(short, None).unwrap();
            let again = &found.columns[found.column(short).unwrap()].values;
            assert_eq!(own.len(), rows, "{name}");
            let bits = |all: &[f64]| all.iter().map(|x| x.to_bits()).collect::<Vec<_>>();
            assert_eq!(bits(&own), bits(again), "{name}: {column}");
        }
    }
}

/// The file for rustaerial is the table without its first column and without units. It has the curves that the propeller was
/// given, and the numbers are those of a run now.
#[test]
fn a_propeller_keeps_its_curves() {
    let text = csv(&run("table_propeller", 9.0, 1.0));
    let (stored, now) = (table(&read("data/rustaerial/propeller.csv")), table(&text));
    let (c_t, c_p) = (
        [0.110, 0.104, 0.095, 0.082, 0.066, 0.047, 0.025, 0.0, -0.027, -0.055],
        [0.045, 0.046, 0.046, 0.044, 0.040, 0.033, 0.023, 0.010, -0.005, -0.022],
    );
    for k in 0..10 {
        let given = [0.1 * f64::from(u8::try_from(k).unwrap()), c_t[k], c_p[k]];
        for (name, given) in ["J", "CT", "CP"].iter().zip(given) {
            for own in [&stored, &now] {
                let value = own.columns[own.column(name).unwrap()].values[k];
                assert!((value - given).abs() < 1e-15, "{name} {k}: {value} instead of {given}");
            }
        }
    }
    assert_eq!(read("data/rustaerial/propeller.csv").lines().next(), Some("J,CT,CP"));
}

/// Asks the question of the comment in the example `simple_motor` or `simple_battery` about a table. A map begins with its second row,
/// because the motor stands in the first one.
fn fit(name: &str, data: &str, columns: &[&str], vary: &[&str], run: &Options) -> FoundFit {
    let mut trial = TrialTexts { file: "table.csv".to_owned(), ..TrialTexts::default() };
    trial.columns = columns.iter().map(|own| format!("{own} = {own}")).collect();
    if name == "simple_motor" {
        trial.start = Some("1 s".to_owned());
    }
    let vary = vary.iter().map(|own| (*own).to_owned()).collect();
    let texts = FitTexts { vary, trials: vec![trial] };
    let mut load = |_: &str| Ok(data.as_bytes().to_vec());
    let compile = CompileOptions::default();
    let question = texts.question(&example(name), &compile, run, false, &mut load).unwrap();
    let found = question.fit(&FitOptions::default()).unwrap_or_else(|own| panic!("{own}"));
    println!("{}", question.write(&found, AnswerFormat::Text));
    assert!(found.fit.converged && found.fit.undetermined.is_empty());
    found
}

const MOTOR: [&str; 6] = ["time", "throttle", "voltage", "torque", "speed", "current"];
const VARY_MOTOR: [&str; 3] =
    ["K_v = 300 .. 3000 rpm/V", "resistance = 0.01 .. 1 Ohm", "I_0 = 0 .. 5 A"];
const BATTERY: [&str; 3] = ["time", "current", "voltage"];
const VARY_BATTERY: [&str; 3] =
    ["resistance = 1 .. 200 mOhm", "full_voltage = 14 .. 18 V", "empty_voltage = 10 .. 16 V"];
/// One turn per minute in rad/s.
const RPM: f64 = PI / 30.0;

/// Speed and current of the supply of a simple motor with `[K_v, resistance, I_0]` in SI units, for a torque at its shaft.
fn simple_motor([k_v, resistance, i_0]: [f64; 3], throttle: f64, v: f64, torque: f64) -> [f64; 2] {
    let current = i_0 + torque * k_v;
    [k_v * (throttle * v - resistance * current), throttle * current]
}

/// The tolerances that the page gives for the battery.
fn exact() -> Options {
    Options { rtol: 1e-9, atol: 1e-11, ..Options::default() }
}

/// The largest error of the values that were found, relative.
fn off(found: &FoundFit, known: [f64; 3]) -> f64 {
    let pairs = found.fit.parameters.iter().zip(known);
    pairs.fold(0.0, |most: f64, (own, known)| {
        assert!(own.interval.is_some());
        println!("{}: {:.1e}", own.name, own.value / known - 1.0);
        most.max((own.value / known - 1.0).abs())
    })
}

/// The values of a simple motor and a simple battery come back from their own curves, which closed forms give here. For the battery, the
/// solver needs smaller errors than by default: with those, 0.01 mV of 16 V hide the last digits of the resistance, as the page says.
#[test]
fn known_values_are_found() {
    let known = [1234.0 * RPM, 0.0876, 0.543];
    let mut text =
        "time [s],throttle,voltage [V],torque [N*m],speed [rad/s],current [A]\n".to_owned();
    for k in 0..60_u32 {
        let throttle = 0.3 + 0.1 * f64::from(k % 8);
        let v = 15.0 - 0.02 * f64::from(k);
        let torque = 0.01 * throttle * f64::from(1 + k % 7);
        let [speed, current] = simple_motor(known, throttle, v, torque);
        writeln!(text, "{},{throttle},{v},{torque},{speed},{current}", k + 1).unwrap();
    }
    let motor = fit("simple_motor", &text, &MOTOR, &VARY_MOTOR, &Options::default());
    assert!(off(&motor, known) < 1e-6);
    // From a small current without load, too.
    let low = [VARY_MOTOR[0], VARY_MOTOR[1], "I_0 = 0 .. 5 A from 0.05 A"];
    assert!(off(&fit("simple_motor", &text, &MOTOR, &low, &Options::default()), known) < 1e-6);

    // The current goes in straight lines, so the charge is a sum of trapezia.
    let pack = [0.0234, 16.5, 13.7];
    let mut text = "time [s],current [A],voltage [V]\n".to_owned();
    let (mut charge, mut before) = (0.0, 0.0);
    for k in 0..120_u32 {
        let current = if k == 0 { 0.0 } else { 4.0 + 6.0 * f64::from(k % 3) };
        charge += 10.0 * f64::midpoint(before, current);
        before = current;
        let open = pack[2] + (pack[1] - pack[2]) * (1.0 - charge / 18_000.0);
        writeln!(text, "{},{current},{}", 10 * k, open - pack[0] * current).unwrap();
    }
    let battery = |run: &Options| fit("simple_battery", &text, &BATTERY, &VARY_BATTERY, run);
    assert!(off(&battery(&exact()), pack) < 1e-6);
    says("--rtol 1e-9 --atol 1e-11\n```");
    assert!(off(&battery(&Options::default()), pack) < 1e-4);
}

/// The root of the mean square and the largest size.
fn sizes(errors: &[f64]) -> [f64; 2] {
    let count = errors.iter().map(|_| 1.0).sum::<f64>();
    let square = errors.iter().map(|own| own * own).sum::<f64>() / count;
    [square.sqrt(), errors.iter().fold(0.0, |most: f64, own| most.max(own.abs()))]
}

#[track_caller]
fn close(name: &str, own: f64, expected: f64, tolerance: f64) {
    assert!((own - expected).abs() <= tolerance, "{name} is {own} instead of {expected}");
}

/// For the detailed motor and battery, the answer has intervals, the mean and the largest error, and the sign that the model is
/// not right. The errors are computed again from the closed forms, and the numbers are those of the page and of the files for
/// rustaerial. A map from which the search starts low gives the same.
#[test]
fn the_error_of_a_simple_model_is_stated() {
    let map = csv(&run("table_motor", 54.0, 1.0));
    let found = fit("simple_motor", &map, &MOTOR, &VARY_MOTOR, &Options::default());
    let values = [0, 1, 2].map(|k| found.fit.parameters[k].value);
    let low = [VARY_MOTOR[0], VARY_MOTOR[1], "I_0 = 0 .. 5 A from 0.1 A"];
    let again = fit("simple_motor", &map, &MOTOR, &low, &Options::default());
    for (own, again) in found.fit.parameters.iter().zip(&again.fit.parameters) {
        let (low, high) = own.interval.unwrap();
        assert!(!own.is_at_bound && low < own.value && own.value < high, "{own:?}");
        close(&own.name, again.value, own.value, 1e-3 * (high - low));
    }
    let shown = |found: &FoundFit, k: usize, unit: f64| {
        let own = &found.fit.parameters[k];
        let (low, high) = own.interval.unwrap();
        [own.value / unit, low / unit, high / unit]
    };
    let [k_v, low, high] = shown(&found, 0, RPM);
    says(&format!("`K_v` | {k_v:.1} rpm/V | {low:.1} to {high:.1} rpm/V | 900 rpm/V |"));
    let [resistance, low, high] = shown(&found, 1, 1e-3);
    says(&format!("| {resistance:.1} mOhm | {low:.1} to {high:.1} mOhm | 100 mOhm |"));
    let [i_0, low, high] = shown(&found, 2, 1.0);
    says(&format!("`I_0` | {i_0:.2} A | {low:.2} to {high:.2} A | 0.6 A |"));
    let file = read("data/rustaerial/drive.xml");
    let motor = format!(
        "kv=\"{k_v:.1} rpm/V\" resistance=\"{resistance:.1} mOhm\" no_load_current=\"{i_0:.3}\""
    );
    assert!(file.contains(&motor), "drive.xml does not have {motor}");
    assert_eq!(found.fit.patterns.len(), 2, "the differences are not random");
    let map = table(&map);
    let column = |name: &str| &map.columns[map.column(name).unwrap()].values;
    let mut errors = [Vec::new(), Vec::new()];
    for k in 1..55 {
        let at = |name: &str| column(name)[k];
        let [speed, current] = simple_motor(values, at("throttle"), at("voltage"), at("torque"));
        errors[0].push(speed - at("speed"));
        errors[1].push(current - at("current"));
    }
    let stated = |own: &Option<FitError>| own.map(|own| [own.mean, own.largest]).unwrap();
    let [speed, current] = [0, 1].map(|k| {
        let (own, again) = (stated(&found.trials[0][k].fitted), sizes(&errors[k]));
        for j in 0..2 {
            close("error of the motor", own[j], again[j], 1e-6 * again[j]);
        }
        own
    });
    says(&format!("{:.1} rad/s in the speed, at most {:.1} rad/s", speed[0], speed[1]));
    says(&format!("{:.2} A in the current, at most {:.2} A", current[0], current[1]));
    let most = ["speed", "current"].map(|name| sizes(column(name))[1]);
    says(&format!("goes up to {:.0} rad/s and {:.0} A", most[0], most[1]));

    let discharge = csv(&run("table_battery", 1296.0, 6.0));
    let found = fit("simple_battery", &discharge, &BATTERY, &VARY_BATTERY, &exact());
    let [resistance, low, high] = shown(&found, 0, 1e-3);
    says(&format!("| `resistance` | {resistance:.2} mOhm | {low:.2} to {high:.2} mOhm |"));
    let battery = format!("resistance=\"{resistance:.2} mOhm\"/>");
    assert!(file.contains(&battery), "drive.xml does not have {battery}");
    let ends = [(1, "full_voltage"), (2, "empty_voltage")].map(|(k, name)| {
        let [own, low, high] = shown(&found, k, 1.0);
        says(&format!("| `{name}` | {own:.3} V | {low:.2} to {high:.2} V |"));
        own
    });
    let line = format!("{:.3} V when full and {:.3} V when empty", ends[0], ends[1]);
    assert!(read("data/rustaerial/flight.csv").contains(&line), "flight.csv does not have {line}");
    let [mean, largest] = stated(&found.trials[0][0].fitted);
    says(&format!("is {mean:.3} V, at most {largest:.3} V"));

    // With the line of a file, which is that of the example, no resistance can be found.
    let found =
        fit("simple_battery", &discharge, &BATTERY, &VARY_BATTERY[..1], &Options::default());
    assert!(found.fit.parameters[0].is_at_bound);
    let [mean, largest] = stated(&found.trials[0][0].fitted);
    says(&format!("with an error of {mean:.2} V, at most {largest:.2} V"));
}

/// The rows of rustaerial: time, throttle, speed and density of the air, and for three drives thrust, current and voltage.
fn rustaerial() -> Vec<[f64; 13]> {
    let text = read("data/rustaerial/flight.csv");
    let lines = text.lines().filter(|line| !line.starts_with('#')).skip(1);
    let row = |line: &str| -> [f64; 13] {
        let all: Vec<f64> = line.split(',').map(|own| own.parse().unwrap()).collect();
        all.try_into().unwrap()
    };
    let rows: Vec<_> = lines.map(row).collect();
    assert_eq!(rows.len(), 380);
    rows
}

/// Voltage without current of the battery when it is full and when it is empty, and its resistance, for the three drives.
const LINES: [[f64; 3]; 3] =
    [[16.8, 12.8, 0.01217], [16.8, 12.8, 0.01073], [16.635, 14.293, 0.01073]];

/// The detailed drive and rustaerial over the same flight. The differences, the charge that is left and the means in
/// parts of the flight are those of the page.
#[test]
fn a_flight_simulator_differs_as_the_page_says() {
    let rows = rustaerial();
    let results = run("flight_to_compare", 1900.0, 5.0);
    let own = |name: &str| results.values(name, None).unwrap()[1..].to_vec();
    let inputs = [own("plan.throttle"), own("plan.speed"), own("plane.air.density")];
    let outputs = [own("plane.thrust"), own("plane.current"), own("plane.voltage")];
    for (k, row) in rows.iter().enumerate() {
        for (j, input) in inputs.iter().enumerate() {
            close("an input of rustaerial", row[j + 1], input[k], 1e-6);
        }
    }

    for (k, (name, unit)) in
        [("Thrust", "N"), ("Current", "A"), ("Voltage", "V")].into_iter().enumerate()
    {
        let mut line = format!("| {name} |");
        for drive in 0..3 {
            let pairs = rows.iter().zip(&outputs[k]);
            let errors: Vec<f64> = pairs.map(|(row, own)| row[4 + 3 * drive + k] - own).collect();
            let [mean, largest] = sizes(&errors);
            write!(line, " {mean:.2} {unit}, {largest:.2} {unit} |").unwrap();
        }
        says(&format!("{line} {:.1} {unit} |", sizes(&outputs[k])[1]));
    }

    // The voltage of a simple battery tells its charge.
    let last = rows.last().unwrap();
    let left = [0, 1, 2].map(|drive| {
        let ([full, empty, resistance], own) = (LINES[drive], &last[4 + 3 * drive..]);
        100.0 * (own[2] + resistance * own[1] - empty) / (full - empty)
    });
    let detailed = 100.0 * own("plane.soc").last().unwrap();
    says(&format!(
        "| Charge at the end, {detailed:.1} % | {:.1} % | {:.1} % | {:.1} % | |",
        left[0], left[1], left[2]
    ));
    let taken = (100.0 - left[2]) / (100.0 - detailed) - 1.0;
    assert!(taken.abs() < 0.02, "the page says 2 %: {taken}");

    // Thrust and current on average, first of the detailed drive.
    let mut thrusts = Vec::new();
    for (name, from, to) in [
        ("Full throttle", 5.0, 15.0),
        ("Climb", 20.0, 400.0),
        ("Cruise", 405.0, 1700.0),
        ("Glide", 1705.0, 1850.0),
    ] {
        let part: Vec<usize> =
            (0..rows.len()).filter(|k| (from..=to).contains(&rows[*k][0])).collect();
        let mean = |value: &dyn Fn(usize) -> f64| {
            part.iter().map(|k| value(*k)).sum::<f64>() / part.iter().map(|_| 1.0).sum::<f64>()
        };
        let digits = if name == "Full throttle" { 1 } else { 2 };
        let mut line = format!("| {name}, {from} s to {to} s |");
        let mut all = Vec::new();
        for drive in 0..4 {
            let [thrust, current] = [0, 1].map(|j| match drive {
                0 => mean(&|k| outputs[j][k]),
                _ => mean(&|k| rows[k][1 + 3 * drive + j]),
            });
            write!(line, " {thrust:.digits$} N, {current:.digits$} A |").unwrap();
            all.push(thrust);
        }
        says(&line);
        thrusts.push(all);
    }
    let more = |part: usize, drive: usize| 100.0 * (thrusts[part][drive] / thrusts[part][0] - 1.0);
    says(&format!("promises {:.0} % more thrust at full throttle", more(0, 1)));
    says(&format!(
        "{:.0} % too high at full throttle and {:.0} % too low in cruise",
        more(0, 3),
        -more(2, 3)
    ));
    says(&format!("the cruise is {:.0} % too weak", -more(2, 2)));

    let winding = own("plane.T_motor");
    let (low, high) = winding
        .iter()
        .fold((f64::INFINITY, 0.0_f64), |(low, high), own| (low.min(*own), high.max(*own)));
    says(&format!("which was {:.0} °C to {:.0} °C here", low - 273.15, high - 273.15));
}

/// The simple motor and battery of the package, with a propeller and an inertia, are the equations of rustaerial: the same flight
/// gives the same thrust, current and voltage. The stored numbers have five digits behind the point. This holds for all three
/// sets of numbers, so they are those of the files and of the page.
#[test]
fn the_simple_models_are_those_of_rustaerial() {
    let flight = read("examples/flight_to_compare.scape");
    let plan = flight.split_once("plan = ").unwrap().1.split_once("plane = ").unwrap().0;
    let sheet = "K_v = {900, 'rpm/V'}, resistance = {100, 'mOhm'}, I_0 = {0.6, 'A'}";
    let found = "K_v = {867.1, 'rpm/V'}, resistance = {167.5, 'mOhm'}, I_0 = {0.211, 'A'}";
    for (drive, motor) in [sheet, found, found].into_iter().enumerate() {
        let [full, empty, resistance] = LINES[drive];
        let sections = format!(
            "components
                plan = {plan}
                air = propulsion.air.atmosphere;
                pack = propulsion.simple.battery(full_voltage = {{{full}, 'V'}}, empty_voltage = {{{empty}, 'V'}}, resistance = {{{resistance}, 'Ohm'}});
                motor = propulsion.simple.motor({motor});
                turning = inertia(inertia = {{5.35e-5, 'kg*m^2'}});
                propeller = propulsion.air.propeller(air = propulsion.air.air_source.given);
              end
              connections
                connect(plan.throttle, motor.throttle); connect(plan.speed, propeller.wind);
                connect(plan.height, air.height); connect(air.density, propeller.density); connect(air.sound, propeller.sound);
                connect(pack.p, motor.p); connect(pack.n, motor.n, *);
                connect(motor.R, turning.I, propeller.A); connect(motor.C, *); connect(propeller.P, *);
              end"
        );
        let mut bench = Bench::new(PACKS, &sections);
        let mut errors = [Vec::new(), Vec::new(), Vec::new()];
        for row in rustaerial() {
            bench.to(row[0]);
            for (k, name) in ["propeller.thrust", "pack.current", "pack.v"].iter().enumerate() {
                errors[k].push(bench.value(name) - row[4 + 3 * drive + k]);
            }
        }
        let sizes = errors.map(|own| sizes(&own));
        println!("drive {drive}: {sizes:?}");
        assert!(sizes.iter().all(|own| own[1] < 2e-5), "{sizes:?}");
    }
    says("agree with rustaerial within 0.00002 N, A and V");
}
