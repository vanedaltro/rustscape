//! The energy of a year for a body with a damper in waves, against what the linear
//! equations give in the frequency domain.

#![cfg(feature = "site")]

use rustscape::analysis::{Experiment, measure};
use rustscape::session::{
    AnswerFormat, CompileOptions, DesignTexts, Measure, MeasuredTable, OptimiseOptions, Options,
    Project, SeaShape, SeaState, SiteSearch, SiteStudy, SweepOptions, TableReading,
};
use rustscape::solver::Settings;
use rustscape::waves::{
    Coefficients, FitOptions, Floating, Heave, Hull, Memory, Motion, ReadOptions, Sea, SeaOptions,
    Spectrum, open,
};

/// The mass in kg with the water that moves along, the stiffness in N/m, the damping of
/// the take-off and that of other losses in N*s/m, and the force in N of a wave of 1 m.
const BODY: [f64; 5] = [4e5, 6e5, 1.2e5, 3e4, 5e5];

fn text() -> String {
    let [mass, stiffness, damping, lost, push] = BODY;
    format!(
        "component buoy
    parameters
        frequencies = {{1, 'rad/s'}};
        heights = {{0, 'm'}};
        phases = {{0, 'rad'}};
        soft_start = {{1, 's'}};
        damping = {{{damping:?}, 'N*s/m'}};
        highest = {{100, 'm'}};
    end
    outputs
        absorbed = {{0, 'W'}};
        delivered = {{0, 'W'}};
    end
    variables
        z = {{value = {{0, 'm'}}, priority = priority.high}};
        v = {{value = {{0, 'm/s'}}, priority = priority.high}};
    end
    equations
        assert(max(heights) < highest, 'the sea is too high');
        let
            grown = if time < soft_start, 0.5 - 0.5*cos({{pi, 'rad'}}*time/soft_start) else 1 end;
            push = {{{push:?}, 'N/m'}}*grown*sum(heights .* cos(frequencies*time + phases));
        in
            der(z) == v;
            {{{mass:?}, 'kg'}}*der(v) == push - {{{stiffness:?}, 'N/m'}}*z - (damping + {{{lost:?}, 'N*s/m'}})*v;
        end
        absorbed == damping*v^2;
        delivered == 0.8*absorbed;
    end
end
"
    )
}

/// The mean power of the take-off in a wave of 1 m with a frequency.
fn power(frequency: f64, damping: f64) -> f64 {
    let [mass, stiffness, _, lost, push] = BODY;
    let (a, b) = (stiffness - mass * frequency * frequency, frequency * (damping + lost));
    0.5 * damping * (push * frequency).powi(2) / (a * a + b * b)
}

fn state(height: f64, period: f64, hours: f64) -> SeaState {
    SeaState { height, period, direction: None, hours, line: None }
}

fn study(states: Vec<SeaState>, shape: SeaShape) -> SiteStudy {
    let run = Options { rtol: 1e-7, atol: 1e-9, ..Options::default() };
    SiteStudy { states, shape, run, ..SiteStudy::default() }
}

fn project() -> Project {
    Project::from_text("buoy.scape", &text())
}

/// Four states of regular waves, on both sides of the resonance at 5.1 s.
fn regular() -> SiteStudy {
    let states = vec![
        state(1.0, 4.0, 1500.0),
        state(1.5, 5.2, 3260.0),
        state(2.0, 7.5, 3000.0),
        state(3.5, 11.0, 1000.0),
    ];
    study(states, SeaShape::Regular)
}

/// A year with a damping in regular waves, in Wh.
fn year(damping: f64) -> f64 {
    let one = |own: &SeaState| {
        let amplitude = 0.5 * own.height;
        own.hours * amplitude * amplitude * power(std::f64::consts::TAU / own.period, damping)
    };
    regular().states.iter().map(one).sum()
}

