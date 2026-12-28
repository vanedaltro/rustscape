//! Questions about parameters, and answers where the truth is known.

use std::fmt::Write;

use rustscape::analysis::FitOptions;
use rustscape::session::{
    AnswerFormat, CompileOptions, Error, FitQuestion, FitTexts, FoundFit, Model, Options, PointUse,
    Project, TrialTexts,
};

/// `x` follows `u`, times a gain that consists of two factors.
const LAG: &str = "component lag
  inputs
    u = {1, 'V'};
  end
  parameters
    tau = {2, 's'};
    a = {2, '1'};
    b = {1.5, '1'};
    offset = {0, 'V'};
  end
  variables
    x = {value = {0, 'V'}, priority = priority.high};
    y = {0, 'mV'};
    T = {293.15, 'K'};
  end
  equations
    tau*der(x) == a*b*u - x;
    y == x + offset;
    T == {293.15, 'K'} + x*{1, 'K/V'};
  end
end";

fn model() -> Model {
    Project::from_text("lag.scape", LAG).model(None, &[]).unwrap()
}

fn trial(columns: &[&str]) -> TrialTexts {
    TrialTexts {
        file: "a.csv".to_owned(),
        columns: columns.iter().map(ToString::to_string).collect(),
        ..TrialTexts::default()
    }
}

fn ask(vary: &[&str], trials: Vec<TrialTexts>, files: &[&str]) -> Result<FitQuestion, Error> {
    let vary = vary.iter().map(ToString::to_string).collect();
    let run = Options { rtol: 1e-8, atol: 1e-8, ..Options::default() };
    let mut files = files.iter();
    let mut load = |_: &str| Ok(files.next().unwrap().as_bytes().to_vec());
    FitTexts { vary, trials }.question(&model(), &CompileOptions::default(), &run, false, &mut load)
}

fn solve(vary: &[&str], trials: Vec<TrialTexts>, files: &[&str]) -> (FitQuestion, FoundFit) {
    let question = ask(vary, trials, files).unwrap_or_else(|own| panic!("{own}"));
    let found = question.fit(&FitOptions::default()).unwrap_or_else(|own| panic!("{own}"));
    (question, found)
}

/// The answer of a lag with a gain to straight lines, from rest.
fn answer(points: &[(f64, f64)], gain: f64, tau: f64, time: f64) -> f64 {
    let mut x = 0.0;
    for pair in points.windows(2) {
        let [(from, u), (to, next)] = [pair[0], pair[1]];
        let rate = gain * (next - u) / (to - from);
        let length = time.min(to) - from;
        let rest = gain * u - rate * tau;
        x = rest + rate * length + (x - rest) * (-length / tau).exp();
        if time <= to {
            return x;
        }
    }
    let (last, u) = points[points.len() - 1];
    gain * u + (x - gain * u) * (-(time - last) / tau).exp()
}

const INPUT: [(f64, f64); 5] = [(0.0, 0.0), (1.0, 2.0), (1.5, 2.0), (3.0, -1.0), (6.0, 0.5)];

/// Rows with the input where it is known, and the answer everywhere.
fn measured(tau: f64, mut change: impl FnMut(usize, f64) -> f64) -> String {
    let mut text = String::from("t [ms];supply_V;out (mV)\n");
    for k in 0..=60 {
        let time = 0.1 * f64::from(k);
        let input = INPUT.iter().find(|own| (own.0 - time).abs() < 1e-9);
        let input = input.map_or(String::new(), |own| own.1.to_string());
        let out = change(usize::try_from(k).unwrap(), answer(&INPUT, 3.0, tau, time));
        writeln!(text, "{};{input};{}", 1000.0 * time, 1000.0 * out).unwrap();
    }
    text.replace('.', ",")
}

const COLUMNS: [&str; 3] = ["time = t", "u = supply_V in V", "y = out"];

