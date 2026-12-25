//! Modules and packs: cells that differ, heat between them, and balancing.

use crate::bench::{Bench, account};

const AROUND: &str = "ground = foundation.electrical.elements.reference;
    air = foundation.thermal.sources.constant_temperature(T0 = {298.15, 'K'});
    zero = foundation.thermal.elements.reference;";

/// Something with the ports of a module, and a load.
fn loaded(part: &str, current: f64) -> Bench {
    Bench::new(
        "battery",
        &format!(
            "components
                part = battery.packs.{part};
                load = foundation.electrical.sources.dc_current(i0 = {{{current}, 'A'}});
                {AROUND}
              end
              connections
                connect(part.p, load.p);
                connect(part.n, load.n, ground.V);
                connect(part.H, air.B);
                connect(air.A, zero.H);
              end"
        ),
    )
}

/// This also shows that both have the same default tables.
#[test]
fn a_module_of_equal_cells_is_one_scaled_cell() {
    let mut module =
        loaded("module(series = 3, parallel = 2, joint_resistance = {0, 'Ohm'})", 10.0);
    let mut cell = Bench::new(
        "battery",
        &format!(
            "components
                part = battery.cells.cell(series = 3, parallel = 2, thermal_port = true);
                load = foundation.electrical.sources.dc_current(i0 = {{10, 'A'}});
                path = foundation.thermal.elements.resistance(resistance = {{3/6, 'K/W'}});
                {AROUND}
              end
              connections
                connect(part.p, load.p);
                connect(part.n, load.n, ground.V);
                connect(part.H, path.A);
                connect(path.B, air.B);
                connect(air.A, zero.H);
              end"
        ),
    );
    for time in [0.0, 100.0, 1500.0, 3000.0] {
        module.to(time);
        cell.to(time);
        module.is("part.p.v", cell.value("part.v"), 1e-6);
        for k in 1..=6 {
            module.is(&format!("part.cell({k}).T"), cell.value("part.T"), 1e-6);
        }
    }
}

#[test]
fn the_weak_cell_reaches_its_limit_first() {
    let mut bench =
        loaded("module(series = 4, parallel = 1, capacity_factors = [1, 1, 0.8, 1])", 2.5);
    // The weak cell is empty after 4 A*hr, which is 5760 s, and reaches 2.5 V near that.
    let mut time = 0.0;
    bench.to(time);
    while bench.value("part.lowest") > 2.5 {
        time += 10.0;
        assert!(time < 7200.0, "no cell reached its limit");
        bench.to(time);
    }
    let volts = |k: usize| bench.value(&format!("part.cell({k}).cell_v"));
    assert!(volts(3) <= 2.5, "{}", volts(3));
    for k in [1, 2, 4] {
        assert!(volts(k) > 3.3, "cell {k} has {} V", volts(k));
    }
    assert!((time / 5760.0 - 1.0).abs() < 0.03, "{time} s");
    for (k, capacity) in [(1, 5.0), (3, 4.0)] {
        let left = 1.0 - 2.5 * time / 3600.0 / capacity;
        bench.is(&format!("part.cell({k}).level"), left, 1e-6);
    }
}

#[test]
fn cells_in_parallel_share_the_current() {
    let mut bench = loaded("module(series = 1, parallel = 2, resistance_factors = [1, 1.5])", 5.0);
    // At the start only the resistances count: 1.5 to 1.
    bench.to(0.0).is("part.cell(1).ohmic.i", -3.0, 1e-7).is("part.cell(2).ohmic.i", -2.0, 1e-7);
    // The charge of both together is what flowed, and they stay near each other.
    bench.to(3000.0);
    let charge = bench.value("part.cell(1).charge") + bench.value("part.cell(2).charge");
    assert!((36_000.0 - charge - 15_000.0).abs() < 1e-3, "{charge}");
    let apart = bench.value("part.cell(1).level") - bench.value("part.cell(2).level");
    assert!(apart < 0.0 && apart > -0.1, "{apart}");
}

#[test]
fn heat_flows_between_neighbours() {
    // The second cell has nine times the resistance and warms its neighbour.
    let mut bench = loaded(
        "module(series = 2, parallel = 1, resistance_factors = [1, 9], neighbour_resistance = {2, 'K/W'},
          T_start = {298.15, 'K'})",
        5.0,
    );
    bench.to(1500.0);
    let (hot, cold) = (bench.value("part.cell(2).T"), bench.value("part.cell(1).T"));
    let (outer, inner) = (bench.value("part.cell(2).H.T"), bench.value("part.cell(1).H.T"));
    assert!(hot > outer && outer > inner && cold > inner, "{hot} {outer} {inner} {cold}");
    // Balance at both surfaces: from the inside, to the neighbour and to the plate.
    for (own, surface, other) in [(hot, outer, inner), (cold, inner, outer)] {
        let rest = (own - surface) / 3.0 - (surface - other) / 2.0 - (surface - 298.15) / 3.0;
        assert!(rest.abs() < 1e-7, "{rest} W");
    }
}

