//! Fits to measurements in steps, answered on this computer.
#![cfg(feature = "fit")]

use std::fmt::Write as _;

use rustscape::analysis::FitOptions;
use rustscape::session::{AnswerFormat, CompileOptions, FitTexts, Options, Project};
use rustscape_web::Engine;
use serde_json::{Value, json};

const COOLING: &str = include_str!("../../../docs/tutorial/measurement/cooling.scape");
const REST: &str = include_str!("../../../docs/tutorial/measurement/rest.json");
const CELLS: [(&str, &str); 3] = [
    ("cell-2.csv", include_str!("../../../docs/tutorial/measurement/cell-2.csv")),
    ("cell-3.csv", include_str!("../../../docs/tutorial/measurement/cell-3.csv")),
    ("cell-4.csv", include_str!("../../../docs/tutorial/measurement/cell-4.csv")),
];
/// Two parameters of which only the product is known.
const BOTH: &str = r#"{"vary": ["R = 1 .. 100 K/W", "C = 10 .. 200 J/K"], "trials": [{
    "file": "cell-2.csv", "set": ["start = 43.6 degC"], "columns":
    ["time = time_s in s", "surface = surface_degC in degC", "chamber = chamber_degC in degC"]}]}"#;
/// Something that grows and never bends as the measured values do.
const WRONG: &str = "component wrong
  parameters
    slope = {1, 'V/s'};
  end
  variables
    v = {value = {0, 'V'}, priority = priority.high};
  end
  equations
    der(v) == slope;
  end
end
";

/// A table with decimal commas and gaps, about a cell that cools in a chamber whose
/// temperature is measured too.
fn commas() -> String {
    let mut text = String::from("t;body (°C);air (°C)\nmin;;\n");
    for k in 0..40 {
        let time = 0.25 * f64::from(k);
        let error = 0.05 * f64::from((k * 7919) % 13 - 6);
        let body = 21.0 + 22.0 * (-60.0 * time / 150.0).exp() + error;
        let body = if k % 9 == 4 { String::new() } else { format!("{body:.2}") };
        writeln!(text, "{time};{body};{}", if k % 2 == 0 { 21.0 } else { 21.1 }).unwrap();
    }
    text.replace('.', ",")
}

fn bent() -> String {
    let mut text = String::from("t [s],v [V]\n");
    for k in 0..30 {
        let time = 0.1 * f64::from(k);
        writeln!(text, "{time:.1},{:.3}", 1.0 - (-time).exp()).unwrap();
    }
    text
}

fn ask(engine: &mut Engine, action: &Value) -> Value {
    let request = json!({"do": "fit", "action": action});
    serde_json::from_slice(&engine.answer(request.to_string().as_bytes())).unwrap()
}

fn with(tables: &[(&str, &str)]) -> Engine {
    let mut engine = Engine::new();
    for (name, text) in tables {
        engine.file(name, Some(text.as_bytes().to_vec()));
    }
    engine
}

fn begin(engine: &mut Engine, text: &str, question: &str) -> Value {
    ask(engine, &json!({"act": "begin", "plan": {"text": text}, "question": question}))
}

/// Goes on to the end, and says how many steps there were.
fn end(engine: &mut Engine) -> (Value, usize) {
    for count in 0.. {
        let answer = ask(engine, &json!({"act": "advance"}));
        assert_eq!(answer["ok"], true, "{answer}");
        if answer["done"] == true {
            return (answer, count);
        }
    }
    unreachable!()
}

/// The answer without steps, as the command line has it.
fn alone(name: &str, text: &str, question: &str, tables: &[(&str, &str)]) -> [String; 2] {
    let model = Project::from_text(&format!("{name}.scape"), text).model(None, &[]).unwrap();
    let mut texts = FitTexts::default();
    texts.read(question).unwrap();
    let mut load = |file: &str| {
        let own = tables.iter().find(|own| own.0 == file).unwrap();
        Ok(own.1.as_bytes().to_vec())
    };
    let (compile, run) = (CompileOptions::default(), Options::default());
    let question = texts.question(&model, &compile, &run, false, &mut load).unwrap();
    let found = question.fit(&FitOptions::default()).unwrap();
    [AnswerFormat::Text, AnswerFormat::Json].map(|own| question.write(&found, own))
}

