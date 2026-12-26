//! Requests of an editor, answered on this computer.
#![allow(clippy::unwrap_used)]

use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use rustscape_web::Engine;
use serde_json::{Value, json};

const CIRCUIT: &str = "component circuit
    % A small circuit \u{2013} for tests
    components
        source = foundation.electrical.sources.dc_voltage(v0 = {5, 'V'});
        load = foundation.electrical.elements.resistor; % The load at(1, 0)
    end
    connections
        connect(source.p, load.p);
        connect(source.n, load.n, *);
    end
end
";

const PACKS: [&str; 7] =
    ["battery", "driveline", "electrical", "electronics", "energy", "fluid_power", "vehicle"];

fn ask(engine: &mut Engine, request: &Value) -> Value {
    serde_json::from_slice(&engine.answer(request.to_string().as_bytes())).unwrap()
}

fn good(engine: &mut Engine, request: &Value) -> Value {
    let answer = ask(engine, request);
    assert_eq!(answer["ok"], true, "{request}\n{answer}");
    answer
}

/// All model files below a directory, by their paths there.
fn files(root: &Path, below: &Path, found: &mut BTreeMap<String, String>) {
    for entry in std::fs::read_dir(below).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(root, &path, found);
        } else if path.extension().is_some_and(|ending| ending == "scape") {
            let name = path.strip_prefix(root).unwrap().to_str().unwrap().replace('\\', "/");
            found.insert(name, std::fs::read_to_string(path).unwrap());
        }
    }
}

fn with_packages() -> Engine {
    let mut engine = Engine::new();
    for pack in PACKS {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs").join(pack);
        let mut found = BTreeMap::new();
        files(&root.join("models"), &root.join("models"), &mut found);
        good(&mut engine, &json!({"do": "package", "name": pack, "files": found}));
    }
    engine
}

fn catalogue(engine: &mut Engine) -> Vec<Value> {
    let mut all = Vec::new();
    loop {
        let request = json!({"do": "catalogue", "from": all.len(), "count": 100});
        let answer = good(engine, &request);
        all.extend(answer["components"].as_array().unwrap().iter().cloned());
        if answer["total"] == all.len() {
            return all;
        }
    }
}

/// The text after edits, as a page would make them.
fn edited(text: &str, edits: &Value) -> String {
    let (mut new, mut done) = (String::new(), 0);
    for edit in edits.as_array().unwrap() {
        let at = |name: &str| usize::try_from(edit[name].as_u64().unwrap()).unwrap();
        new += &text[done..at("start")];
        new += edit["text"].as_str().unwrap();
        done = at("end");
    }
    new + &text[done..]
}

fn slice<'t>(text: &'t str, span: &Value) -> &'t str {
    let at = |index: usize| usize::try_from(span[index].as_u64().unwrap()).unwrap();
    &text[at(0)..at(1)]
}

fn block<'s>(sheet: &'s Value, name: &str) -> &'s Value {
    let blocks = sheet["blocks"].as_array().unwrap();
    blocks.iter().find(|own| own["name"] == name).unwrap()
}

#[test]
fn every_component_is_in_the_catalogue() {
    let mut engine = with_packages();
    let all = catalogue(&mut engine);
    // The files say how many there are.
    let mut found = BTreeMap::new();
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    let library = here.join("../rustscape-lang/library");
    files(&library, &library.join("foundation"), &mut found);
    for pack in PACKS {
        let root = here.join("../../packs").join(pack).join("models");
        files(&root, &root, &mut found);
    }
    let is_shown = |text: &&String| {
        let mut heads = text.lines().filter(|line| line.starts_with("component"));
        heads.next().is_some_and(|line| !line.contains("Hidden = true"))
    };
    assert_eq!(all.len(), found.values().filter(is_shown).count());
    for own in &all {
        let name = own["name"].as_str().unwrap();
        assert!(!own["title"].as_str().unwrap().is_empty(), "{name}");
        assert!(name.starts_with(&format!("{}.", own["area"].as_str().unwrap())), "{name}");
        for port in own["ports"].as_array().unwrap() {
            // What a port of open type takes is known only in a model.
            let domain = port["kind"].as_str().unwrap();
            assert!(port["role"] != "node" || domain.contains('.'), "{name}: {port}");
        }
        for parameter in own["parameters"].as_array().unwrap() {
            let has_text = !parameter["text"].as_str().unwrap().is_empty();
            assert!(has_text && !parameter["value"].as_str().unwrap().is_empty(), "{name}");
        }
    }
    let find = |name: &str| all.iter().find(|own| own["name"] == name).unwrap();
    let resistor = find("foundation.electrical.elements.resistor");
    let [value] = resistor["parameters"].as_array().unwrap().as_slice() else { panic!() };
    assert_eq!((&value["name"], &value["kind"]), (&json!("R"), &json!("Ohm")));
    let p = &resistor["ports"][0];
    assert_eq!((&p["name"], &p["role"]), (&json!("p"), &json!("node")));
    assert_eq!(p["kind"], "foundation.electrical.electrical");
    let choices = all.iter().flat_map(|own| own["parameters"].as_array().unwrap());
    assert!(choices.filter(|own| own["choices"].as_array().unwrap().len() > 1).count() > 10);
}

