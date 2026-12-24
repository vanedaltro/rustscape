//! Subcircuits as components, and their parameters.

use std::collections::BTreeMap;

use rustscape::session::{CompileOptions, Computed, Error, Model, Netlist, Options};
use rustscape::spice::{self, Analysis, electrical};
use rustscape::{ComponentBuilder, Library};

use super::{close, corpus, read, run, single, table};

/// Two uses share a definition. The default of a parameter must not be the
/// value of the first use.
#[test]
fn uses_with_and_without_a_value_do_not_disturb_each_other() {
    for order in [["x1 a s r=1k", "x2 a s"], ["x1 a s", "x2 a s r=1k"]] {
        let [first, second] = order;
        let found = table(&format!(
            "t\nv1 a 0 6\n{first}\n{second}\n.subckt s p r=3k\nr1 p 0 {{r}}\n.ends\n.op\n.end"
        ));
        let given = order.iter().position(|own| own.ends_with("r=1k")).unwrap() + 1;
        close(single(&found, &format!("x{given}.r1.i")), 6e-3, 1e-12);
        close(single(&found, &format!("x{}.r1.i", 3 - given)), 2e-3, 1e-12);
    }
}

/// The same for a value that decides which equations there are.
#[test]
fn a_value_of_zero_changes_only_one_use() {
    let found = run("t\nv1 a 0 1\nx1 a b s c=1u\nx2 a d s c=0\nx3 a e s c=2u\n\
                     .subckt s p q c=5u\nr1 p q 1k\nc1 q 0 {c}\n.ends\n.tran 10u 2m uic\n.end");
    let end = |name: &str| *found.column(name).unwrap().last().unwrap();
    close(end("b.v"), 1.0 - (-2.0_f64).exp(), 1e-3);
    close(end("d.v"), 1.0, 1e-9);
    close(end("e.v"), 1.0 - (-1.0_f64).exp(), 1e-3);
}

/// A name that a subcircuit does not have comes from where it is used, and
/// from where that is used.
#[test]
fn names_come_from_the_place_of_use() {
    let found = table(
        "t\n.param g=2\nv1 a 0 6\nx1 a outer\nx2 a outer g=3\n\
         .subckt outer p g=1\nx1 p inner\n.ends\n\
         .subckt inner p\nr1 p 0 {g*1k}\n.ends\n.op\n.end",
    );
    close(single(&found, "x1.x1.r1.i"), 6e-3, 1e-12);
    close(single(&found, "x2.x1.r1.i"), 2e-3, 1e-12);
}

/// Definitions inside another one hide those outside.
#[test]
fn inner_definitions_are_local() {
    let found = table(
        "t\nv1 a 0 6\nx1 a outer\nx2 a part\n.model m r(rsh=1)\n\
         .subckt part p\nr1 p 0 m l=6m w=1m\n.ends\n\
         .subckt outer p\n.model m r(rsh=2)\n.subckt part p\nr1 p 0 m l=6m w=1m\n.ends\n\
         x1 p part\n.ends\n.op\n.end",
    );
    close(single(&found, "x1.x1.r1.i"), 0.5, 1e-9);
    close(single(&found, "x2.r1.i"), 1.0, 1e-9);
}

/// A pin without use stays free, and a global node is the same everywhere.
#[test]
fn pins_may_be_unused_and_nodes_global() {
    let found = table(
        "t\n.global vdd\nv1 vdd 0 5\nx1 out nowhere s\nr1 out 0 1k\n\
         .subckt s o free\nr1 vdd o 4k\n.ends\n.op\n.end",
    );
    close(single(&found, "out.v"), 1.0, 1e-6);
}

/// Currents and voltages inside of subcircuits can be used outside.
#[test]
fn expressions_see_into_subcircuits() {
    let found = table(
        "t\nv1 a 0 6\nx1 a s\nb1 b 0 v={v(x1.m) + 1k*i(x1.vm)}\nr1 b 0 1\n\
         .subckt s p\nr1 p m 1k\nvm m n 0\nr2 n 0 2k\n.ends\n.op\n.end",
    );
    close(single(&found, "b.v"), 4.0 + 2.0, 1e-9);
}

/// A subcircuit is a component that a program can connect to others.
#[test]
fn a_program_can_use_a_subcircuit() -> Result<(), Error> {
    let options = spice::Options::default();
    let netlist = spice::Netlist::open(corpus().join("nested.cir"), &options)?;
    assert_eq!(netlist.subcircuits(), ["section"]);
    let mut library = Library::new();
    let domain = electrical(&mut library);
    let section = netlist.subcircuit(&mut library, domain, "section", &BTreeMap::new())?;
    assert!(section.warnings.is_empty(), "{:?}", section.warnings);
    let section = section.component;
    let mut top = ComponentBuilder::new(&library, "top");
    let child = top.child("part", section)?;
    top.set(child, "r", 4e3)?;
    let end = top.node("end", domain)?;
    let far = top.port(child, "b")?;
    top.connect(far, end)?;
    top.connect_reference(end);
    let start = top.node("start", domain)?;
    let near = top.port(child, "a")?;
    top.connect(near, start)?;
    let ground = top.node("ground", domain)?;
    top.connect_reference(ground);
    let current = top.branch("current", "i", start, Some(ground))?;
    top.equation(current, rustscape::Expr::quantity(-1e-3, "A"))?;
    // `half`, a function of the netlist, uses a number that only it has.
    top.set(child, "c", 1e-9)?;
    let top = top.finish()?;
    let top = library.add(top);
    let model = library.flatten(top)?;
    let steady = Model::from(model).compile(&CompileOptions::default()).unwrap();
    let mut run = steady.simulate(&Options::until(1e-3)).unwrap();
    run.run().unwrap();
    // One milliampere through 4 kiloohms.
    close(run.value("start.v", None).unwrap(), 4.0, 1e-6);
    Ok(())
}

#[test]
fn a_circuit_is_a_model_like_others() {
    let netlist = read("t\n.param r=1k\nv1 a 0 5\nr1 a 0 {r}\n.tran 1u 1m\n.end");
    let model = netlist.model(&netlist.analyses()[0]).unwrap();
    let options = CompileOptions { adjustable: vec!["r".to_owned()], ..Default::default() };
    let compiled = model.compile(&options).unwrap();
    let mut run = compiled.simulate(&Options::until(1e-3)).unwrap();
    run.set("r", 2e3, None).unwrap();
    run.run().unwrap();
    close(run.value("r1.i", None).unwrap(), 2.5e-3, 1e-9);
}

#[test]
fn an_analysis_can_be_one_that_the_netlist_does_not_ask_for() {
    let netlist: Netlist = read("t\nv1 a 0 5\nr1 a 0 1k\n.tran 1u 1m\n.end");
    let analysis = Analysis::OperatingPoint;
    let found = netlist.run(&analysis, &netlist.options(&analysis)).unwrap();
    let Computed::Table(found) = found else { panic!() };
    close(single(&found, "r1.i"), 5e-3, 1e-12);
}
