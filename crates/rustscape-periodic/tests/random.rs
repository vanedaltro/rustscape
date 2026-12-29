//! Circuits put together by chance. Whatever is not refused has to go on over time as the
//! periodic state says, in the model as it was before anything was rewritten.

mod common;

use std::fmt::Write;

use common::{Circuit, netlist, over_time, show};
use rustscape_analysis::operating_point;
use rustscape_periodic::{PeriodicState, Request, periodic_state};

/// The generator of Park and Miller, so that each circuit has a number.
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> u64 {
        self.0 = self.0 * 48_271 % 2_147_483_647;
        self.0
    }

    fn pick<T: Copy>(&mut self, list: &[T]) -> T {
        list[usize::try_from(self.next()).expect("small") % list.len()]
    }
}

fn source(chance: &mut Chance) -> String {
    let size = chance.pick(&["0.3", "1", "4"]);
    let f = chance.pick(&["1k", "1k", "1k", "2k", "3k", "1.5k", "1000.01", "999"]);
    let late = chance.pick(&["0", "0", "0.21m", "1.7m"]);
    let harmonic = chance.pick(&["1k", "3k", "2.2k"]);
    match chance.next() % 12 {
        0 => format!("dc {size}"),
        1 => format!("pulse(0 {size} {late} 0.2m 0.2m 0.25m 1m)"),
        2 => format!("pulse(-1 {size} {late} 0.1m 0.1m 0.1m 0.7m)"),
        3 => format!("sffm(0 {size} {harmonic} 1 {f})"),
        4 => format!("exp(0 {size} {late} 0.1m 1m 0.1m)"),
        5 => format!("sin(0 {size} {f} {late} {})", chance.pick(&["0", "0", "100"])),
        6 => format!("pwl(0 0 {} {size} 1m 0)", chance.pick(&["0.1m", "0.5m"])),
        7 => format!("am({size} 1 0.5 {f} {harmonic})"),
        8 => format!("pulse(0 {size} {late} 0.2m 0.2m 1 2)"),
        _ => format!(
            "sin({} {size} {f} {late} 0 {})",
            chance.pick(&["0", "1"]),
            chance.pick(&["0", "40"])
        ),
    }
}

fn circuit(chance: &mut Chance) -> String {
    let mut text = String::from("chance\n");
    let node = |chance: &mut Chance| chance.pick(&["0", "a", "b", "c"]);
    writeln!(text, "v1 a 0 {}\nr1 a b 1k\nr2 b c 2k\nr3 c 0 1k", source(chance)).unwrap();
    for k in 0..chance.next() % 5 {
        let (p, n) = (node(chance), node(chance));
        if p == n {
            continue;
        }
        let line = match chance.next() % 9 {
            0 | 1 => format!("c{k} {p} {n} {}", chance.pick(&["10n", "100n", "1u"])),
            2 => format!("l{k} {p} x{k} {}\nrl{k} x{k} {n} 100", chance.pick(&["1m", "50m"])),
            3 | 4 => format!("d{k} {p} {n} dio"),
            5 => {
                let source = source(chance);
                // Constant currents in milliamperes; the others are far too large, which
                // has to end well too.
                let unit = if source.starts_with("dc") { "m" } else { "" };
                format!("i{k} {p} {n} {source}{unit}")
            }
            6 => format!("q{k} {p} {n} 0 npn"),
            7 => format!(
                "b{k} {p} {n} i=1m*tanh(v(b)*v(c)){}",
                chance.pick(&[
                    "",
                    "*(time>0.3m)",
                    "*sin(6283.185307179586*time)",
                    "*(1+100*time)",
                    "*exp(-time*900)"
                ])
            ),
            _ => format!("s{k} {p} {n} b 0 {}\n", chance.pick(&["sw", "soft"])),
        };
        writeln!(text, "{line}").unwrap();
    }
    text + ".model dio d(is=1e-13 rs=1 cjo=10p)\n.model npn npn(is=1e-15 bf=100)\n\
            .model sw sw(vt=0.2 vh=0.1 ron=100 roff=100k)\n\
            .model soft vswitch(von=0.4 voff=0 ron=100 roff=100k)\n.tran 1u 1m\n.end"
}

/// The largest difference from a run over time after 60 periods, as a share of the voltage.
fn long(circuit: &Circuit, state: &PeriodicState) -> Option<f64> {
    let names = ["a", "b", "c"].map(|own| circuit.node(own));
    let harmonics = [0, 1, 2, 3];
    let run = over_time(&circuit.experiment, &names, 1e3, 60.0, &harmonics).ok()?;
    let mut largest = 0.0_f64;
    for (name, own) in names.iter().zip(&run) {
        let size = own.iter().map(|own| own.abs()).fold(1e-3, f64::max);
        for (k, own) in harmonics.iter().zip(own) {
            let state = state.amplitude(name, [*k, 0]).unwrap();
            largest = largest.max((state - *own).abs() / size);
        }
    }
    Some(largest)
}

#[test]
fn a_state_that_is_not_refused_is_one() {
    let number = |name: &str, usual: u64| {
        std::env::var(name).ok().and_then(|own| own.parse().ok()).unwrap_or(usual)
    };
    let (first, count) = (number("RUSTSCAPE_CHANCE_FROM", 1), number("RUSTSCAPE_CHANCE_COUNT", 60));
    let (mut found, mut warned, mut refused, mut failed) = (0, 0, 0, 0);
    let mut wrong = Vec::new();
    for seed in first..first + count {
        let request = Request::one_tone(1e3).with_harmonics(100);
        let mut chance = Chance(seed * 7919 + 1);
        chance.next();
        let text = circuit(&mut chance);
        let circuit = netlist(&text);
        if operating_point(&circuit.experiment).is_err() {
            continue;
        }
        let state = match periodic_state(&circuit.experiment, &request) {
            Ok(state) => state,
            Err(list) => {
                match list[0].code.as_deref() {
                    Some("no-periodic-form" | "invalid-setting") => refused += 1,
                    Some("no-periodic-state") => {
                        failed += 1;
                        println!("{seed}: {}\n{text}", show(&list));
                    }
                    _ => panic!("{seed}: {}\n{text}", show(&list)),
                }
                continue;
            }
        };
        found += 1;
        let is_warned = !state.warnings.is_empty();
        warned += u32::from(is_warned);
        // Beside a jump, a sum of waves is off by 9 % of the jump, however many there are,
        // and on the jump by half of it. So a run over time says less than amplitudes.
        let limits = [if is_warned { 0.2 } else { 1e-4 }, 0.5];
        let Some(amplitudes) = long(&circuit, &state) else {
            println!("{seed}: there is no run over time\n{text}");
            continue;
        };
        // A source that begins late has no start with the state.
        let followed = state.follow(&circuit.experiment, 2);
        let over_time = followed.map_or(0.0, |own| own.first.value.max(own.last.value));
        if !(amplitudes <= limits[0] && over_time <= limits[1]) {
            wrong.push(format!(
                "{seed}: warned {is_warned}, {amplitudes} and {over_time} apart\n{text}"
            ));
        }
    }
    println!(
        "{found} found, {warned} of them with a warning, {refused} refused, {failed} not found"
    );
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
    assert!(count < 60 || found > count / 10, "too few are left to say anything");
}
