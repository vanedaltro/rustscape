//! Diodes and transistors against formulas and against each other. Their
//! comparison with ngspice is in `devices` and `corpus`.

use rustscape::session::Netlist;
use rustscape::spice;

use super::{at, close, compute, run, single, table};

/// Boltzmann's constant divided by the charge of an electron.
const K_Q: f64 = 1.380_649e-23 / 1.602_176_634e-19;

/// Compares all results of two circuits that must behave alike. The analysis is
/// added to both.
#[track_caller]
fn alike(first: &str, second: &str, analysis: &str, columns: &[&str]) {
    let [a, b] = [first, second].map(|text| table(&format!("t\n{text}\n{analysis}")));
    for name in columns {
        let (a, b) = (a.column(name).unwrap(), b.column(name).unwrap());
        assert_eq!(a.len(), b.len());
        for (a, b) in a.iter().zip(b) {
            assert!((a - b).abs() <= 1e-7 * b.abs() + 1e-15, "{name}: {a} and {b}");
        }
    }
}

#[test]
fn an_ideal_diode_follows_shockleys_equation() {
    for (temperature, factor) in [(27.0, 1.0), (27.0, 1.8)] {
        let text = format!(
            "t\nv1 a 0 0\nd1 a 0 m\n.model m d(is=2e-14 n={factor})\n.options gmin=0 temp={temperature}\n\
             .dc v1 -1 0.7 0.1"
        );
        let found = table(&text);
        let thermal = factor * K_Q * (temperature + 273.15);
        for (v, i) in found.columns[0].values.iter().zip(found.column("d1.i").unwrap()) {
            let expected = 2e-14 * (v / thermal).exp_m1();
            // Below -3 `thermal`, SPICE lets the current reach saturation by a cubic
            // law, so that it always has a slope.
            let cubic = if *v < -3.0 * thermal {
                2e-14 * (3.0 * thermal / (std::f64::consts::E * v)).powi(3).abs()
            } else {
                0.0
            };
            close(*i, expected, cubic + 1e-6 * expected.abs());
        }
    }
}

/// `.options gmin` is a conductance across the junction.
#[test]
fn the_smallest_conductance_can_be_chosen() {
    let found = table("t\nd1 0 a m\nv1 a 0 5\n.model m d(is=1e-15)\n.options gmin=1n\n.op");
    close(single(&found, "v1.i"), -(1e-15 + 5e-9), 1e-17);
}

/// The square law of a transistor without any secondary effect.
#[test]
fn a_transistor_of_level_1_follows_the_square_law() {
    let found = table(
        "t\nvd d 0 5\nvg g 0 3\nm1 d g 0 0 m l=2u w=20u\nm2 d g 0 0 m l=2u w=20u m=3\n\
         .model m nmos(vto=1 kp=50u)\n.options gmin=0\n.dc vd 1 5 4",
    );
    let linear = 50e-6 * 10.0 * (2.0 * 1.0 - 0.5);
    let saturated = 50e-6 * 10.0 / 2.0 * 4.0;
    for (name, count) in [("m1.i", 1.0), ("m2.i", 3.0)] {
        let current = found.column(name).unwrap();
        close(current[0], count * linear, 1e-9 * linear);
        close(current[1], count * saturated, 1e-9 * saturated);
    }
}

/// The charge of a junction at rest is that of its capacitance, integrated.
#[test]
fn a_junction_takes_up_its_charge() {
    // Through 1 Ohm, the junction follows the ramp of -10 V within 1 us.
    let found =
        run("t\nv1 a 0 pwl(0 0 1u -10)\nd1 a 0 m\n.model m d(is=1e-20 cjo=100p vj=0.8 m=0.5)\n\
         .options gmin=0\n.tran 1n 1u uic");
    for time in [0.2e-6, 0.5e-6, 0.9e-6_f64] {
        let voltage = -1e7 * time;
        let expected = -1e7 * 100e-12 / (1.0 - voltage / 0.8).sqrt();
        close(at(&found, "d1.i", time), expected, 1e-4 * expected.abs());
    }
}