#[test]
fn a_measured_input_gives_the_known_parameters() {
    let file = measured(0.8, |_, own| own);
    let (question, found) =
        solve(&["tau = 0.1 .. 10 s", "a from 1.9"], vec![trial(&COLUMNS)], &[&file]);
    let value =
        |name: &str| found.fit.parameters.iter().find(|own| own.name == name).unwrap().value;
    assert!((value("tau") - 0.8).abs() < 1e-6 && (value("a") - 2.0).abs() < 1e-6, "{found:?}");
    assert!(found.fit.converged && found.notes.is_empty(), "{:?}", found.notes);
    let own = &question.trials()[0];
    assert_eq!((own.inputs[0].name.as_str(), own.run.options().stop), ("u", 6.0));
    assert_eq!(own.inputs[0].missing, 56);
    assert_eq!(own.series[0].unit(), "mV");
    let text = question.write(&found, AnswerFormat::Text);
    assert!(text.contains("tau = 0.8 s, between") && text.contains("61 values fitted"), "{text}");
    assert!(text.contains("u: 56 missing"), "{text}");
    let curves = question.curves(&found);
    assert_eq!(curves.lines().count(), 62);
    let last = curves.lines().last().unwrap();
    assert!(last.starts_with("a.csv,y,mV,62,6.0,") && last.ends_with(",fit"), "{last}");
}

/// Numbers that depend only on the last ones, nearly normal.
fn noise(state: &mut u64) -> f64 {
    let mut sum = -6.0;
    for _ in 0..12 {
        *state =
            state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        sum += f64::from(u32::try_from(*state >> 32).unwrap()) / f64::from(u32::MAX);
    }
    sum
}

#[test]
fn intervals_contain_the_truth_and_good_fits_get_no_warning() {
    let mut state = 1;
    let (mut inside, mut notes) = ([0; 2], 0);
    for _ in 0..100 {
        let file = measured(0.8, |_, own| own + 0.02 * noise(&mut state));
        let mut own = trial(&COLUMNS);
        own.check = vec!["4500 .. 6000".to_owned()];
        let (_, found) = solve(&["tau = 0.1 .. 10 s", "a from 1.9"], vec![own], &[&file]);
        for ((own, truth), count) in found.fit.parameters.iter().zip([0.8, 2.0]).zip(&mut inside) {
            let (low, high) = own.interval.unwrap();
            *count += i32::from(low < truth && truth < high);
        }
        notes += found.notes.len();
    }
    assert!(inside.iter().all(|own| (90..=99).contains(own)), "{inside:?}");
    assert_eq!(notes, 0);
}

#[test]
fn parameters_that_hide_each_other_have_no_interval() {
    let file = measured(0.8, |_, own| own);
    let vary = ["a from 1", "tau = 0.1 .. 10 s", "b from 1"];
    let (question, found) = solve(&vary, vec![trial(&COLUMNS)], &[&file]);
    assert_eq!(found.fit.undetermined, [["a", "b"]]);
    let known: Vec<bool> = found.fit.parameters.iter().map(|own| own.interval.is_some()).collect();
    assert_eq!(known, [false, true, false]);
    let text = question.write(&found, AnswerFormat::Text);
    assert!(text.contains("a and b hide each other"), "{text}");
    let csv = question.write(&found, AnswerFormat::Csv);
    assert!(csv.contains(",,,not-determined\n"), "{csv}");
}

#[test]
fn too_little_data_is_said() {
    let file = "t [s];y [V]\n0;0\n1;1,1\n2;1,8\n";
    let columns = trial(&["time = t", "y = y"]);
    let (_, found) = solve(&["tau from 1 s", "a", "offset"], vec![columns.clone()], &[file]);
    let codes: Vec<_> = found.notes.iter().filter_map(|own| own.code.as_deref()).collect();
    assert_eq!(codes, ["too-few-values"]);
    assert!(found.fit.parameters.iter().all(|own| own.interval.is_none()));
    let question = ask(&["tau", "a", "b", "offset"], vec![columns], &[file]).unwrap();
    let error = question.fit(&FitOptions::default()).unwrap_err();
    assert!(error.message().contains("cannot determine 4 parameters"), "{error}");
}

#[test]
fn a_wrong_model_fails_where_it_was_not_fitted() {
    // A second time constant that the model does not have.
    let file = measured(0.8, |k, own| {
        own + 0.4 * answer(&INPUT, 1.0, 0.1, 0.1 * f64::from(u32::try_from(k).unwrap()))
    });
    let mut own = trial(&COLUMNS);
    own.check = vec!["2500 .. ".to_owned()];
    own.leave_out = vec![".. 0".to_owned()];
    let (question, found) = solve(&["tau = 0.1 .. 10 s", "a"], vec![own], &[&file]);
    let own = &found.trials[0][0];
    assert_eq!((own.fitted.unwrap().count, own.checked.unwrap().count), (24, 36));
    assert!(own.fails_check, "{own:?}");
    let codes: Vec<_> = found.notes.iter().filter_map(|own| own.code.as_deref()).collect();
    assert!(codes.contains(&"check-failed"), "{:?}", found.notes);
    assert_eq!(question.trials()[0].series[0].points[0].used, PointUse::None);
    let text = question.write(&found, AnswerFormat::Text);
    assert!(text.contains("36 values for checking") && text.contains("1 value left out"), "{text}");
}

