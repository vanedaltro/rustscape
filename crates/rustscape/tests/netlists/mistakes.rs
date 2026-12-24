//! What is wrong is named with its line.

use rustscape::session::{Error, Netlist};
use rustscape::spice;

/// The first message of reading or running a netlist.
fn failure(text: &str) -> String {
    let netlist = match Netlist::from_text("t.cir", text, &spice::Options::default()) {
        Ok(netlist) => netlist,
        Err(error) => return error.to_string(),
    };
    let analysis = &netlist.analyses()[0];
    let result: Result<_, Error> = netlist.run(analysis, &netlist.options(analysis));
    result.unwrap_err().to_string()
}

#[test]
fn problems_of_the_circuit_name_elements_and_lines() {
    let found = failure("t\nv1 a 0 1\nv2 a 0 2\nr1 a 0 1\n.op");
    assert!(found.contains("too-many-equations") && found.contains("`v2`"), "{found}");
    assert!(found.contains("t.cir:2:1") && found.contains("t.cir:3:1"), "{found}");
    let found = failure("t\nv1 a b 1\nr1 a b 1\n.op");
    assert!(found.contains("no-reference") && found.contains("node `a`"), "{found}");
}

#[test]
fn a_failed_value_of_a_sweep_is_named() {
    let found = failure("t\nv1 a 0 1\nb1 b 0 v={ln(v(a))}\nr1 b 0 1\n.dc v1 2 -1 1");
    assert!(found.contains("sweep-value") && found.contains("v1 = 0"), "{found}");
}

#[test]
fn an_analysis_needs_a_signal_and_a_sweep_a_quantity() {
    let found = failure("t\nv1 a 0 1\nr1 a 0 1\n.ac dec 1 1 10");
    assert!(found.contains("no source has a signal"), "{found}");
    let found = failure("t\nv1 a 0 1\nr1 a 0 1\n.dc v2 0 1 1");
    assert!(found.contains("no source, resistor or parameter `v2`"), "{found}");
}

#[test]
fn a_table_that_needs_too_much_memory_is_refused() {
    let found = failure("t\nv1 a 0 ac 1\nr1 a 0 1\n.ac lin 9000000 1 2");
    assert!(found.contains("too-large"), "{found}");
}

#[test]
fn a_circuit_without_elements_is_refused() {
    assert!(failure("t\n.op").contains("empty-netlist"));
}
