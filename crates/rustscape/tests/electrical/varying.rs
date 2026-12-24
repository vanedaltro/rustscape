//! Elements whose value is given by a signal.

use rustscape::compiler::{Options, compile};
use rustscape::solver::{Settings, Simulator};

use crate::bench::{Bench, balanced, close, settings};

#[test]
fn a_variable_resistor_uses_its_signal_down_to_a_limit() {
    let bench = Bench::new(
        "components
           s = dc_voltage(v0 = {6, 'V'});
           w = wave_Ohm(mean = 2, amp = 3);
           r = variable_resistor(R_min = {0.5, 'Ohm'});
         end
         connections
           connect(s.p, r.p);
           connect(s.n, r.n, *);
           connect(w.y, r.R);
         end",
    );
    close(bench.at(1.0, ["r.i"])[0], 6.0 / (2.0 + 3.0 * f64::sin(1.0)), 1.0);
    close(bench.at(4.5, ["r.i"])[0], 12.0, 1.0);
    balanced(&bench.audit().source("s"), 6.0);
}

/// A capacitor at a constant voltage takes only half of the energy that comes
/// in; the other half moves the plates.
#[test]
fn a_variable_capacitor_keeps_its_charge_and_its_energy() {
    let alone = Bench::new(
        "components
           w = wave_mF(mean = 3, amp = 2);
           c = variable_capacitor(v_c.value = {12, 'V'});
           gap = open_circuit;
         end
         connections
           connect(c.p, gap.p);
           connect(c.n, gap.n, *);
           connect(w.y, c.C);
         end",
    );
    close(alone.at(1.5, ["c.v"])[0], 36.0 / (3.0 + 2.0 * f64::sin(1.5)), 12.0);

    let driven = Bench::new(
        "components
           s = dc_voltage(v0 = {12, 'V'});
           w = wave_mF(mean = 3, amp = 2);
           c = variable_capacitor(r = {0.5, 'Ohm'}, v_c.value = {12, 'V'});
         end
         variables
           slope = {0, 'F/s'};
         end
         connections
           connect(s.p, c.p);
           connect(s.n, c.n, *);
           connect(w.y, c.C);
         end
         equations
           slope == {2, 'mF/s'}*cos(time/{1, 's'});
         end",
    );
    let used = |x: &[f64]| x[0] * x[0] / 2.0 * x[1] + 0.5 * x[2] * x[2];
    let audit = driven
        .audit()
        .source("s")
        .source("c")
        .stores("c", &["c.q", "c.v_c"], |x| x[0] * x[1] / 2.0)
        .dissipates("c", &["c.v_c", "slope", "c.i"], used);
    balanced(&audit, 5.0);
}

#[test]
fn a_variable_inductor_keeps_its_flux_and_its_energy() {
    let alone = Bench::new(
        "components
           w = wave_mH(mean = 3, amp = 2);
           l = variable_inductor(i_L.value = {2, 'A'});
         end
         connections
           connect(l.p, l.n, *);
           connect(w.y, l.L);
         end",
    );
    close(alone.at(1.5, ["l.i"])[0], 6.0 / (3.0 + 2.0 * f64::sin(1.5)), 2.0);

    let driven = Bench::new(
        "components
           s = dc_voltage(v0 = {1, 'V'});
           w = wave_mH(mean = 300, amp = 200);
           l = variable_inductor(r = {0.5, 'Ohm'});
         end
         variables
           slope = {0, 'H/s'};
         end
         connections
           connect(s.p, l.p);
           connect(s.n, l.n, *);
           connect(w.y, l.L);
         end
         equations
           slope == {0.2, 'H/s'}*cos(time/{1, 's'});
         end",
    );
    let used = |x: &[f64]| x[0] * x[0] / 2.0 * x[1] + 0.5 * x[0] * x[0];
    let audit = driven
        .audit()
        .source("s")
        .source("l")
        .stores("l", &["l.psi", "l.i"], |x| x[0] * x[1] / 2.0)
        .dissipates("l", &["l.i", "slope"], used);
    balanced(&audit, 5.0);
}

/// When an inductance jumps, the flux of the whole loop stays. Two inductors in
/// series share it, which the solver finds if it conserves impulses.
#[test]
fn a_jump_of_an_inductance_keeps_the_flux_of_the_loop() {
    let run = |other: &str, times: [f64; 2]| {
        let bench = Bench::new(&format!(
            "components
               s = dc_voltage(v0 = {{5, 'V'}});
               r = resistor(R = {{1, 'Ohm'}});
               l = variable_inductor;
               size = foundation.signal.sources.step( ...
                 before = {{1, 'mH'}}, after = {{2, 'mH'}}, t_step = {{1, 'ms'}});
               o = {other};
             end
             connections
               connect(size.y, l.L);
               connect(s.p, r.p);
               connect(r.n, l.p);
               connect(l.n, o.p);
               connect(s.n, o.n, *);
             end"
        ));
        let compiled = compile(&bench.model, &Options::default()).unwrap();
        let settings = Settings { conserve_impulses: true, ..settings() };
        let mut run = Simulator::new(compiled.into(), settings).unwrap();
        times.map(|time| {
            run.advance(time).unwrap();
            run.value("l.i_L").unwrap()
        })
    };
    // Inductances before and after the jump, in mH.
    for (other, before, after) in
        [("resistor(R = {0, 'Ohm'})", 1.0, 2.0), ("inductor(l = {3, 'mH'})", 4.0, 5.0)]
    {
        let [first, second] = run(other, [0.9e-3, 1.5e-3]);
        close(first, 5.0 * (1.0 - f64::exp(-0.9 / before)), 5.0);
        let landed = 5.0 * (1.0 - f64::exp(-1.0 / before)) * before / after;
        close(second, 5.0 + (landed - 5.0) * f64::exp(-0.5 / after), 5.0);
    }
}
