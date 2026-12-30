//! Questions about radio circuits, answered on this computer. The numbers are those
//! that `rustscape radio` and `rustscape periodic` print in `docs/radio-design.md`,
//! where a test of the command line keeps them. Its transistor and its diode are
//! written in Scape here, as the pages do not read other languages.
#![cfg(feature = "radio")]

use std::path::Path;

use rustscape_web::Engine;
use serde_json::{Value, json};

const MATCHING: &str = "component matching
  parameters
    L = {150, 'nH'};
    C = {12, 'pF'};
  end
  components
    input = rf.port(port_number = 1);
    coil = foundation.electrical.elements.inductor(l = L, r = {2.4, 'Ohm'});
    capacitor = foundation.electrical.elements.capacitor(c = C, r = {0.3, 'Ohm'});
    output = rf.port(port_number = 2, R = {200, 'Ohm'});
  end
  connections
    connect(input.p, coil.p);
    connect(coil.n, capacitor.p, output.p);
    connect(input.n, capacitor.n, output.n, *);
  end
end
";

fn ask(engine: &mut Engine, action: &Value) -> Value {
    let request = json!({"do": "radio", "action": action});
    serde_json::from_slice(&engine.answer(request.to_string().as_bytes())).unwrap()
}

/// An engine with the package that has the ports.
fn engine() -> Engine {
    let place = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/rf/models/rf");
    let mut files = serde_json::Map::new();
    for entry in std::fs::read_dir(place).unwrap() {
        let entry = entry.unwrap();
        let name = format!("rf/{}", entry.file_name().to_str().unwrap());
        files.insert(name, std::fs::read_to_string(entry.path()).unwrap().into());
    }
    let mut engine = Engine::new();
    let request = json!({"do": "package", "name": "rf", "files": files});
    let answer: Value =
        serde_json::from_slice(&engine.answer(request.to_string().as_bytes())).unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    engine
}

fn model(name: &str) -> String {
    let place = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/radio");
    std::fs::read_to_string(place.join(format!("{name}.scape"))).unwrap()
}

/// The size of an element in decibels at each frequency, with three digits.
fn decibels(answer: &Value, to: u32, from: u32) -> Vec<String> {
    let all = answer["elements"].as_array().unwrap_or_else(|| panic!("{answer}"));
    let own = all.iter().find(|own| own["to"] == to && own["from"] == from).unwrap();
    let part = |number: usize| own["values"][number].as_array().unwrap().iter();
    let size = |(re, im): (&Value, &Value)| re.as_f64().unwrap().hypot(im.as_f64().unwrap());
    part(0).zip(part(1)).map(|own| format!("{:.3}", 20.0 * size(own).log10())).collect()
}

fn digits(list: &Value) -> Vec<String> {
    let text = |own: &Value| own.as_f64().map_or("-".to_owned(), |own| format!("{own:.3}"));
    list.as_array().unwrap().iter().map(text).collect()
}

fn message(answer: &Value) -> &str {
    assert_eq!(answer["ok"], false, "{answer}");
    answer["messages"][0]["text"].as_str().unwrap()
}

#[test]
fn a_matching_network_has_the_numbers_of_the_guide() {
    let mut engine = engine();
    let sweep = json!({"act": "sweep", "text": MATCHING, "from": "80MHz", "to": "120 MHz",
        "points": "5", "noise": true});
    let answer = ask(&mut engine, &sweep);
    assert_eq!(answer["ports"], json!(["input", "output"]));
    assert_eq!(answer["references"], json!([[50.0, 0.0], [200.0, 0.0]]));
    assert_eq!(answer["frequencies"], json!([80e6, 90e6, 100e6, 110e6, 120e6]));
    let own = decibels(&answer, 1, 1);
    assert_eq!(own, ["-10.448", "-13.813", "-18.331", "-16.236", "-11.149"]);
    let own = decibels(&answer, 2, 1);
    assert_eq!(own, ["-0.546", "-0.342", "-0.246", "-0.313", "-0.585"]);
    let own = decibels(&answer, 2, 2);
    assert_eq!(own, ["-11.296", "-15.407", "-22.213", "-17.041", "-11.115"]);
    let own = &answer["stability"];
    assert_eq!(digits(&own["mu"]), ["1.002"; 5]);
    assert_eq!(digits(&own["available"]), ["-0.044", "-0.050", "-0.056", "-0.061", "-0.067"]);
    let own = &answer["noise"];
    assert_eq!(digits(&own["figure"]), ["0.211", "0.215", "0.220", "0.227", "0.235"]);
    assert_eq!(digits(&own["least"]), ["0.044", "0.050", "0.056", "0.061", "0.067"]);

    let other = MATCHING.replace("150,", "120,").replace("12,", "15,");
    let sweep = json!({"act": "sweep", "text": other, "from": "100 MHz", "to": "1 GHz",
        "points": "10", "decade": true});
    let answer = ask(&mut engine, &sweep);
    assert_eq!(answer["frequencies"].as_array().unwrap().len(), 11);
    assert_eq!(decibels(&answer, 1, 1)[0], "-21.615");
    assert_eq!(decibels(&answer, 2, 2)[0], "-18.534");
    assert_eq!(answer["noise"], Value::Null);
}