/// `m` devices are as many separate ones, and an area is that of all currents,
/// capacitances and conductances of the card.
#[test]
fn count_and_area_scale_a_device() {
    let bias = "vc c 0 3\nvb b 0 0.8 ac 1\n";
    let card = ".model q npn(is=3e-15 bf=150 vaf=70 ikf=20m ise=1e-14 br=3 var=8 isc=1e-14 rb=100 \
                rbm=10 irb=1m re=1 rc=5 cje=2p cjc=1p cjs=2p mjs=.3 tf=100p itf=20m xtf=2 vtf=5 \
                iss=1e-16)";
    let double = ".model q npn(is=6e-15 bf=150 vaf=70 ikf=40m ise=2e-14 br=3 var=8 isc=2e-14 rb=50 \
                  rbm=5 irb=2m re=.5 rc=2.5 cje=4p cjc=2p cjs=4p mjs=.3 tf=100p itf=40m xtf=2 \
                  vtf=5 iss=2e-16)";
    let columns = ["vc.i.re", "vc.i.im", "vb.i.re", "vb.i.im"];
    let own = format!("{bias}q1 c b 0 0 q area=2\n{card}\n.options gmin=0");
    let by_hand = format!("{bias}q1 c b 0 0 q\n{double}\n.options gmin=0");
    alike(&own, &by_hand, ".ac dec 1 1e5 1e10", &columns);
    let own = format!("{bias}q1 c b 0 0 q m=2\n{card}");
    let pair = format!("{bias}q1 c b 0 0 q\nq2 c b 0 0 q\n{card}");
    alike(&own, &pair, ".ac dec 1 1e5 1e10", &columns);

    let bias = "vd d 0 5\nvg g 0 0.6 ac 1\n";
    let card = ".model j njf(beta=1m rd=10 rs=20 cgs=3p cgd=2p is=1e-14)";
    let double = ".model j njf(beta=2m rd=5 rs=10 cgs=6p cgd=4p is=2e-14)";
    let own = format!("{bias}j1 d g 0 j 2\n{card}\n.options gmin=0");
    let by_hand = format!("{bias}j1 d g 0 j\n{double}\n.options gmin=0");
    let columns = ["vd.i.re", "vd.i.im", "vg.i.re", "vg.i.im"];
    alike(&own, &by_hand, ".ac dec 1 1e5 1e10", &columns);

    let bias = "vd d 0 0.8 ac 1\n";
    let card = ".model d d(is=1f rs=4 cjo=2p tt=1n ikf=1m isr=1p)";
    let double = ".model d d(is=2f rs=2 cjo=4p tt=1n ikf=2m isr=2p)";
    let own = format!("{bias}d1 d 0 d area=2\n{card}\n.options gmin=0");
    let by_hand = format!("{bias}d1 d 0 d\n{double}\n.options gmin=0");
    alike(&own, &by_hand, ".ac dec 1 1e5 1e10", &["vd.i.re", "vd.i.im"]);
}

/// Three ways to give a temperature mean the same.
#[test]
fn a_temperature_can_be_given_in_three_ways() {
    let circuit = "v1 a 0 5\nr1 a b 1k\nm1 b b c 0 m l=2u w=20u ad=30p as=30p TEMP\nq1 c c 0 q TEMP\n\
                   .model m nmos(level=3 tox=2e-8 nsub=1e16 js=1u)\n.model q npn(is=1e-15 xtb=1)";
    let all = format!("{}\n.temp 85", circuit.replace("TEMP", ""));
    for way in ["temp=85", "dtemp=58"] {
        alike(&circuit.replace("TEMP", way), &all, ".op", &["b.v", "c.v", "v1.i"]);
    }
}

#[test]
fn what_is_not_supported_in_a_card_is_named() {
    let circuit = "t\nv1 a 0 5\nr1 a b 1k\nq1 b b 0 q\n.op\n";
    let text = format!("{circuit}.model q npn(is=1e-15 kf=1e-16 rco=10\n+ tlev=1 bf=100)");
    let found = table(&text);
    let warnings = &found.warnings;
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    for (warning, (name, place)) in warnings.iter().zip([("`rco`", ":6:"), ("`tlev`", ":7:")]) {
        let shown = warning.to_string();
        assert!(shown.contains(name) && shown.contains(place) && shown.contains("`q`"), "{shown}");
        assert_eq!(warning.code.as_deref(), Some("no-effect"));
    }
    // The rest of the card counts.
    let plain = table(&format!("{circuit}.model q npn(is=1e-15 bf=100)"));
    close(single(&found, "b.v"), single(&plain, "b.v"), 1e-12);
}

