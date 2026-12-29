//! The analyses, compared with results that can be written down.

use std::f64::consts::{PI, TAU};

use rustscape::session::{Computed, Netlist};
use rustscape::spice::{Analysis, Options};

use super::{at, close, interpolated, read, run, single, table};

#[test]
fn an_operating_point_has_a_row_and_units() {
    let found = table("t\nv1 a 0 9\nr1 a b 1k\nr2 b 0 2k\n.op\n.end");
    close(single(&found, "b.v"), 6.0, 1e-9);
    close(single(&found, "v1.i"), -3e-3, 1e-12);
    let unit = |name: &str| &found.columns.iter().find(|own| own.name == name).unwrap().unit;
    assert_eq!((unit("b.v").as_str(), unit("r1.i").as_str()), ("V", "A"));
    assert!(found.column("gnd.v").is_err());
}

/// The first quantity changes fastest, and the order of the limits decides the
/// direction.
#[test]
fn a_sweep_of_two_quantities_has_all_pairs() {
    let found = table("t\nv1 a 0 1\nr1 a b 1k\nr2 b 0 1k\n.dc v1 2 0 1 r2 1k 3k 2k\n.end");
    assert_eq!(found.column("v1").unwrap(), [2.0, 1.0, 0.0, 2.0, 1.0, 0.0]);
    assert_eq!(found.column("r2").unwrap(), [1e3, 1e3, 1e3, 3e3, 3e3, 3e3]);
    for (found, expected) in found.column("b.v").unwrap().iter().zip([1.0, 0.5, 0.0, 1.5, 0.75]) {
        close(*found, expected, 1e-9);
    }
}

#[test]
fn a_parameter_and_the_temperature_can_be_swept() {
    let found = table(
        "t\n.param k=1\nv1 a 0 {k*2}\nx1 a s q={k}\nr1 a 0 1k tc1=0.01\n\
         .subckt s p q=5\nb1 z 0 v={q*10}\nr1 z p 1meg\n.ends\n.dc k 1 3 1 temp 27 127 100\n.end",
    );
    assert_eq!(found.columns[0].name, "k");
    assert_eq!(found.column("temp").unwrap(), [27.0, 27.0, 27.0, 127.0, 127.0, 127.0]);
    assert_eq!(found.column("x1.z.v").unwrap(), [10.0, 20.0, 30.0, 10.0, 20.0, 30.0]);
    // At 127 degrees, the resistance has doubled.
    for (found, expected) in
        found.column("r1.i").unwrap().iter().zip([2e-3, 4e-3, 6e-3, 1e-3, 2e-3, 3e-3])
    {
        close(*found, expected, 1e-10);
    }
}

/// The current of a capacitance depends on the rate of change of the source.
#[test]
fn a_capacitor_at_a_source_has_a_response() {
    let found = table("t\nv1 a 0 ac 2 30\nc1 a 0 1u\nr1 a 0 1k\n.ac dec 2 10 1k\n.end");
    let (real, imaginary) = (found.column("c1.i.re").unwrap(), found.column("c1.i.im").unwrap());
    let frequencies = found.column("frequency").unwrap();
    assert_eq!(frequencies.len(), 5);
    let (sine, cosine) = (PI / 6.0).sin_cos();
    for (k, frequency) in frequencies.iter().enumerate() {
        close(*frequency, 10f64.powf(1.0 + 0.5 * count(k)), 1e-9 * frequency);
        let current = 2.0 * TAU * frequency * 1e-6;
        close(real[k], -current * sine, 1e-9 * current);
        close(imaginary[k], current * cosine, 1e-9 * current);
    }
}

fn count(k: usize) -> f64 {
    f64::from(u32::try_from(k).unwrap())
}

/// A series circuit with little damping, from rest.
#[test]
fn a_resonance_rings_as_it_should() {
    let found = run("t\nv1 a 0 pulse(0 1 0 1n 1n 1 2)\nr1 a b 10\nl1 b c 1m\nc1 c 0 1u\n\
                     .tran 1u 1m\n.end");
    let (damping, natural): (f64, f64) = (10.0 / 2e-3, 1.0 / 1e-3f64.sqrt() / 1e-3);
    let turning = (natural * natural - damping * damping).sqrt();
    for time in [0.05e-3, 0.21e-3, 0.4e-3, 0.77e-3] {
        let wave = (turning * time).cos() + damping / turning * (turning * time).sin();
        close(at(&found, "c.v", time), 1.0 - (-damping * time).exp() * wave, 5e-4);
    }
}

