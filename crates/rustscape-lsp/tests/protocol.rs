//! Conversations with the server as an editor has them.

mod client;

use std::collections::BTreeMap;
use std::fs;

use client::{Client, edited, text_of};
use rustscape::Severity;
use rustscape::session::Project;
use serde_json::{Value, json};

/// A load whose parameter two other files use, one of them by extending it.
const LOAD: &str = "component load
% Electrical load
% Something that uses power.
  nodes
    p = foundation.electrical.electrical; % +:left
    n = foundation.electrical.electrical; % -:right
  end
  parameters
    rating = {2, 'kOhm'}; % Resistance
  end
  variables
    i = {0, 'A'}; % Current
    v = {0, 'V'}; % Voltage
  end
  branches
    i : p.i -> n.i;
  end
  equations
    v == p.v - n.v;
    v == i*rating;
  end
end
";

const LAMP: &str = "component lamp < parts.load(rating = {240, 'Ohm'})
  variables
    heat = {0, 'W'};
  end
  equations
    heat == i^2*rating;
  end
end
";

const BENCH: &str = "import foundation.electrical.elements.*;
import parts.load as burden;

component bench
  parameters
    strength = {1, 'kOhm'};
  end
  components
    source = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
    first = parts.load(rating = strength);
    second = burden(rating = 2*strength);
    ground = reference;
  end
  connections
    connect(source.p, first.p, second.p);
    connect(source.n, first.n, second.n, ground.V);
  end
end
";

const FILES: [(&str, &str); 3] =
    [("parts/load.scape", LOAD), ("parts/lamp.scape", LAMP), ("bench.scape", BENCH)];

fn severity(message: &Value) -> u64 {
    message["severity"].as_u64().unwrap()
}

/// The mistakes in the files of a directory according to the engine.
fn mistakes(client: &Client) -> Vec<String> {
    let project = Project::open(&client.directory).unwrap();
    let errors = project.check().into_iter().filter(|m| m.severity == Severity::Error);
    errors.map(|message| message.message).collect()
}

/// Writes the changes of an answer to `rename` into the files.
fn apply(client: &Client, edit: &Value) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    let root = client.uri("");
    for change in edit["documentChanges"].as_array().unwrap() {
        let path = |uri: &Value| {
            uri.as_str().unwrap().strip_prefix(&root).unwrap().trim_start_matches('/').to_owned()
        };
        if change["kind"] == "rename" {
            let (from, to) = (path(&change["oldUri"]), path(&change["newUri"]));
            fs::rename(client.directory.join(from), client.directory.join(to)).unwrap();
            continue;
        }
        let path = path(&change["textDocument"]["uri"]);
        let new = edited(&client.stored(&path), &change["edits"]);
        fs::write(client.directory.join(&path), new).unwrap();
        counts.insert(path, change["edits"].as_array().unwrap().len());
    }
    counts
}

/// The files and lines, counted from one, of a list of places.
fn places(client: &Client, list: &Value) -> Vec<(String, u64)> {
    let root = client.uri("");
    let place = |place: &Value| {
        let uri = place["uri"].as_str().unwrap();
        let path = uri.strip_prefix(&root).map_or(uri, |path| path.trim_start_matches('/'));
        (path.to_owned(), place["range"]["start"]["line"].as_u64().unwrap() + 1)
    };
    let mut places: Vec<_> = list.as_array().unwrap().iter().map(place).collect();
    places.sort();
    places
}

fn labels(list: &Value) -> Vec<&str> {
    list.as_array().unwrap().iter().map(|item| item["label"].as_str().unwrap()).collect()
}

#[test]
fn begins_and_ends_in_order() {
    let mut client = Client::without_start("order", &[]);
    let early = client.answer("textDocument/hover", json!({}));
    assert_eq!(early["error"]["code"], -32002);
    let answer = client.initialize(Value::Null);
    for ability in [
        "hoverProvider",
        "definitionProvider",
        "referencesProvider",
        "documentFormattingProvider",
        "completionProvider",
        "renameProvider",
    ] {
        let given = &answer["capabilities"][ability];
        assert!(given == true || given.is_object(), "{ability}");
    }
    assert_eq!(client.answer("nothing/known", json!({}))["error"]["code"], -32601);
    assert_eq!(client.answer("textDocument/hover", json!({}))["error"]["code"], -32602);
    assert_eq!(client.end(), Some(0));
}

#[test]
fn ends_with_an_error_if_the_editor_disappears() {
    assert_eq!(Client::new("leave", &[], Value::Null).leave(), Some(1));
    let mut client = Client::new("damaged", &[], Value::Null);
    client.raw(b"nonsense\r\n\r\n");
    assert_eq!(client.leave(), Some(1));
}

