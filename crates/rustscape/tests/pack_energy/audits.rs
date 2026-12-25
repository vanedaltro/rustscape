//! Whole systems with waves: what goes in comes out, stays or becomes heat, in every part.

use crate::quick;

#[test]
fn an_array_and_its_converter_account_for_their_energy() {
    let mut run = quick(
        "components
           x = energy.solar.array(blocking = true);
           c = energy.converters.solar_converter(T = {0.1, 's'}, v_begin = {55, 'V'});
           store = energy.storage.supercapacitor(series = 20, v_1.value = {2, 'V'}, v_2.value = {2, 'V'});
           sun = SS.constant(c = {900, 'W/m^2'});
           shadow = SS.constant(c = [1, 1, 1, 1, 0.4, 1, 1, 1, 1, 1, 1, 1]);
         end
         connections
           connect(sun.y, x.E); connect(shadow.y, x.light); connect(x.p, c.p); connect(c.o, store.p);
           connect(x.n, c.n, store.n, *);
         end",
    );
    run.to(3.05);
    let cells: Vec<String> = (1..=2)
        .flat_map(|string| (1..=6).map(move |group| format!("x.string({string}).group({group})")))
        .collect();
    let cells: Vec<&str> = cells.iter().map(String::as_str).collect();
    // The capacitors hold some 14 kJ.
    let report = run.audit_beside(&cells, 14e3);
    assert!(report.account("store").unwrap().stored > 1000.0, "{report}");
}

#[test]
fn a_generator_set_accounts_for_its_energy() {
    let mut run = quick(
        "components
           set = energy.generators.generator_set;
           active = SS.constant(c = {8, 'kW'});
           reactive = SS.constant(c = {3, 'kvar'});
           load = energy.converters.variable_load;
         end
         connections
           connect(active.y, load.P); connect(reactive.y, load.Q); connect(set.a, load.a); connect(set.n, *);
         end",
    );
    run.to(0.2);
    // The shaft holds 18 kJ.
    let report = run.audit_beside(&["set.engine", "set.field"], 18e3);
    assert!(report.account("load").unwrap().dissipated > 1000.0, "{report}");
}

#[test]
fn a_house_accounts_for_its_energy() {
    let mut run = quick(
        "components
           home = energy.systems.house(hour = 11);
           grid = electrical.networks.grid(S_k = {500, 'kVA'});
         end
         connections
           connect(home.a, grid.p); connect(grid.n, *);
         end",
    );
    run.to(0.1);
    let groups =
        ["home.modules.group(1)", "home.modules.group(2)", "home.modules.group(3)", "grid"];
    let report = run.audit(&groups);
    assert!(report.account("home.appliances").unwrap().dissipated > 10.0, "{report}");
}
