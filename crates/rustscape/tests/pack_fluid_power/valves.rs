//! Hydraulic valves: the flow through each way, and the pressures at which they work.

use crate::bench::fails_to_start;
use crate::oil::{density, opening, work};
use crate::{ATM, BAR, Flows, PACK, bench, full, held, near, root};

const AREA: f64 = 30e-6;

/// Compares the flow of each way with a share of the full opening, which leaks a
/// ten-thousandth, and the lost power with the work that the oil could have done.
#[track_caller]
fn ways(valve: &str, position: f64, ports: &str, wanted: &[(&str, f64)]) {
    let run = &mut held("liquid", &format!("valves.{valve}"), &format!("{ports} s:{position}"));
    run.to(1e-3);
    let pressure = |port: char| {
        let port = format!("{}=", port.to_ascii_uppercase());
        let bar = ports.split_whitespace().find_map(|p| p.strip_prefix(&port)).unwrap();
        ATM + bar.parse::<f64>().unwrap() * BAR
    };
    let mut lost = 0.0;
    for (way, share) in wanted {
        let ends: Vec<char> = way.chars().collect();
        let (from, to) = (pressure(ends[0]), pressure(ends[1]));
        let flow = (1e-4 + (1.0 - 1e-4) * share) * opening(AREA, from, to);
        near(run.value(&format!("x.{way}.mdot")), flow, 1e-9);
        lost += flow * work(to, from);
    }
    near(run.value("x.heat"), lost, 1e-8);
}

#[test]
fn a_spool_joins_its_ports() {
    let ports = "P=100 A=60 B=40 T=0";
    let all = |pa: f64, pb: f64, at: f64, bt: f64, pt: f64| {
        [("pa", pa), ("pb", pb), ("at", at), ("bt", bt), ("pt", pt)]
    };
    for (middle, rest) in [
        ("closed", all(0.0, 0.0, 0.0, 0.0, 0.0)),
        ("open", all(1.0, 1.0, 1.0, 1.0, 0.0)),
        ("tandem", all(0.0, 0.0, 0.0, 0.0, 1.0)),
        ("float", all(0.0, 0.0, 1.0, 1.0, 0.0)),
        ("regenerative", all(1.0, 1.0, 0.0, 0.0, 0.0)),
    ] {
        let valve = format!("valve_4_3(middle = fluid_power.valves.centre.{middle})");
        ways(&valve, 0.0, ports, &rest);
        ways(&valve, 1.0, ports, &all(1.0, 0.0, 0.0, 1.0, 0.0));
        ways(&valve, -1.5, ports, &all(0.0, 1.0, 1.0, 0.0, 0.0));
        // The first tenth of the way is overlap.
        ways(&valve, 0.55, ports, &all(0.5, 0.0, 0.0, 0.5, 0.0));
        ways(&valve, 0.1, ports, &all(0.0, 0.0, 0.0, 0.0, 0.0));
        let half: Vec<(&str, f64)> = rest.iter().map(|(way, share)| (*way, share / 2.0)).collect();
        ways(&valve, 0.05, ports, &half);
    }
    // Without overlap, but 0.2 of the stroke open in the middle.
    let under = "valve_4_3(overlap = -0.2)";
    ways(under, 0.0, ports, &all(0.2 / 1.2, 0.2 / 1.2, 0.2 / 1.2, 0.2 / 1.2, 0.0));
    ways(under, 0.4, ports, &all(0.5, 0.0, 0.0, 0.5, 0.0));

    let four = |pa: f64, pb: f64| [("pa", pa), ("pb", pb), ("at", pb), ("bt", pa)];
    ways("valve_4_2", 0.0, ports, &four(0.0, 1.0));
    ways("valve_4_2", 0.5, ports, &four(0.0, 0.0));
    ways("valve_4_2", 0.775, ports, &four(0.5, 0.0));
    ways("valve_4_2", 1.0, ports, &four(1.0, 0.0));
    let ports = "P=100 A=60 T=0";
    ways("valve_3_2", 0.0, ports, &[("pa", 0.0), ("at", 1.0)]);
    ways("valve_3_2", 1.0, ports, &[("pa", 1.0), ("at", 0.0)]);
    ways("valve_3_2(normally_open = true)", 0.0, ports, &[("pa", 1.0), ("at", 0.0)]);
    ways("valve_3_2(normally_open = true)", 1.0, ports, &[("pa", 0.0), ("at", 1.0)]);
}

