//! Pneumatic parts: the law of ISO 6358 for each way, pressures of the regulator, and
//! the time in which an ejector empties a chamber.

use std::f64::consts::PI;

use crate::{ATM, BAR, Flows, bench, held, loose, near, root};

const RHO: f64 = 1.185;
const R: f64 = 287.117;
const ROOM: f64 = 293.15;

/// Mass flow after ISO 6358 at 20 degC, with C in l/(s*bar) and absolute pressures.
pub fn iso(c: f64, b: f64, from: f64, to: f64) -> f64 {
    let choked = c * 1e-8 * RHO * from;
    let r = to / from;
    if r <= b { choked } else { choked * (1.0 - ((r - b) / (1.0 - b)).powi(2)).max(0.0).sqrt() }
}

/// Compares the flow of each way with the law. Near equal pressures the parts blend it into
/// a straight line, which takes off up to a thousandth where the ratio is above 0.98.
#[track_caller]
fn ways(part: &str, ports: &str, wanted: &[(&str, f64)]) {
    let mut run = held("gas", &format!("pneumatics.{part}"), ports);
    run.to(0.2);
    let share = if ports.contains("5.9") || ports.contains("4.06") { 1e-3 } else { 1e-5 };
    for (way, flow) in wanted {
        let actual = run.value(&format!("x.{way}"));
        assert!((actual - flow).abs() <= share * flow.abs() + 1e-15, "{way}: {actual}, not {flow}");
    }
}

fn abs(bar: f64) -> f64 {
    ATM + bar * BAR
}

#[test]
fn a_throttle_follows_the_standard() {
    // From choked to nearly no flow
    for to in [0.0, 1.0, 3.0, 5.0, 5.9] {
        let flow = iso(1.0, 0.35, abs(6.0), abs(to));
        ways("throttle", &format!("A=6 B={to} s:1"), &[("mdot", flow)]);
        ways("throttle", &format!("A={to} B=6 s:0.4"), &[("mdot", -0.4 * flow)]);
    }
    ways("throttle", "A=6 B=0 s:0", &[("mdot", 0.0)]);
    // The nominal point of a valve as data sheets give it: 2.5 l/(s*bar) at 6 bar absolute
    // are 15 l/s of air in the reference state.
    let mut run = held("gas", "pneumatics.throttle(C = {2.5, 'l/(s*bar)'})", "A=4.98675 B=0 s:1");
    run.to(1e-3);
    near(run.value("x.mdot") / RHO, 15e-3, 1e-5);
}

#[test]
fn hot_air_flows_with_less_mass() {
    // In proportion to 1/sqrt(T), from whichever side it comes
    for (a, b) in [("hot", "cold"), ("cold", "hot")] {
        let mut run = bench(&format!(
            "components
               hot = GE.reservoir(p0 = {{6, 'bar'}}, T0 = {{400, 'K'}});
               cold = GE.reservoir(p0 = {{1, 'bar'}});
               x = F.pneumatics.throttle;
             end
             connections
               connect({a}.A, x.A); connect({b}.A, x.B);
             end"
        ));
        run.to(1e-3);
        near(run.value("x.mdot").abs(), 1e-8 * RHO * 6e5 * (ROOM / 400.0).sqrt(), 1e-5);
    }
}

#[test]
fn valves_join_their_ports() {
    let (c, b) = (2.5, 0.35);
    let leak = 1e-5;
    let way = |share: f64, from: f64, to: f64| {
        (leak + (1.0 - leak) * share) * iso(c, b, abs(from), abs(to))
    };
    let three = |pa: f64, ar: f64| [("pa.mdot", way(pa, 6.0, 4.0)), ("ar.mdot", way(ar, 4.0, 0.0))];
    ways("valve_3_2", "P=6 A=4 R=0 s:0", &three(0.0, 1.0));
    ways("valve_3_2", "P=6 A=4 R=0 s:1", &three(1.0, 0.0));
    ways("valve_3_2", "P=6 A=4 R=0 s:0.775", &three(0.5, 0.0));
    ways("valve_3_2(normally_open = true)", "P=6 A=4 R=0 s:0", &three(1.0, 0.0));
    ways("valve_3_2(normally_open = true)", "P=6 A=4 R=0 s:1", &three(0.0, 1.0));
    let five = |pa: f64, pb: f64| {
        [
            ("pa.mdot", way(pa, 6.0, 4.0)),
            ("br.mdot", way(pa, 3.0, 0.5)),
            ("pb.mdot", way(pb, 6.0, 3.0)),
            ("ar.mdot", way(pb, 4.0, 0.0)),
        ]
    };
    ways("valve_5_2", "P=6 A=4 B=3 RA=0 RB=0.5 s:0", &five(0.0, 1.0));
    ways("valve_5_2", "P=6 A=4 B=3 RA=0 RB=0.5 s:0.5", &five(0.0, 0.0));
    ways("valve_5_2", "P=6 A=4 B=3 RA=0 RB=0.5 s:1", &five(1.0, 0.0));
}

