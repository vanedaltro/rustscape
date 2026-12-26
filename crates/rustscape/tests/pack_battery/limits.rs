//! Parameters outside their range, and warnings.

use crate::bench::{Bench, refuses, text, try_compile};

#[test]
fn bad_parameters_are_refused_with_a_reason() {
    for (part, message) in [
        ("cells.cell(capacity = {0, 'A*hr'})", "capacity must be"),
        ("cells.cell(R0 = {zeros(12, 4), 'Ohm'})", "resistances of a cell must be"),
        ("cells.cell(C1 = {0, 'F'})", "C1 and C2 must be"),
        ("cells.cell(series = 0)", "series and parallel must be"),
        ("cells.cell(series = 2.5)", "series and parallel must be whole"),
        ("cells.lfp_cell(parallel = 1.5)", "series and parallel must be whole"),
        ("cells.cell(v_min = {5, 'V'})", "v_max must be"),
        ("cells.cell(resistance_factor = 0)", "resistance_factor must be"),
        ("cells.cell(thermal_port = true, heat_capacity = {0, 'J/K'})", "heat_capacity must be"),
        ("cells.cell(ageing = true, cycle_life = 0)", "cycle_life and cycle_exponent"),
        ("cells.cell(ageing = true, calendar_life = {0, 'hr'})", "calendar_life and"),
        ("cells.cell(ageing = true, resistance_rise = -1)", "resistance_rise must be"),
        ("cells.cell(soc_points = [0, 1])", "must have 2 values"),
        ("cells.lfp_cell(capacity = {-1, 'A*hr'})", "capacity must be"),
        ("balancing.bleed_resistor(R = {0, 'Ohm'})", "R must be"),
        ("balancing.bleed_resistor(stop = {20, 'mV'})", "start must be"),
        ("cells.cell(T_ref = {0, 'K'})", "T_ref and T_fixed must be"),
        ("cells.cell(ageing = true, activation = {-1, 'K'})", "activation must be"),
        ("balancing.bleed_resistor(least_on = {0, 's'})", "least_on must be"),
        ("packs.module(capacity_factors = [1, 1])", "capacity_factors must have"),
        ("packs.module(soc_start = [1, 1])", "soc_start must have"),
        ("packs.module(series = 0)", "series must be a whole number"),
        ("packs.module(series = 2.5)", "series must be a whole number"),
        ("packs.module(series = inf)", "series must be a whole number"),
        ("packs.module(parallel = inf)", "parallel must be a whole number"),
        ("packs.pack(modules = inf)", "modules must be a whole number"),
        ("packs.module(parallel = 0)", "parallel must be a whole number"),
        ("packs.module(parallel = -2)", "parallel must be a whole number"),
        ("packs.module(T_start = {0, 'K'})", "T_start must be"),
        ("packs.module(series = 1000, parallel = 1000)", "more than 1000 cells"),
        ("packs.pack(modules = 1e6)", "more than 1000 cells"),
        ("packs.pack(modules = 0)", "modules must be a whole number"),
        ("packs.pack(modules = 1.5)", "modules must be a whole number"),
        ("packs.pack(series = 0)", "series must be a whole number"),
        ("packs.pack(resistance_factors = [1, 1])", "resistance_factors must have"),
        ("packs.module(capacity_factors = ones(1, 9))", "capacity_factors must have"),
        ("packs.module(soc_start = ones(1, 9))", "soc_start must have"),
        ("packs.pack(resistance_factors = ones(1, 17))", "resistance_factors must have"),
        ("testing.cycler(count = 0)", "count must be"),
        ("testing.cycler(count = 2.5)", "count must be"),
        ("testing.cycler(v_low = {5, 'V'})", "v_high must be"),
        ("testing.cycler(cut_off = {9, 'A'})", "charge_current must be"),
        ("testing.cycler(rest_time = {0, 's'})", "rest_time must be"),
    ] {
        let nodes = match part.split('(').next() {
            Some("packs.module" | "packs.pack") => "n H",
            _ if part.contains("thermal_port") => "n H",
            _ => "n",
        };
        refuses("battery", &format!("battery.{part}"), nodes, message);
    }
}

/// What only follows from the wrong number is left out.
#[test]
fn a_wrong_number_of_parts_is_the_only_error() {
    for (part, value) in
        [("module(series = 0)", "`series` is 0"), ("pack(modules = 1.5)", "`modules` is 1.5")]
    {
        let sections = format!(
            "components\npart = battery.packs.{part};\nend\nconnections\nconnect(part.n, *);\n\
             end"
        );
        let errors = try_compile("battery", &sections).unwrap_err();
        assert!(errors.contains(value), "{errors}");
        assert_eq!(errors.matches("error:").count(), 1, "{errors}");
        for noise in ["is not known", "is not an index", "do not match"] {
            assert!(!errors.contains(noise), "{errors}");
        }
    }
}

/// Conditions that were computed while the model was read have no names left.
#[test]
fn an_assertion_never_shows_a_computed_condition() {
    let sections =
        "components\nc = battery.cells.cell(series = 0);\nend\nconnections\nconnect(c.n, *);\nend";
    let errors = try_compile("battery", sections).unwrap_err();
    assert!(errors.contains("in `c`") && !errors.contains("requires 0 > 1"), "{errors}");
}

#[test]
fn a_cell_that_is_too_empty_warns_and_goes_on() {
    let mut bench = Bench::new(
        "battery",
        "components
            cell = battery.cells.cell(soc.value = 0.01);
            load = foundation.electrical.sources.dc_current(i0 = {5, 'A'});
            ground = foundation.electrical.elements.reference;
          end
          connections
            connect(cell.p, load.p);
            connect(cell.n, load.n, ground.V);
          end",
    );
    bench.to(360.0).is("cell.soc", -0.09, 1e-8);
    let warnings = text(bench.run.warnings());
    assert!(warnings.contains("below its lowest voltage"), "{warnings}");
    // 8 V for each unit of soc below the first point of the table.
    let sagging = bench.value("cell.v");
    assert!(sagging < 2.8 - 8.0 * 0.09 && sagging > 1.0, "{sagging}");
}
