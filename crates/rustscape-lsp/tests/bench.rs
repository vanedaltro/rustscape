//! Conversations about tests that stand beside models.

mod client;

use std::fs;

use client::{Client, text_of};
use rustscape::session::{TestOptions, run_tests};
use serde_json::{Value, json};

const HEATER: &str = "component heater
  parameters
    load = 1;
    tau = {10, 's'};
  end
  variables
    T = {value = {20, 'degC'}, priority = priority.high};
  end
  equations
    tau*der(T) == {load*80, 'K'} - (T - {20, 'degC'});
  end
end
";

/// One of two cases fails, a name is misspelt, an error comes and another one does not, and
/// of two stored curves one leaves its tolerance.
const TESTS: &str = "stop = \"30 s\"

[[test]]
name = \"stays cool\"
cases = [\"light: load = 0.5\", \"heavy: load = 1\"]
limits = [\"max(T) <= 80 degC\"]

[[test]]
name = \"a name\"
limits = [\"max(t) <= 80 degC\"]

[[test]]
name = \"an error comes\"
set = [\"moment = 1 V\"]
error = \"unknown-name\"

[[test]]
name = \"no error comes\"
error = \"singular\"

[[test]]
name = \"other steps\"
max-step = \"100 ms\"
curves = [\"T within 0.1 K\"]

[[test]]
name = \"other values\"
set = [\"load = 1.1\"]
curves = [\"T within 0.1 K\"]
";

const WATER: &str = include_str!("../../../docs/examples/mechanisms/buoy.scape");
const FLOATS: &str =
    "stop = \"2 s\"\n[[test]]\nname = \"gives power\"\nlimits = [\"max(wake.power) <= 1 W\"]\n";
const ENDLESS: &str = "component endless\n variables\n \
    x = {value = 1, priority = priority.high};\n y = {value = 0, priority = priority.high};\n \
    end\n equations\n der(x) == {1e4, '1/s'}*y;\n der(y) == -{1e4, '1/s'}*x;\n end\nend\n";
const LONG: &str = "stop = \"1e6 s\"\n[[test]]\nname = \"long\"\nlimits = [\"max(x) <= 2\"]\n";

const FILE: &str = "heater.test.toml";

/// A project whose stored curves are those of the model with its usual values.
fn project(name: &str) -> Client {
    let files = [
        ("heater.scape", HEATER),
        (FILE, TESTS),
        ("sea/buoy.scape", WATER),
        ("sea/buoy.test.toml", FLOATS),
        ("sea/bad.test.toml", "stop = = 1\n"),
    ];
    let directory = Client::directory(name, &files);
    let options = |update| TestOptions { update, ..TestOptions::default() };
    // The curve of both tests is that of the usual values.
    let usual = TESTS.replace("load = 1.1", "load = 1");
    fs::write(directory.join(FILE), usual).unwrap();
    run_tests(&[directory.join(FILE)], &options(true)).unwrap();
    fs::write(directory.join(FILE), TESTS).unwrap();
    start(Client::with_arguments(&directory, &[]))
}

/// Begins the conversation as an editor that shows progress and commands above lines.
fn start(mut client: Client) -> Client {
    let folder = json!({ "uri": client.uri(""), "name": "test" });
    let answer = client.request(
        "initialize",
        json!({
            "processId": null,
            "workspaceFolders": [folder],
            "capabilities": {
                "window": { "workDoneProgress": true },
                "workspace": { "codeLens": { "refreshSupport": true } },
            },
        }),
    );
    let abilities = &answer["capabilities"];
    assert_eq!(abilities["executeCommandProvider"]["commands"], json!(["rustscape.runTests"]));
    client.notify("initialized", json!({}));
    client
}

fn run(client: &mut Client, arguments: &Value) -> Value {
    let params = json!({ "command": "rustscape.runTests", "arguments": arguments });
    client.request("workspace/executeCommand", params)
}

fn codes(list: &[Value]) -> Vec<&str> {
    list.iter().map(|own| own["code"].as_str().unwrap()).collect()
}

fn titles(client: &mut Client) -> Vec<String> {
    let params = json!({ "textDocument": { "uri": client.uri(FILE) } });
    let all = client.request("textDocument/codeLens", params);
    let title = |own: &Value| own["command"]["title"].as_str().unwrap().to_owned();
    all.as_array().unwrap().iter().map(title).collect()
}

#[test]
fn the_server_and_the_command_have_the_same_results() {
    let mut client = project("tests-same");
    let mut answer = run(&mut client, &json!([]));
    let report = run_tests(&[&client.directory], &TestOptions::default()).unwrap();
    assert_eq!(answer["text"].take(), report.to_text());
    answer.as_object_mut().unwrap().remove("text");
    // Every number with all its digits.
    assert_eq!(answer, serde_json::from_str::<Value>(&report.to_json()).unwrap());
    let counts = ["passed", "failed", "broken"].map(|name| answer[name].as_u64().unwrap());
    assert_eq!(counts, [3, 4, 2], "{}", report.to_text());

    // Files that nobody has opened have their messages as well.
    let list = client.wait("sea/buoy.test.toml", |_, list| !list.is_empty());
    let message = list[0]["message"].as_str().unwrap();
    assert!(message.starts_with("wanted at most 1 W, but got 168533 W at 1.26105 s"), "{message}");
    assert_eq!(text_of(FLOATS, &list[0]["range"]), "\"max(wake.power) <= 1 W\"");
    let list = client.wait("sea/bad.test.toml", |_, list| !list.is_empty());
    assert_eq!(codes(&list), ["invalid-toml"]);
    assert_eq!(client.end(), Some(0));
}

#[test]
fn mistakes_show_while_somebody_types() {
    let mut client = project("tests-typing");
    client.open(FILE);
    let list = client.wait(FILE, |_, list| !list.is_empty());
    assert_eq!(codes(&list), ["unknown-name"]);
    assert_eq!(text_of(TESTS, &list[0]["range"]), "\"max(t) <= 80 degC\"");
    assert!(list[0]["message"].as_str().unwrap().contains("help: similar names: `T`"));

    // Every message is that of the command.
    let report = run_tests(&[client.directory.join(FILE)], &TestOptions::default()).unwrap();
    let broken = report.runs().find(|own| own.test == "a name").unwrap();
    assert!(list[0]["message"].as_str().unwrap().starts_with(&broken.messages[0].message));

    client.change(FILE, 2, &TESTS.replace("max(t)", "max(T)"));
    client.wait(FILE, |version, list| *version == 2 && list.is_empty());
    client.change(FILE, 3, &TESTS.replace("stop = \"30 s\"", "stop = 30 s"));
    let list = client.wait(FILE, |version, _| *version == 3);
    assert_eq!(codes(&list), ["invalid-toml"]);
    assert_eq!(list[0]["range"]["start"]["line"], 0);
    client.change(FILE, 4, &TESTS.replace("max(t)", "max(T)").replace("limits", "limit"));
    let list = client.wait(FILE, |version, _| *version == 4);
    assert_eq!(codes(&list)[0], "invalid-test", "{list:?}");

    // A mistake in the model stands once at the first test that it stops, and in the model.
    client.change(FILE, 5, &TESTS.replace("max(t)", "max(T)"));
    client.wait(FILE, |version, list| *version == 5 && list.is_empty());
    client.open("heater.scape");
    client.change("heater.scape", 2, &HEATER.replace("load*80", "lod*80"));
    client.wait("heater.scape", |_, list| !list.is_empty());
    let list = client.wait(FILE, |_, list| !list.is_empty());
    assert_eq!(codes(&list), ["unknown-name"], "{list:?}");
    assert_eq!(text_of(TESTS, &list[0]["range"]), "\"stays cool\"");
    client.change("heater.scape", 3, HEATER);
    client.wait(FILE, |_, list| list.is_empty());
    // A file with tests is no text in Verilog.
    let params = json!({ "textDocument": { "uri": client.uri(FILE) } });
    assert_eq!(client.request("textDocument/formatting", params), json!([]));
    assert_eq!(client.end(), Some(0));
}

#[test]
fn a_failed_test_stands_at_its_limit_until_something_changes() {
    let mut client = project("tests-failed");
    client.open(FILE);
    client.wait(FILE, |_, list| list.len() == 1);
    let all = titles(&mut client);
    let first = ["Run all 6 tests", "Run all 2 cases", "Run `light`", "Run `heavy`", "Run test"];
    assert_eq!(all[..5], first);
    let uri = client.uri(FILE);
    let answer = run(&mut client, &json!([uri, "stays cool", "heavy"]));
    assert_eq!((&answer["passed"], &answer["failed"]), (&json!(0), &json!(1)), "{answer}");
    let is_failed = |list: &[Value]| codes(list).contains(&"failed-test");
    let list = client.wait(FILE, |_, list| is_failed(list));
    let own = list.iter().find(|own| own["code"] == "failed-test").unwrap();
    assert_eq!(text_of(TESTS, &own["range"]), "\"max(T) <= 80 degC\"");
    let wanted =
        "wanted at most 80 degC, but got 96.017 degC at 30 s\nin the test `stays cool / heavy`";
    assert_eq!(own["message"], wanted);
    assert_eq!(titles(&mut client)[2..4], ["Run `light`", "Run `heavy` (failed)"]);

    // It goes with a change of the tests, of the model, of a file that nobody has opened,
    // and of a stored curve.
    client.change(FILE, 2, &TESTS.replace("80 degC", "81 degC"));
    client.wait(FILE, |version, list| *version == 2 && !is_failed(list));
    let fails = |client: &mut Client| {
        run(client, &json!([uri]));
        let list = client.wait(FILE, |_, list| is_failed(list));
        assert_eq!(codes(&list).iter().filter(|own| **own == "failed-test").count(), 3);
    };
    fails(&mut client);
    client.open("heater.scape");
    client.change("heater.scape", 2, &HEATER.replace("80, 'K'", "90, 'K'"));
    client.wait(FILE, |_, list| !is_failed(list));
    client.change("heater.scape", 3, HEATER);
    for path in ["sea/buoy.scape", "heater.test/other-values.csv"] {
        fails(&mut client);
        let text = client.stored(path).replacen('2', "3", 1);
        fs::write(client.directory.join(path), text).unwrap();
        let changes = json!([{ "uri": client.uri(path), "type": 2 }]);
        client.notify("workspace/didChangeWatchedFiles", json!({ "changes": changes }));
        client.wait(FILE, |_, list| !is_failed(list));
    }
    assert!(titles(&mut client).iter().all(|own| !own.contains("failed")));
    assert_eq!(client.end(), Some(0));
}

#[test]
fn a_run_holds_up_nothing_and_ends_when_it_is_asked_to() {
    let files = [("endless.scape", ENDLESS), ("endless.test.toml", LONG), ("heater.scape", HEATER)];
    let directory = Client::directory("tests-long", &files);
    let mut client = start(Client::with_arguments(&directory, &[]));
    client.open("endless.test.toml");
    let params = json!({ "command": "rustscape.runTests" });
    let begins = |message: &Value| message["params"]["value"]["kind"] == "begin";
    let id = client.ask("workspace/executeCommand", params.clone());
    let token = client.until(begins)["params"]["token"].clone();
    // Other questions have their answers while it goes on, and mistakes are found.
    client.open("heater.scape");
    let place = client.at("heater.scape", "tau*", 0);
    let hover = client.request("textDocument/hover", place);
    assert!(hover["contents"]["value"].as_str().unwrap().contains("tau"), "{hover}");
    client.change("heater.scape", 2, &HEATER.replace("load*80", "lod*80"));
    // The change was one of a model, so that nobody can use the results any more.
    let answer = client.answer_to(id);
    assert_eq!(answer["error"]["code"], -32801, "{answer}");
    client.wait("heater.scape", |_, list| !list.is_empty());

    let id = client.ask("workspace/executeCommand", params.clone());
    client.until(begins);
    client.notify("$/cancelRequest", json!({ "id": id }));
    assert_eq!(client.answer_to(id)["error"]["code"], -32800);

    let id = client.ask("workspace/executeCommand", params.clone());
    let other = client.until(begins)["params"]["token"].clone();
    assert_ne!(token, other);
    client.notify("window/workDoneProgress/cancel", json!({ "token": other }));
    let end = client.until(|message| message["params"]["value"]["kind"] == "end");
    assert_eq!(end["params"]["token"], other);
    assert_eq!(client.answer_to(id)["error"]["code"], -32800);

    // The server also ends while tests run.
    client.ask("workspace/executeCommand", params);
    client.until(begins);
    assert_eq!(client.end(), Some(0));
}

#[test]
fn two_hundred_tests_run() {
    let one = |own: usize| {
        format!(
            "[[test]]\nname = \"number {own}\"\nset = [\"load = 0.{own:03}\"]\n\
             limits = [\"max(T) <= 30 degC\"]\n"
        )
    };
    let tests: String = "stop = \"30 s\"\n".to_owned() + &(0..200).map(one).collect::<String>();
    let directory = Client::directory("tests-many", &[("heater.scape", HEATER), (FILE, &tests)]);
    let mut client = start(Client::with_arguments(&directory, &[]));
    client.open(FILE);
    let uri = client.uri(FILE);
    let mut answer = run(&mut client, &json!([uri]));
    let report = run_tests(&[client.directory.join(FILE)], &TestOptions::default()).unwrap();
    assert_eq!(answer["text"].take(), report.to_text());
    let failed = usize::try_from(answer["failed"].as_u64().unwrap()).unwrap();
    assert!(failed > 0);
    client.wait(FILE, |_, list| list.len() == failed);
    assert_eq!(client.end(), Some(0));
}

#[test]
fn names_and_keys_are_proposed() {
    let mut client = project("tests-names");
    client.open(FILE);
    client.wait(FILE, |_, list| !list.is_empty());
    let labels = |answer: &Value| -> Vec<String> {
        let items = answer["items"].as_array().unwrap().iter();
        items.map(|own| own["label"].as_str().unwrap().to_owned()).collect()
    };
    let mut ask = |version: i64, text: &str, after: &str| {
        client.change(FILE, version, text);
        let offset = text.find(after).unwrap() + after.len();
        let place = client.position(FILE, text, offset);
        client.request("textDocument/completion", place)
    };
    // The text is no TOML while somebody writes in it. The names are those of before.
    let text = TESTS.replace("max(t) <= 80 degC\"", "max(ta");
    let answer = ask(2, &text, "max(ta");
    let found = labels(&answer);
    assert!(found.contains(&"tau".to_owned()) && !found.contains(&"T".to_owned()), "{found:?}");
    let own = answer["items"].as_array().unwrap().iter().find(|own| own["label"] == "tau").unwrap();
    assert_eq!(
        (own["detail"].as_str(), text_of(&text, &own["textEdit"]["range"])),
        (Some("s"), "ta")
    );
    let text = format!("{TESTS}l");
    let found = labels(&ask(3, &text, "K\"]\nl"));
    assert!(found.contains(&"limits".to_owned()) && !found.contains(&"models".to_owned()));
    let found = labels(&ask(4, "m", "m"));
    assert!(found.contains(&"models".to_owned()) && found.contains(&"[[test]]".to_owned()));
    let found = labels(&ask(5, "method = \"", "\""));
    assert!(found.contains(&"trapezoidal".to_owned()));
    assert_eq!(client.end(), Some(0));
}

#[test]
fn tests_in_another_folder_see_the_models_as_they_are_written() {
    let tests = "models = \"../models\"\nstop = \"30 s\"\n[[test]]\nname = \"cool\"\nlimits = [\"max(T) <= 80 degC\"]\n";
    let files = [("models/heater.scape", HEATER), ("tests/heater.test.toml", tests)];
    let mut client = start(Client::with_arguments(&Client::directory("tests-apart", &files), &[]));
    let file = "tests/heater.test.toml";
    client.open("models/heater.scape");
    // Nobody saves this change.
    client.change("models/heater.scape", 2, &HEATER.replace("load*80", "load*8"));
    let answer = run(&mut client, &json!([]));
    assert_eq!(answer["passed"], 1, "{answer}");
    client.change("models/heater.scape", 3, &HEATER.replace("load*80", "lod*80"));
    client.open(file);
    let list = client.wait(file, |_, list| !list.is_empty());
    assert_eq!(codes(&list), ["unknown-name"]);
    // A run finds the same mistake, which is still said once.
    let answer = run(&mut client, &json!([]));
    assert_eq!(answer["broken"], 1, "{answer}");
    let params = json!({ "textDocument": { "uri": client.uri(file) } });
    client.request("textDocument/codeLens", params);
    let (_, list) = &client.shown[&client.uri(file)];
    assert_eq!(list.len(), 1, "{list:?}");
    assert_eq!(client.end(), Some(0));
}

#[test]
fn results_go_with_a_folder_that_disappears() {
    let mut client = project("tests-folders");
    let is_failed = |list: &[Value]| codes(list).contains(&"failed-test");
    let gone = |client: &mut Client, path: &str| {
        fs::remove_dir_all(client.directory.join(path)).unwrap();
        // Editors tell only about the folder.
        let changes = json!([{ "uri": client.uri(path), "type": 3 }]);
        client.notify("workspace/didChangeWatchedFiles", json!({ "changes": changes }));
    };
    run(&mut client, &json!([]));
    client.wait(FILE, |_, list| is_failed(list));
    gone(&mut client, "heater.test");
    client.wait(FILE, |_, list| !is_failed(list));
    fs::create_dir_all(client.directory.join("only")).unwrap();
    let alone = "component = \"foundation.electrical.elements.resistor\"\n[[test]]\nname = \"a\"\nlimits = [\"R <= 0 Ohm\"]\n";
    fs::write(client.directory.join("only/a.test.toml"), alone).unwrap();
    run(&mut client, &json!([]));
    client.wait("only/a.test.toml", |_, list| !list.is_empty());
    gone(&mut client, "only");
    client.wait("only/a.test.toml", |_, list| list.is_empty());
    assert_eq!(client.end(), Some(0));
}

#[test]
fn a_file_with_tests_is_no_program() {
    let mut client = project("tests-questions");
    client.open(FILE);
    client.wait(FILE, |_, list| !list.is_empty());
    for (word, number) in [("max(T)", 0), ("stop", 0), ("load", 1), ("error", 2)] {
        let place = client.at(FILE, word, number);
        for method in ["hover", "definition", "references", "prepareRename"] {
            let mut place = place.clone();
            place["context"] = json!({ "includeDeclaration": true });
            let answer = client.answer(&format!("textDocument/{method}"), place)["result"].take();
            let is_empty = answer.is_null() || answer.as_array().is_some_and(Vec::is_empty);
            assert!(is_empty, "{method} {word}: {answer}");
        }
        let mut place = place.clone();
        place["newName"] = "other".into();
        let answer = client.answer("textDocument/rename", place);
        assert!(answer["result"].is_null(), "{answer}");
    }
    assert_eq!(client.end(), Some(0));
}