#[test]
fn shows_both_units_at_the_expression() {
    let mut client = Client::new("units", &FILES, Value::Null);
    client.open("parts/load.scape");
    let clean = client.wait("parts/load.scape", |version, _| *version == 1);
    assert_eq!(clean, Vec::<Value>::new());
    // Adds a current to a voltage, without saving.
    let new = LOAD.replace("v == p.v - n.v;", "v == p.v - n.v + i;");
    client.change("parts/load.scape", 2, &new);
    let found = client.wait("parts/load.scape", |version, _| *version == 2);
    let [message] = found.as_slice() else { panic!("{found:?}") };
    assert_eq!((severity(message), &message["code"]), (1, &json!("unit-mismatch")));
    let text = message["message"].as_str().unwrap();
    assert!(text.contains("`V`") && text.contains("`A`"), "{text}");
    let line = message["range"]["start"]["line"].as_u64().unwrap();
    assert_eq!(new.lines().nth(usize::try_from(line).unwrap()), Some("    v == p.v - n.v + i;"));
    let shown = text_of(&new, &message["range"]);
    assert!(["p.v", "i"].contains(&shown), "{shown}");
    // The mistake disappears with its reason.
    client.change("parts/load.scape", 3, LOAD);
    let found = client.wait("parts/load.scape", |version, _| *version == 3);
    assert_eq!(found, Vec::<Value>::new());
}

#[test]
fn follows_changes_of_parts_of_a_text() {
    let text = "component a\n% \u{1f600} \u{e9}\n parameters\n  x = 1; % \u{1f600}\n end\nend\n";
    let mut client = Client::new("parts", &[("a.scape", text)], Value::Null);
    client.open("a.scape");
    let position = |line: u64, character: u64| json!({ "line": line, "character": character });
    let edit = |from: Value, to: Value, text: &str| json!({ "range": { "start": from, "end": to }, "text": text });
    let document = json!({ "uri": client.uri("a.scape"), "version": 2 });
    let changes = json!([
        // After a character that takes two units.
        edit(position(1, 5), position(1, 6), "z"),
        edit(position(3, 7), position(3, 7), " + missing"),
    ]);
    let params = json!({ "textDocument": document, "contentChanges": changes });
    client.notify("textDocument/didChange", params);
    let found = client.wait("a.scape", |version, _| *version == 2);
    let expected = text.replace('\u{e9}', "z").replace("x = 1", "x = 1 + missing");
    let uri = client.uri("a.scape");
    assert_eq!(client.request("rustscape/text", json!({ "uri": uri })), json!(expected));
    assert_eq!(found[0]["code"], "unknown-name");
    assert_eq!(text_of(&expected, &found[0]["range"]), "missing");
}

#[test]
fn reports_syntax_and_mistakes_in_files_that_are_not_open() {
    let mut client = Client::new("others", &FILES, Value::Null);
    client.open("parts/load.scape");
    client.wait("parts/load.scape", |version, _| *version == 1);
    let new = LOAD.replace("rating = {2", "size = {2").replace("i*rating", "i*size");
    client.change("parts/load.scape", 2, &new);
    for path in ["parts/lamp.scape", "bench.scape"] {
        let found = client.wait(path, |_, list| !list.is_empty());
        assert!(found.iter().all(|message| severity(message) == 1), "{found:?}");
        let text = client.stored(path);
        assert!(found.iter().any(|message| text_of(&text, &message["range"]) == "rating"));
    }
    client.change("parts/load.scape", 3, &LOAD.replace("equations\n", "equations\n    v ==;\n"));
    let found = client.wait("parts/load.scape", |version, _| *version == 3);
    let line = LOAD.lines().position(|line| line == "  equations").unwrap() + 1;
    assert_eq!(found[0]["range"]["start"]["line"], line);
}

#[test]
fn reports_structural_mistakes_without_a_run() {
    // Nothing connects the source to the reference.
    let floating = BENCH.replace(", ground.V", "");
    let short =
        LOAD.replace("    v == i*rating;\n", "").replace("component load", "component short");
    let files = [
        ("parts/load.scape", LOAD),
        ("bench.scape", floating.as_str()),
        ("short.scape", short.as_str()),
    ];
    let mut client = Client::new("structure", &files, Value::Null);
    let found = client.wait("bench.scape", |_, list| !list.is_empty());
    assert_eq!(found[0]["code"], "no-reference", "{found:?}");
    let found = client.wait("short.scape", |_, list| !list.is_empty());
    assert_eq!(found[0]["code"], "too-few-equations", "{found:?}");
    assert_eq!(text_of(&short, &found[0]["range"]), "short");
    // Repairing the file removes the message.
    client.open("bench.scape");
    client.change("bench.scape", 2, BENCH);
    client.wait("bench.scape", |version, list| *version == 2 && list.is_empty());
}

#[test]
fn follows_files_that_change_outside() {
    let mut client = Client::new("watch", &FILES, Value::Null);
    client.open("bench.scape");
    client.wait("bench.scape", |version, _| *version == 1);
    let path = client.directory.join("parts/load.scape");
    fs::remove_file(&path).unwrap();
    let changes = json!([{ "uri": client.uri("parts/load.scape"), "type": 3 }]);
    client.notify("workspace/didChangeWatchedFiles", json!({ "changes": changes }));
    client.wait("bench.scape", |_, list| list.iter().any(|m| m["code"] == "unknown-name"));
    fs::write(&path, LOAD).unwrap();
    client.notify("workspace/didChangeWatchedFiles", json!({ "changes": changes }));
    client.wait("bench.scape", |_, list| list.is_empty());
}

