//! Parts between electricity and heat, motion or sound against closed forms.

use std::f64::consts::PI;

use crate::bench;
use crate::bench::account;
use crate::board::{circuit, circuit_with, integrals};
use crate::near;

#[test]
fn a_peltier_element_meets_its_data_sheet() {
    // 6 A, 15 V and 67 K at 300 K. With an insulated cold side it reaches just this difference.
    let sheet = "parameters
        [S, R, K] = electronics.data_sheets.peltier_element({6, 'A'}, {15, 'V'}, {67, 'K'}, {300, 'K'});
      end";
    let element = ("x", "electronics.transducers.peltier_element(S = S, R = R, K = K)");
    let cold = "foundation.thermal.elements.mass(mass = {1, 'g'}, sp_heat = {400, 'J/(kg*K)'}, T = {300, 'K'})";
    let mut run = bench(&circuit_with(
        sheet,
        &[element, ("i", "I 6"), ("cold", cold), ("warm", "T 300")],
        "i.n x.p; i.p x.n 0; x.C cold.M; x.H warm.B; warm.A 0",
    ));
    run.to(100.0);
    near(run.value("cold.T"), 233.0, 1e-6);
    near(run.value("x.v"), 15.0, 1e-6);
    // The first law, and nothing is made from nothing: S T_C i = R i^2/2 + K dT.
    let given = run.value("x.Q_h") - run.value("x.Q_c");
    near(given, 15.0 * 6.0, 1e-9);
    run.audit(&["i"]);
    // Without a difference it carries I_max V_max (T_h - dT_max/...) as the closed form says.
    let mut run = bench(&circuit_with(
        sheet,
        &[element, ("i", "I 3"), ("a", "T 290"), ("b", "T 300")],
        "i.n x.p; i.p x.n 0; x.C a.B; x.H b.B; a.A b.A 0",
    ));
    run.to(1.0);
    let (s, r) = (15.0 / 300.0, 15.0 * 233.0 / (6.0 * 300.0));
    let k = 15.0 * 6.0 * 233.0 / (2.0 * 300.0 * 67.0);
    near(run.value("x.Q_c"), s * 3.0 * 290.0 - r * 4.5 - k * 10.0, 1e-9);
    near(run.value("x.v"), s * 10.0 + r * 3.0, 1e-9);
    // As a generator it gives (S dT)^2/(4 R) to a load of the same resistance.
    let mut run = bench(&circuit(
        &[
            ("x", "electronics.transducers.peltier_element"),
            ("r", "R 2"),
            ("a", "T 300"),
            ("b", "T 400"),
        ],
        "x.p r.p; x.n r.n 0; x.C a.B; x.H b.B; a.A b.A 0",
    ));
    run.to(1.0);
    near(run.value("r.v") * run.value("r.i"), 25.0 / 8.0, 1e-9);
    // What it gives is missing in the heat.
    near(-run.value("x.Q_h") + run.value("x.Q_c"), 25.0 / 8.0, 1e-9);
}

