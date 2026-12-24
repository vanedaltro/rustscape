//! What programs understand differently.

use rustscape::session::{Computed, Netlist};
use rustscape::spice::{Dialect, Options};

use super::{at, close, corpus, single};

fn dialect(dialect: Dialect) -> Options {
    Options { dialect, ..Options::default() }
}

fn point(text: &str, own: Dialect) -> Result<f64, String> {
    let netlist = Netlist::from_text("test.cir", text, &dialect(own)).map_err(|e| e.to_string())?;
    let analysis = &netlist.analyses()[0];
    match netlist.run(analysis, &netlist.options(analysis)).map_err(|e| e.to_string())? {
        Computed::Table(table) => Ok(single(&table, "a.v")),
        _ => panic!("this is a run"),
    }
}

#[test]
fn a_netlist_of_ltspice_runs() {
    let path = corpus().join("ltspice.cir");
    let netlist = Netlist::open(&path, &dialect(Dialect::Ltspice)).unwrap();
    let warnings: Vec<String> = netlist.warnings().iter().map(ToString::to_string).collect();
    assert!(warnings.len() == 1 && warnings[0].contains(".backanno"), "{warnings:?}");
    let analysis = &netlist.analyses()[0];
    let mut options = netlist.options(analysis);
    options.rtol = 1e-6;
    // Values between two steps are interpolated below.
    options.max_step = Some(1e-6);
    let Computed::Run(results) = netlist.run(analysis, &options).unwrap() else { panic!() };
    // `4k7` is 4700 and the limit makes the other resistor 4000.
    let out = 10.0 * 4000.0 / 8700.0;
    close(at(&results, "out.v", 0.5e-3), out, 1e-9);
    // On the line from (2, 4) to (6, 5), and one because `^` is an exclusive or.
    close(at(&results, "t.v", 0.5e-3), 4.0 + (out - 2.0) / 4.0 + 1.0, 1e-9);
    close(at(&results, "w.v", 0.5e-3), 2.7, 1e-12);
    // The answer of an RC element to a ramp of 1 us that stays at its end.
    let (rise, tau): (f64, f64) = (1e-6, 1e-4);
    for time in [0.02e-3, 0.1e-3, 0.19e-3] {
        let expected = 1.0 - tau / rise * (rise / tau).exp_m1() * (-time / tau).exp();
        close(at(&results, "q.v", time), expected, 2e-4);
    }
    assert!(Netlist::open(&path, &dialect(Dialect::Ngspice)).is_err());
}

#[test]
fn an_accent_is_a_power_except_in_ltspice() {
    let text = "t\nb1 a 0 v={2^3}\nr1 a 0 1\n.op";
    assert_eq!(point(text, Dialect::Ngspice), Ok(8.0));
    assert_eq!(point(text, Dialect::Pspice), Ok(8.0));
    // Both are true, so not exactly one.
    assert_eq!(point(text, Dialect::Ltspice), Ok(0.0));
}

/// Values between braces, also those of elements and gains, follow the rules of
/// parameters. Only what a source computes itself has rules of its own. The
/// values were checked with ngspice 47.
#[test]
fn a_power_of_a_negative_parameter_does_not_depend_on_its_place() {
    let value = |element: &str| {
        let text = format!(
            "t\n.param b=-0.7 c=0.5 z={{b^c}}\nv0 q 0 1\nr0 q 0 1\n{element}\nr1 a 0 1\n.op"
        );
        point(&text, Dialect::Ngspice).unwrap()
    };
    let root = 0.7_f64.sqrt();
    for element in ["v1 a 0 {b^c}", "v1 a 0 {z}", "e1 a 0 q 0 {b^c}", "b1 a 0 v={z}"] {
        close(value(element), root, 1e-12);
    }
    close(value("v1 a 0 {b^3}"), 0.343, 1e-12);
    close(value("v1 a 0 {pwr(b, c)}"), root, 1e-12);
    close(value("v1 a 0 {pow(b, 3)}"), -0.343, 1e-12);
    close(value("b1 a 0 v=b^c + 1"), 1.0, 1e-12);
    close(value("b1 a 0 v=b^3"), -0.343, 1e-12);
}

#[test]
fn a_dollar_begins_a_comment_only_in_ngspice() {
    let text = "t\nv1 a 0 5 $ volts\nr1 a 0 1\n.op";
    assert_eq!(point(text, Dialect::Ngspice), Ok(5.0));
    assert!(point(text, Dialect::Ltspice).is_err());
}

/// Two levels and a cubic polynomial between their logarithms, as `PSpice`
/// describes it.
#[test]
fn a_switch_with_two_levels_changes_gradually() {
    let circuit = |control: f64| {
        let text = format!(
            "t\nvc c 0 {control}\nv1 b 0 1\ns1 b a c 0 m\nr1 a 0 1k\n\
             .model m vswitch(ron=10 roff=100k von=3 voff=1)\n.op"
        );
        1.0 / point(&text, Dialect::Pspice).unwrap() * 1e3 - 1e3
    };
    close(circuit(0.5), 1e5, 1e-3);
    close(circuit(3.5), 10.0, 1e-9);
    // Half-way it is the geometric mean.
    close(circuit(2.0), 1e3, 1e-6);
    let x: f64 = 0.25;
    let logarithm = 3.0 + (1.0 - 5.0) * (1.5 * x - 2.0 * x.powi(3));
    close(circuit(2.5) / 10f64.powf(logarithm), 1.0, 1e-6);
}