#[test]
fn the_energy_is_the_sum_of_power_times_hours_and_each_state_is_listed() {
    let study = study(vec![state(1.0, 5.0, 5000.0), state(2.0, 8.0, 3760.0)], SeaShape::Regular);
    let found = project().site_yield(&study).unwrap();
    let powers: Vec<f64> = found.states.iter().map(|own| own.absorbed.unwrap().mean).collect();
    let sum = powers[0] * 5000.0 + powers[1] * 3760.0;
    let energy = found.absorbed().unwrap();
    assert!((energy.watt_hours / sum - 1.0).abs() < 1e-14 && energy.hours == 8760.0);
    // What is delivered is told apart from what is taken from the waves.
    let delivered = found.delivered().unwrap().watt_hours;
    assert!((delivered / (0.8 * sum) - 1.0).abs() < 1e-9);
    assert!(found.notes.is_empty(), "{:?}", found.notes);

    let text = found.write(AnswerFormat::Text);
    assert!(text.contains("absorbed: `absorbed`, the power taken from the waves"), "{text}");
    assert!(text.contains("delivered: `delivered`, the power delivered"), "{text}");
    assert!(text.contains("twice the energy of these seas"), "{text}");
    let csv = found.write(AnswerFormat::Csv);
    let rows: Vec<Vec<&str>> = csv.lines().map(|own| own.split(',').collect()).collect();
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|own| own.len() == rows[0].len()), "{csv}");
    for (row, power) in rows[1..].iter().zip(&powers) {
        assert_eq!(row[7].parse::<f64>().unwrap(), *power);
    }
    let json: serde_json::Value = serde_json::from_str(&found.write(AnswerFormat::Json)).unwrap();
    assert_eq!(json["states"].as_array().unwrap().len(), 2);
}

#[test]
fn regular_waves_give_the_power_of_the_closed_form_in_all_states() {
    let study = regular();
    let found = project().site_yield(&study).unwrap();
    for own in &found.states {
        let amplitude = 0.5 * own.state.height;
        let known =
            amplitude * amplitude * power(std::f64::consts::TAU / own.state.period, BODY[2]);
        let mean = own.absorbed.unwrap();
        assert!((mean.mean / known - 1.0).abs() < 1e-4, "{} {known}", mean.mean);
        assert!(mean.margin.is_none() && mean.change.abs() < 1e-3 * known);
        // Whole periods, and an even number of them.
        let count = own.averaged / own.state.period;
        assert!((0.5 * count - (0.5 * count).round()).abs() < 1e-9, "{count}");
    }
    assert!((found.absorbed().unwrap().watt_hours / year(BODY[2]) - 1.0).abs() < 1e-4);
}

#[test]
fn irregular_waves_give_the_sum_over_the_spectrum() {
    let mut study =
        study(vec![state(1.5, 6.0, 5000.0), state(2.5, 9.0, 3760.0)], SeaShape::Irregular(3.3));
    study.seeds = 8;
    study.length = Some(1500.0);
    let found = project().site_yield(&study).unwrap();
    let mut sum = 0.0;
    for own in &found.states {
        // The variance of the height in each small band, times the power for it.
        let spectrum = Spectrum::jonswap(own.state.height, own.state.period, 3.3).unwrap();
        let step = 1e-3;
        let known: f64 = (1..8000)
            .map(|k| f64::from(k) * step)
            .map(|w| 2.0 * spectrum.density(w) * step * power(w, BODY[2]))
            .sum();
        sum += known * own.state.hours;
        let mean = own.absorbed.unwrap();
        let (margin, deviation) = (mean.margin.unwrap(), mean.deviation.unwrap());
        println!("{} +- {margin} ({deviation}), {known}", mean.mean);
        assert!((mean.mean - known).abs() < margin, "{} {margin} {known}", mean.mean);
        assert!(margin < 0.06 * known && deviation > 0.0);
        assert_eq!((mean.seas, own.seeds.len()), (8, 8));
    }
    let year = found.absorbed().unwrap();
    assert!((year.watt_hours - sum).abs() < year.margin.unwrap(), "{year:?} {sum}");
    // No sea is used twice.
    let mut seeds: Vec<u64> = found.states.iter().flat_map(|own| own.seeds.clone()).collect();
    seeds.dedup();
    assert_eq!(seeds, (1..=16).collect::<Vec<u64>>());
}