/// With few values, the error of a good fit is small by chance now and then, so that
/// others look much larger.
#[test]
fn few_values_are_no_reason_to_blame_the_model() {
    let mut state = 7;
    for round in 0..300 {
        let mut file = String::from("t [s];y [V]\n");
        for k in 0..42 {
            // Long after the step, only the gain matters.
            let time = 20.0 + f64::from(k);
            writeln!(file, "{time};{}", 3.0 + 0.1 * noise(&mut state)).unwrap();
        }
        let mut own = trial(&["time = t", "y = y"]);
        own.check = vec!["21.5 ..".to_owned()];
        own.start = Some("0".to_owned());
        let (_, found) = solve(&["a from 1.9"], vec![own], &[&file]);
        assert_eq!(found.trials[0][0].fitted.unwrap().count, 2);
        assert!(!found.trials[0][0].fails_check, "{round}: {found:?}");
    }
}

#[test]
fn trials_have_their_own_values() {
    let file = |gain: f64| {
        let row = |k: i32| {
            let time = 0.5 * f64::from(k);
            format!("{time} {}\n", gain * (1.0 - (-time / 0.8).exp()))
        };
        format!("# time[s] y[V]\n{}", (0..12).map(row).collect::<String>())
    };
    let with = |set: &[&str], only_checks| TrialTexts {
        set: set.iter().map(ToString::to_string).collect(),
        only_checks,
        name: Some(set[0].to_owned()),
        ..trial(&["y = y"])
    };
    // The time needs no text if its column is called so.
    let trials = vec![
        with(&["b = 1", "u = 2000 mV"], false),
        with(&["b = 4"], true),
        with(&["b = 2", "u = 3 V"], false),
    ];
    let files = [file(4.0), file(8.0), file(12.0)];
    let files: Vec<&str> = files.iter().map(String::as_str).collect();
    let (_, found) = solve(&["tau", "a from 1"], trials, &files);
    assert!((found.fit.parameters[1].value - 2.0).abs() < 1e-5, "{found:?}");
    assert_eq!(found.trials.len(), 3);
    assert!(found.trials[1][0].fitted.is_none() && found.trials[1][0].checked.is_some());
    assert_eq!(found.notes, []);
}

#[test]
fn gaps_leave_the_other_values_of_a_row() {
    let file = "time [s],y [V],T [degC]\n0,0,20\n1,,21.1\n2,1.9,\n3,2.3,22.3\n4,2.5,22.6\n";
    let (question, found) =
        solve(&["tau", "a"], vec![trial(&["y = y", "T = T +- 0.5 K"])], &[file]);
    let own = &question.trials()[0].series;
    assert_eq!([own[0].missing, own[1].missing], [1, 1]);
    assert_eq!([own[0].points.len(), own[1].points.len()], [4, 4]);
    assert_eq!(own[1].points[1].measured, 21.1 + 273.15);
    assert_eq!((own[1].deviation, own[1].points[2].line), (Some(0.5), 5));
    assert!(question.write(&found, AnswerFormat::Text).contains("4 values fitted, "));
}

