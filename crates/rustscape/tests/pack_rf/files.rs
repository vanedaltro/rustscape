//! Networks from files as parts of a model.

use super::*;
use rustscape::rf::{
    Beyond, Network, NoiseParameters, Rational, RationalOptions, Touchstone, WriteOptions,
};
use rustscape::session::RadioFile;

const FILTER: &str = "l = EE.inductor(l = {8, 'nH'}, r = {2, 'Ohm'});
    k = EE.capacitor(c = {3, 'pF'});\nm = EE.inductor(l = {5, 'nH'});";
const FILTER_WIRES: &str =
    "connect(a.p, l.p);\nconnect(l.n, k.p, m.p);\nconnect(m.n, b.p);\nconnect(k.n, a.n);";
const FILE: &str = "x = rf.two_port;";
const FILE_WIRES: &str = "connect(a.p, x.p1);\nconnect(x.p2, b.p);\nconnect(x.n, a.n);";

fn even(from: f64, to: f64, count: usize) -> Vec<f64> {
    (0..count).map(|k| from + (to - from) * k as f64 / (count - 1) as f64).collect()
}

fn with_file(own: Touchstone) -> RadioOptions {
    RadioOptions { files: vec![RadioFile::new("x", own)], ..RadioOptions::default() }
}

fn far(a: &Network, b: &Network) -> f64 {
    let pairs = a.matrices().iter().zip(b.matrices());
    pairs.map(|(a, b)| a.minus(b).largest_gain()).fold(0.0, f64::max)
}

#[test]
fn a_file_stands_for_the_circuit_that_made_it() {
    let f = even(1e8, 3e9, 30);
    let mut own = noisy(&format!("{PORTS}{FILTER}"), &format!("{GROUND}{FILTER_WIRES}"), &f);
    // The file has other references than the ports.
    own.network = own.network.renormalised(&[c(20.0, 0.0), c(80.0, 0.0)]).unwrap();
    let options = WriteOptions { version: rustscape::rf::Version::Two, ..WriteOptions::default() };
    let file = Touchstone::new(own.network.clone()).text(&options).unwrap();
    let file = Touchstone::parse("filter.s2p", &file, Some(2)).unwrap();
    let mut options = with_file(file.clone());
    options.noise = true;
    let whole =
        solve(&project(&format!("{PORTS}{FILE}"), &format!("{GROUND}{FILE_WIRES}")), &f, &options);
    let wanted = noisy(&format!("{PORTS}{FILTER}"), &format!("{GROUND}{FILTER_WIRES}"), &f);
    assert!(far(&whole.network, &wanted.network) < 1e-12);
    assert!(whole.warnings.is_empty(), "{:?}", whole.warnings);
    // A passive file has the noise of its losses.
    for (a, b) in whole.noise_waves.iter().zip(&wanted.noise_waves) {
        assert!(a.minus(b).largest_gain() < 1e-12 * 4e-21, "{a:?} {b:?}");
    }
    // The same with the noise parameters of the circuit in the file.
    let mut file = wanted.touchstone().unwrap();
    assert_eq!(file.noise.len(), f.len());
    file =
        Touchstone::parse("own.s2p", &file.text(&WriteOptions::default()).unwrap(), None).unwrap();
    let mut options = with_file(file);
    options.noise = true;
    let whole =
        solve(&project(&format!("{PORTS}{FILE}"), &format!("{GROUND}{FILE_WIRES}")), &f, &options);
    for (a, b) in whole.noise_waves.iter().zip(&wanted.noise_waves) {
        assert!(a.minus(b).largest_gain() < 1e-9 * 4e-21, "{a:?} {b:?}");
    }
}