#[test]
fn the_answers_are_those_of_the_command_line() {
    let (commas, bent) = (commas(), bent());
    let commas = [("a.csv", &*commas)];
    let measured = r#"{"vary": ["R = 1 .. 100 K/W from 8 K/W"], "trials": [{"file": "a.csv",
        "columns": ["time = t", "surface = body", "chamber = air"], "check": ["7 .. 10 min"]}]}"#;
    let bent = [("v.csv", &*bent)];
    let wrong =
        r#"{"vary": ["slope"], "trials": [{"file": "v.csv", "columns": ["time = t", "v = v"]}]}"#;
    for (name, text, question, tables, code, part) in [
        ("cooling", COOLING, REST, &CELLS[..], "not-random", "R = 17.1965 K/W"),
        ("cooling", COOLING, BOTH, &CELLS[..1], "not-determined", "R and C hide each other"),
        ("cooling", COOLING, measured, &commas, "", "4 missing"),
        ("wrong", WRONG, wrong, &bent, "not-random", "slope = "),
    ] {
        let mut engine = with(tables);
        let begun = begin(&mut engine, text, question);
        assert_eq!(begun["ok"], true, "{begun}");
        let (answer, steps) = end(&mut engine);
        let expected = alone(name, text, question, tables);
        let own = [&answer["text"], &answer["answer"]].map(|own| own.as_str().unwrap().to_owned());
        assert_eq!(own, expected);
        assert!(own[0].contains(part), "{}", own[0]);
        let full: Value = serde_json::from_str(&own[1]).unwrap();
        assert_eq!(full["evaluations"], steps);
        let codes = answer["messages"].as_array().unwrap();
        assert!(code.is_empty() || codes.iter().any(|own| own["code"] == code), "{codes:?}");
        // Each value has its time and what is computed for it.
        let series = begun["series"].as_array().unwrap();
        assert_eq!(series.len(), answer["after"].as_array().unwrap().len());
        for (own, after) in series.iter().zip(answer["after"].as_array().unwrap()) {
            let count = own["times"].as_array().unwrap().len();
            assert_eq!(own["used"].as_str().unwrap().len(), count);
            for other in [&own["measured"], &own["before"], after] {
                assert_eq!(other.as_array().unwrap().len(), count, "{own}");
            }
        }
        // The fit is over, and nobody goes on with it.
        assert_eq!(ask(&mut engine, &json!({"act": "advance"}))["ok"], false);
    }
}

#[test]
fn a_fit_ends_early_with_its_best_parameters() {
    let mut engine = with(&CELLS);
    begin(&mut engine, COOLING, REST);
    let first = ask(&mut engine, &json!({"act": "advance"}));
    assert_eq!((&first["done"], &first["now"]), (&json!(false), &json!([5.0])), "{first}");
    let second = ask(&mut engine, &json!({"act": "advance"}));
    assert!(second["sum"].as_f64() < first["sum"].as_f64());
    let answer = ask(&mut engine, &json!({"act": "finish"}));
    let own: Value = serde_json::from_str(answer["answer"].as_str().unwrap()).unwrap();
    assert_eq!((&own["converged"], &own["evaluations"]), (&json!(false), &json!(2)));
    assert_eq!(own["parameters"][0]["value"], second["now"][0]);
}

#[test]
fn tables_say_how_they_were_understood() {
    let doubtful = "t [s];x [m];x [m]\n0;1,234;1\n1;2,345;\n";
    let mut engine = with(&[("b.csv", doubtful), ("c.csv", "nothing\n"), ("a.csv", &commas())]);
    let question = r#"{"trials": [{"file": "b.csv"}, {"file": "c.csv"}, {"file": "d.csv"},
        {"file": "b.csv", "reading": {"decimal": ","}}, {"file": "a.csv"}]}"#;
    let answer = ask(&mut engine, &json!({"act": "tables", "question": question}));
    let all = answer["tables"].as_array().unwrap();
    assert_eq!(all[0]["questions"][0]["choice"], "decimal", "{answer}");
    let keys = all[0]["columns"].as_array().unwrap().iter().map(|own| &own["key"]);
    assert_eq!(keys.collect::<Vec<_>>(), ["t", "column 2", "column 3"]);
    assert!(all[1]["trouble"].as_str().unwrap().contains("`c.csv`"), "{answer}");
    assert_eq!(all[2]["trouble"], "the table `d.csv` is not open");
    assert_eq!(
        (&all[3]["questions"], &all[3]["columns"][1]["highest"]),
        (&json!([]), &json!(2.345))
    );
    assert_eq!((&all[4]["decimal"], &all[4]["columns"][1]["missing"]), (&json!(","), &json!(4)));
}