#[test]
fn the_best_damping_is_that_of_a_direct_search() {
    let mut texts = DesignTexts::default();
    texts.vary("damping = 10 .. 1000 kN*s/m");
    let search = SiteSearch {
        texts,
        search: OptimiseOptions { starts: 2, tolerance: 1e-5, ..OptimiseOptions::default() },
        ..SiteSearch::default()
    };
    let found = project().site_optimise(&regular(), &search).unwrap();
    // Every damping from 10 to 1000 kN*s/m in steps of 0.1 kN*s/m.
    let all = (0..=9900).map(|k| 1e4 + 100.0 * f64::from(k));
    let best = all.max_by(|a, b| year(*a).total_cmp(&year(*b))).unwrap();
    let own = found.found.best().value("damping").unwrap();
    println!("{own} {best}");
    assert!((own / best - 1.0).abs() < 3e-3, "{own} {best}");
    // The goal is what is delivered, and its mean over the hours that the site has.
    assert_eq!(found.goal, "delivered");
    let energy = found.best.delivered().unwrap();
    // With so little damping, the state at resonance is still settling by some 1e-4.
    assert!((energy.watt_hours / (0.8 * year(best)) - 1.0).abs() < 3e-4);
    let goal = found.found.best().goals[0].value.unwrap();
    assert!((goal / energy.mean_power() - 1.0).abs() < 1e-6, "{goal} {energy:?}");
    assert!(energy.watt_hours > found.before.delivered().unwrap().watt_hours);
    assert!(found.fresh.is_none() && found.is_good());
}

#[test]
fn a_design_meets_the_same_seas_and_then_others() {
    let mut study =
        study(vec![state(1.5, 6.0, 5000.0), state(2.5, 9.0, 3760.0)], SeaShape::Irregular(3.3));
    (study.seeds, study.waves, study.length) = (2, 40, Some(200.0));
    study.run = Options { rtol: 1e-5, atol: 1e-7, ..Options::default() };
    let mut texts = DesignTexts::default();
    texts.vary("damping = 50, 100, 200, 400 kN*s/m");
    texts.limit("max(z) <= 100 m");
    let search = SiteSearch { texts, absorbed: true, ..SiteSearch::default() };
    let answers = [1, 4].map(|threads| {
        let sweep = SweepOptions { threads, ..SweepOptions::default() };
        let found =
            project().site_optimise(&SiteStudy { sweep, ..study.clone() }, &search).unwrap();
        // The list is computed with the same seas as the year.
        let own = found.found.best().value("damping").unwrap();
        for damping in [5e4, 1e5, 2e5, 4e5] {
            let overrides = vec![("damping".to_owned(), format!("{damping:?} N*s/m"))];
            let other = project().site_yield(&SiteStudy { overrides, ..study.clone() }).unwrap();
            let (best, other) = (found.best.absorbed().unwrap(), other.absorbed().unwrap());
            if damping == own {
                assert!((other.watt_hours / best.watt_hours - 1.0).abs() < 1e-12);
            } else {
                assert!(other.watt_hours < best.watt_hours, "{damping} {own}");
            }
        }
        assert_eq!(found.goal, "absorbed");
        let fresh = found.fresh.as_ref().unwrap();
        assert_eq!(fresh.states[0].seeds, [5, 6]);
        found.write(AnswerFormat::Json) + &found.write(AnswerFormat::Text)
    });
    // To the last digit, whatever the number of processors.
    assert_eq!(answers[0], answers[1]);
}

#[test]
fn the_number_of_threads_does_not_change_a_year() {
    let mut study =
        study(vec![state(1.5, 6.0, 5000.0), state(2.5, 9.0, 3760.0)], SeaShape::Irregular(1.0));
    (study.seeds, study.waves, study.length) = (3, 50, Some(120.0));
    let answers = [1, 2, 7].map(|threads| {
        study.sweep = SweepOptions { threads, ..SweepOptions::default() };
        let found = project().site_yield(&study).unwrap();
        found.write(AnswerFormat::Json)
    });
    assert!(answers.iter().all(|own| *own == answers[0]));
}

