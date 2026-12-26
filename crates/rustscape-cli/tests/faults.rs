//! Faults in `rustscape run`, `rustscape faults` and other commands.

mod common;

use common::Directory;

/// 1 V over 1 kOhm and 1 uF. The resistor can change.
const RC: &str = "component rc
  outputs
    level = {0, 'mV'}; % Of the capacitor
  end
  parameters
    R = {1, 'kOhm'};
  end
  variables
    v = {value = {1, 'V'}, priority = priority.high};
    i = {0, 'mA'};
  end
  equations
    level == v;
    law : v == R*i;
    {1, 'uF'}*der(v) == -i;
  end
  faults
    fault open % It breaks
      equations
        law : i == {0, 'A'};
      end
    end
    fault drift % It moves away
      parameters
        factor = 2; % How far
      end
      changes
        R = R*(1 + (factor - 1)*severity);
      end
    end
    fault wrong % It has no value
      equations
        law : v == i*{1, 'Ohm'}*sqrt(-1 - i/{1, 'mA'}*0);
      end
    end
  end
end
";

#[test]
fn the_guide_shows_what_the_commands_print() {
    let here = Directory::new();
    check_page("faults.md", 5, &here, &here.0);
}

/// The studies use the packages, and thus run in the folder of the repository.
#[test]
fn the_studies_of_the_guide_show_what_the_commands_print() {
    check_page("fault-studies.md", 4, &Directory::new(), &common::repository());
}

/// Runs the commands of a page of the guide in a folder, with its models `here`. With
/// `UPDATE_GUIDE=1`, it writes what they print into the page.
fn check_page(name: &str, least: usize, here: &Directory, folder: &std::path::Path) {
    let path = common::repository().join("docs").join(name);
    let page = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    let mut written = String::new();
    let mut commands = 0;
    for (index, part) in page.split("```").enumerate() {
        if index > 0 {
            written.push_str("```");
        }
        if let Some(model) = part.strip_prefix("scape\n") {
            let name = model.strip_prefix("component ").unwrap().lines().next().unwrap();
            here.write(&format!("{name}.scape"), model);
        }
        if let Some(text) = part.strip_prefix("console\n$ rustscape ") {
            let command = text.lines().next().unwrap();
            let arguments: Vec<&str> = command
                .split('"')
                .enumerate()
                .flat_map(|(position, own)| match position % 2 {
                    0 => own.split_whitespace().collect(),
                    _ => vec![own],
                })
                .collect();
            let mut run = here.command();
            let done =
                common::Done::from(run.current_dir(folder).args(&arguments).output().unwrap());
            let output = format!("{}{}", done.output, done.errors);
            assert!(!output.contains("error["), "{command}\n{output}");
            written += &["console\n$ rustscape ", command, "\n", &output].concat();
            commands += 1;
        } else {
            written.push_str(part);
        }
    }
    assert!(commands >= least);
    if std::env::var_os("UPDATE_GUIDE").is_some() {
        std::fs::write(&path, &written).unwrap();
        return;
    }
    // Other processors may round the last digits in another way.
    let (found, shown) = (words(&written), words(&page));
    assert_eq!(found.len(), shown.len(), "{written}");
    for (found, shown) in found.iter().zip(&shown) {
        match (found.parse::<f64>(), shown.parse::<f64>()) {
            (Ok(a), Ok(b)) => assert!((a - b).abs() <= 1e-9 + 1e-5 * b.abs(), "{a} is not {b}"),
            _ => assert_eq!(found, shown),
        }
    }
}

fn words(text: &str) -> Vec<&str> {
    text.split([' ', ',', '\n']).filter(|word| !word.is_empty()).collect()
}

fn number(text: &str) -> f64 {
    text.parse().unwrap_or_else(|_| panic!("`{text}` is no number"))
}