/// The flow through a part with two ports.
#[track_caller]
fn through(part: &str, ports: &str) -> f64 {
    let mut run = held("liquid", &format!("valves.{part}"), ports);
    run.to(0.2);
    run.value("x.mdot")
}

#[test]
fn valves_with_two_ports_open_and_are_tight() {
    let full = opening(AREA, ATM + 50.0 * BAR, ATM);
    for (part, ports, share) in [
        ("valve_2_2", "A=50 B=0 s:0", 0.0),
        ("valve_2_2", "A=0 B=50 s:0.55", -0.5),
        ("valve_2_2(normally_open = true)", "A=50 B=0 s:0", 1.0),
        ("valve_2_2(normally_open = true)", "A=50 B=0 s:1", 0.0),
        ("valve_2_2(leak = 0.01)", "A=50 B=0 s:0", 0.01),
        ("throttle", "A=50 B=0 s:0.25", 0.25),
        ("throttle", "A=0 B=50 s:0.25", -0.25),
        ("check_valve", "A=50 B=0", 1.0),
        ("check_valve", "A=0 B=50", 0.0),
        // Half way between 0.5 and 99.5 bar
        ("check_valve(dp_open = {99.5, 'bar'})", "A=50 B=0", 0.5),
    ] {
        let flow = through(part, ports);
        assert!((flow - share * full).abs() <= 1e-9 * full, "{part}: {flow}");
    }
}

/// A chamber into which a fixed volume flow goes, and a valve that lets it out.
fn fed(valve: &str, joins: &str, flow: f64) -> String {
    format!(
        "components
           oil = F.liquids.oil;
           tank = I.reservoir;
           source = IS.constant_mass_flow(mdot0 = {{{flow}, 'kg/s'}});
           line = I.constant_volume_chamber(volume = {{0.2, 'l'}});
           x = F.valves.{valve};
         end
         connections
           connect(oil.A, tank.A, source.A);
           connect(source.B, line.A);
           {joins}
         end"
    )
}

#[test]
fn a_relief_valve_limits_the_pressure() {
    let mut run = Flows::new(
        &fed("relief_valve", "connect(line.A, x.A); connect(x.B, tank.A);", 0.5),
        &["line"],
    );
    run.to(1.0);
    // 200 to 220 bar open it completely.
    let p = root(ATM + 200.0 * BAR, ATM + 220.0 * BAR, |p| {
        (p - ATM - 200.0 * BAR) / (20.0 * BAR) * opening(AREA, p, ATM) - 0.5
    });
    near(run.value("line.p"), p, 1e-7);
    near(run.value("x.heat"), 0.5 * work(ATM, p), 1e-7);
    run.closes(&["tank"], 1e-7);
}

#[test]
fn a_reducing_valve_holds_the_pressure_behind_it() {
    // Oil leaves the chamber at A through a throttle of 5 mm^2.
    let circuit = |flow: f64| {
        format!(
            "components
               oil = F.liquids.oil;
               tank = I.reservoir;
               supply = I.reservoir(p0 = {{{}, 'Pa'}});
               x = F.valves.reducing_valve;
               line = I.constant_volume_chamber(volume = {{0.2, 'l'}});
               load = F.valves.throttle(area = {{5, 'mm^2'}});
               push = IS.constant_mass_flow(mdot0 = {{{flow}, 'kg/s'}});
             end
             connections
               connect(oil.A, tank.A, x.T, load.B, push.A);
               connect(supply.A, x.P);
               connect(x.A, line.A, load.A, push.B);
             end",
            ATM + 150.0 * BAR
        )
    };
    let mut run = Flows::new(&circuit(0.0), &["line"]);
    run.to(1.0);
    let supply = ATM + 150.0 * BAR;
    let p = root(ATM + 55.0 * BAR, ATM + 60.0 * BAR, |p| {
        let share = (ATM + 60.0 * BAR - p) / (5.0 * BAR);
        share * opening(AREA, supply, p) - opening(5e-6, p, ATM)
    });
    near(run.value("line.p"), p, 1e-7);
    assert!(run.value("x.relief.mdot").abs() < 1e-12);
    run.closes(&["tank", "supply"], 1e-7);
    // Pushed from outside, it relieves the chamber from 63 bar on.
    let mut run = Flows::new(&circuit(1.0), &["line"]);
    run.to(1.0);
    let p = root(ATM + 63.0 * BAR, ATM + 68.0 * BAR, |p| {
        let share = (p - ATM - 63.0 * BAR) / (5.0 * BAR);
        share * opening(AREA, p, ATM) + opening(5e-6, p, ATM) - 1.0
    });
    near(run.value("line.p"), p, 1e-7);
    assert!(run.value("x.supply.mdot").abs() < 1e-12);
}