#[test]
fn check_valves_work_one_way() {
    let check = |from: f64, to: f64| iso(1.2, 0.3, abs(from), abs(to));
    let throttle = |share: f64, from: f64, to: f64| share * iso(0.4, 0.3, abs(from), abs(to));
    ways("check_valve", "A=6 B=4", &[("mdot", iso(1.0, 0.35, abs(6.0), abs(4.0)))]);
    ways("check_valve", "A=4 B=6", &[("mdot", 0.0)]);
    // Half open at 0.06 bar, in the middle between 0.02 and 0.1 bar
    ways("check_valve", "A=4.06 B=4", &[("mdot", 0.5 * iso(1.0, 0.35, abs(4.06), abs(4.0)))]);
    ways(
        "speed_controller",
        "A=6 B=4 s:0.5",
        &[("throttle.mdot", throttle(0.5, 6.0, 4.0)), ("check.mdot", 0.0)],
    );
    ways(
        "speed_controller",
        "A=4 B=6 s:0.5",
        &[("throttle.mdot", -throttle(0.5, 6.0, 4.0)), ("check.mdot", check(6.0, 4.0))],
    );
    // The quick exhaust feeds A, and empties it once P is lower.
    ways(
        "quick_exhaust",
        "P=6 A=4 R=0",
        &[("feed.mdot", iso(1.5, 0.3, abs(6.0), abs(4.0))), ("exhaust.mdot", 0.0)],
    );
    ways(
        "quick_exhaust",
        "P=3 A=4 R=0",
        &[("feed.mdot", 0.0), ("exhaust.mdot", iso(4.0, 0.3, abs(4.0), abs(0.0)))],
    );
    // Half open at 1.5 times 0.1 bar
    ways(
        "quick_exhaust",
        "P=3.85 A=4 R=0",
        &[("exhaust.mdot", 0.5 * iso(4.0, 0.3, abs(4.0), abs(0.0)))],
    );
}

/// A regulator that feeds a chamber, from which a throttle takes air.
fn regulated(joins: &str) -> String {
    format!(
        "components
           supply = GE.reservoir(p0 = {{9, 'bar'}});
           room = GE.reservoir;
           x = F.pneumatics.regulator;
           store = GE.constant_volume_chamber(volume = {{1, 'l'}}, p.value = {{6, 'bar'}});
           load = F.pneumatics.throttle(C = {{0.5, 'l/(s*bar)'}});
           walls = foundation.thermal.sources.constant_temperature;
         end
         connections
           connect(supply.A, x.P); connect(x.A, store.A); connect(room.A, x.R, load.B);
           connect(store.H, walls.B); connect(walls.A, *);
           {joins}
         end"
    )
}

#[test]
fn a_regulator_holds_its_pressure() {
    let mut run = Flows::new(&regulated("connect(load.A, store.A);"), &["store"]);
    run.to(3.0);
    // The way is closed 6 bar above the room and open 1 bar below that.
    let p = root(abs(5.0), abs(6.0), |p| {
        (abs(6.0) - p) / BAR * iso(5.0, 0.3, 9.0 * BAR, p) - iso(0.5, 0.35, p, ATM)
    });
    near(run.value("store.p"), p, 1e-5);
    // The walls of the chamber keep its air at 20 degC.
    run.closes(&["supply", "room", "walls"], 1e-6);

    // Air from outside goes through the relief, which opens 0.2 bar above the limit.
    let mut run = Flows::new(
        &regulated("connect(load.A, supply.A);")
            .replace("connect(room.A, x.R, load.B)", "connect(room.A, x.R); connect(load.B, x.A)")
            .replace("C = {0.5", "C = {0.03"),
        &["store"],
    );
    run.to(20.0);
    let p = root(abs(6.2), abs(7.2), |p| {
        (p - abs(6.2)) / BAR * iso(0.3, 0.3, p, ATM) - iso(0.03, 0.35, 9.0 * BAR, p)
    });
    near(run.value("store.p"), p, 1e-5);
}