#[test]
fn a_state_that_fails_is_named_and_not_counted() {
    let mut study = regular();
    study.overrides = vec![("highest".to_owned(), "1.7 m".to_owned())];
    study.states.push(state(1.0, 6.0, 0.0));
    let found = project().site_yield(&study).unwrap();
    let failed: Vec<usize> = found.failed().map(|(k, _)| k).collect();
    assert_eq!(failed, [3]);
    assert!(found.states[3].errors[0].message.contains("too high"), "{:?}", found.states[3]);
    let known: f64 =
        found.states[..3].iter().map(|own| own.absorbed.unwrap().mean * own.state.hours).sum();
    let energy = found.absorbed().unwrap();
    assert!((energy.watt_hours / known - 1.0).abs() < 1e-14 && energy.hours == 7760.0);
    let notes: Vec<&str> = found.notes.iter().map(|own| own.message.as_str()).collect();
    assert_eq!(notes, ["the energy of the year lacks 1000.0 h, because these states failed: 4"]);
    let text = found.write(AnswerFormat::Text);
    assert!(text.contains("failed") && text.contains("in 7760 h"), "{text}");
    // A state without hours is listed, but nothing is computed for it.
    assert!(!found.states[4].is_known() && found.states[4].errors.is_empty());
    let csv = found.write(AnswerFormat::Csv);
    assert!(csv.lines().last().unwrap().ends_with("no hours"), "{csv}");

    // If all fail, the energy is not known, which is not the same as none.
    let overrides = vec![("highest".to_owned(), "0.1 m".to_owned())];
    let none = project().site_yield(&SiteStudy { overrides, ..study.clone() }).unwrap();
    assert!(none.absorbed().is_none() && none.delivered().is_none());
    let text = none.write(AnswerFormat::Text);
    assert!(text.contains("energy absorbed: not known") && !text.contains("0 h:"), "{text}");
    let json: serde_json::Value = serde_json::from_str(&none.write(AnswerFormat::Json)).unwrap();
    assert!(json["absorbed"].is_null() && json["failed"].as_array().unwrap().len() == 4);

    // A search does not begin with it.
    let mut texts = DesignTexts::default();
    texts.vary("damping = 10 .. 1000 kN*s/m");
    let error = project()
        .site_optimise(&study, &SiteSearch { texts, ..SiteSearch::default() })
        .unwrap_err();
    assert!(error.message().starts_with("state 4: "), "{error}");
}

#[test]
fn what_a_mean_cannot_say_is_said() {
    let mut study = study(vec![state(1.5, 6.0, 4000.0)], SeaShape::Irregular(3.3));
    (study.seeds, study.waves, study.length) = (1, 30, Some(60.0));
    let found = project().site_yield(&study).unwrap();
    let notes: Vec<&str> = found.notes.iter().map(|own| own.message.as_str()).collect();
    assert!(
        notes[0].contains("4000.0 h") && notes[0].contains("4760.0 h are missing"),
        "{notes:?}"
    );
    assert!(notes[1].contains("one sea only"), "{notes:?}");
    assert!(found.absorbed().unwrap().margin.is_none());
    // A short mean that begins with the soft start has not settled.
    let mut study = regular();
    (study.soft_start, study.skip, study.length) = (Some(1.0), Some(1.0), Some(5.0));
    let found = project().site_yield(&study).unwrap();
    assert!(found.notes.iter().any(|own| own.message.contains("still changes")));

    let wrong = |change: &dyn Fn(&mut SiteStudy)| {
        let mut study = regular();
        change(&mut study);
        project().site_yield(&study).unwrap_err().message().to_owned()
    };
    assert!(wrong(&|own| own.skip = Some(1.0)).contains("still grow"));
    assert!(wrong(&|own| own.states.clear()).contains("at least one state"));
    assert!(wrong(&|own| own.absorbed = Some("z".into())).contains("is no power"));
    assert!(wrong(&|own| own.delivered = Some("none".into())).contains("no variable `none`"));
    let sea = |own: &mut SiteStudy| own.overrides = vec![("heights".into(), "1 m".into())];
    assert!(wrong(&sea).contains("belongs to the sea"));
    let turned = |own: &mut SiteStudy| own.states[0].direction = Some(0.5);
    let found = {
        let mut study = regular();
        turned(&mut study);
        project().site_yield(&study).unwrap()
    };
    assert!(found.states[0].errors[0].message.contains("`directions`"));
}