#[test]
fn a_file_with_other_parts_around_it() {
    // One port of a file, behind a coil and beside a resistor.
    let s = Matrix::from_rows(1, 1, vec![c(0.2, -0.5)]).unwrap();
    let network = Network::new(vec![1e9], vec![c(75.0, 0.0)], vec![s]).unwrap();
    let z = network.impedances().unwrap()[0][(0, 0)];
    let parts = "a = rf.port(port_number = 1);\nx = rf.one_port;\nr = EE.resistor(R = {90, 'Ohm'});
        l = EE.inductor(l = {4, 'nH'});";
    let wires = "connect(a.p, l.p);\nconnect(l.n, x.p1, r.p);\nconnect(a.n, x.n, r.n, *);";
    let own = solve(&project(parts, wires), &[1e9], &with_file(Touchstone::new(network)));
    let both = c(1.0, 0.0) / (c(1.0, 0.0) / z + c(1.0 / 90.0, 0.0)) + c(0.0, TAU * 4.0);
    close(own.network.s(1, 1)[0], (both - c(50.0, 0.0)) / (both + c(50.0, 0.0)), 1e-13);
}

#[test]
fn values_that_a_file_does_not_have_are_said() {
    let parts = format!("{PORTS}{FILE}");
    let own = project(&parts, &format!("{GROUND}{FILE_WIRES}"));
    let made =
        scatter(&format!("{PORTS}{FILTER}"), &format!("{GROUND}{FILTER_WIRES}"), &[1e9, 2e9]);
    let mut options = with_file(Touchstone::new(made.network));
    let found = solve(&own, &[1e9, 1.5e9], &options);
    assert!(found.warnings[0].message.contains("at one frequency, `x` has values on straight"));
    let error = at_rest(&own).s_parameters(&[3e9], &options).unwrap_err().to_string();
    assert!(error.contains("no data for 3000000000 Hz") && error.contains("`x`"), "{error}");
    options.files[0].beyond = Beyond::Hold;
    let found = solve(&own, &[2e9, 3e9], &options);
    assert!(found.warnings[0].message.contains("beyond its file"), "{:?}", found.warnings);
    assert_eq!(found.network.matrices()[0], found.network.matrices()[1]);
    // A file for another number of ports, and one for a part that is no network.
    options.files[0].component = "a".into();
    let error = at_rest(&own).s_parameters(&[1e9], &options).unwrap_err().to_string();
    assert!(error.contains("not a component with 2 ports"), "{error}");
}

#[test]
fn an_active_file_needs_its_noise() {
    let s = [c(0.1, 0.0), c(0.0, 0.0), c(4.0, 0.0), c(0.2, 0.0)];
    let s = Matrix::from_rows(2, 2, s.to_vec()).unwrap();
    let network = Network::new(vec![1e9], vec![c(50.0, 0.0); 2], vec![s]).unwrap();
    let mut file = Touchstone::new(network);
    let own = project(&format!("{PORTS}{FILE}"), &format!("{GROUND}{FILE_WIRES}"));
    let mut options = with_file(file.clone());
    options.noise = true;
    let found = solve(&own, &[1e9], &options);
    assert!(found.warnings[0].message.contains("has no noise"), "{:?}", found.warnings);
    let given = NoiseParameters::new(1.5, c(0.3, 0.2), 20.0, c(50.0, 0.0)).unwrap();
    file.noise = vec![(1e9, given)];
    options.files[0].touchstone = file;
    let found = solve(&own, &[1e9], &options);
    assert!(found.warnings.is_empty(), "{:?}", found.warnings);
    let back = found.noise().unwrap()[0];
    assert!((back.minimum - 1.5).abs() < 1e-12 && (back.resistance() - 20.0).abs() < 1e-10);
    close(back.best_source, given.best_source, 1e-12);
}