#[test]
fn an_ejector_follows_its_data_sheet() {
    let part = "ejector";
    let nozzle = |p: f64| iso(0.15, 0.5, abs(p), ATM);
    let most = RHO * 0.5e-3;
    // The whole flow without a vacuum, half of it at half the vacuum, and none at 0.85 bar
    ways(part, "P=6 V=0 R=0", &[("nozzle.mdot", nozzle(6.0)), ("suction.mdot", most)]);
    ways(part, "P=6 V=-0.425 R=0", &[("suction.mdot", most / 2.0)]);
    ways(part, "P=6 V=-0.85 R=0", &[("suction.mdot", 0.0)]);
    // Without supply, V is joined with R.
    ways(part, "P=0 V=0.5 R=0", &[("suction.mdot", iso(0.5, 0.3, abs(0.5), ATM))]);
    // Between 1 and 4.5 bar, both in proportion
    let back = iso(0.5, 0.3, ATM, abs(-0.425));
    ways(part, "P=2.75 V=-0.425 R=0", &[("suction.mdot", most / 4.0 - back / 2.0)]);
}

#[test]
fn an_ejector_empties_a_chamber_in_time() {
    let mut run = Flows::new(
        "components
           supply = GE.reservoir(p0 = {7, 'bar'});
           room = GE.reservoir;
           x = F.pneumatics.ejector;
           cup = GE.constant_volume_chamber(volume = {2, 'l'});
           walls = foundation.thermal.sources.constant_temperature;
         end
         connections
           connect(supply.A, x.P); connect(room.A, x.R); connect(cup.A, x.V);
           connect(cup.H, walls.B); connect(walls.A, *);
         end",
        &["cup"],
    );
    // At constant temperature, V/(R T) dp/dt = -rho_0 q (p - p_least)/p_deepest.
    let constant = 2e-3 * 0.85 * BAR / (R * ROOM * RHO * 0.5e-3);
    for t in [1.0, 3.0, 9.0] {
        run.to(t);
        // The jet needs 5 ms to build up.
        let vacuum = 0.85 * (1.0 - (-(t - 5e-3) / constant).exp());
        near((ATM - run.value("cup.p")) / BAR, vacuum, 2e-3);
    }
    run.closes(&["supply", "room", "walls"], 1e-6);
}

#[test]
fn a_cylinder_keeps_account_of_the_energy_of_its_air() {
    let mut run = Flows::with(
        "components
           supply = GE.reservoir(p0 = {6, 'bar'});
           room = GE.reservoir;
           x = F.pneumatics.cylinder;
           walls = foundation.thermal.sources.constant_temperature;
           load = MT.mass(mass = {5, 'kg'});
         end
         connections
           connect(supply.A, x.A); connect(room.A, x.B);
           connect(x.H, walls.B); connect(walls.A, *);
           connect(x.R, load.M); connect(x.C, *);
         end",
        &["x.body.a", "x.body.b"],
        // At rest, tighter ones resolve speeds of a nanometre per second.
        loose(),
    );
    run.to(30.0);
    near(run.value("x.x"), 0.1, 1e-3);
    // In the end the air has the temperature of the walls and the pressures outside.
    near(run.value("x.body.a.p"), 6.0 * BAR, 1e-4);
    near(run.value("x.body.a.T"), ROOM, 1e-3);
    near(run.value("x.body.b.p"), ATM, 1e-4);
    let others = ["supply", "room", "walls", "load", "x.rub", "x.body.ends"];
    let report = run.closes(&[&others[..], &["x.body.a", "x.body.b"]].concat(), 1e-5);
    // The chambers miss the work that the air around does on the piston and the rod.
    let created = |chamber: &str| {
        let energy =
            report.accounts.iter().find(|a| a.component == chamber && a.quantity == "energy");
        energy.map(|a| a.stored - a.received).unwrap()
    };
    let x = run.value("x.x");
    near(created("x.body.a"), -ATM * PI * 0.04 * 0.04 / 4.0 * x, 1e-5);
    near(created("x.body.b"), ATM * PI * (0.04 * 0.04 - 0.016 * 0.016) / 4.0 * x, 1e-5);
}
