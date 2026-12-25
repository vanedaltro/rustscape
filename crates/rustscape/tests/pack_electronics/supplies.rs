//! Regulator, battery holder and light.

use crate::{bench, near};

/// A regulator between two sources of voltage, or a source and a load.
fn regulator(volts: f64, load: &str) -> String {
    format!(
        "components
           s = foundation.electrical.sources.dc_voltage(v0 = {{{volts}, 'V'}});
           u = electronics.supplies.voltage_regulator;
           r = {load};
         end
         connections
           connect(s.p, u.p); connect(u.o, r.p); connect(s.n, u.n, r.n, *);
         end"
    )
}

#[test]
fn a_regulator_regulates_drops_out_and_limits() {
    let resistor =
        |ohms: f64| format!("foundation.electrical.elements.resistor(R = {{{ohms}, 'Ohm'}})");
    // Regulating: 5 V behind 10 mOhm.
    let mut run = bench(&regulator(9.0, &resistor(9.99)));
    run.to(1e-3).is("u.v_o", 4.995, 1e-9).is("u.i", 0.5, 1e-9).is("u.i_p", 0.505, 1e-9);
    run.is("u.heat", 9.0 * 0.505 - 4.995 * 0.5, 1e-8);
    run.audit(&["s"]);
    // Dropped out: 5.5 V behind 1.1 V/0.8 A.
    let mut run = bench(&regulator(5.5, &resistor(8.0)));
    run.to(1e-3).is("u.v_o", 5.5 * 8.0 / (8.0 + 1.375), 1e-9);
    run.audit(&["s"]);
    // At the drop-out voltage of the data sheet the output just begins to fall.
    let mut run = bench(&regulator(4.992 + 1.1, &resistor(4.992 / 0.8)));
    run.to(1e-3).is("u.v_o", 4.992, 1e-9);
    // Short circuit: the current stays below 1.1 times the limit.
    let mut run = bench(&regulator(9.0, &resistor(1e-3)));
    let current = run.to(1e-3).value("u.i");
    assert!(current > 1.09 && current <= 1.1, "{current}");
    run.audit(&["s"]);
    // Pushed from outside: 1 V too much drives 0.2 mA to ground, none back to the source.
    let mut run = bench(&regulator(9.0, "foundation.electrical.sources.dc_voltage(v0 = {6, 'V'})"));
    run.to(1e-3).is("u.i", -2e-4, 1e-12).is("u.i_p", 5e-3, 1e-12);
    run.audit(&["s", "r"]);
    // Without a supply there is no output.
    bench(&regulator(0.0, &resistor(10.0))).to(1e-3).is("u.v_o", 0.0, 1e-12);
}

#[test]
fn a_battery_holder_gives_the_voltage_of_its_cells() {
    let mut run = bench(
        "components
           b = electronics.supplies.battery_holder(cells = 3, soc_start = 0.5);
           r = foundation.electrical.sources.dc_current(i0 = {2, 'A'});
         end
         connections
           connect(b.p, r.p); connect(b.n, r.n, *);
         end",
    );
    // At once: three times 3.71 V, 1.5*22 mOhm and two contacts of 20 mOhm.
    let volts = 3.0 * (3.71 - 2.0 * (1.5 * 22e-3 + 40e-3));
    run.to(1e-6).is("b.p.v", volts, 1e-5);
    // 2 A empty 2.5 A*hr by 2 % in 90 s.
    run.to(90.0).is("b.level", 0.48, 1e-9);
    run.audit(&["b.row.store"]);
}

#[test]
fn a_light_emitting_diode_meets_its_data_sheet() {
    for (milliamperes, volts) in [(20.0, 3.1), (5.0, 3.1 - 0.12 - 3.0 * 0.025_865 * f64::ln(4.0))] {
        let mut run = bench(&format!(
            "components
               s = foundation.electrical.sources.dc_current(i0 = {{{milliamperes}, 'mA'}});
               d = electronics.lights.led;
             end
             connections
               connect(s.n, d.p); connect(s.p, d.n, *);
             end"
        ));
        // k*300.15 K/q is 25.865 mV.
        run.to(1e-3).is("d.v", volts, 1e-5);
        let share = milliamperes / 20.0;
        run.is("d.light", 18e-3 * share, 1e-12).is("d.intensity", 8.0 * share, 1e-9);
        let heat = volts * milliamperes * 1e-3 - 18e-3 * share;
        near(run.value("d.heat"), heat, 1e-5);
        run.audit(&["s"]);
    }
}