#[test]
fn a_passive_model_of_a_file_runs_over_time() {
    let f = even(0.0, 6e9, 241);
    let made = scatter(&format!("{PORTS}{FILTER}"), &format!("{GROUND}{FILTER_WIRES}"), &f);
    let network = made.network.renormalised(&[c(50.0, 0.0), c(80.0, 0.0)]).unwrap();
    let model = Rational::new(&network, &RationalOptions { error: 1e-4, ..Default::default() });
    let model = model.unwrap();
    let component = model.text("filter", "filter.s2p").unwrap();
    // Over frequency, the component has the S-parameters of the file.
    let step = "e = foundation.signal.sources.step(before = {0, 'V'}, after = {2, 'V'}, t_step = {0.1, 'ns'});";
    let parts = format!("{PORTS}{step}x = filter;");
    let wires = format!("{GROUND}{FILE_WIRES}\nconnect(e.y, a.e);");
    let mut own = project(&parts, &wires);
    own.add_text("filter.scape", component);
    let found = solve(&own, &f, &RadioOptions::default());
    assert!(far(&found.network, &made.network) < 3e-4, "{}", far(&found.network, &made.network));
    // Over time, it answers like the circuit.
    let circuit = project(
        &format!("{PORTS}{step}{FILTER}"),
        &format!("{GROUND}{FILTER_WIRES}connect(e.y, a.e);"),
    );
    let run = |own: &Project, at: f64| {
        let model = own.model(Some("trial"), &[]).unwrap_or_else(|error| panic!("{error}"));
        let model = model.compile(&CompileOptions::default()).unwrap();
        let options = Options { rtol: 1e-8, atol: 1e-10, energy: true, ..Options::until(at) };
        let mut run = model.simulate(&options).unwrap();
        run.run().unwrap_or_else(|error| panic!("{error}"));
        run.value("b.v", None).unwrap()
    };
    for at in [0.3e-9, 0.5e-9, 1e-9, 4e-9] {
        let (a, b) = (run(&own, at), run(&circuit, at));
        assert!((a - b).abs() < 2e-3, "{at}: {a} {b}");
    }
}

#[test]
fn a_network_from_a_file_does_not_run_over_time() {
    let own = project(&format!("{PORTS}{FILE}"), &format!("{GROUND}{FILE_WIRES}"));
    let model = own.model(Some("trial"), &[]).unwrap().compile(&CompileOptions::default()).unwrap();
    let error = model.simulate(&Options::until(1e-9)).unwrap().run().unwrap_err().to_string();
    assert!(error.contains("make a passive model"), "{error}");
}

#[test]
fn group_delays_are_right_at_the_ends_of_a_file_and_at_rest() {
    // A line of 1 ns, in a file with steps far smaller than a turn.
    let f = even(1e9, 1.01e9, 11);
    let line = "l = EC.wave_line(l = {50, 'nH'}, c = {20, 'pF'});";
    let wires = "connect(a.p, l.p);\nconnect(l.n, b.p);";
    let made = scatter(&format!("{PORTS}{line}"), &format!("{GROUND}{wires}"), &f);
    let own = project(&format!("{PORTS}{FILE}"), &format!("{GROUND}{FILE_WIRES}"));
    let mut options = with_file(Touchstone::new(made.network.clone()));
    options.group_delay = true;
    let found = solve(&own, &f, &options).group_delay(2, 1);
    assert_eq!(found.len(), f.len());
    for (f, delay) in f.iter().zip(&found) {
        assert!((delay / 1e-9 - 1.0).abs() < 1e-4, "{f}: {delay:e}");
    }
    // One frequency says nothing about a slope.
    let (s, _) = made.network.at(1e9, Beyond::Refuse).unwrap();
    let one = Network::new(vec![1e9], made.network.references().to_vec(), vec![s]).unwrap();
    options.files[0].touchstone = Touchstone::new(one);
    assert!(solve(&own, &[1e9], &options).group_delay(2, 1)[0].is_nan());
    // At 0 Hz the line delays as everywhere, also if there is no other frequency.
    let options = RadioOptions { group_delay: true, ..RadioOptions::default() };
    let own = project(&format!("{PORTS}{line}"), &format!("{GROUND}{wires}"));
    for f in [&[0.0, 1e6, 1e9][..], &[0.0]] {
        for delay in solve(&own, f, &options).group_delay(2, 1) {
            assert!((delay / 1e-9 - 1.0).abs() < 1e-5, "{f:?}: {delay:e}");
        }
    }
}