#[test]
fn an_amplifier_has_the_numbers_of_the_guide() {
    let mut engine = engine();
    let files = json!({"fet.scape": model("fet")});
    let text = model("amplifier");
    let answer = ask(
        &mut engine,
        &json!({"act": "sweep", "text": text, "files": files, "from": "1 GHz", "to": "3 GHz",
            "points": "3"}),
    );
    assert_eq!(decibels(&answer, 1, 1), ["-0.725", "-6.976", "-5.364"]);
    assert_eq!(decibels(&answer, 2, 1), ["3.241", "13.151", "9.914"]);
    assert_eq!(decibels(&answer, 1, 2), ["-46.321", "-29.939", "-28.911"]);
    let own = &answer["stability"];
    assert_eq!(digits(&own["k"]), ["2.308", "2.689", "3.235"]);
    assert_eq!(digits(&own["mu"]), ["1.069", "2.359", "5.279"]);
    assert_eq!(digits(&own["available"]), ["18.358", "14.398", "11.411"]);
    assert_eq!(digits(&own["stable"]), ["24.781", "21.545", "19.412"]);

    // What MAG has not where the circuit is not stable for certain.
    let far = json!({"act": "sweep", "text": text, "files": files, "from": "20 GHz",
        "to": "30 GHz", "points": "2"});
    assert_eq!(digits(&ask(&mut engine, &far)["stability"]["available"]), ["-0.495", "-"]);

    let names = ask(&mut engine, &json!({"act": "names", "text": text, "files": files}));
    let signal = json!({"name": "signal", "unit": "V", "value": 0.0});
    assert!(names["inputs"].as_array().unwrap().contains(&signal), "{names}");

    let drive = |peak: &str| json!([{"input": "signal", "peak": peak, "frequency": "2.4GHz"}]);
    let find = json!({"act": "find", "text": text, "files": files, "tones": ["2.4 GHz"],
        "harmonics": "8", "drives": drive("500 mV")});
    let found = ask(&mut engine, &find);
    assert_eq!(found["kept"], 9, "{found}");
    let own = ask(&mut engine, &json!({"act": "spectrum", "name": "output.v"}));
    assert_eq!(own["unit"], "V");
    let first = own["lines"].as_array().unwrap().iter().find(|own| own[0] == 1).unwrap();
    let (re, im) = (first[3].as_f64().unwrap(), first[4].as_f64().unwrap());
    assert_eq!(format!("{:.6}", re.hypot(im) / 0.5), "1.828025");
    assert_eq!(format!("{:.2}", im.atan2(re).to_degrees()), "145.65");
}

#[test]
fn a_mixer_has_the_numbers_of_the_guide() {
    let mut engine = engine();
    let drives = json!([
        {"input": "waves", "peak": "0.01", "frequency": "2.4 GHz"},
        {"input": "waves", "peak": "1", "frequency": "2.3 GHz"},
    ]);
    let files = json!({"schottky.scape": model("schottky")});
    let find = json!({"act": "find", "text": model("mixer"), "files": files,
        "tones": ["2.4 GHz", "2.3 GHz"], "harmonics": "1, 16", "order": "17", "drives": drives});
    let found = ask(&mut engine, &find);
    assert_eq!((&found["kept"], &found["tones"]), (&json!(50), &json!([2.4e9, 2.3e9])), "{found}");
    let own = ask(&mut engine, &json!({"act": "spectrum", "name": "output.v"}));
    let gain = |product: [i32; 2], peak: f64| {
        let mut all = own["lines"].as_array().unwrap().iter();
        let own = all.find(|own| own[0] == product[0] && own[1] == product[1]).unwrap();
        let (re, im) = (own[3].as_f64().unwrap(), own[4].as_f64().unwrap());
        format!("{:.6} {:.2}", re.hypot(im) / peak, im.atan2(re).to_degrees())
    };
    assert_eq!(gain([1, -1], 0.01), "0.247298 -21.13");
    assert_eq!(gain([0, 1], 1.0), "0.006749 -148.20");
    // It is gone when another one cannot be found.
    let other = json!({"act": "find", "text": model("mixer"), "files": files, "tones": ["0 Hz"]});
    assert!(message(&ask(&mut engine, &other)).starts_with("a tone must be a frequency"));
    let gone = ask(&mut engine, &json!({"act": "spectrum", "name": "output.v"}));
    assert_eq!(message(&gone), "no state was found yet");
}

