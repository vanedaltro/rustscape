//! Valves: flow coefficients, characteristics, boiling, measured positions, mixing, balancing,
//! control by temperature, and safety valves.

use crate::{FIXED, bench, closes, disc, near, quick, warnings};

/// Mass flow of a part from a reservoir with `p` in Pa to one with 1 bar, in fixed water.
fn flow(part: &str, s: Option<f64>, p: f64) -> f64 {
    let signal = s.map_or(String::new(), |s| format!("s = SS.constant(c = {s});"));
    let mut run = bench(
        &format!(
            "{FIXED} x = {part}; {signal} r1 = TL.reservoir(p0 = {{{p}, 'Pa'}}); r2 = TL.reservoir(p0 = {{1e5, 'Pa'}});"
        ),
        &format!("w.A r1.A x.A; x.B r2.A; {}", if s.is_some() { "s.y x.s" } else { "" }),
    );
    run.to(1.0);
    closes(&mut run, &[]);
    run.value("x.mdot")
}

#[test]
fn a_valve_lets_its_coefficient_pass_at_one_bar() {
    let valve = "piping.valves.control_valve(Kvs = 2.5)";
    near(flow(valve, Some(1.0), 2e5), 2500.0 / 3600.0, 1e-4);
    // Four times the pressure difference gives twice the flow, and backwards it is the same.
    near(flow(valve, Some(1.0), 5e5), 2.0 * 2500.0 / 3600.0, 1e-4);
    near(flow(valve, Some(1.0), 0.5e5), -(0.5_f64).sqrt() * 2500.0 / 3600.0, 1e-4);
    // Closed, a ten-thousandth passes.
    near(flow(valve, Some(0.0), 2e5), 0.25 / 3600.0, 1e-3);
}

#[test]
fn valves_open_along_their_characteristics() {
    let share = |kind: &str, s: f64| {
        let valve = format!(
            "piping.valves.control_valve(kind = piping.valves.characteristic.{kind}, leak = 1e-9)"
        );
        flow(&valve, Some(s), 2e5) / (2500.0 / 3600.0)
    };
    for s in [0.1, 0.5, 0.8] {
        near(share("linear", s), 0.02 + 0.98 * s, 1e-4);
        near(share("quick_opening", s), (4e-4 + (1.0 - 4e-4) * s).sqrt(), 1e-4);
    }
    // Equal steps change the flow by equal shares: ln(share) grows evenly.
    let [a, b, c] = [0.2, 0.5, 0.8].map(|s| share("equal_percentage", s));
    near(b / a, c / b, 1e-4);
    near(b, (0.02_f64).sqrt(), 1e-4);
    near(share("points", 0.5), 0.3, 1e-4);
    near(share("points", 0.625), 0.475, 1e-4);
}