#[test]
fn impossible_values_are_errors_that_name_the_element() {
    for (element, card, name) in [
        ("d1 b 0 m", "d(is=-1)", "`is`"),
        ("d1 b 0 m area=0", "d()", "`area`"),
        ("d1 b 0 m temp=-300", "d()", "absolute zero"),
        ("q1 b b 0 m m=0", "npn()", "`m` must"),
        ("m1 b b 0 0 m l=1u", "nmos(tox=1e-7 nsub=1e15 ld=0.6u)", "length"),
        ("m1 b b 0 0 m w=-1u", "nmos()", "`w`"),
        ("j1 b b 0 m", "njf(cgs=-1p)", "`cgs`"),
        ("d1 b 0 m", "d(isr=-1p)", "`isr`"),
        ("q1 b b 0 m", "npn(rb=10 rbm=-1)", "`rbm`"),
        ("m1 b b 0 0 m", "nmos(level=2 tox=0)", "`tox`"),
        ("m1 b b 0 0 m", "nmos(phi=0)", "`phi`"),
    ] {
        let text = format!("t\nv1 a 0 1\nr1 a b 1k\n{element}\n.model m {card}\n.op");
        let options = spice::Options::default();
        let netlist = Netlist::from_text("test.cir", &text, &options);
        let error = netlist.and_then(|own| compute(&own).map(|_| ())).unwrap_err().to_string();
        let owner = format!("`{}`", &element[..2]);
        assert!(error.contains(name) && error.contains(&owner), "{element}: {error}");
        assert!(error.contains("test.cir:4:"), "{element}: {error}");
    }
}

/// With `uic`, the voltages of `ic` count: here, that of a junction that
/// discharges its own capacitance through a resistor.
#[test]
fn a_run_can_begin_with_the_voltage_of_a_device() {
    let found =
        run("t\nd1 0 a m ic=-2\nr1 a 0 1k\n.model m d(is=1e-20 cjo=1n m=0)\n.options gmin=0\n\
         .tran 10n 2u uic");
    for time in [0.0, 0.5e-6, 1.5e-6_f64] {
        close(at(&found, "a.v", time), 2.0 * (-time / 1e-6).exp(), 1e-3);
    }
    let found = run("t\nvd d 0 5\nr0 g 0 1k\nm1 d g 0 0 m l=2u w=20u ic=5,1.5\n\
         .model m nmos(vto=1 kp=50u tox=1e-7 cgso=50u cgdo=0)\n.tran 10n 1u uic");
    close(at(&found, "g.v", 0.0), 1.5, 1e-3);
}

/// Two gates that hold each other have two states, and a first guess chooses.
#[test]
fn a_guess_chooses_the_state_of_a_flip_flop() {
    let circuit = "t\nv1 p 0 5\nr1 p a 1k\nr2 p b 1k\nr3 a d 10k\nr4 b c 10k\nq1 a c 0 q\n\
                   q2 b d 0 q\n.model q npn(is=1e-15 bf=100)\n.op\n";
    for (guess, low, high) in [("a", "a", "b"), ("b", "b", "a")] {
        let found = table(&format!("{circuit}.nodeset v({guess})=0.1 v({high})=4.5"));
        assert!(single(&found, &format!("{low}.v")) < 0.3, "{guess}");
        assert!(single(&found, &format!("{high}.v")) > 4.0, "{guess}");
    }
}

/// A sweep follows a circuit with hysteresis, instead of searching each point
/// anew: a trigger switches at other voltages upwards than downwards.
#[test]
fn a_sweep_follows_a_trigger() {
    let circuit = "t\nvcc p 0 5\nvin i 0 0\nr1 p c 2k\nr2 p o 1k\nre e 0 200\nr3 c b 1k\nr4 b 0 10k\n\
                   q1 c i e q\nq2 o b e q\n.model q npn(is=1e-15 bf=100)\n";
    let switched = |analysis: &str| {
        let found = table(&format!("{circuit}{analysis}"));
        let (input, output) = (&found.columns[0].values, found.column("o.v").unwrap());
        let step = output.windows(2).position(|own| (own[1] - own[0]).abs() > 1.0);
        input[step.unwrap_or_else(|| panic!("{output:?}"))]
    };
    let (up, down) = (switched(".dc vin 0 3 0.02"), switched(".dc vin 3 0 -0.02"));
    assert!(up > down + 0.1, "{up} and {down}");
}