#[test]
fn waves_have_the_units_of_their_inputs() {
    let text = "component warm\n inputs\n  T = {20, 'degC'};\n  u = {1, 'V'};\n end\n outputs\n  \
                y = {0, 'K'};\n  z = {0, 'V'};\n end\n equations\n  y == T;\n  z == u;\n end\nend\n";
    let mut engine = Engine::new();
    let drives = json!([
        {"input": "T", "mean": "25", "peak": "10", "frequency": "1 kHz", "phase": "90"},
        {"input": "u", "mean": "2 V", "peak": "5 mV", "frequency": "2 kHz", "phase": "1 rad"},
    ]);
    let find = json!({"act": "find", "text": text, "tones": ["1000"], "drives": drives});
    let found = ask(&mut engine, &find);
    assert_eq!((&found["ok"], &found["kept"]), (&json!(true), &json!(21)), "{found}");
    let mut spectrum = |name: &str, number: usize| {
        let own = ask(&mut engine, &json!({"act": "spectrum", "name": name}));
        let own = own["lines"][number].clone();
        (own[3].as_f64().unwrap(), own[4].as_f64().unwrap())
    };
    let near = |(a, b): (f64, f64), (c, d): (f64, f64)| (a - c).abs() + (b - d).abs() < 1e-9;
    // A mean of 25 degrees, and a wave of 10 kelvin.
    assert!(near(spectrum("y", 0), (298.15, 0.0)));
    assert!(near(spectrum("y", 1), (0.0, 10.0)));
    assert!(near(spectrum("z", 0), (2.0, 0.0)));
    assert!(near(spectrum("z", 2), (5e-3 * 1_f64.cos(), 5e-3 * 1_f64.sin())));

    // No mean is 0 degrees and not 0 kelvin, and the means of two waves add up in degrees.
    for (means, kelvin) in [(["", ""], 273.15), (["0", "0"], 273.15), (["", "25"], 298.15)] {
        let [one, two] =
            means.map(|own| json!({"input": "T", "mean": own, "peak": "1", "frequency": "1 kHz"}));
        let find = json!({"act": "find", "text": text, "tones": ["1000"], "drives": [one, two]});
        assert_eq!(ask(&mut engine, &find)["ok"], true);
        let own = ask(&mut engine, &json!({"act": "spectrum", "name": "y"}));
        let part = |line: usize| own["lines"][line][3].as_f64().unwrap();
        assert!((part(0) - kelvin).abs() < 1e-9 && (part(1) - 2.0).abs() < 1e-9, "{own}");
    }
}

#[test]
fn mistakes_are_said_with_what_was_written() {
    let mut engine = engine();
    let mut sweep = |from: &str, to: &str, points: &str, decade: bool| {
        let own = json!({"act": "sweep", "text": MATCHING, "from": from, "to": to,
            "points": points, "decade": decade});
        message(&ask(&mut engine, &own)).to_owned()
    };
    assert_eq!(
        sweep("fast", "1 GHz", "5", false),
        "the lowest frequency must be a number such as `2.4 GHz`, not `fast`"
    );
    assert_eq!(
        sweep("2 GHz", "1 GHz", "5", false),
        "the highest frequency must be above the lowest one"
    );
    assert_eq!(sweep("0", "1 GHz", "ten", false), "the points must be a whole number, not `ten`");
    assert_eq!(sweep("0", "1 GHz", "1", false), "a range needs two points or more");
    assert!(sweep("0", "1 GHz", "10", true).contains("must be above 0 Hz"));
    for decade in [false, true] {
        assert!(sweep("1 Hz", "1 GHz", "4000000", decade).contains("up to 10001 frequencies"));
    }

    // One in the text has its place.
    let text = MATCHING.replace("coil.n", "coil.m");
    let own = json!({"act": "sweep", "text": text, "from": "0", "to": "1 GHz", "points": "3"});
    let answer = ask(&mut engine, &own);
    message(&answer);
    assert_eq!(answer["messages"][0]["places"][0]["line"], 14, "{answer}");
    let none = "component a\n variables\n  x = 1;\n end\n equations\n  der(x) == -x/{1, 's'};\n end\nend\n";
    let own = json!({"act": "sweep", "text": none, "from": "0", "to": "1 GHz", "points": "3"});
    assert_eq!(message(&ask(&mut engine, &own)), "the model has no ports");

    let mut find = |drive: Value, harmonics: &str| {
        let own = json!({"act": "find", "text": MATCHING, "tones": ["1 GHz"], "drives": [drive],
            "harmonics": harmonics});
        ask(&mut engine, &own)["messages"][0].clone()
    };
    let wave =
        |input: &str, peak: &str| json!({"input": input, "peak": peak, "frequency": "1 GHz"});
    let own = find(wave("signal", "1"), "");
    assert_eq!(own["text"], "the model has no input `signal`, which a wave could drive");
    let own = find(wave("input.e", "1 A"), "");
    assert_eq!(
        own["text"],
        "the peak of the wave for `input.e` must be a number in `V`, not `1 A`"
    );
    let own = find(wave("input.e", "1"), "3, few");
    assert_eq!(own["text"], "the harmonics must be a whole number above 0, not `few`");
}
