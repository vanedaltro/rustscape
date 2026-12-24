//! How long an editor waits for messages after a change in a large project.
//!
//! `cargo test --release -p rustscape-lsp --test latency -- --nocapture` prints
//! the times. Without optimisation, the limit is wider.

mod client;

use std::fmt::Write;
use std::time::{Duration, Instant};

use client::Client;
use rustscape::session::Project;
use serde_json::{Value, json};

/// The required median in a program that is built for use.
const LIMIT: Duration = Duration::from_millis(if cfg!(debug_assertions) { 1000 } else { 100 });

const CELLS: usize = 700;
const GROUPS: usize = 250;
const BASES: usize = 25;
const FUNCTIONS: usize = 24;

/// A project of 1,000 files: a domain, bases, functions, 700 cells with
/// equations, and 250 groups of six cells.
fn project() -> Vec<(String, String)> {
    let mut files = vec![(
        "lib/line.scape".to_owned(),
        "domain line\n  variables\n    v = {0, 'V'};\n  end\n  variables (Balancing = true)\n    \
         i = {0, 'A'};\n  end\nend\n"
            .to_owned(),
    )];
    for k in 0..BASES {
        let text = format!(
            "component (Hidden = true) base{k}\n% Two ends\n  nodes\n    p = lib.line; % +:left\n    \
             n = lib.line; % -:right\n  end\n  variables\n    i = {{0, 'A'}}; % Current\n    \
             v = {{0, 'V'}}; % Voltage\n  end\n  branches\n    i : p.i -> n.i;\n  end\n  equations\n    \
             v == p.v - n.v;\n  end\nend\n"
        );
        files.push((format!("lib/base{k}.scape"), text));
    }
    for k in 0..FUNCTIONS {
        let text = format!(
            "function y = shape{k}(x)\n  definitions\n    half = x/2;\n    y = half*(1 + tanh(half)) + {k};\n  end\nend\n"
        );
        files.push((format!("lib/shape{k}.scape"), text));
    }
    for k in 0..CELLS {
        files.push((format!("cells/cell{k}.scape"), cell(k)));
    }
    for k in 0..GROUPS {
        let mut text = format!(
            "component group{k}\n% Six cells\n  parameters\n    size = {{{}, 'kOhm'}}; % Size\n  end\n  \
             nodes\n    p = lib.line; % +:left\n    n = lib.line; % -:right\n  end\n  components\n",
            k + 1
        );
        for part in 0..6 {
            let cell = (k * 6 + part * 37) % CELLS;
            let _ = writeln!(text, "    part{part} = cells.cell{cell}(R = {}*size);", part + 1);
        }
        text += "  end\n  connections\n    connect(p, part0.p, part1.p, part2.p);\n    \
                 connect(part0.n, part3.p);\n    connect(part1.n, part4.p);\n    \
                 connect(part2.n, part5.p);\n    connect(n, part3.n, part4.n, part5.n);\n  end\nend\n";
        files.push((format!("groups/group{k}.scape"), text));
    }
    assert_eq!(files.len(), 1000);
    files
}

/// A cell of about 40 lines with a resistance, a capacitance and a loss that
/// heats it.
fn cell(k: usize) -> String {
    format!(
        "component cell{k} < lib.base{}
% Cell {k}
  parameters
    R = {{1, 'kOhm'}};            % Resistance
    C = {{{}, 'uF'}};             % Capacitance
    mass = {{0.1, 'kg'}};         % Mass
    heat = {{900, 'J/(kg*K)'}};   % Specific heat
    loss = {{0.02, 'W/K'}};       % Loss to the air
    slope = {{4e-3, '1/K'}};      % Temperature coefficient
  end
  variables
    u = {{value = {{0, 'V'}}, priority = priority.high}}; % Inner voltage
    T = {{value = {{300, 'K'}}, priority = priority.high}}; % Temperature
    power = {{0, 'W'}};           % Loss
  end
  intermediates
    now = R*(1 + slope*(T - {{300, 'K'}})); % Resistance at this temperature
  end
  equations
    assert(R > {{0, 'Ohm'}}, 'The resistance must be positive');
    let
      drop = v - u;
      scale = lib.shape{}(u/{{1, 'V'}});
    in
      drop == i*now*(1 + 0*scale);
      i == C*der(u);
      power == drop*i;
    end
    mass*heat*der(T) == power - loss*(T - {{300, 'K'}});
  end
end
",
        k % BASES,
        k % 90 + 1,
        k % FUNCTIONS
    )
}

