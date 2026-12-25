//! Networks with random parts between random nodes.

use std::collections::BTreeMap;
use std::fmt::Write;

use rustscape::session::{CompileOptions, Options};

use crate::bench::{Both, build, compiled, narrow, phasor};

/// Numbers that look random and are the same in each run.
struct Numbers(u64);

impl Numbers {
    fn below(&mut self, limit: u64) -> u64 {
        // Multiplier and increment of Knuth's MMIX.
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005);
        self.0 = self.0.wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % limit
    }

    /// From one to a hundred times a unit, in steps of a third of a decade.
    fn size(&mut self) -> u64 {
        [1, 2, 5, 10, 20, 50, 100][usize::try_from(self.below(7)).unwrap()]
    }
}

/// Each node has a resistor and a capacitor to the ground, so that all of them
/// have a potential, and then there are random branches.
fn network(numbers: &mut Numbers) -> String {
    const NODES: u64 = 4;
    let (mut parts, mut links) = (String::new(), String::new());
    let mut add = |name: String, part: String, a: u64, b: u64| {
        writeln!(parts, "{name} = {part};").unwrap();
        writeln!(links, "connect({name}.p, r{a}.p);").unwrap();
        let other = if b == NODES { "*".to_owned() } else { format!("r{b}.p") };
        writeln!(links, "connect({name}.n, {other});").unwrap();
    };
    for node in 0..NODES {
        let (r, c) = (numbers.size(), numbers.size());
        add(format!("c{node}"), format!("capacitor(c = {{{c}, 'uF'}})"), node, NODES);
        add(format!("z{node}"), format!("resistor(R = {{{r}, 'Ohm'}})"), node, NODES);
    }
    for k in 0..8 {
        let a = numbers.below(NODES);
        let b = (a + 1 + numbers.below(NODES)) % (NODES + 1);
        let (a, b) = if a == NODES { (b, a) } else { (a, b) };
        let size = numbers.size();
        let angle = numbers.below(360);
        // The first is a source, and the next join all nodes.
        let joins = (1..NODES).contains(&k);
        let (a, b) = if joins { (k - 1, k) } else { (a, b) };
        let kind = if joins { 2 + numbers.below(4) } else { numbers.below(6) };
        let part = match if k == 0 { 0 } else { kind } {
            0 => format!(
                "ac_current(amp = {{{size}, 'A'}}, frequency = {{50, 'Hz'}}, \
                 shift = {{{angle}, 'deg'}})"
            ),
            1 => format!("dc_current(i0 = {{{size}, 'A'}})"),
            2 | 3 => format!("resistor(R = {{{size}, 'Ohm'}})"),
            _ => format!("inductor(l = {{{size}, 'mH'}}, r = {{1, 'Ohm'}})"),
        };
        add(format!("x{k}"), part, a, b);
    }
    let base: String = (0..NODES)
        .fold(String::new(), |text, k| text + &format!("r{k} = resistor(R = {{1, 'kOhm'}});\n"));
    let ground: String =
        (0..NODES).fold(String::new(), |text, k| text + &format!("connect(r{k}.n, *);\n"));
    format!("components\n{base}{parts}end\nconnections\n{ground}{links}end")
}

#[test]
fn random_networks_have_the_same_waves() {
    let mut numbers = Numbers(1);
    for _ in 0..30 {
        let text = network(&mut numbers);
        let both = Both::new(&build(&text, &[]), 50.0, &[], 0.05);
        both.same_waves(&["r0.v", "r1.v", "r2.v", "r3.v", "x0.v"], 0.0, 1e-3);
    }
}

#[test]
fn random_networks_have_the_same_energies() {
    // Direct sources stand beside alternating ones. Accounts with amplitudes
    // leave out what oscillates, and so does the mean over a period.
    let mut numbers = Numbers(7);
    let mut compared = 0;
    for _ in 0..5 {
        let model = build(&network(&mut numbers), &[]);
        let options = Options { energy: true, ..narrow(0.1) };
        let means = [CompileOptions::default(), phasor(50.0, &[])].map(|choice| {
            let mut run = compiled(&model, &choice).simulate(&options).unwrap();
            let mut means: BTreeMap<String, [f64; 3]> = BTreeMap::new();
            for k in 0..20 {
                run.advance_to(0.07 + f64::from(k) * 1e-3).unwrap();
                for own in &run.energy().unwrap().accounts {
                    let mean = means.entry(own.component.clone()).or_default();
                    mean[0] += own.absorbed / 20.0;
                    mean[1] += own.stored / 20.0;
                    mean[2] = own.exchanged;
                }
            }
            means
        });
        for (name, full) in &means[0] {
            let slow = means[1][name];
            // About what the power moves to and fro within a period.
            let swing = full[2] / 0.09 / 314.0;
            for k in [0, 1] {
                let same = (full[k] - slow[k]).abs() <= 0.01 * swing + 1e-9;
                assert!(same, "{name}: {full:?} and {slow:?}");
            }
            compared += 1;
        }
    }
    assert!(compared > 50);
}