#[test]
fn balancing_brings_all_groups_to_the_lowest() {
    let mut bench = loaded(
        "module(series = 3, parallel = 1, balancing = true, soc_start = [0.8, 0.75, 0.78])",
        0.0,
    );
    let hours = 100.0;
    bench.to(hours * 3600.0);
    let lowest = bench.value("part.lowest");
    // Between a soc of 0.7 and 0.8 the voltage rises by 1 V for each unit of soc.
    for k in [1, 3] {
        let above = bench.value(&format!("part.cell({k}).cell_v")) - lowest;
        assert!((0.0..=0.0101).contains(&above), "group {k} is {above} V above");
        bench.is(&format!("part.bleed({k}).contact"), 0.0, 0.0);
    }
    // The lowest group lost nothing.
    bench.is("part.cell(2).level", 0.75, 1e-9);
    // Without balancing nothing changes.
    let mut bench = loaded("module(series = 2, parallel = 1, soc_start = [0.8, 0.75])", 0.0);
    bench.to(hours * 3600.0).is("part.cell(1).level", 0.8, 1e-9);
}

/// The current of a bleed resistor lowers the voltage that decides about it. In the
/// cold this is more than the hysteresis, and once led to endless events.
#[test]
fn balancing_works_with_cold_cells() {
    let mut bench = loaded(
        "module(series = 2, parallel = 1, balancing = true, soc_start = [0.8, 0.75],
          T_start = {253.15, 'K'}, cooling_resistance = {1e6, 'K/W'})",
        0.0,
    );
    bench.to(20.0 * 3600.0);
    let volts = |k: usize| bench.value(&format!("part.cell({k}).cell_v"));
    let above = volts(1) - volts(2);
    assert!(above > 0.0 && above < 0.0101, "{above} V");
    bench.is("part.cell(2).level", 0.75, 1e-9);
}

#[test]
fn a_bleed_resistor_warms_what_it_is_mounted_on() {
    let mut bench = Bench::new(
        "battery",
        "components
            group = foundation.electrical.sources.dc_voltage(v0 = {4, 'V'});
            least = foundation.signal.sources.constant(c = {3.9, 'V'});
            bleed = battery.balancing.bleed_resistor(R = {32, 'Ohm'}, thermal_port = true);
            plate = foundation.thermal.elements.mass(mass = {1, 'kg'},
              sp_heat = {100, 'J/(kg*K)'}, T.value = {300, 'K'});
            ground = foundation.electrical.elements.reference;
          end
          connections
            connect(group.p, bleed.p);
            connect(group.n, bleed.n, ground.V);
            connect(least.y, bleed.lowest);
            connect(bleed.H, plate.M);
          end",
    );
    // 4 V at 32 Ohm are 0.5 W.
    bench.to(1000.0).is("bleed.i", 0.125, 1e-9).is("bleed.heat", 0.5, 1e-9);
    bench.is("plate.T", 305.0, 1e-6);
    account(&bench.audit(&["group"]), "bleed", 0.0, 500.0);
}

#[test]
fn a_pack_balances_across_its_modules() {
    let mut bench = loaded(
        "pack(modules = 2, series = 2, parallel = 1, balancing = true,
          soc_start = [0.75, 0.75, 0.75, 0.72], plate_resistance = {0.5, 'K/W'})",
        0.0,
    );
    bench.to(1.0);
    // All other groups have to give, also those in the first module.
    for (part, group, closed) in [(1, 1, 1.0), (1, 2, 1.0), (2, 1, 1.0), (2, 2, 0.0)] {
        bench.is(&format!("part.part({part}).bleed({group}).contact"), closed, 0.0);
    }
    bench.to(360_000.0).is("part.part(2).cell(2).level", 0.72, 1e-9);
    let apart = bench.value("part.highest") - bench.value("part.lowest");
    assert!(apart < 0.0101, "{apart} V");
}

#[test]
fn the_plates_carry_the_heat_to_the_coolant() {
    // Heat of a module = growth of its plate + flow to the coolant.
    let mut bench = loaded("pack", 10.0);
    bench.to(1000.0);
    let plate = |bench: &Bench, k: usize| bench.value(&format!("part.plate({k}).T"));
    for k in [1, 2] {
        let mut into = 0.0;
        for cell in 1..=8 {
            let of = |name: &str| bench.value(&format!("part.part({k}).{name}"));
            into += (of(&format!("cell({cell}).T")) - plate(&bench, k)) / 6.0;
        }
        let out = (plate(&bench, k) - 298.15) / 0.2;
        let stored = bench.value(&format!("part.plate({k}).Q"));
        assert!((into - out - stored).abs() < 1e-6, "{into} {out} {stored}");
        assert!(out > 0.0);
    }
}