/// Each component is put into a model, looked at, and taken out again.
#[test]
fn every_component_can_be_placed_and_removed() {
    let mut engine = with_packages();
    let names: Vec<String> =
        catalogue(&mut engine).iter().map(|own| own["name"].as_str().unwrap().to_owned()).collect();
    let start = "component bench\n    % A bench\nend\n";
    let mut placed = 0;
    for name in &names {
        let action = json!({"act": "add", "component": name, "name": "part_1", "place": [1, 2]});
        let answer = ask(&mut engine, &json!({"do": "change", "text": start, "action": action}));
        if answer["ok"] == false {
            // Only what needs signals of a certain kind can be refused.
            let text = answer.to_string();
            assert!(text.contains("open type") || text.contains("abstract"), "{name}: {text}");
            continue;
        }
        placed += 1;
        let text = edited(start, &answer["edits"]);
        assert_eq!(edited(&text, &answer["undo"]), start);
        let own = block(&answer["sheet"], "part_1");
        assert_eq!((&own["component"], &own["place"]), (&json!(name), &json!([1, 2])));
        assert_eq!(slice(&text, &own["name_span"]), "part_1");
        assert_eq!(slice(&text, &own["component_span"]), name);
        // The same as a diagram that is read from the text.
        let read = good(&mut engine, &json!({"do": "sheet", "text": text, "path": "bench.scape"}));
        assert_eq!(read["sheet"], answer["sheet"]);
        let at = text.find(name.as_str()).unwrap() + name.len();
        let shown = good(&mut engine, &json!({"do": "describe", "text": text, "at": at}));
        assert!(shown["text"].as_str().unwrap().contains(name.as_str()), "{name}: {shown}");
        let items = good(&mut engine, &json!({"do": "complete", "text": text, "at": at}));
        let last = name.rsplit('.').next().unwrap();
        let items = items["items"].as_array().unwrap();
        assert!(items.iter().any(|item| item["label"] == last), "{name}");
        let action = json!({"act": "remove", "blocks": ["part_1"]});
        let answer = good(&mut engine, &json!({"do": "change", "text": text, "action": action}));
        assert_eq!(edited(&text, &answer["edits"]), start);
    }
    assert_eq!(placed, names.len());
}