/// Models inside of subcircuits belong to them, and parameters reach them.
#[test]
fn subcircuits_can_have_their_own_models() {
    let found = table(
        "t\ni1 0 a 1m\ni2 0 b 1m\nx1 a clamp size=1\nx2 b clamp size=10\n\
         .subckt clamp n size=1\nd1 n 0 own\n.model own d(is={size*1e-15})\n.ends\n\
         .options gmin=0\n.op",
    );
    let expected = K_Q * 300.15 * 10_f64.ln();
    close(single(&found, "a.v") - single(&found, "b.v"), expected, 1e-7);
}

/// Only currents of picoamperes hold a node that nothing else is connected to,
/// while the same node controls a current of a milliampere. At the bulk, the
/// leakage from the drain is as large as the current into the source:
/// `is (exp(v/vt) - 1) + g v = is (1 - exp(-(d - v)/vt)) + g (d - v)` for each of
/// the devices, with `g` once for all of them.
#[test]
fn nodes_that_only_leakage_holds_are_found() {
    let cards = [
        "level=1 tox=5e-8 nsub=1e16",
        "level=2 tox=5e-8 nsub=1e16 ld=.3u nfs=2e11 xj=.3u delta=1",
        "level=3 tox=5e-8 nsub=1e16 nfs=2e11 xj=.3u",
    ];
    for card in cards {
        for (count, drain) in [(1.0, 1.0), (3.0, 2.0), (10.0, 2.0), (3.0, 5.0)] {
            let found = table(&format!(
                "t\nvd d 0 {drain}\nvg g 0 1.2\nm1 d g 0 b n l=2u w=10u m={count}\n\
                 .model n nmos({card})\n.op"
            ));
            let bulk = single(&found, "b.v");
            let (vt, is, least) = (K_Q * 300.15, count * 1e-14, 1e-12);
            let into = is * ((bulk / vt).exp() - 1.0) + least * bulk;
            let from = is * (1.0 - ((bulk - drain) / vt).exp()) + least * (drain - bulk);
            close(into, from, 1e-6 * from);
        }
    }
    // A drain without a load, at two temperatures: the values of ngspice 47.
    for (temperature, expected) in [(-40, -0.97279), (27, -0.85064)] {
        let found = table(&format!(
            "t\n.temp {temperature}\nvg g 0 -1\nvb b 0 -1\n\
             m1 d g 0 b n l=2u w=10u m=2 ad=30p as=40p pd=20u ps=25u\n\
             .model n nmos(level=2 tox=5e-8 nsub=1e16 uo=600 ld=.3u cj=3e-4 cjsw=4e-10 vmax=5e4 \
             xj=.4u nfs=1e11)\n.op"
        ));
        close(single(&found, "d.v"), expected, 1e-3 * expected.abs());
    }
}

/// An oscillator with a junction transistor. The voltages at the end are from
/// ngspice 47 with `reltol=1e-6` and steps of at most 200, 100 and 50 ps, whose
/// error falls by four each time, continued to steps of no length.
///
/// The current of a capacitor carries the error of the derivative, which jumps
/// with the order and the length of steps. When this counted as a change of the
/// signal, the run took 7745 steps and was wrong by 1 mV; now 1665 and 0.06 mV.
#[test]
fn currents_of_capacitors_do_not_shorten_the_steps_of_an_oscillator() {
    let netlist = crate::read("colpitts
vdd vdd 0 12
l1 vdd d 1.74e-06
rl vdd d 4.07e+04
c1 d s 1.51e-09
c2 s 0 3.94e-09
rs s 0 236
rg g 0 1meg
j1 d g s jj
.model jj njf(vto=-2.5 beta=0.00133 lambda=0.0179 rd=1.64 rs=2.29 cgs=1.12e-12 cgd=5.88e-13 is=1e-14)
.tran 3.276e-09 3.276e-06 uic");
    let analysis = &netlist.analyses()[0];
    let mut run = netlist.simulate(analysis, &netlist.options(analysis)).unwrap();
    run.run().unwrap();
    for (name, expected) in [("d.v", 8.067_783), ("s.v", -0.182_343), ("g.v", -1.792_463)] {
        close(run.value(name, None).unwrap(), expected, 1.5e-4);
    }
    let steps = run.inner().statistics().steps;
    assert!(steps < 2500, "{steps}");
}