#[test]
fn a_piezo_element_moves_pushes_and_senses() {
    let piezo = ("x", "electronics.transducers.piezo_element");
    let wall = "foundation.mechanical.translational.reference";
    // Free it grows by 10 um, held it pushes with 900 N, and against a spring of its own stiffness half of both is left.
    let free = "foundation.mechanical.translational.free_end";
    let spring = "foundation.mechanical.translational.spring(spr_rate = {90e6, 'N/m'})";
    let mut run = bench(&circuit(
        &[
            ("x", piezo.1),
            ("y", piezo.1),
            ("z", piezo.1),
            ("v", "V 150"),
            ("w", wall),
            ("f", free),
            ("s", spring),
            ("r", "R 1000"),
        ],
        "v.p r.p; r.n x.p y.p z.p; v.n x.n y.n z.n 0; x.R f.V; y.R w.V; z.R s.R; s.C w.V; x.C y.C z.C w.V",
    ));
    // 1.5 uF + twice the rest behind 1 kOhm need 5 ms; the leakage takes 150 V/33 MOhm.
    run.to(0.2);
    near(run.value("x.x"), 10e-6, 1e-4);
    near(run.value("y.f"), -900.0, 1e-4);
    near(run.value("z.x"), 5e-6, 1e-4);
    run.audit(&["v"]);
    // The charge of a free element is that of C_free: 1.5 uF*150 V.
    let mut run = bench(&circuit_with(
        &integrals(&[("q", "uA*s", "x.i")]),
        &[("x", piezo.1), ("v", "V 150"), ("w", wall), ("f", free), ("r", "R 1000")],
        "v.p r.p; r.n x.p; v.n x.n 0; x.R f.V; x.C w.V",
    ));
    run.to(0.05);
    near(run.value("q"), 1.5e-6 * 150.0, 1e-3);
    // As a sensor without a load, a force F gives F x_free/(V_most C_free) = 0.0444 V/N.
    let mut run = bench(&circuit(
        &[
            ("x", piezo.1),
            ("f", "foundation.mechanical.sources.constant_force(f0 = {10, 'N'})"),
            ("w", wall),
            ("r", "R 1e12"),
            ("m", "foundation.mechanical.translational.mass(mass = {1, 'g'})"),
            ("d", "foundation.mechanical.translational.damper(D = {600, 'N*s/m'})"),
        ],
        "x.p r.p; x.n r.n 0; f.R x.R m.M d.R; f.C x.C d.C w.V",
    ));
    run.to(0.01);
    near(run.value("x.p.v"), -10.0 * 10e-6 / (150.0 * 1.5e-6), 1e-4);
    run.audit(&["f"]);
}

#[test]
fn a_loudspeaker_has_the_impedance_of_its_data_sheet() {
    // R_e (1 + Q_ms/Q_es) at the resonance, and beside it the resonant circuit that the cone is for the coil.
    let ohms = |hertz: f64| {
        let w = 2.0 * PI * hertz;
        let mut run = bench(&circuit_with(
            &integrals(&[
                ("s", "mV*ms", &format!("x.v*sin({w}*time*{{1, '1/s'}})")),
                ("c", "mV*ms", &format!("x.v*cos({w}*time*{{1, '1/s'}})")),
            ]),
            &[
                ("x", "electronics.transducers.loudspeaker(L_e = {0.5, 'mH'})"),
                (
                    "i",
                    &format!(
                        "foundation.electrical.sources.ac_current(amp = {{0.01, 'A'}}, frequency = {{{hertz}, 'Hz'}})"
                    ),
                ),
            ],
            "i.n x.p; i.p x.n 0",
        ));
        run.to(0.5);
        let (s, c) = (run.value("s"), run.value("c"));
        run.to(0.5 + 10.0 / hertz);
        run.audit(&["i"]);
        f64::hypot(run.value("s") - s, run.value("c") - c) * hertz / 5.0 / 0.01
    };
    for hertz in [25.0, 50.0, 200.0, 2000.0] {
        // R_e + j w L_e + R_es/(1 + j Q_ms (f/f_s - f_s/f)) with R_es = R_e Q_ms/Q_es = 48 Ohm.
        let detuned = 4.0 * (hertz / 50.0 - 50.0 / hertz);
        let size = 48.0 / (1.0 + detuned * detuned);
        let imaginary = 2.0 * PI * hertz * 0.5e-3 - detuned * size;
        near(ohms(hertz), f64::hypot(6.0 + size, imaginary), 2e-3);
    }
}

#[test]
fn a_loudspeaker_makes_the_pressure_of_its_acceleration() {
    // Far above the resonance only the mass counts: p = rho S_d Bl i/(2 pi r M).
    let hertz = 1000.0;
    let mut run = bench(&circuit_with(
        &integrals(&[("e", "Pa^2*us", "x.p_s^2")]),
        &[
            ("x", "electronics.transducers.loudspeaker"),
            (
                "i",
                "foundation.electrical.sources.ac_current(amp = {1, 'A'}, frequency = {1000, 'Hz'})",
            ),
        ],
        "i.n x.p; i.p x.n 0",
    ));
    run.to(0.5);
    let before = run.value("e");
    run.to(0.51);
    let effective = f64::sqrt((run.value("e") - before) / 0.01);
    let force = f64::sqrt(2.0 * PI * 50.0 * 0.012 * 6.0 / 0.5);
    let expected = 1.2 * 0.013 * force / (2.0 * PI * 0.012) / f64::sqrt(2.0);
    // The spring takes (f_s/f)^2.
    near(effective, expected / (1.0 - f64::powi(50.0 / hertz, 2)), 1e-3);
}