#[test]
fn a_circuit_is_changed_step_by_step() {
    let mut engine = Engine::new();
    let sheet = good(&mut engine, &json!({"do": "sheet", "text": CIRCUIT}))["sheet"].clone();
    assert_eq!((&sheet["editable"], &sheet["path"]), (&json!(true), &json!("circuit.scape")));
    let load = block(&sheet, "load");
    assert_eq!(slice(CIRCUIT, &load["place_span"]), "at(1, 0)");
    assert_eq!(load["cell"], json!({"column": 1, "row": 0, "turn": 0}));
    assert_eq!(slice(CIRCUIT, &block(&sheet, "source")["settings"][0]["span"]), "v0 = {5, 'V'}");
    assert_eq!(sheet["wires"].as_array().unwrap().len(), 2);
    assert_eq!(sheet["connections"][0]["wires"], json!([0]));

    let mut text = CIRCUIT.to_owned();
    for action in [
        json!({"act": "add", "component": "foundation.electrical.elements.capacitor", "name": "c"}),
        json!({"act": "connect", "ends": ["c.p", "load.p"]}),
        json!({"act": "connect", "ends": ["c.n", "*"]}),
        json!({"act": "set", "block": "c", "parameter": "c", "value": "2", "unit": "mF"}),
        json!({"act": "turn", "block": "c", "degrees": 90}),
        json!({"act": "rename", "block": "load", "name": "lamp"}),
    ] {
        let answer = good(&mut engine, &json!({"do": "change", "text": text, "action": action}));
        let new = edited(&text, &answer["edits"]);
        assert_eq!(edited(&new, &answer["undo"]), text);
        text = new;
    }
    let found = good(&mut engine, &json!({"do": "messages", "text": text}));
    assert_eq!(found["messages"], json!([]), "{text}");
    // The run understands the same text.
    assert_eq!(good(&mut engine, &json!({"do": "check", "text": text}))["name"], "circuit");
    let action = json!({"act": "connect", "ends": ["c.p", "nothing.p"]});
    let answer = ask(&mut engine, &json!({"do": "change", "text": text, "action": action}));
    assert_eq!(
        (&answer["ok"], &answer["messages"][0]["code"]),
        (&json!(false), &json!("unknown-name"))
    );
}

#[test]
fn messages_have_places_in_bytes() {
    let mut engine = Engine::new();
    let text =
        CIRCUIT.replace("{5, 'V'}", "{5, 'A'}").replace("elements.resistor", "elements.resister");
    let answer = good(&mut engine, &json!({"do": "messages", "text": text}));
    let messages = answer["messages"].as_array().unwrap();
    let places: Vec<&str> = messages.iter().map(|own| slice(&text, &own["span"])).collect();
    assert_eq!(places, ["{5, 'A'}", "resister"], "{answer}");
    // A diagram of a text with mistakes says the same and has no blocks.
    let answer = ask(&mut engine, &json!({"do": "sheet", "text": text}));
    assert_eq!(answer["ok"], false);
    assert!(answer["messages"][0]["span"].is_array(), "{answer}");
    let answer =
        ask(&mut engine, &json!({"do": "sheet", "text": "component c\n components\n x = ;\n"}));
    assert_eq!(answer["ok"], false);
    // So does a change of it, and what a refusal is about.
    let action = json!({"act": "cut", "end": "source.p"});
    let answer = ask(&mut engine, &json!({"do": "change", "text": text, "action": action}));
    assert_eq!(slice(&text, &answer["messages"][0]["span"]), "{5, 'A'}", "{answer}");
    let text = CIRCUIT.replace("load.p)", "[load.p])");
    let action = json!({"act": "detach", "end": "load.p"});
    let answer = ask(&mut engine, &json!({"do": "change", "text": text, "action": action}));
    let place = slice(&text, &answer["messages"][0]["span"]);
    assert!(place.starts_with("connect("), "{answer}");
    // A folder can have a name with `+`, which is no part of the names in it.
    let request = json!({"do": "sheet", "text": CIRCUIT, "path": "+shop/circuit.scape"});
    assert_eq!(good(&mut engine, &request)["sheet"]["name"], "shop.circuit");
    // What concerns the whole model has no place.
    let text = CIRCUIT.replace(", *)", ")");
    let answer = good(&mut engine, &json!({"do": "messages", "text": text}));
    assert_eq!(answer["messages"][0]["code"], "no-reference", "{answer}");
}