fn read(text: &str, given: &[&str], sharpness: Option<f64>) -> Result<Vec<SeaState>, String> {
    let table = MeasuredTable::read("site.csv", text.as_bytes(), &TableReading::default()).unwrap();
    let given: Vec<String> = given.iter().map(ToString::to_string).collect();
    let found = SeaState::read(&table, &given, sharpness);
    found.map(|own| own.0).map_err(|error| error.message().to_owned())
}

#[test]
fn tables_are_read_with_their_units_and_periods() {
    let own = read("Hs [m],Tp [s],Dir [deg],hours [h]\n1.5,8,90,4000\n2,10,-45,4760\n", &[], None);
    let own = own.unwrap();
    assert_eq!((own[0].height, own[0].period, own[0].hours), (1.5, 8.0, 4000.0));
    assert!((own[1].direction.unwrap() + std::f64::consts::FRAC_PI_4).abs() < 1e-15);
    assert_eq!(own[1].line, Some(3));
    let own = read("wave height (cm);period;hours\n150;8;100\n50;7;20\n", &[], None).unwrap();
    assert!((own[0].height - 1.5).abs() < 1e-15 && own[0].direction.is_none());

    // The energy period of the spectrum of Pierson and Moskowitz is 0.857 of that of its
    // peak, and the one between crossings 0.710.
    let table = "a,Te,hours\n1,8.572,1\n2,6,1\n";
    let own = read(table, &["height = a"], Some(1.0)).unwrap();
    assert!((own[0].period - 10.0).abs() < 0.01, "{}", own[0].period);
    let own = read("Hs,Tz,hours\n1,7.104,1\n2,6,1\n", &[], Some(1.0)).unwrap();
    assert!((own[0].period - 10.0).abs() < 0.02, "{}", own[0].period);
    // Regular waves have the period of the table.
    assert!((read(table, &["height = a"], None).unwrap()[0].period - 8.572).abs() < 1e-15);

    let wrong = |text: &str, given: &[&str]| read(text, given, None).unwrap_err();
    assert!(wrong("a,Tp,hours\n1,8,1\n1,9,1\n", &[]).contains("known as the height"));
    assert!(wrong("Hs,Tp,share\n1,8,1\n1,9,1\n", &[]).contains("hours in a year"));
    assert!(wrong("Hs,Tp,hours\n1,8,1\n1,,1\n", &[]).contains("line 3"));
    assert!(wrong("Hs,Tp,hours\n1,8,1\n1,9,-1\n", &[]).contains("line 3"));
    assert!(wrong("Hs,H,Tp,hours\n1,1,8,1\n1,2,9,1\n", &[]).contains("several columns"));
    assert!(wrong("Hs [s],Tp,hours\n1,8,1\n1,9,1\n", &[]).contains("cannot be converted"));
    assert!(wrong("Hs,Tp,hours\n1,8,1\n1,9,1\n", &["size = Hs"]).contains("what a column is"));
}