#[test]
fn shows_units_on_hover() {
    let mut client = Client::new("hover", &FILES, Value::Null);
    let mut hover = |path: &str, text: &str, number: usize| {
        let place = client.at(path, text, number);
        let answer = client.request("textDocument/hover", place);
        answer["contents"]["value"].as_str().unwrap_or_default().to_owned()
    };
    let shown = hover("parts/load.scape", "rating;", 0);
    for part in ["parameter rating", "`parts.load`", "Resistance", "Unit: `kOhm`"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    // The value that the component gives to what it inherits.
    let shown = hover("parts/lamp.scape", "rating;", 0);
    assert!(shown.contains("Unit: `Ohm`") && shown.contains("240"), "{shown}");
    let shown = hover("parts/load.scape", "v - n.v", 0);
    assert!(shown.contains("variable") && shown.contains("Unit: `V`"), "{shown}");
    let shown = hover("bench.scape", "strength", 0);
    assert!(shown.contains("Unit: `kOhm`"), "{shown}");
    let shown = hover("bench.scape", "load(", 0);
    assert!(shown.contains("component parts.load"), "{shown}");
    assert!(shown.contains("Something that uses power."), "{shown}");
    // 1 kOhm = 1000 kg*m^2/(s^3*A^2)
    let shown = hover("bench.scape", "kOhm", 0);
    assert!(shown.contains("1000 "), "{shown}");
    assert_eq!(hover("bench.scape", "end\nend", 0), "");
}

#[test]
fn shows_comments_of_functions_and_enumerations() {
    let twice =
        "function y = twice(x)\n% Two times a value\n  definitions\n    y = 2*x;\n  end\nend\n";
    let grip = "enumeration grip\n% How firmly it is held\n  loose = 1\n  firm = 2\nend\n";
    let user = "component user\n  parameters\n    a = parts.twice(3);\n    b = parts.grip.firm;\n  end\nend\n";
    let files = [("parts/twice.scape", twice), ("parts/grip.scape", grip), ("user.scape", user)];
    let mut client = Client::new("comments", &files, Value::Null);
    for (name, head, comment) in [
        ("twice(3)", "function y = twice(x)", "Two times a value"),
        ("grip.firm", "enumeration parts.grip", "How firmly it is held"),
    ] {
        let place = client.at("user.scape", name, 0);
        let answer = client.request("textDocument/hover", place);
        let shown = answer["contents"]["value"].as_str().unwrap();
        assert!(shown.contains(head) && shown.contains(comment), "{shown}");
    }
}

#[test]
fn completes_names_units_and_arguments() {
    let mut client = Client::new("complete", &FILES, Value::Null);
    client.open("bench.scape");
    let marks = [
        // The text to replace, what is written instead up to the cursor, names
        // that must be proposed and one that must not.
        ("strength);\n    second", "str", &["strength", "sin"][..], "rating"),
        ("rating = strength", "rat", &["rating"], "strength"),
        ("load(rating", "", &["load", "lamp"], "strength"),
        ("p, first.p, second.p", "", &["p", "n", "v0"], "strength"),
        ("kOhm", "", &["Ohm", "V", "degC"], "strength"),
        ("load as", "", &["load", "lamp", "*"], "strength"),
        ("  components\n", "", &["nodes", "equations"], "strength"),
    ];
    for (version, (old, new, wanted, unwanted)) in (2..).zip(marks) {
        let start = BENCH.find(old).unwrap();
        let text = [&BENCH[..start], new, &BENCH[start + old.len()..]].concat();
        client.change("bench.scape", version, &text);
        let place = client.position("bench.scape", &text, start + new.len());
        let list = client.request("textDocument/completion", place);
        let labels = labels(&list);
        for name in wanted {
            assert!(labels.contains(name), "{name} is missing for `{old}`: {labels:?}");
        }
        assert!(!labels.contains(&unwanted), "`{unwanted}` for `{old}`");
    }
}

const FUSE: &str = "component fuse
  parameters
    R = {4, 'Ohm'};
  end
  variables
    i = {0, 'A'};
  end
  equations
    law : i*R == {12, 'V'};
  end
  faults
    fault worn % It gets hot
      parameters
        factor = 2;
      end
      changes
        R = R*(1 + factor*severity);
      end
    end
    fault stuck
      equations
        law : i == frozen(i);
      end
    end
  end
end
";

/// A component whose fault replaces an equation of its base.
const SLOW_FUSE: &str = "component slow_fuse < fuse
  faults
    fault open
      equations
        law : i == {0, 'A'};
      end
    end
  end
end
";

#[test]
fn knows_the_names_in_faults() {
    let files = [("fuse.scape", FUSE), ("slow_fuse.scape", SLOW_FUSE)];
    let mut client = Client::new("faults", &files, Value::Null);
    client.open("fuse.scape");
    let diagnostics = client.wait("fuse.scape", |version, _| *version == 1);
    assert_eq!(diagnostics, Vec::<Value>::new());

    let mut hover = |word: &str, index: usize| {
        let place = client.at("fuse.scape", word, index);
        let found = client.request("textDocument/hover", place);
        found["contents"]["value"].as_str().unwrap_or_default().to_owned()
    };
    assert!(hover("worn", 0).ends_with("It gets hot"));
    assert!(hover("severity", 0).contains("while it grows"));
    assert!(hover("frozen", 0).contains("just before the fault began"));

    let mut lines = |word: &str, index: usize| -> Vec<(String, u64)> {
        let mut place = client.at("fuse.scape", word, index);
        place["context"] = json!({ "includeDeclaration": true });
        let found = client.request("textDocument/references", place);
        let found = found.as_array().unwrap().iter().map(|place| {
            let uri = place["uri"].as_str().unwrap();
            let name = uri.rsplit('/').next().unwrap().to_owned();
            (name, place["range"]["start"]["line"].as_u64().unwrap() + 1)
        });
        found.collect()
    };
    let own = |line: u64| ("fuse.scape".to_owned(), line);
    let mut laws = lines("law", 1);
    laws.sort();
    assert_eq!(laws, [own(9), own(22), ("slow_fuse.scape".to_owned(), 5)]);
    assert_eq!(lines("factor", 0), [own(14), own(17)]);
    assert_eq!(lines("R = R", 0), [own(3), own(9), own(17), own(17)]);

    let stuck = &FUSE[FUSE.find("    fault stuck").unwrap()..FUSE.len() - "  end\nend\n".len()];
    let marks = [
        (stuck, "", &["fault", "changes", "severity"][..]),
        ("factor*severity", "", &["severity", "frozen", "factor", "R"]),
        ("  faults\n", "", &["faults", "equations"]),
    ];
    for (version, (old, new, wanted)) in (2..).zip(marks) {
        let start = FUSE.find(old).unwrap();
        let text = [&FUSE[..start], new, &FUSE[start + old.len()..]].concat();
        client.change("fuse.scape", version, &text);
        let place = client.position("fuse.scape", &text, start + new.len());
        let list = client.request("textDocument/completion", place);
        let labels = labels(&list);
        for name in wanted {
            assert!(labels.contains(name), "{name} is missing for `{old}`: {labels:?}");
        }
    }
}

#[test]
fn finds_definitions_and_references() {
    let mut client = Client::new("references", &FILES, Value::Null);
    let place = client.at("bench.scape", "rating", 1);
    let found = client.request("textDocument/definition", place);
    assert_eq!(found["uri"], client.uri("parts/load.scape"));
    let line = LOAD.lines().position(|line| line.contains("rating =")).unwrap();
    assert_eq!(found["range"]["start"]["line"], line);
    assert_eq!(text_of(LOAD, &found["range"]), "rating");

    let mut expected = Vec::new();
    for (path, text) in FILES {
        for (line, text) in (1_u64..).zip(text.lines()) {
            let count = text.matches("rating").count();
            expected.extend(std::iter::repeat_n((path.to_owned(), line), count));
        }
    }
    expected.sort();
    let mut place = client.at("parts/lamp.scape", "rating", 0);
    place["context"] = json!({ "includeDeclaration": true });
    let found = client.request("textDocument/references", place.clone());
    assert_eq!(places(&client, &found), expected);
    place["context"] = json!({ "includeDeclaration": false });
    let found = client.request("textDocument/references", place);
    expected.retain(|(path, at)| !(path.ends_with("load.scape") && *at == line as u64 + 1));
    assert_eq!(places(&client, &found), expected);

    // The other name of an import leads to the component.
    let place = client.at("bench.scape", "burden", 1);
    let found = client.request("textDocument/definition", place);
    assert_eq!(text_of(LOAD, &found["range"]), "load");

    // Definitions in the library have a text as well.
    let place = client.at("bench.scape", "reference", 0);
    let found = client.request("textDocument/definition", place);
    let uri = found["uri"].as_str().unwrap();
    assert!(uri.starts_with("rustscape:/foundation/electrical/elements/"), "{uri}");
    let text = client.request("rustscape/text", json!({ "uri": uri }));
    assert_eq!(text_of(text.as_str().unwrap(), &found["range"]), "reference");
}

#[test]
fn renames_a_parameter_in_three_files() {
    let mut client = Client::new("rename", &FILES, Value::Null);
    assert_eq!(mistakes(&client), Vec::<String>::new());
    let mut place = client.at("parts/lamp.scape", "rating;", 0);
    let prepared = client.request("textDocument/prepareRename", place.clone());
    assert_eq!(prepared["placeholder"], "rating");
    place["newName"] = json!("resistance");
    let edit = client.request("textDocument/rename", place);
    let counts = apply(&client, &edit);
    let expected = FILES.map(|(path, text)| (path.to_owned(), text.matches("rating").count()));
    assert_eq!(counts, BTreeMap::from(expected));
    for (path, text) in FILES {
        assert_eq!(client.stored(path), text.replace("rating", "resistance"), "{path}");
    }
    assert_eq!(mistakes(&client), Vec::<String>::new());
}

#[test]
fn renames_a_component_with_its_file() {
    let mut client = Client::new("move", &FILES, Value::Null);
    let mut place = client.at("parts/load.scape", "load", 0);
    place["newName"] = json!("consumer");
    let edit = client.request("textDocument/rename", place);
    let counts = apply(&client, &edit);
    // In `bench`, the import and one full name; the other use has another name.
    assert_eq!(counts["bench.scape"], 2);
    assert!(!client.directory.join("parts/load.scape").exists());
    assert_eq!(client.stored("bench.scape"), BENCH.replace("parts.load", "parts.consumer"));
    assert_eq!(mistakes(&client), Vec::<String>::new());

    let mut client = Client::new("alias", &FILES, Value::Null);
    let mut place = client.at("bench.scape", "burden", 1);
    place["newName"] = json!("consumer");
    let edit = client.request("textDocument/rename", place);
    assert_eq!(apply(&client, &edit), BTreeMap::from([("bench.scape".to_owned(), 2)]));
    assert_eq!(client.stored("bench.scape"), BENCH.replace("burden", "consumer"));
    assert_eq!(mistakes(&client), Vec::<String>::new());
}

#[test]
fn changes_open_and_closed_files_by_their_version() {
    let mut client = Client::without_start("versions", &FILES);
    // An editor that knows only the older form of changes.
    let folder = json!({ "uri": client.uri(""), "name": "test" });
    client.request("initialize", json!({ "workspaceFolders": [folder], "capabilities": {} }));
    client.notify("initialized", json!({}));
    client.open("bench.scape");
    // A text that is not saved, in which the name stands elsewhere.
    let new = format!("% One line more\n{BENCH}");
    client.change("bench.scape", 7, &new);
    let mut place = client.at("parts/load.scape", "rating", 0);
    place["newName"] = json!("resistance");
    let edit = client.request("textDocument/rename", place.clone());
    let changes = edit["changes"].as_object().unwrap();
    assert_eq!(changes.len(), 3);
    let result = edited(&new, &changes[&client.uri("bench.scape")]);
    assert_eq!(result, new.replace("rating", "resistance"));
    // Without saving, the stored text counts again.
    let document = json!({ "uri": client.uri("bench.scape") });
    client.notify("textDocument/didClose", json!({ "textDocument": document }));
    let edit = client.request("textDocument/rename", place);
    let result = edited(BENCH, &edit["changes"][client.uri("bench.scape")]);
    assert_eq!(result, BENCH.replace("rating", "resistance"));

    let mut client = Client::new("versions", &FILES, Value::Null);
    client.open("bench.scape");
    client.change("bench.scape", 7, BENCH);
    let mut place = client.at("parts/load.scape", "rating", 0);
    place["newName"] = json!("resistance");
    let edit = client.request("textDocument/rename", place);
    let changes = edit["documentChanges"].as_array().unwrap();
    let version = |path: &str| {
        let uri = json!(client.uri(path));
        let mut found = changes.iter().map(|change| &change["textDocument"]);
        found.find(|document| document["uri"] == uri).unwrap()["version"].clone()
    };
    assert_eq!(version("bench.scape"), 7);
    assert_eq!(version("parts/lamp.scape"), Value::Null);
}

#[test]
fn refuses_names_that_would_change_the_meaning() {
    let mut client = Client::new("refuse", &FILES, Value::Null);
    for (path, text, number, name) in [
        // A member of the same component, and one of a component that extends it.
        ("parts/load.scape", "rating", 0, "v"),
        ("parts/load.scape", "rating", 0, "heat"),
        ("parts/load.scape", "rating", 0, "end"),
        ("parts/load.scape", "rating", 0, "2x"),
        ("parts/load.scape", "rating", 0, "a b"),
        ("parts/load.scape", "rating", 0, ""),
        ("parts/load.scape", "load", 0, "lamp"),
        ("bench.scape", "burden", 0, "reference"),
        ("bench.scape", "reference", 0, "earth"),
        ("bench.scape", "parts", 0, "pieces"),
    ] {
        let mut place = client.at(path, text, number);
        place["newName"] = json!(name);
        let answer = client.answer("textDocument/rename", place);
        assert_eq!(answer["error"]["code"], -32803, "{text} -> {name}: {answer}");
    }
}

const MODULES: &str = "`include \"disciplines.vams\"
`include \"size.vams\"
module leak(a, c);
    inout a, c;
    electrical a, c;
    (* desc = \"conductance\", units = \"S\" *)
    parameter real g = `SIZE from (0:inf);
    analog I(a, c) <+ g*V(a, c);
endmodule
module pair(a, c);
    inout electrical a, c;
    leak #(.g(2)) one(.a(a), .c(c));
    \\parts.load #(.rating(3)) two(.p(a), .n(c));
endmodule
";

const USER: &str = "component user
  components
    source = foundation.electrical.sources.dc_voltage;
    drain = leak(g = {2, 'S'});
    ground = foundation.electrical.elements.reference;
  end
  connections
    connect(source.p, drain.a);
    connect(source.n, drain.c, ground.V);
  end
end
";

fn mixed() -> [(&'static str, &'static str); 4] {
    [
        ("models/parts/load.scape", LOAD),
        ("models/user.scape", USER),
        ("verilog/leak.va", MODULES),
        ("verilog/size.vams", "`define SIZE 1m\n"),
    ]
}

fn mixed_options() -> Value {
    json!({ "roots": ["models"], "verilog": ["verilog/leak.va"] })
}

/// The mistakes of a project in both languages according to the engine.
fn mixed_mistakes(client: &Client) -> Vec<String> {
    let mut project = Project::open(client.directory.join("models")).unwrap();
    project.add_verilog(client.directory.join("verilog/leak.va")).unwrap();
    let errors = project.check().into_iter().filter(|m| m.severity == Severity::Error);
    errors.map(|message| message.message).collect()
}

#[test]
fn renames_across_languages() {
    let mut client = Client::new("mixed", &mixed(), mixed_options());
    assert_eq!(mixed_mistakes(&client), Vec::<String>::new());
    let mut place = client.at("models/user.scape", "g =", 0);
    let found = client.request("textDocument/definition", place.clone());
    assert_eq!(found["uri"], client.uri("verilog/leak.va"));
    assert_eq!(found["range"]["start"]["line"], 6);
    place["context"] = json!({ "includeDeclaration": true });
    let found = client.request("textDocument/references", place.clone());
    let expected = [("models/user.scape", 4), ("verilog/leak.va", 7)];
    let expected = [&expected[..], &[("verilog/leak.va", 8), ("verilog/leak.va", 12)]].concat();
    let expected: Vec<_> = expected.into_iter().map(|(p, line)| (p.to_owned(), line)).collect();
    assert_eq!(places(&client, &found), expected);

    place["newName"] = json!("conductance");
    let edit = client.request("textDocument/rename", place);
    apply(&client, &edit);
    assert_eq!(client.stored("models/user.scape"), USER.replace("g = {2", "conductance = {2"));
    assert_eq!(mixed_mistakes(&client), Vec::<String>::new());

    // A parameter of a component in Scape that a module uses.
    let mut client = Client::new("mixed", &mixed(), mixed_options());
    let mut place = client.at("models/parts/load.scape", "rating", 0);
    place["newName"] = json!("resistance");
    let edit = client.request("textDocument/rename", place);
    apply(&client, &edit);
    assert_eq!(client.stored("verilog/leak.va"), MODULES.replace("rating", "resistance"));
    assert_eq!(mixed_mistakes(&client), Vec::<String>::new());

    // The component itself, whose name is within an escaped one.
    let mut client = Client::new("mixed", &mixed(), mixed_options());
    let mut place = client.at("verilog/leak.va", "load", 0);
    place["newName"] = json!("consumer");
    let edit = client.request("textDocument/rename", place);
    apply(&client, &edit);
    assert_eq!(client.stored("verilog/leak.va"), MODULES.replace("parts.load", "parts.consumer"));
    assert!(client.directory.join("models/parts/consumer.scape").exists());
    assert_eq!(mixed_mistakes(&client), Vec::<String>::new());
}

#[test]
fn supports_programs_in_verilog() {
    let files = [("leak.va", MODULES), ("size.vams", "`define SIZE 1m\n")];
    // Alone, the program does not know the component.
    let mut client = Client::new("verilog", &files, Value::Null);
    let found = client.wait("leak.va", |_, list| !list.is_empty());
    assert_eq!(text_of(MODULES, &found[0]["range"]), "\\parts.load");

    let own = MODULES.replace("    \\parts.load #(.rating(3)) two(.p(a), .n(c));\n", "");
    fs::write(client.directory.join("leak.va"), &own).unwrap();
    client.open("leak.va");
    let found = client.wait("leak.va", |version, _| *version == 1);
    assert_eq!(found, Vec::<Value>::new());
    client.change("leak.va", 2, &own.replace("g*V(a, c)", "g*V(a, d)"));
    let found = client.wait("leak.va", |version, _| *version == 2);
    assert_eq!((severity(&found[0]), &found[0]["code"]), (1, &json!("unknown-name")));
    client.change("leak.va", 3, &own);
    client.wait("leak.va", |version, list| *version == 3 && list.is_empty());

    // A change of an included file that is not saved counts as well.
    client.open("size.vams");
    client.change("size.vams", 2, "`define SIZE unknown\n");
    client.wait("leak.va", |_, list| !list.is_empty());
    client.change("size.vams", 3, "`define SIZE 1m\n");
    client.wait("leak.va", |_, list| list.is_empty());

    let place = client.at("leak.va", "g*V", 0);
    let shown = client.request("textDocument/hover", place);
    let shown = shown["contents"]["value"].as_str().unwrap();
    for part in ["parameter real g", "conductance", "Unit: `S`", "module `leak`"] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    let place = client.at("leak.va", "V(a", 0);
    let shown = client.request("textDocument/hover", place);
    assert!(shown["contents"]["value"].as_str().unwrap().contains("Unit: `V`"), "{shown}");
    let place = client.at("leak.va", "SIZE from", 0);
    let found = client.request("textDocument/definition", place);
    assert_eq!(found["uri"], client.uri("size.vams"));

    for (version, (old, new, wanted, unwanted)) in (4..).zip([
        ("g(2)", "", &["g"][..], "a"),
        ("a(a)", "", &["a", "c"], "g"),
        ("g*V(a, c)", "", &["g", "a", "V", "ddt"], "one"),
        ("SIZE", "", &["SIZE", "include"], "g"),
    ]) {
        let start = own.find(old).unwrap();
        let text = [&own[..start], new, &own[start + old.len()..]].concat();
        client.change("leak.va", version, &text);
        let place = client.position("leak.va", &text, start + new.len());
        let list = client.request("textDocument/completion", place);
        let labels = labels(&list);
        for name in wanted {
            assert!(labels.contains(name), "{name} is missing for `{old}`: {labels:?}");
        }
        assert!(!labels.contains(&unwanted), "`{unwanted}` for `{old}`");
    }
}

#[test]
fn formats_both_languages() {
    let scape = "component a\nparameters\n\t  x=1 ; % \u{e9}\n   end\nend";
    let verilog = "module a;\nreal x;\n  analog x = 1;\nendmodule\n";
    let damaged = "component b\n  parameters\n x = ;\n";
    let files = [("a.scape", scape), ("a.va", verilog), ("b.scape", damaged)];
    let mut client = Client::new("format", &files, Value::Null);
    let mut formatted = |path: &str| {
        let document = json!({ "uri": client.uri(path) });
        let options = json!({ "tabSize": 4, "insertSpaces": true });
        let params = json!({ "textDocument": document, "options": options });
        let edits = client.request("textDocument/formatting", params);
        edited(&client.stored(path), &edits)
    };
    let parse = rustscape::language::syntax::parse;
    let profile = rustscape::language::syntax::Profile::Native;
    let expected = rustscape::language::syntax::format(&parse("a", scape, profile)).unwrap();
    assert_ne!(expected, scape);
    assert_eq!(formatted("a.scape"), expected);
    let expected = "module a;\n    real x;\n    analog x = 1;\nendmodule\n";
    assert_eq!(formatted("a.va"), expected);
    assert_eq!(formatted("b.scape"), damaged);
}

#[test]
fn takes_new_settings() {
    let mut client = Client::new("settings", &mixed(), json!({ "roots": ["models"] }));
    client.wait("models/user.scape", |_, list| list.iter().any(|m| m["code"] == "unknown-name"));
    let settings = json!({ "settings": { "rustscape": mixed_options() } });
    client.notify("workspace/didChangeConfiguration", settings);
    client.wait("models/user.scape", |_, list| list.is_empty());
}

/// Tells the server that something appeared or disappeared.
fn report(client: &mut Client, path: &str, kind: u8) {
    let changes = json!([{ "uri": client.uri(path), "type": kind }]);
    client.notify("workspace/didChangeWatchedFiles", json!({ "changes": changes }));
}

fn close(client: &mut Client, path: &str) {
    let document = json!({ "uri": client.uri(path) });
    client.notify("textDocument/didClose", json!({ "textDocument": document }));
}

/// Characters of three bytes, the longest underlined text would end within one.
#[test]
fn survives_long_lines_without_ascii() {
    let mut client = Client::new("long", &FILES, Value::Null);
    client.open("bench.scape");
    let line = "\u{20ac}".repeat(300);
    client.change("bench.scape", 2, &BENCH.replace("  connections\n", &format!("{line}\n")));
    let found = client.wait("bench.scape", |version, _| *version == 2);
    assert!(found.iter().any(|message| message["code"] == "invalid-character"), "{found:?}");
    assert_eq!(client.end(), Some(0));
}

/// Editors report a directory that disappears, but not the files in it.
#[test]
fn follows_directories_that_change_outside() {
    let mut client = Client::new("directories", &FILES, Value::Null);
    client.open("bench.scape");
    client.wait("bench.scape", |version, _| *version == 1);
    let (here, away) = (client.directory.join("parts"), client.directory.join("../lsp-away"));
    drop(fs::remove_dir_all(&away));
    fs::rename(&here, &away).unwrap();
    report(&mut client, "parts", 3);
    client.wait("bench.scape", |_, list| list.iter().any(|m| m["code"] == "unknown-name"));
    fs::rename(&away, &here).unwrap();
    report(&mut client, "parts", 1);
    client.wait("bench.scape", |_, list| list.is_empty());
}

#[test]
fn forgets_files_elsewhere_when_they_are_closed() {
    let program = "module m; real x; analog x = y; endmodule\n";
    let wrong = "component x\n parameters\n a = unknown;\n end\nend\n";
    let files = [
        ("models/bench.scape", "component bench\nend\n"),
        ("models/.hidden/m.va", program),
        ("other/m.va", program),
        ("other/x.scape", wrong),
    ];
    let mut client = Client::new("elsewhere", &files, json!({ "roots": ["models"] }));
    for path in ["other/m.va", "other/x.scape"] {
        client.open(path);
        client.wait(path, |version, list| *version == 1 && !list.is_empty());
        close(&mut client, path);
        client.wait(path, |version, list| version.is_null() && list.is_empty());
    }
    report(&mut client, "models/.hidden/m.va", 1);
    client.open("models/bench.scape");
    client.wait("models/bench.scape", |version, _| *version == 1);
    assert_eq!(client.shown.get(&client.uri("models/.hidden/m.va")), None);
}

#[test]
fn follows_folders_that_are_opened_and_closed() {
    let files = [
        ("one/a.scape", "component a\n components\n p = b;\n end\nend\n"),
        ("two/b.scape", "component b\nend\n"),
    ];
    let mut client = Client::without_start("folders", &files);
    let folder = |client: &Client| json!([{ "uri": client.uri("two"), "name": "two" }]);
    let first = json!([{ "uri": client.uri("one"), "name": "one" }]);
    client.request("initialize", json!({ "workspaceFolders": first, "capabilities": {} }));
    client.notify("initialized", json!({}));
    client.wait("one/a.scape", |_, list| list.iter().any(|m| m["code"] == "unknown-name"));
    let event = json!({ "event": { "added": folder(&client), "removed": [] } });
    client.notify("workspace/didChangeWorkspaceFolders", event);
    client.wait("one/a.scape", |_, list| list.is_empty());
    let event = json!({ "event": { "added": [], "removed": folder(&client) } });
    client.notify("workspace/didChangeWorkspaceFolders", event);
    client.wait("one/a.scape", |_, list| !list.is_empty());
}

/// Editors do not show the mark, so they do not count it.
#[test]
fn does_not_count_a_byte_order_mark() {
    let part = "component part\nend\n";
    let user = "component user\n components\n p = part;\n end\nend\n";
    let marked = format!("\u{feff}{part}");
    let files = [("part.scape", marked.as_str()), ("user.scape", user)];
    let mut client = Client::new("mark", &files, Value::Null);
    let place = client.at("user.scape", "part", 0);
    let found = client.request("textDocument/definition", place);
    assert_eq!(text_of(part, &found["range"]), "part");
}

#[test]
fn renames_only_what_it_understands() {
    // The second use stands in a statement that cannot be read.
    let damaged = BENCH.replace("second = burden", "second = = burden");
    let files = [("parts/load.scape", LOAD), ("bench.scape", damaged.as_str())];
    let mut client = Client::new("hidden", &files, Value::Null);
    for (name, new) in [("rating", "resistance"), ("load", "consumer")] {
        let mut place = client.at("parts/load.scape", name, 0);
        place["newName"] = json!(new);
        let answer = client.answer("textDocument/rename", place);
        if name == "rating" {
            let text = answer["error"]["message"].as_str().unwrap();
            assert!(text.contains("line 11 of") && text.contains("bench.scape"), "{text}");
        } else {
            // All uses of the component have another name or can be read.
            assert_eq!(answer.get("error"), None);
        }
    }
    let mut place = client.at("bench.scape", "burden", 0);
    place["newName"] = json!("consumer");
    assert_eq!(client.answer("textDocument/rename", place)["error"]["code"], -32803);

    let damaged = MODULES.replace("two(.p", "two .p").replace("one(.a(a)", "one(g .a(a)");
    let files = [("leak.va", damaged.as_str()), ("size.vams", "`define SIZE 1m\n")];
    let mut client = Client::new("hidden", &files, Value::Null);
    let mut place = client.at("leak.va", "g =", 0);
    place["newName"] = json!("conductance");
    let answer = client.answer("textDocument/rename", place);
    let text = answer["error"]["message"].as_str().unwrap();
    assert!(text.contains("line 12 of"), "{text}");
}

#[test]
fn refuses_names_that_something_unused_has() {
    let mut client = Client::new("twice", &mixed(), mixed_options());
    let mut place = client.at("verilog/leak.va", "pair", 0);
    place["newName"] = json!("user");
    let answer = client.answer("textDocument/rename", place);
    let text = answer["error"]["message"].as_str().unwrap();
    assert!(text.contains("already") && text.contains("`user`"), "{text}");
}

/// On some systems `Load.scape` is the same file as `load.scape`.
#[test]
fn changes_only_the_case_of_a_component() {
    let mut client = Client::new("case", &FILES, Value::Null);
    let mut place = client.at("parts/load.scape", "load", 0);
    place["newName"] = json!("Load");
    let edit = client.request("textDocument/rename", place);
    apply(&client, &edit);
    let names = fs::read_dir(client.directory.join("parts")).unwrap();
    let names: Vec<_> = names.map(|entry| entry.unwrap().file_name()).collect();
    assert!(names.iter().any(|name| name == "Load.scape"), "{names:?}");
    assert_eq!(mistakes(&client), Vec::<String>::new());
}

/// Three short files that ask for a billion parts.
#[test]
fn does_not_build_enormous_models() {
    let level = |name: &str, part: &str| {
        format!("component {name}\n components\n all = repmat({part}, 1, 1000);\n end\nend\n")
    };
    let texts = [
        level("one", "foundation.electrical.elements.resistor"),
        level("two", "one"),
        level("three", "two"),
    ];
    let files = [
        ("one.scape", texts[0].as_str()),
        ("two.scape", texts[1].as_str()),
        ("three.scape", texts[2].as_str()),
        ("zero.scape", "component zero\nend\n"),
    ];
    let mut client = Client::new("enormous", &files, Value::Null);
    client.open("three.scape");
    client.open("zero.scape");
    client.change("three.scape", 2, &texts[2].replace("1000", "1001"));
    client.change("zero.scape", 2, &level("zero", "foundation.electrical.elements.resistor"));
    // Complete models are looked at in the order of their names, so the large
    // one has had its turn when this one has a message.
    client.wait("zero.scape", |_, list| list.iter().any(|m| m["code"] == "no-reference"));
    let shown = client.shown.get(&client.uri("three.scape"));
    assert!(shown.is_some_and(|(_, list)| list.is_empty()), "{shown:?}");
}
