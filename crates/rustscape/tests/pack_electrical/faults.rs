//! Faults of machines and semiconductors against closed forms.

use std::f64::consts::PI;

use crate::faulty::{Case, case, check_package};

const IMPORTS: &str = "import foundation.electrical.elements.*;
import foundation.electrical.sources.*;
import foundation.mechanical.rotational.inertia;
import foundation.mechanical.sources.constant_angular_velocity;
import foundation.signal.sources.*;";

/// A machine whose shaft turns with 100 rad/s.
fn turned(name: &str, part: &str, extra: &str, nets: &str, choice: &str, stop: f64) -> Case {
    case(
        &format!("electrical.machines.{name}"),
        &format!(
            "a = constant_angular_velocity(w0 = {{100, 'rad/s'}}); still = foundation.mechanical.rotational.reference;
             x = electrical.machines.{part}; {extra} g = reference;"
        ),
        &format!("a.R x.R; a.C x.C still.W; {nets}"),
        choice,
        stop,
    )
}

fn machines() -> Vec<Case> {
    let supply = "s = dc_voltage(v0 = {12, 'V'});";
    let motor = "s.p x.p; s.n x.n g.V";
    let idle = "dc_permanent_magnet(w_rotor.value = {100, 'rad/s'})";
    // Three resistors at a machine with 0.1 Wb, 2 pole pairs and 4 mH. In its frame a
    // voltage of 200 sqrt(3/2) psi drives a current through 1000.5 Ohm and 0.8 Ohm.
    let magnets = "permanent_magnet_synchronous(w_rotor.value = {100, 'rad/s'})";
    let star = |r: f64| format!("load = three_phase_star_load(R = {{{r}, 'Ohm'}});");
    let driving = 200.0 * 1.5_f64.sqrt() * 0.08;
    // Without phase 1, sqrt(3) psi w cos(w t) drives the others through 21 Ohm and 8 mH.
    let (t, reactance) = (0.05, 200.0 * 8e-3);
    let alone = -(3.0_f64.sqrt()) * 20.0 / f64::hypot(21.0, reactance)
        * f64::cos(200.0 * t - f64::atan2(reactance, 21.0));
    let induction = "induction(w_rotor.value = {100, 'rad/s'})";
    vec![
        turned("machine.worn", idle, "", "x.p g.V", "x.worn(from = 1 s, drag = 2e-3 N*m*s/rad)", 2.0)
            .is("x.t", -0.2, 1e-9)
            .is("x.loss", 20.0, 1e-7),
        turned("machine.seized", idle, "", "x.p g.V", "x.seized(from = 1 s)", 2.0)
            .is("x.t", -10.0, 1e-9)
            .is("x.loss", 1000.0, 1e-7),
        // 10 N*m stop 0.01 kg*m^2 with 100 rad/s within 0.1 s.
        case(
            "electrical.machines.machine.seized",
            &format!("still = foundation.mechanical.rotational.reference; x = electrical.machines.{idle}; g = reference;"),
            "x.C still.W; x.p g.V",
            "x.seized(from = 1 s)",
            1.04,
        )
        .is("x.w", 60.0, 1e-6),
        turned("dc_permanent_magnet.weakened", idle, supply, motor, "x.weakened(from = 1 s)", 2.0)
            .is("x.i", (12.0 - 0.8 * 7.0) / 0.5, 1e-6),
        turned("dc_permanent_magnet.shorted", idle, supply, motor, "x.shorted(from = 1 s, share = 0.2)", 2.0)
            .is("x.i", (12.0 - 0.8 * 7.0) / 0.4, 1e-6),
        turned(
            "dc_wound.shorted",
            "dc_wound(i_f.value = {1, 'A'}, w_rotor.value = {100, 'rad/s'})",
            "s = dc_voltage(v0 = {150, 'V'}); e = dc_voltage(v0 = {220, 'V'});",
            "s.p x.p; e.p x.f; s.n x.n e.n x.g g.V",
            "x.shorted(from = 1 s)",
            2.0,
        )
        .is("x.i", (150.0 - 0.9 * 120.0) / 0.9, 1e-6)
        .is("x.i_f", 1.0, 1e-9),
        turned("permanent_magnet_synchronous.weakened", magnets, &star(1000.0), "x.s load.p; load.n g.V", "x.weakened(from = 0.01 s)", 0.05)
            .is("x.i_dq0(2)", -driving * 1000.5 / (1000.5_f64.powi(2) + 0.64), 1e-9),
        turned("rotor_frame_machine.lost_phase", magnets, &star(10.0), "x.s load.p; load.n g.V", "x.lost_phase(from = 0.01 s)", t)
            .is("x.I(1)", 0.0, 1e-4)
            .is("x.I(2)", alone, 1e-4)
            .is("x.I(3)", -alone, 1e-4),
        // As a machine that has had these bars from the start, once both have settled.
        case(
            "electrical.machines.induction.broken_bars",
            &format!(
                "a = constant_angular_velocity(w0 = {{150, 'rad/s'}}); still = foundation.mechanical.rotational.reference;
                 s = three_phase_voltage; g = reference; x = electrical.machines.{};
                 twin = electrical.machines.{};",
                induction.replace("100", "150"),
                induction.replace("100", "150").replace("induction(", "induction(R_r = {2.1, 'Ohm'}, ")
            ),
            "a.R x.R twin.R; a.C x.C twin.C still.W; s.p x.s twin.s; s.n g.V",
            "x.broken_bars(from = 0.5 s)",
            2.5,
        )
        .same("x.t_e", "twin.t_e", 1e-4),
    ]
}