#[test]
fn a_run_has_faults_and_says_when_they_began() {
    let here = Directory::with(&[("rc.scape", RC)]);
    let base = ["run", "rc.scape", "--stop", "2 ms", "--record", "level", "--rtol", "1e-9"];
    let run = |fault: &str| here.run(&[&base[..], &["--fault", fault]].concat());
    let done = run("open(from = 1 ms)").with(0);
    let last = done.output.lines().last().unwrap();
    // The capacitor keeps what it had. The fault is recorded in any case.
    let fields: Vec<&str> = last.split(',').collect();
    assert!((number(fields[2]) - 1e3 * (-1.0_f64).exp()).abs() < 1e-4, "{last}");
    assert_eq!(fields[1], "faulty");
    assert!(done.output.starts_with("time [s],open,level [mV]\n"), "{}", done.output);
    let begun = done.errors.lines().find(|line| line.starts_with("note:")).unwrap();
    assert!(begun.starts_with("note: the fault `open` began at 0.00100000"), "{begun}");
    let late = run("open(from = 1 s)").with(0);
    assert!(late.errors.contains("the fault `open` did not begin"), "{}", late.errors);
    let unknown = run("opne").with(1);
    assert!(unknown.errors.contains("error[unknown-fault]"), "{}", unknown.errors);
    assert!(unknown.errors.contains("did you mean `open`?"), "{}", unknown.errors);
    let failed = run("wrong(from = 1 ms)").with(1);
    assert!(failed.errors.contains("fault `wrong`"), "{}", failed.errors);
    run("open(from = call)").with(2);
}

#[test]
fn a_study_writes_a_table_in_every_format() {
    let here = Directory::with(&[("rc.scape", RC)]);
    let base = ["faults", "rc.scape", "--stop", "1 ms", "--rtol", "1e-9"];
    let run = |more: &[&str]| here.run(&[&base[..], more].concat());
    let listed = run(&["--list"]).with(0).output;
    assert_eq!(
        listed,
        "open            It breaks\n\
         drift           It moves away\n    \
             factor = 2  How far\n    \
             growth      it can grow slowly, over this time\n\
         wrong           It has no value\n"
    );
    // All stated faults, one of which fails.
    let all = run(&["--format", "csv"]).with(1);
    let lines: Vec<&str> = all.output.lines().collect();
    assert_eq!(lines[0], "fault,began [s],ended [s],status,level [mV],reason");
    let end = |line: &str| number(line.split(',').nth(4).unwrap());
    assert!((end(lines[1]) - 1e3 * (-1.0_f64).exp()).abs() < 1e-4);
    assert!((end(lines[2]) - 1e3).abs() < 1e-9);
    assert!((end(lines[3]) - 1e3 * (-0.5_f64).exp()).abs() < 1e-4);
    assert!(lines[4].starts_with("wrong,,,failed,,"), "{}", lines[4]);
    assert_eq!(all.errors.trim_end(), "1 of 4 runs failed");

    let cases = ["--fault", "drift(factor = 4, from = 0.5 ms) + open(from = 0.8 ms)"];
    let more = ["--show", "max(i)", "--show", "level", "--threads", "3"];
    let text = run(&[&cases[..], &more].concat()).with(0).output;
    let lines: Vec<&str> = text.lines().collect();
    assert!(lines[0].starts_with("fault") && lines[0].ends_with("max(i) [mA]  level [mV]"));
    assert!(lines[1].starts_with("(none)") && lines[1].ends_with("367.879"), "{}", lines[1]);
    // exp(-0.5 - 0.3/4)
    assert!(lines[2].ends_with("562.705"), "{}", lines[2]);

    run(&["--fault", "drift", "-o", "table.json", "--si"]).with(0);
    let json: serde_json::Value = serde_json::from_str(&here.read("table.json")).unwrap();
    assert_eq!(json["outputs"][0]["unit"], "kg*m^2*s^-3*A^-1");
    let value = json["cases"][1]["values"][0].as_f64().unwrap();
    assert!((value - (-0.5_f64).exp()).abs() < 1e-7);
    run(&["--fault", "drift", "-o", "table.txt"]).with(2);
    run(&["--format", "xml"]).with(2);
    run(&["--threads", "0"]).with(2);
    let wrong = run(&["--fault", "drift", "--fault", "short"]).with(1);
    assert!(wrong.errors.contains("has no fault `short`"), "{}", wrong.errors);
}

#[test]
fn other_commands_know_faults() {
    let here = Directory::with(&[("rc.scape", RC)]);
    let fault = ["--fault", "drift(from = call, growth = 1 ms)"];
    let base = ["generate", "rc.scape", "--step", "10 us"];
    here.run(&[&base[..], &fault].concat()).with(0);
    let header = here.read("rc.h");
    assert!(header.contains("rc_u_drift_call"), "{header}");
    let base = ["realtime", "rc.scape", "--stop", "2 ms"];
    here.run(&[&base[..], &["--fault", "open(from = 1 ms)"]].concat()).with(0);
    here.run(&["explain", "rc.scape", "--fault", "open"]).with(0);
}