#[test]
fn a_thermocouple_shows_the_voltages_of_its_standard() {
    // Type K of ITS-90 between the points of the table, in mV (NIST Monograph 175).
    for (celsius, millivolts) in [
        (-135.0, -4.5416),
        (25.0, 1.0),
        (250.0, 10.153),
        (450.0, 18.516),
        (650.0, 27.025),
        (1250.0, 50.644),
    ] {
        let mut run = bench(&circuit(
            &[
                ("x", "electronics.sensors.thermocouple"),
                ("r", "R 1e9"),
                ("h", &format!("T {}", celsius + 273.15)),
                ("c", "T 273.15"),
            ],
            "x.p r.p; x.n r.n 0; x.H h.B; x.C c.B; h.A c.A 0",
        ));
        run.to(60.0);
        let error = run.value("r.v") * 1e3 - millivolts;
        // 2 uV of the curve between the points, and 0.5 uV of the rounding on either side.
        assert!(error.abs() < 0.003, "{celsius} degC: {error} mV");
    }
    // It follows with 10 mJ/K over 5 mW/K = 2 s, and what it gives to a load is missing at the junction.
    let mut run = bench(&circuit(
        &[
            ("x", "electronics.sensors.thermocouple(T = {273.15, 'K'})"),
            ("r", "R 10"),
            ("h", "T 1273.15"),
            ("c", "T 273.15"),
        ],
        "x.p r.p; x.n r.n 0; x.H h.B; x.C c.B; h.A c.A 0",
    ));
    run.to(2.0);
    near(run.value("x.T"), 273.15 + 1000.0 * (1.0 - f64::exp(-1.0)), 1e-3);
    run.to(60.0);
    let watts = run.value("r.v") * run.value("r.i");
    near(run.value("x.Q") + run.value("x.Q_C"), watts, 1e-3);
    near(run.value("r.v"), 41.276e-3 / 2.0, 1e-3);
}

#[test]
fn a_load_cell_gives_its_sensitivity() {
    let parts = |newtons: f64| {
        circuit(
            &[
                ("x", "electronics.sensors.load_cell(zero = 1e-4)"),
                ("s", "V 5"),
                (
                    "f",
                    &format!(
                        "foundation.mechanical.sources.constant_force(f0 = {{{newtons}, 'N'}})"
                    ),
                ),
                ("w", "foundation.mechanical.translational.reference"),
                ("m", "foundation.mechanical.translational.mass(mass = {0.1, 'kg'})"),
                ("d", "foundation.mechanical.translational.damper(D = {300, 'N*s/m'})"),
                ("r", "R 1e9"),
            ],
            "s.p x.p; s.n x.n 0; x.a r.p; x.b r.n; f.R x.R m.M d.R; f.C x.C d.C w.V",
        )
    };
    for newtons in [50.0, -20.0] {
        let mut run = bench(&parts(newtons));
        run.to(0.5).is("r.v", 5.0 * (0.002 * newtons / 50.0 + 1e-4), 1e-7);
        // The sources of force and voltage give what the spring stores and the bridge turns into heat.
        let report = run.audit(&["s", "f"]);
        let x: f64 = 0.2e-3 * newtons / 50.0;
        let heat = report.account("x").unwrap().dissipated;
        assert!(heat > 25.0 / 1000.0 * 0.5 * 0.999, "{heat}");
        assert!((run.value("x.x") - x).abs() < 1e-9);
        account(&report, "x", 50.0 / 0.2e-3 * x * x / 2.0, heat);
    }
}
