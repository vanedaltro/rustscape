//! Measures where time and memory go for networks of 10 to 2,000 parts.
//!
//! `cargo bench -p rustscape --bench networks` writes the table of
//! `docs/large-networks.md`. After `--`, words choose networks, sizes and numbers
//! of threads, as in `-- battery 100 1000 threads=1,4 seconds=20`.
//!
//! Each case runs in a process of its own, so that its memory can be measured,
//! and is repeated; the fastest run counts. The last column is a sum of all
//! recorded values, bit by bit, which shows whether results are the same.

#![allow(clippy::print_stdout, clippy::cast_precision_loss)]

use std::fmt::Write as _;
use std::io::{BufRead, BufReader, Read, Write as _};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use rustscape::session::{Activity, CompileOptions, Options, Project, Simulation};

/// A network that can have any number of parts.
struct Network {
    name: &'static str,
    /// The component, which has the name of its file.
    component: &'static str,
    text: &'static str,
    /// The package with its parts, if the library does not have them.
    package: Option<&'static str>,
    /// The parameter for the number of parts.
    count: &'static str,
    /// How long the run is.
    stop: f64,
}

const NETWORKS: [Network; 3] = [
    Network {
        name: "battery",
        component: "battery_pack",
        text: include_str!("networks/battery_pack.scape"),
        package: Some("battery"),
        count: "count",
        stop: 100.0,
    },
    Network {
        name: "feeder",
        component: "feeder",
        text: include_str!("networks/feeder.scape"),
        package: Some("electrical"),
        count: "lines",
        stop: 0.02,
    },
    Network {
        name: "pipes",
        component: "pipes",
        text: include_str!("networks/pipes.scape"),
        package: None,
        count: "pipes",
        stop: 0.02,
    },
];

const SIZES: [usize; 6] = [10, 50, 200, 500, 1000, 2000];

/// The word that makes this program run one case.
const CASE: &str = "one-case";

fn main() {
    let words: Vec<String> = std::env::args().skip(1).filter(|word| word != "--bench").collect();
    if words.first().is_some_and(|word| word == CASE) {
        return case(&words[1..]);
    }
    // `cargo test --benches` only checks that this builds and runs.
    let quick = !std::env::args().any(|argument| argument == "--bench");
    let numbers: Vec<usize> = words.iter().filter_map(|word| word.parse().ok()).collect();
    let sizes = match (&numbers[..], quick) {
        (_, true) => &[10][..],
        ([], _) => &SIZES,
        (own, _) => own,
    };
    let option = |name: &str| {
        words.iter().find_map(|word| word.strip_prefix(name)?.strip_prefix('=').map(str::to_owned))
    };
    let threads = option("threads").unwrap_or_else(|| "1".to_owned());
    let threads: Vec<&str> = threads.split(',').collect();
    let seconds = option("seconds").and_then(|text| text.parse().ok()).unwrap_or(20.0);
    let chosen = |network: &&Network| {
        let named = |word: &&String| NETWORKS.iter().any(|own| own.name == word.as_str());
        !words.iter().any(|word| named(&word)) || words.iter().any(|word| word == network.name)
    };
    let mut head =
        "| Network | Parts | Threads | Unknowns | Steps | Reading | Compiling |".to_owned();
    for activity in Activity::ALL {
        let _ = write!(head, " {} |", activity.name());
    }
    println!("{head} run | processor | MB | results |");
    println!("|---|{}", "---|".repeat(head.matches('|').count() + 2));
    for network in NETWORKS.iter().filter(chosen) {
        for size in sizes {
            for count in &threads {
                measure(network, *size, count, if quick { 0.0 } else { seconds });
            }
        }
    }
}

/// Repeats a case for some seconds, but at most five times, and writes a row with
/// the fastest run.
fn measure(network: &Network, size: usize, threads: &str, seconds: f64) {
    let start = Instant::now();
    let mut best: Option<(f64, String)> = None;
    for _ in 0..5 {
        let Some((time, row)) = repeat(network, size, threads) else {
            println!("| {} | {size} | {threads} | failed |", network.name);
            return;
        };
        if best.as_ref().is_none_or(|(known, _)| time < *known) {
            best = Some((time, row));
        }
        if start.elapsed().as_secs_f64() * 1.5 > seconds {
            break;
        }
    }
    if let Some((_, row)) = best {
        println!("| {} | {size} | {threads} | {row}", network.name);
    }
}