#[test]
fn a_sequence_valve_looks_only_at_its_inlet() {
    for (inlet, behind, share) in
        [(79.0, 0.0, 0.0), (84.0, 0.0, 0.5), (84.0, 60.0, 0.5), (90.0, 85.0, 1.0)]
    {
        let mut run = held("liquid", "valves.sequence_valve", &format!("A={inlet} B={behind} Y=0"));
        run.to(0.2);
        let flow = share * opening(AREA, ATM + inlet * BAR, ATM + behind * BAR);
        run.is("x.main.mdot", flow, 1e-9).is("x.back.mdot", 0.0, 1e-12);
    }
    let mut run = held("liquid", "valves.sequence_valve", "A=0 B=10 Y=0");
    run.to(0.2).is("x.main.mdot", 0.0, 1e-12);
    near(run.value("x.back.mdot"), opening(AREA, ATM + 10.0 * BAR, ATM), 1e-9);
}

#[test]
fn a_counterbalance_valve_needs_its_pilot() {
    // The load makes 150 bar, less than the 200 bar of the spring; each bar of the pilot
    // counts three times, and each bar behind the valve four times against it.
    for (behind, pilot, share) in [
        (0.0, 0.0, 0.0),
        (0.0, 16.0, 0.0),
        (0.0, 26.0 + 2.0 / 3.0, 0.5),
        (0.0, 40.0, 1.0),
        (5.0, 33.0 + 1.0 / 3.0, 0.5),
    ] {
        let mut run =
            held("liquid", "valves.counterbalance_valve", &format!("A=150 B={behind} X={pilot}"));
        run.to(0.3);
        let flow = share * opening(AREA, ATM + 150.0 * BAR, ATM + behind * BAR);
        run.is("x.main.mdot", flow, 1e-8).is("x.free.mdot", 0.0, 1e-12);
    }
    let mut run = held("liquid", "valves.counterbalance_valve", "A=0 B=10 X=0");
    run.to(0.2);
    near(run.value("x.free.mdot"), opening(AREA, ATM + 10.0 * BAR, ATM), 1e-9);
}

#[test]
fn a_pilot_opens_a_check_valve() {
    // 60 bar hold the poppet. It begins to move at (60 + 1)/3 bar of pilot pressure and is
    // open at (60 + 5)/3 bar.
    for (pilot, share) in
        [(0.0, 0.0), (61.0 / 3.0 - 0.01, 0.0), (21.0, 0.5), (65.0 / 3.0 + 0.01, 1.0)]
    {
        let mut run = held("liquid", "valves.pilot_check_valve", &format!("A=0 B=60 X={pilot}"));
        run.to(0.2);
        let flow = -share * opening(AREA, ATM + 60.0 * BAR, ATM);
        run.is("x.main.mdot", flow, 1e-8);
    }
    let mut run = held("liquid", "valves.pilot_check_valve", "A=10 B=0 X=0");
    run.to(0.2);
    near(run.value("x.main.mdot"), opening(AREA, ATM + 10.0 * BAR, ATM), 1e-9);
}