fn median(times: &mut [Duration]) -> Duration {
    times.sort_unstable();
    times[times.len() / 2]
}

fn has(code: &str) -> impl Fn(&Value, &[Value]) -> bool {
    move |_, list| list.iter().any(|message| message["code"] == code)
}

#[test]
fn messages_come_fast_in_a_project_of_a_thousand_files() {
    let files = project();
    let files: Vec<(&str, &str)> = files.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
    let started = Instant::now();
    let mut client = Client::new("latency", &files, Value::Null);
    println!("start: {:?}", started.elapsed());
    let mistakes = Project::open(&client.directory).unwrap().check();
    assert_eq!(mistakes.first().map(ToString::to_string), None);
    // The first look at all files is over when the last of them has a message.
    client.open("groups/group249.scape");
    client.wait("groups/group249.scape", |version, _| *version == 1);
    println!("first file: {:?}", started.elapsed());

    // Every mistake is reported while the other files are still looked at.
    let (mut broken, mut repaired) = (Vec::new(), Vec::new());
    for round in 0..61_usize {
        // In all kinds of files in the proportion in which there are such.
        let (path, text) = files[(round * 389 + 17) % files.len()];
        client.open(path);
        client.wait(path, |version, _| *version == 1);
        // As while typing: one character, which makes a name unknown or a word
        // meaningless.
        let mark = text.rfind(" end\n").unwrap();
        let line = text[..mark].matches('\n').count();
        let place = json!({ "line": line, "character": 0 });
        let change = json!([{ "range": { "start": place, "end": place }, "text": "=" }]);
        let document = json!({ "uri": client.uri(path), "version": 2 });
        let before = Instant::now();
        let params = json!({ "textDocument": document, "contentChanges": change });
        client.notify("textDocument/didChange", params);
        client.wait(path, |version, list| *version == 2 && !list.is_empty());
        broken.push(before.elapsed());
        let before = Instant::now();
        client.change(path, 3, text);
        client.wait(path, |version, list| *version == 3 && list.is_empty());
        repaired.push(before.elapsed());
        let document = json!({ "uri": client.uri(path) });
        client.notify("textDocument/didClose", json!({ "textDocument": document }));
    }
    println!("a syntax error: median {:?}", median(&mut broken));
    // This needs the whole analysis of the file.
    let typical = median(&mut repaired);
    println!("its repair: median {typical:?}, longest {:?}", repaired[repaired.len() - 1]);

    // A cell and the groups that use it.
    let mut users = Vec::new();
    for k in 0..15 {
        let path = format!("cells/cell{}.scape", k * 6);
        let group = format!("groups/group{k}.scape");
        client.open(&path);
        let before = Instant::now();
        client.change(
            &path,
            2,
            &cell(k * 6).replace("R = {", "Q = {").replace("R*", "Q*").replace("R > ", "Q > "),
        );
        client.wait(&group, |_, list| !list.is_empty());
        users.push(before.elapsed());
        client.change(&path, 3, &cell(k * 6));
        client.wait(&group, |_, list| list.is_empty());
    }
    println!("until the users of a cell know: median {:?}", median(&mut users));

    // The domain, on which all but the functions depend.
    client.open("lib/line.scape");
    let line = files[0].1;
    client.wait("lib/line.scape", |version, _| *version == 1);
    let before = Instant::now();
    client.change("lib/line.scape", 2, &line.replace("v = {0, 'V'}", "v = {0, 'm'}"));
    client.wait("lib/line.scape", |version, _| *version == 2);
    println!("the domain itself: {:?}", before.elapsed());
    for k in 0..BASES {
        client.wait(&format!("lib/base{k}.scape"), has("unit-mismatch"));
    }
    println!("until everything that extends it or uses it directly knows: {:?}", before.elapsed());
    assert!(typical < LIMIT, "{typical:?}");
}