/// Runs a case in another process and returns the time of its run and its row.
fn repeat(network: &Network, size: usize, threads: &str) -> Option<(f64, String)> {
    let mut command = Command::new(std::env::current_exe().ok()?);
    command.args([CASE, network.name, &size.to_string(), threads]);
    let mut child = command.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().ok()?;
    let id = child.id().to_string();
    let output = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut line = String::new();
        BufReader::new(output).read_line(&mut line).map(|_| line)
    });
    let mut most = 0.0_f64;
    let mut processor = String::new();
    while !reader.is_finished() {
        if let Some((memory, time)) = usage(&id) {
            most = most.max(memory);
            processor = time;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    // It waits until its processor time has been read.
    if let Some((memory, time)) = usage(&id) {
        most = most.max(memory);
        processor = time;
    }
    drop(child.stdin.take());
    let line = reader.join().ok()?.ok()?;
    child.wait().ok()?;
    let (time, rest) = line.trim_end().split_once(';')?;
    let (rest, sum) = rest.rsplit_once(';')?;
    Some((time.parse().ok()?, format!("{rest} {processor} | {most:.0} | {sum} |")))
}

/// Memory in megabytes and processor time of a process, where there is `ps`.
fn usage(id: &str) -> Option<(f64, String)> {
    let output = Command::new("ps").args(["-o", "rss=,time=", "-p", id]).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let mut words = text.split_whitespace();
    let memory: f64 = words.next()?.parse().ok()?;
    Some((memory / 1024.0, words.next()?.to_owned()))
}

/// Runs one case and writes its numbers in one line.
fn case(words: &[String]) {
    let [name, size, threads] = words else { panic!("a network, a size and threads") };
    let network = NETWORKS.iter().find(|network| network.name == name).expect("a known network");
    let (row, time, sum) = run(network, size, threads);
    println!("{time};{row};{sum:016x}");
    std::io::stdout().flush().expect("somebody listens");
    let _ = std::io::stdin().read(&mut [0]);
}

fn run(network: &Network, size: &str, threads: &str) -> (String, f64, u64) {
    let clock = Instant::now();
    let mut project = Project::new();
    if let Some(package) = network.package {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packs");
        project.add_library(format!("{root}/{package}/models")).expect("a package");
    }
    project.add_text(format!("{}.scape", network.component), network.text);
    let given = [(network.count, size)];
    let model = project.model(Some(network.component), &given).expect("a valid model");
    let reading = clock.elapsed();
    let clock = Instant::now();
    let compiled = model.compile(&CompileOptions::default()).expect("compiles");
    let compiling = clock.elapsed();
    let threads = threads.parse().expect("a number of threads");
    let options = Options { profile: true, threads, ..Options::until(network.stop) };
    let mut run = compiled.simulate(&options).expect("valid options");
    let clock = Instant::now();
    run.run().expect("runs");
    let whole = clock.elapsed();
    let times = run.times().expect("times are on");
    let summary = run.inner().statistics();
    let inner = compiled.inner();
    let system = inner.system(&inner.mode(|_, _| false)).expect("solvable");
    let unknowns = system.unknowns().len();
    let mut row = format!("{unknowns} | {} |", summary.steps);
    let all = Activity::ALL.map(|activity| times.of(activity));
    for time in [reading, compiling].into_iter().chain(all).chain([whole]) {
        let _ = write!(row, " {:.3} |", time.as_secs_f64());
    }
    (row, whole.as_secs_f64(), sum(&run))
}

/// A number that depends on every bit of all results.
fn sum(run: &Simulation) -> u64 {
    let results = run.results();
    let mut sum = 0xcbf2_9ce4_8422_2325_u64;
    let mut add = |values: &[f64]| {
        for value in values {
            sum = (sum ^ value.to_bits()).wrapping_mul(0x0100_0000_01b3).rotate_left(7);
        }
    };
    add(results.times().expect("results in memory"));
    for k in 0..results.columns().len() {
        add(results.column_at(k).expect("results in memory"));
    }
    sum
}