#[test]
fn all_mistakes_are_found_at_once() {
    let mut engine = with(&CELLS);
    let question = r#"{"vary": ["R = 1 .. 9 kg", "C = 10 .. 200 J/K", "Q"], "trials": [
        {"file": "cell-2.csv", "columns": ["time = time_s", "surface = surface_degC in K/W",
            "chamber = chamber_degC in degC", "nothing = time_s in s"]},
        {"file": "cell-3.csv", "columns": ["time = time_s in s", "surface = surface_degC in degC"],
            "check": ["7"]},
        {"file": "cell-4.csv", "columns": ["time = time_s in s", "surface = surface_degC in degC"]}]}"#;
    let action = json!({"act": "check", "plan": {"text": COOLING}, "question": question});
    let answer = ask(&mut engine, &action);
    let has = |own: &Value, part: &str| assert!(own.as_str().unwrap().contains(part), "{own}");
    has(&answer["vary"][0], "unit");
    assert_eq!(answer["vary"][1], Value::Null);
    has(&answer["vary"][2], "`Q`");
    let [first, second, third] = &answer["trials"].as_array().unwrap()[..] else { panic!() };
    has(&first["columns"][0], "does not say its unit");
    has(&first["columns"][1], "`surface` is in `degC`, but column `surface_degC`");
    assert_eq!((&first["columns"][2], &first["rest"]), (&Value::Null, &Value::Null));
    has(&first["columns"][3], "`nothing`");
    has(&second["rest"], "`7` is not a span of time");
    assert_eq!(third, &json!({"columns": [null, null], "rest": null}));
}

#[test]
fn damaged_tables_never_break_the_engine() {
    let whole = CELLS[0].1.as_bytes();
    let mut engine = Engine::new();
    let question = REST.replace("cell-3", "cell-2").replace("cell-4", "cell-2");
    let mut good = 0;
    // Cut anywhere, with bytes that are no text, or with other separators.
    for k in 0..whole.len() {
        let mut bytes = whole.to_vec();
        match k % 5 {
            0 => bytes.truncate(k),
            1 => bytes[k] = 0xff,
            2 => bytes[k] = b'\n',
            3 => bytes[k] = b'"',
            _ => bytes[k] = 0,
        }
        engine.file("cell-2.csv", Some(bytes));
        for act in ["tables", "check", "begin"] {
            // Half of them is enough for what takes longer.
            if act == "tables" || k % 7 == 0 {
                let plan = json!({"text": COOLING});
                let answer =
                    ask(&mut engine, &json!({"act": act, "plan": plan, "question": question}));
                let has_reason =
                    answer["messages"][0]["text"].as_str().is_some_and(|own| !own.is_empty());
                assert!(answer["ok"] == true || has_reason, "{k}: {answer}");
                good += usize::from(act == "begin" && answer["ok"] == true);
            }
        }
    }
    assert!(good > 5, "{good}");
    engine.file("cell-2.csv", Some(whole.to_vec()));
    assert_eq!(begin(&mut engine, COOLING, &question)["ok"], true);
}

#[test]
fn a_long_measurement_names_the_command() {
    let mut text = String::from("t [s],v [V]\n");
    for k in 0..100_001 {
        writeln!(text, "{k},{}", k % 10).unwrap();
    }
    let mut engine = with(&[("v.csv", &text)]);
    let question =
        r#"{"vary": ["slope"], "trials": [{"file": "v.csv", "columns": ["time = t", "v = v"]}]}"#;
    let answer = begin(&mut engine, WRONG, question);
    let own = &answer["messages"][0];
    assert_eq!(own["code"], "too-large", "{answer}");
    assert!(own["help"].as_str().unwrap().contains("rustscape fit"));
}