/// The scenario of the specification: a load on a cylinder stays where it is until the
/// pilot opens the valve.
#[test]
fn a_loaded_cylinder_does_not_sink_before_the_pilot_opens() {
    let mut run = bench(
        "components
           oil = F.liquids.oil;
           tank = I.reservoir;
           push = SS.step(before = {0, 'bar'}, after = {100, 'bar'}, t_step = {100, 's'});
           pilot = IS.pressure;
           x = F.valves.pilot_check_valve;
           brake = F.valves.throttle(area = {2, 'mm^2'});
           cylinder = F.cylinders.cylinder(x_start = {0.2, 'm'}, p_A_start = {51, 'bar'});
           load = MT.weighted_mass(mass = {1000, 'kg'}, x.value = {0.2, 'm'});
         end
         connections
           connect(oil.A, tank.A, brake.B, pilot.A, cylinder.B);
           connect(push.y, pilot.S);
           connect(pilot.B, x.X);
           connect(brake.A, x.A);
           connect(x.B, cylinder.A);
           connect(cylinder.R, load.M); connect(cylinder.C, *);
         end",
    );
    let settled = run.to(10.0).value("load.x");
    run.to(100.0).is("load.x", settled, 1e-9).is("x.main.mdot", 0.0, 1e-12);
    // The pilot also works against the 50 bar that the brake then holds behind the valve.
    // The load sinks as fast as the brake lets the oil out. The pressure at A holds the
    // weight less the friction, which is 100 N and 200 N*s/m.
    run.to(100.5);
    let area = std::f64::consts::PI * 0.05_f64.powi(2) / 4.0;
    let v = root(0.0, 0.5, |v| {
        let p = ATM + (9810.0 - 100.0 - 200.0 * v) / area;
        opening(2e-6, p, ATM) - density(p) * area * v
    });
    // The port and the open check valve take a little of the pressure away.
    near(-run.value("load.v"), v, 0.01);
}

#[test]
fn a_flow_control_valve_keeps_the_flow() {
    // Two openings in a row; the second one closes from 8 to 9 bar at the first.
    let flow = |inlet: f64| {
        let inlet = ATM + inlet * BAR;
        let middle = root(ATM, inlet, |p| {
            let share = 1.0 - (((inlet - p) / BAR - 8.0).clamp(0.0, 1.0));
            opening(15e-6, inlet, p) - (1e-4 + (1.0 - 1e-4) * share) * opening(40e-6, p, ATM)
        });
        opening(15e-6, inlet, middle)
    };
    let mut held_flow = Vec::new();
    for inlet in [3.0, 15.0, 50.0, 200.0] {
        let mut run = held("liquid", "valves.flow_control_valve", &format!("A={inlet} B=0 s:1"));
        run.to(0.2);
        near(run.value("x.edge.mdot"), flow(inlet), 1e-7);
        held_flow.push(run.value("x.edge.mdot"));
    }
    // From 15 bar to 200 bar, the flow stays within the 6 % that 8 to 9 bar allow, while
    // a throttle would let 3.7 times as much through.
    assert!(held_flow[3] / held_flow[1] < (9.0_f64 / 8.0).sqrt(), "{held_flow:?}");
    let mut closed = held("liquid", "valves.flow_control_valve", "A=50 B=0 s:0");
    closed.to(0.1).is("x.edge.mdot", 0.0, 1e-12);
}

#[test]
fn a_throttle_with_a_check_valve_throttles_one_way() {
    let mut run = held("liquid", "valves.throttle_check_valve", "A=50 B=0 s:0.5");
    run.to(0.01).is("x.check.mdot", 0.0, 1e-12);
    near(run.value("x.throttle.mdot"), 0.5 * opening(5e-6, ATM + 50.0 * BAR, ATM), 1e-9);
    let mut run = held("liquid", "valves.throttle_check_valve", "A=0 B=50 s:0.5");
    run.to(0.01);
    near(run.value("x.check.mdot"), opening(AREA, ATM + 50.0 * BAR, ATM), 1e-9);
}

/// Nothing stores liquid between two valves that are shut, so its pressure is
/// open. The message says where.
#[test]
fn liquid_that_is_shut_in_without_a_volume_is_named() {
    let message = fails_to_start(
        PACK,
        &full(
            "components
               oil = F.liquids.oil;
               a = I.reservoir(p0 = {2, 'MPa'});
               b = I.reservoir(p0 = {1, 'MPa'});
               first = F.valves.throttle;
               second = F.valves.throttle;
               shut = SS.constant(c = 0);
             end
             connections
               connect(shut.y, first.s, second.s); connect(oil.A, a.A, first.A);
               connect(first.B, second.A); connect(second.B, b.A);
             end",
        ),
    );
    assert!(message.contains("do not determine all of"), "{message}");
    assert!(message.contains("equations of `first`, `second` only repeat"), "{message}");
    assert!(message.contains("first.dp") && message.contains("restriction.scape"), "{message}");
}