#[test]
fn water_that_boils_in_a_valve_flows_no_faster() {
    let hot = |p_2: f64| {
        let mut run = quick(
            &format!("x = piping.valves.control_valve(Kvs = 10); s = SS.constant(c = 1);
                r1 = TL.reservoir(p0 = {{4, 'bar'}}, T0 = {{80, 'degC'}}); r2 = TL.reservoir(p0 = {{{p_2}, 'bar'}}, T0 = {{80, 'degC'}});"),
            "r1.A x.A; x.B r2.A; s.y x.s",
        );
        run.to(1.0);
        (run.value("x.mdot"), warnings(&run))
    };
    let (before, quiet) = hot(3.0);
    assert!(quiet.is_empty(), "{quiet}");
    near(before, 10.0 / 3600.0 * (971.8e3_f64).sqrt(), 1e-3);
    let ((first, warned), (second, _)) = (hot(0.9), hot(0.5));
    assert!(warned.contains("boils in the valve"), "{warned}");
    near(second, first, 1e-3);
    // Steam tables: 47.41 kPa and 971.8 kg/m^3 at 80 degC. IEC 60534-2-1 with F_L = 0.9.
    let factor = 0.96 - 0.28 * (0.4741 / 220.64_f64).sqrt();
    let most = 10.0 / 3600.0 * 0.9 * ((4.0 - factor * 0.4741) * 971.8e3).sqrt();
    near(first, most, 2e-3);
}

#[test]
fn shut_off_valves_agree_with_the_measurements_of_weisbach() {
    let cases = [
        ("gate", 0.5, 2.06),
        ("gate", 0.75, 0.26),
        ("ball", 0.5, 31.2),
        ("ball", 60.0 / 90.0, 5.47),
        ("butterfly", 0.5, 18.7),
        ("butterfly", 1.0, 0.0),
    ];
    for (kind, s, more) in cases {
        let valve = format!(
            "piping.valves.shut_off_valve(kind = piping.valves.shut_off_kind.{kind}, leak = 1e-9)"
        );
        let speed = (2.0 * 5e4 / 1000.0 / (0.1_f64 + more)).sqrt();
        near(flow(&valve, Some(s), 1.5e5), 1000.0 * disc(0.025) * speed, 1e-4);
    }
}

#[test]
fn a_mixing_valve_divides_the_flow_and_mixes_the_heat() {
    let mut run = bench(
        &format!("{FIXED} x = piping.valves.mixing_valve; s = SS.constant(c = 0.25); q = TLS.constant_mass_flow(mdot0 = {{0.5, 'kg/s'}});
            r1 = TL.reservoir(T0 = {{350, 'K'}}, p0 = {{3e5, 'Pa'}}); r2 = TL.reservoir(T0 = {{300, 'K'}}, p0 = {{3e5, 'Pa'}}); r3 = TL.reservoir;
            t = foundation.thermal_liquid.sensors.temperature;"),
        "w.A r1.A x.A; r2.A x.B; x.AB q.A t.A; q.B r3.A; s.y x.s",
    );
    run.to(1.0);
    let way = |s: f64| 1e-3 + (1.0 - 1e-3) * (0.02 + 0.98 * s);
    let part = way(0.25) / (way(0.25) + way(0.75));
    near(run.value("x.from_A.mdot"), 0.5 * part, 1e-4);
    // Heat by conduction through the valve is some thousandths of a kelvin.
    run.is("t.S", 300.0 + 50.0 * part, 0.01);
    closes(&mut run, &["q"]);
}

#[test]
fn a_balancing_valve_follows_its_table() {
    near(
        flow("piping.valves.balancing_valve(turns = 1.5, leak = 1e-9)", None, 1.2e5),
        1300.0 / 3600.0 * 0.2_f64.sqrt(),
        1e-4,
    );
}

#[test]
fn a_flow_limiter_keeps_its_flow() {
    let valve = "piping.valves.flow_limiter";
    let set = 300.0 / 3600.0;
    near(flow(valve, None, 1.5e5), set * (1.0 + 0.03 * 0.5), 1e-5);
    near(flow(valve, None, 3.0e5), set * (1.0 + 0.03 * 2.0), 1e-5);
    // Not enough pressure: it is a valve with Kvs, also backwards.
    near(flow(valve, None, 1.02e5), 1500.0 / 3600.0 * 0.02_f64.sqrt(), 1e-4);
    near(flow(valve, None, 0.5e5), -1500.0 / 3600.0 * 0.5_f64.sqrt(), 1e-4);
}

#[test]
fn a_thermostatic_valve_opens_as_the_room_cools() {
    let room = |celsius: f64, time: f64| {
        let mut run = bench(
            &format!("{FIXED} x = piping.valves.thermostatic_valve(leak = 1e-9, T_start = {{22, 'degC'}}); air = TS.constant_temperature(T0 = {{{celsius}, 'degC'}}); z = TE.reference;
                r1 = TL.reservoir(p0 = {{1.1e5, 'Pa'}}); r2 = TL.reservoir(p0 = {{1e5, 'Pa'}});"),
            "w.A r1.A x.A; x.B r2.A; air.B x.S; air.A z.H",
        );
        run.to(time);
        run.value("x.mdot") * 3.6 / 0.1_f64.sqrt()
    };
    // The definition of its coefficient: 2 K below the temperature at which it closes
    near(room(20.0, 1e5), 0.5, 1e-3);
    near(room(21.0, 1e5), 0.25, 1e-3);
    near(room(10.0, 1e5), 0.9, 1e-3);
    assert!(room(23.0, 1e5) < 1e-5);
    // After one time constant of 20 min
    near(room(20.0, 1200.0), 0.5 * (1.0 - (-1.0_f64).exp()), 1e-3);
}

#[test]
fn a_safety_valve_opens_at_its_pressure_and_closes_below_it() {
    // Water is pumped into an expansion vessel, whose pressure follows from the water in it.
    let parts = "x = piping.valves.safety_valve(p_set = {3, 'bar'}); q = TLS.constant_mass_flow(mdot0 = {0.02, 'kg/s'}); r1 = TL.reservoir; r2 = TL.reservoir;
        v = piping.storage.expansion_vessel(p_max = {5, 'bar'}, diameter = {80, 'mm'});";
    let mut run = quick(parts, "r1.A q.A; q.B v.A x.A; x.B r2.A");
    let mut highest: f64 = 0.0;
    for step in 1..=3000 {
        run.to(f64::from(step));
        highest = highest.max(run.value("v.bag.p"));
        if step == 100 {
            assert!(run.value("x.lift") < 1e-9 && run.value("x.count") == 0.0);
        }
    }
    near(highest, 101_325.0 + 3e5, 5e-3);
    let count = run.value("x.count");
    // From 3 to 2.4 bar the vessel gives a volume that the pump brings back.
    let rest = 1e5 + 101_325.0;
    let given = 25.0 * (rest / (2.4e5 + 101_325.0) - rest / (3e5 + 101_325.0));
    let first = 25.0 * (rest / 2.5e5 - rest / (3e5 + 101_325.0));
    // About 1.1 kg/s flow out while it is open.
    let expected = 1.0 + (3000.0 - first / 0.02) / (given / 0.02 + given / 1.1);
    assert!((count - expected).abs() < 2.0, "{count} instead of {expected}");
    assert!(warnings(&run).is_empty(), "{}", warnings(&run));
    // The gas in the vessel gives back its work while the valve is open.
    closes(&mut run, &["q", "v.bag"]);
}

#[test]
fn a_closed_valve_does_not_warn_of_boiling() {
    // Water of 95 degC at 4 bar would boil at the seat, but only an open valve lets it pass.
    let hot = |p_set: f64| {
        let mut run = quick(
            &format!(
                "x = piping.valves.safety_valve(p_set = {{{p_set}, 'bar'}}); r1 = TL.reservoir(p0 = {{4, 'bar'}}, T0 = {{95, 'degC'}}); r2 = TL.reservoir(T0 = {{95, 'degC'}});"
            ),
            "r1.A x.A; x.B r2.A",
        );
        run.to(2.0);
        warnings(&run)
    };
    assert!(hot(5.0).is_empty(), "{}", hot(5.0));
    assert!(hot(2.0).contains("boils in the valve"));
}

#[test]
fn a_mixing_valve_starts_where_it_stands() {
    let mut run = quick(
        "x = piping.valves.mixing_valve(t_stroke = {10, 's'}, start = 0.4); s = SS.constant(c = 0.4); r1 = TL.reservoir; r2 = TL.reservoir;",
        "r1.A x.A x.B; x.AB r2.A; s.y x.s",
    );
    run.to(1.0).is("x.from_A.position", 0.4, 1e-6).is("x.from_B.position", 0.6, 1e-6);
}

#[test]
fn an_open_safety_valve_lets_its_rated_flow_pass() {
    let mut run = bench(
        &format!(
            "{FIXED} x = piping.valves.safety_valve; r1 = TL.reservoir(p0 = {{5e5, 'Pa'}}); r2 = TL.reservoir(p0 = {{1e5, 'Pa'}});"
        ),
        "w.A r1.A x.A; x.B r2.A",
    );
    run.to(5.0).is("x.lift", 1.0, 1e-6);
    // K_dr times an ideal nozzle
    near(run.value("x.seat.mdot"), 0.4 * disc(0.012) * (2.0 * 1000.0 * 4e5_f64).sqrt(), 1e-4);
}