/// Means from a time on, with their derivatives.
#[test]
fn a_mean_leaves_out_the_start() {
    let text = "component ramp
    parameters
        p = 2;
        first = {1, 's'};
        second = {3, 's'};
    end
    variables
        x = 0;
        early = 0;
        late = 0;
        s = {value = {0, 's'}, priority = priority.high};
    end
    equations
        der(s) == 1;
        x == p*s/{1, 's'};
        early == if s > first, 1 else 0 end;
        late == if s > second, 1 else 0 end;
    end
end";
    let project = Project::from_text("ramp.scape", text);
    let names = ["p", "first", "second"];
    let model = project.model(None, &[]).unwrap();
    let model = model.compile(&CompileOptions::adjustable(&names)).unwrap();
    let settings =
        Settings { relative_tolerance: 1e-9, absolute_tolerance: 1e-9, ..Settings::default() };
    let experiment = Experiment::new(model.inner().clone()).until(4.0).with_settings(settings);
    let means = ["x", "early", "late"].map(|name| Measure::mean_from(name, 2.0));
    let found = measure(&experiment, &means, &names).unwrap();
    let expected = [(6.0, [3.0, 0.0, 0.0]), (1.0, [0.0; 3]), (0.5, [0.0, 0.0, -0.5])];
    for (row, (mean, slopes)) in expected.into_iter().enumerate() {
        let own = found.readings[row].value.unwrap();
        assert!((own - mean).abs() < 1e-6, "{own} {mean}");
        for (column, slope) in slopes.into_iter().enumerate() {
            let own = found.slopes[(row, column)];
            assert!((own - slope).abs() < 1e-5, "{row} {column}: {own} {slope}");
        }
    }
    let late = measure(&experiment, &[Measure::mean_from("x", 4.0)], &[]).unwrap_err();
    assert!(late[0].message.contains("has no mean from 4 s"), "{late:?}");
}

/// A sea that takes the place of another one gives the same motion, to the last bit, as a
/// body that was written with it.
#[test]
fn another_sea_is_as_good_as_the_one_that_was_written() {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let sphere = data.join("../../docs/examples/water/sphere");
    let buoy = data.join("../rustscape-waves/tests/data/one_body.nc");
    for (file, motions) in [
        (sphere, &[Motion::Heave][..]),
        (buoy.clone(), &[Motion::Heave]),
        (buoy, &[Motion::Surge, Motion::Heave, Motion::Pitch]),
    ] {
        let mut own = open(&file, &ReadOptions::default()).unwrap();
        own = own.repair(&own.check()).unwrap().coefficients;
        let places: Vec<usize> = motions.iter().map(|k| Coefficients::place(0, *k)).collect();
        let options = FitOptions { error: 0.1, accept: true, ..FitOptions::default() };
        let memory = Memory::fit(&own, &places, &options).unwrap();
        let base = SeaOptions { soft_start: 5.0, waves: 12, ..SeaOptions::of(&own) };
        let one = Sea::regular(0.1, 5.0, &base).unwrap();
        let other = Spectrum::jonswap(0.2, 6.0, 3.3).unwrap();
        let other = Sea::irregular(&other, &SeaOptions { soft_start: 3.0, ..base }).unwrap();
        let mechanism = own.bodies[0].name == "buoy";
        let write = |sea: &Sea| {
            let hull = Hull { body: 0, inertia: Some([2e5; 3]), ..Hull::default() };
            let (coefficients, memory, sea) = (&own, &memory, Some(sea));
            let text = if mechanism {
                Floating { name: "body", coefficients, hulls: &[hull], memory, sea }.text()
            } else {
                Heave { name: "body", coefficients, body: 0, memory, mass: None, sea }.text()
            };
            text.unwrap()
        };
        let run = |text: &str, overrides: &[(&str, &str)]| {
            let project = Project::from_text("body.scape", text);
            let model = project.model(None, overrides).unwrap_or_else(|error| panic!("{error}"));
            let model = model.compile(&CompileOptions::default()).unwrap();
            let mut run = model.simulate(&Options::until(12.0)).unwrap();
            run.run().unwrap();
            let name = match motions {
                _ if !mechanism => "z",
                [_] => "buoy_joint.q",
                _ => "buoy_joint.q2",
            };
            run.results().values(name, None).unwrap()
        };
        let text = write(&one);
        let has = |name: &str| text.contains(&format!("{name} = {{"));
        assert_eq!(has("moments"), motions.len() > 1);
        assert!(has("frequencies") && has("delays"));
        let settings = other.settings(has, Some((&own, &[0]))).unwrap();
        let settings: Vec<(&str, &str)> =
            settings.iter().map(|(name, value)| (*name, &**value)).collect();
        let (own, known) = (run(&text, &settings), run(&write(&other), &[]));
        assert!(known.iter().any(|own| own.abs() > 1e-3));
        assert_eq!(own, known);
    }
}