#[test]
fn a_source_may_change_its_derivative() {
    let found = run("t\nv1 a 0 sin(0 1 1k)\nr1 a 0 1\nb1 b 0 v=ddt(v(a))*1m\nr2 b 0 1\n\
                     .tran 1u 2m 0 1u\n.end");
    for time in [0.111e-3, 0.4e-3, 1.3e-3] {
        close(at(&found, "b.v", time), TAU * (TAU * 1e3 * time).cos(), 1e-3);
    }
}

/// The switch closes when the voltage crosses its threshold, not at the next
/// step.
#[test]
fn switches_change_at_the_exact_time() {
    let found = run("t\nv1 a 0 sin(0 2 1k)\nv2 d 0 1\nr1 d b 1k\ns1 b 0 a 0 m\n\
                     .model m sw(vt=1 vh=0.25 ron=1 roff=1g)\n.tran 10u 1m 0 10u\n.end");
    let (times, state) = (found.times().unwrap(), found.column("s1.state").unwrap());
    let change = |from: f64, to: f64| {
        let pair = state.windows(2).position(|pair| pair[0] == from && pair[1] == to);
        times[pair.unwrap() + 1]
    };
    close(change(0.0, 1.0), 0.625_f64.asin() / (TAU * 1e3), 1e-9);
    close(change(1.0, 0.0), (PI - 0.375_f64.asin()) / (TAU * 1e3), 1e-9);
}

/// The cubic conductance has three places without current, at -1, 0 and 1 V.
#[test]
fn a_first_guess_chooses_among_solutions() {
    for (guess, expected) in [(0.8, 1.0), (-0.8, -1.0)] {
        let found = table(&format!(
            "t\nb1 a 0 i={{v(a)**3 - v(a)}}\nc1 a 0 1u\n.nodeset v(a)={guess}\n.op\n.end"
        ));
        close(single(&found, "a.v"), expected, 1e-6);
    }
}

/// `.ic` holds a node only while the start is searched. Other nodes follow it.
#[test]
fn a_condition_holds_until_the_run_begins() {
    let circuit = "t\nv1 a 0 3\nr1 a b 1k\nc1 b 0 1u\ne1 c 0 b 0 2\nr2 c 0 1\n.ic v(b)=1\n";
    let found = run(&format!("{circuit}.tran 10u 3m\n.end"));
    close(found.column("b.v").unwrap()[0], 1.0, 1e-3);
    close(found.column("c.v").unwrap()[0], 2.0, 2e-3);
    close(at(&found, "b.v", 1e-3), 3.0 - 2.0 * (-1.0_f64).exp(), 1e-3);
    // An operating point ignores it.
    let analysis = Analysis::OperatingPoint;
    let netlist = read(&format!("{circuit}.op\n.end"));
    let Computed::Table(found) = netlist.run(&analysis, &netlist.options(&analysis)).unwrap()
    else {
        panic!()
    };
    close(single(&found, "b.v"), 3.0, 1e-9);
}

#[test]
fn a_run_can_skip_the_operating_point() {
    let found = run("t\nv1 a 0 3\nr1 a b 1k\nc1 b 0 1u ic=2\nr2 a d 1k\nl1 d 0 1 ic=1m\n\
                     .tran 10u 3m uic\n.end");
    close(found.column("b.v").unwrap()[0], 2.0, 1e-9);
    close(found.column("l1.i").unwrap()[0], 1e-3, 1e-12);
    close(at(&found, "b.v", 1e-3), 3.0 - (-1.0_f64).exp(), 1e-3);
    close(at(&found, "l1.i", 1e-3), 3e-3 - 2e-3 * (-1.0_f64).exp(), 2e-6);
}

#[test]
fn results_begin_at_the_wanted_time() {
    let found = run("t\nv1 a 0 sin(0 1 1k)\nr1 a 0 1\n.tran 10u 3m 2m 10u\n.end");
    let times = found.times().unwrap();
    assert!((2e-3..2.02e-3).contains(&times[0]), "{}", times[0]);
    close(times[times.len() - 1], 3e-3, 1e-12);
    let expected = (TAU * 1e3 * 2.3e-3).sin();
    close(interpolated(times, found.column("a.v").unwrap(), 2.3e-3), expected, 1e-3);
}