/// 12 V or -12 V and 2 Ohm in series with a semiconductor at 25 degC.
fn switch(name: &str, part: &str, volts: f64, gate: Option<f64>, choice: &str) -> Case {
    let (hand, net) = gate
        .map_or_else(Default::default, |on| (format!("hand = constant(c = {on});"), "hand.y x.g;"));
    case(
        &format!("electrical.semiconductors.{name}"),
        &format!(
            "s = dc_voltage(v0 = {{{volts}, 'V'}}); r1 = resistor(R = {{2, 'Ohm'}}); g = reference; {hand}
             zero = foundation.thermal.elements.reference; x = electrical.semiconductors.{part};
             sink = foundation.thermal.sources.constant_temperature(T0 = {{298.15, 'K'}});"
        ),
        &format!("s.p r1.p; r1.n x.p; x.n s.n g.V; sink.B x.H; sink.A zero.H; {net}"),
        choice,
        2e-3,
    )
}

fn cases() -> Vec<Case> {
    let mut cases = machines();
    cases.push(
        switch("diode.open", "diode", 12.0, None, "x.open(from = 1 ms)").is("x.i", 12e-9, 1e-13),
    );
    cases.push(switch("diode.shorted", "diode", -12.0, None, "x.shorted(from = 1 ms)").is(
        "x.i",
        -12.0 / 2.001,
        1e-6,
    ));
    for kind in ["mosfet", "igbt"] {
        cases.push(
            switch(
                &format!("{kind}.stuck_open"),
                kind,
                12.0,
                Some(1.0),
                "x.stuck_open(from = 1 ms)",
            )
            .is("x.i", 12e-6, 1e-10),
        );
        cases.push(
            switch(&format!("{kind}.shorted"), kind, 12.0, Some(0.0), "x.shorted(from = 1 ms)").is(
                "x.i",
                12.0 / 2.001,
                1e-5,
            ),
        );
    }
    let phase = |k: f64| 325.0 * f64::sin(100.0 * PI * 27e-3 - k * 2.0 * PI / 3.0) / 10.001;
    cases.push(
        case(
            "electrical.networks.breaker.welded",
            "s = three_phase_voltage; x = electrical.networks.breaker; load = three_phase_star_load; g = reference;
             hand = step(before = 1, after = 0, t_step = {5, 'ms'});",
            "s.p x.p; x.n load.p; load.n s.n g.V; hand.y x.closed",
            "x.welded(from = 1 ms)",
            27e-3,
        )
        .is("x.I(1)", phase(0.0), 1e-7)
        .is("x.I(3)", phase(2.0), 1e-7),
    );
    cases
}

#[test]
fn faults_of_machines_and_switches_do_what_they_say() {
    check_package("electrical", "", IMPORTS, &cases());
}