#[test]
fn runs_begin_where_the_question_says() {
    let start = |file: &str, start: Option<&str>| {
        let mut own = trial(&["time = t", "y = y", "u = u"]);
        own.start = start.map(str::to_owned);
        ask(&["tau"], vec![own], &[file]).map(|own| {
            let own = &own.trials()[0];
            (
                own.series[0].points.iter().map(|own| own.time).collect::<Vec<_>>(),
                own.run.options().stop,
            )
        })
    };
    let far = "t [s];y [V];u [V]\n100;0;1\n101;1;1\n102;2;1\n";
    let error = start(far, None).unwrap_err();
    assert_eq!(error.code(), "unknown-start");
    assert_eq!(start(far, Some("first")).unwrap(), (vec![0.0, 1.0, 2.0], 2.0));
    assert_eq!(start(far, Some("101 s")).unwrap().0, [0.0, 1.0]);
    assert_eq!(start(far, Some("0")).unwrap().0, [100.0, 101.0, 102.0]);
    let before = "t [s];y [V];u [V]\n-1;0;1\n0;1;1\n1;2;1\n";
    assert_eq!(start(before, None).unwrap_err().code(), "unknown-start");
    assert_eq!(start(before, Some("0 ms")).unwrap().0, [0.0, 1.0]);
    let clock = "t;y [V];u [V]\n23:59:59;0;1\n00:00:01;1;1\n00:00:02;2;1\n";
    assert_eq!(start(clock, None).unwrap().0, [0.0, 2.0, 3.0]);
    assert_eq!(start(clock, Some("00:00:01")).unwrap().0, [0.0, 1.0]);
    assert_eq!(start(clock, Some("23:59:58")).unwrap().0, [1.0, 3.0, 4.0]);
    assert!(start(clock, Some("1 s")).unwrap_err().help().unwrap().contains("`23:59:59`"));
    // A start is read like the column.
    let months =
        "t;y [V];u [V]\n02/03/2026 12:00;0;1\n02/04/2026 12:00;1;1\n02/13/2026 12:00;2;1\n";
    let day = 86400.0;
    assert_eq!(start(months, Some("02/04/2026 12:00")).unwrap().0, [0.0, 9.0 * day]);
    let short = "t;y [V];u [V]\n9:59.5;0;1\n10:00.0;1;1\n10:00.5;2;1\n";
    assert_eq!(start(short, Some("10:00")).unwrap().0, [0.0, 0.5]);
    let zones = "t;y [V];u [V]\n2026-01-01T10:00:00+02:00;0;1\n2026-01-01T10:00:01+02:00;1;1\n";
    assert_eq!(start(zones, Some("2026-01-01T08:00:01Z")).unwrap().0, [0.0]);
    assert_eq!(start(zones, Some("2026-01-01T10:00:00")).unwrap_err().code(), "invalid-question");
}

#[test]
fn mistakes_are_refused_with_a_reason() {
    let good = "t [s];y [V];z;n_mV\n0;0,5;1;5\n1;1;2;6\n2;1,5;3;7\n";
    let refused = |vary: &[&str], columns: &[&str], file: &str| {
        let error = ask(vary, vec![trial(columns)], &[file]).unwrap_err();
        let help = error.help().unwrap_or_default().to_owned();
        (error.code().to_owned(), format!("{} {help}", error.message()))
    };
    for (vary, columns, code, part) in [
        ("tau", &["time = t", "y = nothing"][..], "unknown-name", "no column `nothing`"),
        ("tau", &["time = t", "w = y"], "unknown-name", "`w`"),
        ("w", &["time = t", "y = y"], "unknown-name", "`w`"),
        ("tau", &["time = t", "y = t"], "unit-mismatch", "`y` is in `mV`"),
        ("tau", &["time = t", "y = y in degC"], "unit-mismatch", "in `degC`"),
        ("tau", &["time = t", "y = y in blob"], "invalid-unit", "`blob`"),
        ("tau", &["time = t", "y = z"], "unknown-unit", "y = z in mV"),
        ("tau", &["time = t", "y = n_mV"], "unknown-unit", "it can be `mV`"),
        ("tau", &["time = y", "y = y"], "unit-mismatch", "`time`"),
        ("tau", &["y = y"], "invalid-question", "which column"),
        ("tau", &["time = t"], "nothing-measured", "no measured value"),
        ("tau", &["time = t", "y = y", "y = z in V"], "invalid-question", "two columns"),
        ("tau", &["time = t", "y = y +- 3 s"], "unit-mismatch", "deviation"),
        ("tau", &["time = t", "y = y +- -3"], "invalid-question", "deviation"),
        ("tau", &["time = t", "u = y +- 1 V", "y = y"], "invalid-question", "exact"),
        ("tau", &["time = t", "y"], "invalid-question", "does not name a column"),
        ("u", &["time = t", "u = y", "y = y"], "invalid-question", "`u` is to be found"),
        ("tau = 5 .. 1 s", &["time = t", "y = y"], "invalid-question", "range"),
        ("tau = 1 .. 5 s from 9 s", &["time = t", "y = y"], "invalid-question", "outside"),
        ("tau = 1, 2 s", &["time = t", "y = y"], "invalid-question", "needs a range"),
    ] {
        let (found, text) = refused(&[vary], columns, good);
        assert!(found == code && text.contains(part), "{vary} {columns:?}: {found}: {text}");
    }
    let columns = &["time = t", "y = y"];
    for (file, code, part) in [
        ("t [s];y [V]\n0;1,234\n1;2,345\n", "ambiguous-table", "two meanings"),
        ("t [s];y [V]\n0;1\n2;2\n1;3\n", "times-decrease", "line 4"),
        ("t [s];y [V]\n0;1\n1;?!\n2;3\n3;4\n", "unreadable-cell", "`?!` in line 3"),
        ("t [s];y [V]\n12:30;1\n12:31;2\n", "ambiguous-table", "minutes"),
    ] {
        let error = ask(&["tau"], vec![trial(columns)], &[file]).unwrap_err();
        let text = format!("{error}");
        assert!(error.code() == code && (text.contains(part) || part == "two meanings"), "{text}");
    }
}