#[test]
fn a_question_that_cannot_begin_has_a_reason() {
    let mut engine = with(&CELLS[..1]);
    for (action, part) in [
        (
            json!({"act": "begin", "plan": {"text": COOLING}, "question": REST}),
            "`cell-3.csv` is not open",
        ),
        (json!({"act": "begin", "plan": {"text": COOLING}, "question": "{}"}), "needs a parameter"),
        (
            json!({"act": "begin", "plan": {"text": COOLING}, "question": "["}),
            "the file with the question",
        ),
        (json!({"act": "begin", "plan": {"text": "component"}, "question": BOTH}), ""),
        (json!({"act": "check", "question": BOTH}), "needs the plan"),
        (json!({"act": "advance"}), "no fit was begun"),
        (json!({"act": "finish"}), "no fit was begun"),
        (json!({"act": "dance"}), "not known"),
    ] {
        let answer = ask(&mut engine, &action);
        assert_eq!(answer["ok"], false, "{answer}");
        assert!(answer["messages"][0]["text"].as_str().unwrap().contains(part), "{answer}");
    }
    assert_eq!(ask(&mut engine, &json!({"act": "drop"}))["ok"], true);
}

#[test]
fn values_come_in_the_units_of_the_text() {
    let text = "component charging
  components
    supply = foundation.electrical.sources.dc_voltage(v0 = {1, 'V'});
    ground = foundation.electrical.elements.reference();
    R = foundation.electrical.elements.resistor(R = {2, 'kOhm'});
    C = foundation.electrical.elements.capacitor(c = {100, 'uF'}, vc = {value = {0, 'V'}, priority = priority.high});
  end
  connections
    connect(supply.p, R.p);
    connect(R.n, C.p);
    connect(supply.n, C.n, ground.V);
  end
end
";
    let mut table = String::from("t [s],v [V]\n");
    for k in 0..30 {
        let time = 0.02 * f64::from(k);
        writeln!(table, "{time:.2},{:.6}", 1.0 - (-time / 0.15).exp()).unwrap();
    }
    let question = r#"{"vary": ["R.R = 0.1 .. 10 kOhm"], "trials":
        [{"file": "a.csv", "columns": ["time = t", "C.v = v"]}]}"#;
    let mut engine = with(&[("a.csv", &table)]);
    let begun = begin(&mut engine, text, question);
    assert_eq!(begun["ok"], true, "{begun}");
    assert_eq!(begun["units"], json!(["Ohm"]));
    let own = &end(&mut engine).0["values"][0];
    assert_eq!((&own["name"], &own["unit"]), (&json!("R.R"), &json!("kOhm")));
    assert!((own["value"].as_f64().unwrap() - 1.5).abs() < 1e-3, "{own}");
    // The other quotes are the same.
    let mut engine = with(&[("a.csv", &table)]);
    begin(&mut engine, &text.replace("'kOhm'", "\"kOhm\""), question);
    assert_eq!(end(&mut engine).0["values"][0], *own);
}

#[test]
fn the_first_curves_are_those_of_the_model_as_it_is() {
    let whole = REST.replace("100 K/W\"", "100 K/W from 8 K/W\"");
    let mut engine = with(&CELLS);
    let plain = begin(&mut engine, COOLING, REST);
    let begun = begin(&mut engine, COOLING, &whole);
    assert!(begun["series"][0]["before"].is_array(), "{begun}");
    assert_eq!(begun["series"], plain["series"], "where the search starts is not in the text");
    assert_eq!(begun["failed"], Value::Null);
    assert_eq!(ask(&mut engine, &json!({"act": "advance"}))["now"], json!([8.0]));
}

#[test]
fn a_model_that_fails_as_it_is_has_a_reason() {
    // It has no value after one second, but with a smaller parameter it has.
    let text = "component burst
  parameters
    k = {1, '1/s'};
  end
  variables
    x = {value = 1, priority = priority.high};
  end
  equations
    der(x) == k*x^2;
  end
end
";
    let mut engine = with(&[("a.csv", "t [s],x\n0,1\n1,1.11\n2,1.25\n3,1.43\n")]);
    let question = r#"{"vary": ["k = 0.01 .. 2 1/s from 0.2 1/s"], "trials":
        [{"file": "a.csv", "columns": ["time = t", "x = x"]}]}"#;
    let begun = begin(&mut engine, text, question);
    assert_eq!((&begun["ok"], &begun["series"][0]["before"]), (&json!(true), &Value::Null));
    assert!(begun["failed"].as_str().is_some_and(|own| !own.is_empty()), "{begun}");
    // The fit does not need this run.
    let value = end(&mut engine).0["values"][0]["value"].as_f64().unwrap();
    assert!((value - 0.1).abs() < 1e-3, "{value}");
}