/// The temperature changes resistors with coefficients and expressions.
#[test]
fn temperatures_come_from_the_netlist_or_from_outside() {
    let text = "t\nv1 a 0 1\nr1 a 0 1k tc1=0.01 tc2=0.0001\nb1 b 0 v=temper\nr2 b 0 1\n\
                .temp 57\n.options tnom=37\n.op\n.end";
    let found = table(text);
    close(single(&found, "r1.i"), 1e-3 / (1.0 + 0.2 + 0.04), 1e-12);
    close(single(&found, "b.v"), 57.0, 1e-9);
    let parameters = vec![("temp".to_owned(), "47".to_owned())];
    let options = Options { parameters, ..Options::default() };
    let netlist = Netlist::from_text("t.cir", text, &options).unwrap();
    let analysis = &netlist.analyses()[0];
    let Computed::Table(found) = netlist.run(analysis, &netlist.options(analysis)).unwrap() else {
        panic!()
    };
    close(single(&found, "r1.i"), 1e-3 / (1.0 + 0.1 + 0.01), 1e-12);
}

#[test]
fn names_of_spice_choose_what_is_recorded() {
    let netlist = read("t\nv1 IN 0 1\nx1 in s\n.subckt s a\nr1 a b 1k\nr2 b 0 1k\n.ends\n.op");
    let analysis = &netlist.analyses()[0];
    let mut options = netlist.options(analysis);
    options.record = vec!["V(in)".to_owned(), "v(x1.b)".to_owned(), "i(x1.r2)".to_owned()];
    let Computed::Table(found) = netlist.run(analysis, &options).unwrap() else { panic!() };
    let mut names: Vec<&str> = found.columns.iter().map(|own| own.name.as_str()).collect();
    names.sort_unstable();
    assert_eq!(names, ["in.v", "x1.b.v", "x1.r2.i"]);
    options.record = vec!["v(nothing)".to_owned()];
    let error = netlist.run(analysis, &options).unwrap_err();
    assert_eq!(error.messages()[0].code.as_deref(), Some("unknown-name"), "{error}");
}

/// The same netlist gives the same bits.
#[test]
fn results_are_repeatable() {
    let text = "t\nv1 a 0 sin(0 1 1k)\nr1 a b 1k\nl1 b 0 1m\nl2 c 0 1m\nk1 l1 l2 0.5\n\
                r2 c 0 1k\n.tran 10u 1m\n.end";
    let (first, second) = (run(text), run(text));
    assert_eq!(first.times().unwrap(), second.times().unwrap());
    assert_eq!(first.column("c.v").unwrap(), second.column("c.v").unwrap());
}

/// A line that is matched at its end passes a step on after its delay. With
/// `uic` it begins without waves.
#[test]
fn a_line_delays() {
    let found = run("t\nv1 a 0 2\nr1 a b 50\nt1 b 0 c 0 z0=50 td=1n\nr2 c 0 50\n\
                     .tran 0.1n 3n 0 0.05n uic\n.end");
    close(at(&found, "b.v", 0.5e-9), 1.0, 1e-9);
    close(at(&found, "t1.i", 0.5e-9), 0.02, 1e-12);
    close(at(&found, "c.v", 0.9e-9), 0.0, 1e-9);
    close(at(&found, "c.v", 1.1e-9), 1.0, 1e-9);
}

/// The sweep needs an operating point at which the slope of the capacitor is
/// known badly.
#[test]
fn a_small_capacitance_does_not_stop_a_sweep() {
    let found = table("t\n.param c=1\nv1 a 0 1\nr1 a b 1\nc1 b 0 1n\nr2 b 0 {c}\n.dc c 1 20 1\n");
    for (c, voltage) in found.columns[0].values.iter().zip(found.column("b.v").unwrap()) {
        close(*voltage, c / (1.0 + c), 1e-9);
    }
}

#[test]
fn stacked_transistors_with_transit_times_have_an_operating_point() {
    // The sources hold the lower base 4 V below the upper ones. The slope of a junction
    // with such a voltage once hid that the charges in both upper transistors move.
    let found = table(
        "t\nvcc vcc 0 12\nvb b 0 6\nvl low 0 2\nv2 lo b 0\ni1 e 0 1m\n\
         q1 x low e q\nq2 out b x q\nq3 vcc lo x q\nr1 vcc out 2k\n\
         .model q npn(is=1e-16 bf=200 tf=30p)\n.op\n.end",
    );
    // Half of the current, less what the bases take.
    let part = 200.0 / 201.0;
    close(single(&found, "out.v"), 12.0 - 2e3 * 0.5e-3 * part * part, 1e-6);
}