/// At a motor, `1/min` has turns, but for the units it is a number of radians.
#[test]
fn turns_are_not_taken_for_radians() {
    let text = "component motor
  parameters
    k = {1, '1'};
  end
  variables
    w = {0, 'rad/s'};
    f = {0, 'Hz'};
  end
  equations
    w == k*{100, 'rad/s'};
    f == k*{100, 'Hz'};
  end
end";
    let model = Project::from_text("motor.scape", text).model(None, &[]).unwrap();
    let ask = |column: &str| {
        let trials = vec![trial(&["time = t", column])];
        let texts = FitTexts { vary: vec!["k".to_owned()], trials };
        let file = "t [s];n [1/min];m [rpm]\n0;1000;1000\n1;1000;1000\n";
        let mut load = |_: &str| Ok(file.as_bytes().to_vec());
        let (compile, run) = (CompileOptions::default(), Options::default());
        let question = texts.question(&model, &compile, &run, false, &mut load)?;
        Ok::<f64, Error>(question.trials()[0].series[0].points[0].measured)
    };
    let error = ask("w = n").unwrap_err();
    assert_eq!(error.code(), "unknown-unit");
    assert!(error.help().unwrap().contains("`w = n in rpm`"), "{error}");
    let speed = 1000.0 * std::f64::consts::TAU / 60.0;
    for (column, expected) in [
        ("w = n in rpm", speed),
        ("w = m", speed),
        ("w = n in 1/min", 1000.0 / 60.0),
        ("f = n", 1000.0 / 60.0),
    ] {
        assert!((ask(column).unwrap() / expected - 1.0).abs() < 1e-14, "{column}");
    }
}

#[test]
fn files_with_questions_are_read() {
    let mut texts = FitTexts::default();
    let text = r#"{
        "vary": ["tau = 0.1 .. 10 s"],
        "trials": [
            { "file": "a.csv", "columns": ["time = t in s"], "reading": { "decimal": ",", "names": 2 } },
            { "file": "b.csv", "name": "b", "use": "check", "start": "first", "set": ["a = 1"],
              "leave_out": ["1 .. 2 s"], "check": ["3 .. s"], "reading": { "missing": ["x", "y"] } }
        ]
    }"#;
    texts.read(text).unwrap();
    assert_eq!((texts.vary.len(), texts.trials.len()), (1, 2));
    assert_eq!(
        (texts.trials[0].reading.decimal, texts.trials[0].reading.names),
        (Some(','), Some(2))
    );
    let own = &texts.trials[1];
    assert!(own.only_checks && own.reading.missing == ["x", "y"], "{own:?}");
    for (text, part) in [
        ("{", "the file with the question"),
        (r#"{"goals": []}"#, "`goals` has no meaning"),
        (r#"{"vary": [1]}"#, "list of texts"),
        (r#"{"trials": [1]}"#, "list of objects"),
        (r#"{"trials": [{}]}"#, "needs a `file`"),
        (r#"{"trials": [{"file": 1}]}"#, "must be a text"),
        (r#"{"trials": [{"colour": 1}]}"#, "`leave_out`"),
        (r#"{"trials": [{"use": "no"}]}"#, "`fit` or `check`"),
        (r#"{"trials": [{"reading": {"decimal": ";"}}]}"#, "`decimal`"),
    ] {
        let error = FitTexts::default().read(text).unwrap_err();
        assert!(error.code() == "invalid-question" && error.message().contains(part), "{error}");
    }
}