#[test]
fn texts_take_the_place_of_files_with_their_path() {
    let mut engine = Engine::new();
    let lamp = "component lamp\n    % A lamp\n    nodes\n        \
                p = foundation.electrical.electrical;\n    end\nend\n";
    let files = json!({"shop/lamp.scape": lamp});
    good(&mut engine, &json!({"do": "package", "name": "shop", "files": files}));
    let room = "component room\n    components\n        l = shop.lamp;\n    end\nend\n";
    let ports = |engine: &mut Engine| {
        let answer = good(engine, &json!({"do": "sheet", "text": room}));
        block(&answer["sheet"], "l")["ports"].as_array().unwrap().len()
    };
    assert_eq!(ports(&mut engine), 1);
    // The part is changed as its own text, and shown inside as it is stored.
    let new = lamp.replace("p =", "q = foundation.electrical.electrical;\n        p =");
    let request = json!({"do": "sheet", "text": new, "path": "shop/lamp.scape"});
    assert_eq!(good(&mut engine, &request)["sheet"]["name"], "shop.lamp");
    good(&mut engine, &json!({"do": "messages", "text": new, "path": "shop/lamp.scape"}));
    assert_eq!(ports(&mut engine), 1);
    let files = json!({"shop/lamp.scape": new});
    good(&mut engine, &json!({"do": "package", "name": "shop", "files": files}));
    assert_eq!(ports(&mut engine), 2);
    // A diagram that was made while another text was shown is not used again.
    let old = json!({"do": "sheet", "text": lamp, "path": "shop/lamp.scape", "component": "room"});
    let stored = json!({"room.scape": room});
    good(&mut engine, &json!({"do": "package", "name": "rooms", "files": stored}));
    let shown = good(&mut engine, &old);
    assert_eq!(block(&shown["sheet"], "l")["ports"].as_array().unwrap().len(), 1);
    assert_eq!(ports(&mut engine), 2);
    good(&mut engine, &json!({"do": "package", "name": "rooms", "files": {}}));
    // Parts of the library can be looked at.
    let request = json!({"do": "sheet", "text": room, "component": "shop.lamp"});
    assert_eq!(good(&mut engine, &request)["sheet"]["editable"], false);
    let total =
        good(&mut engine, &json!({"do": "catalogue", "count": 0}))["total"].as_u64().unwrap();
    let from = json!({"do": "catalogue", "from": total - 1});
    assert_eq!(good(&mut engine, &from)["components"][0]["name"], "shop.lamp");
}

#[test]
fn requests_with_mistakes_are_refused() {
    let mut engine = Engine::new();
    for request in [
        json!({"do": "complete", "text": "component c\nend\n"}),
        json!({"do": "sheet", "text": "", "place": 1}),
        json!({"do": "change", "text": "", "action": {"act": "fly"}}),
        json!({"do": "describe", "at": 1}),
        // Nobody would look for mistakes in these.
        json!({"do": "messages", "text": "component", "path": "lamp.txt"}),
        json!({"do": "messages", "text": "component", "path": ""}),
        json!({"do": "sheet", "text": "", "path": "../lamp.scape"}),
        json!({"do": "complete", "text": "", "path": "a//lamp.scape", "at": 0}),
    ] {
        let answer = ask(&mut engine, &request);
        assert_eq!(answer["messages"][0]["code"], "invalid-request", "{request}");
    }
    for request in [
        json!({"do": "sheet", "text": ""}),
        json!({"do": "sheet", "text": "domain d\nend\n"}),
        json!({"do": "change", "text": "", "action": {"act": "cut", "end": "a.p"}}),
        json!({"do": "sheet", "text": CIRCUIT, "component": "nowhere"}),
    ] {
        assert_eq!(ask(&mut engine, &request)["ok"], false, "{request}");
    }
    let answer = good(&mut engine, &json!({"do": "describe", "text": "\u{20ac}", "at": 1}));
    assert_eq!(answer["text"], Value::Null);
    good(&mut engine, &json!({"do": "complete", "text": "\u{20ac}", "at": 1}));
}

/// How long the requests take with all packages, for a look by hand.
#[test]
#[ignore = "prints times"]
#[allow(clippy::print_stdout)]
fn times_of_requests() {
    let mut engine = with_packages();
    let time = |engine: &mut Engine, what: &str, request: &Value| {
        let start = Instant::now();
        let length = engine.answer(request.to_string().as_bytes()).len();
        println!("{what}: {:.1} ms, {length} bytes", start.elapsed().as_secs_f64() * 1e3);
    };
    time(&mut engine, "catalogue", &json!({"do": "catalogue"}));
    for round in ["first", "second"] {
        let at = CIRCUIT.find("dc_volt").unwrap() + 5;
        for request in ["messages", "complete", "describe", "sheet"] {
            let mut plan = json!({"do": request, "text": CIRCUIT});
            if ["complete", "describe"].contains(&request) {
                plan["at"] = json!(at);
            }
            time(&mut engine, &format!("{round} {request}"), &plan);
        }
    }
}
