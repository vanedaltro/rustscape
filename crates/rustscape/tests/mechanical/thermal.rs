//! Heat: cooling curves and a balance of heat. A heat flow is itself a power,
//! so energy meters leave these parts out.

use std::sync::Arc;

use crate::bench::{Bench, text};

const USED: &[&str] = &["foundation.thermal.elements.*", "foundation.thermal.sources.*"];

/// Runs a circuit until a time and returns the heat in joules that each of
/// the named flows carried.
#[track_caller]
fn heats(bench: &mut Bench, flows: &[&str], until: f64) -> Vec<f64> {
    let model = bench.run.model();
    let place = |name: &&str| {
        let mut all = 0..model.symbol_count();
        all.find(|k| model.name(model.symbol_at(*k)) == **name).unwrap()
    };
    let places: Vec<usize> = flows.iter().map(place).collect();
    let tally = move |samples: &[rustscape::solver::Sample<'_>], totals: &mut [f64]| {
        for sample in samples {
            for (place, total) in places.iter().zip(totals.iter_mut()) {
                *total += sample.weight * sample.values[*place];
            }
        }
    };
    bench.run.set_tally(flows.len(), Arc::new(tally));
    bench.to(until);
    bench.run.totals().to_vec()
}

#[track_caller]
fn close(actual: f64, expected: f64, tolerance: f64) {
    assert!((actual - expected).abs() <= tolerance, "{actual} instead of {expected}");
}

/// A body of 1 kJ/K that cools from 400 K to 300 K through one path.
fn cooling(path: &str) -> Bench {
    Bench::new(
        USED,
        &format!(
            "components
                body = mass(mass = {{2, 'kg'}}, sp_heat = {{500, 'J/(kg*K)'}}, T.value = {{400, 'K'}});
                path = {path};
                room = constant_temperature(T0 = {{300, 'K'}});
                zero = reference;
              end
              connections
                connect(body.M, path.A);
                connect(path.B, room.B);
                connect(room.A, zero.H);
              end"
        ),
    )
}

#[test]
fn bodies_cool_down_exponentially() {
    // The conductance of every path is 2 W/K, so the time constant is 500 s.
    let paths = [
        "conduction(area = {0.1, 'm^2'}, thickness = {0.02, 'm'}, th_cond = {0.4, 'W/(m*K)'})",
        "convection(area = {0.1, 'm^2'}, heat_tr_coeff = {20, 'W/(m^2*K)'})",
        "resistance(resistance = {0.5, 'K/W'})",
    ];
    for path in paths {
        let mut bench = cooling(path);
        let flows = ["path.Q", "body.Q", "room.Q"];
        let heat = heats(&mut bench, &flows, 700.0);
        let left = 100.0 * f64::exp(-700.0 / 500.0);
        bench.is("body.T", 300.0 + left, 1e-5).is("path.T", left, 1e-5).is(
            "path.Q",
            2.0 * left,
            1e-5,
        );
        // What the body gave away reached the room.
        let given = 1e3 * (100.0 - left);
        close(heat[0], given, 1e-3);
        close(heat[1], -given, 1e-3);
        close(heat[2], -given, 1e-3);
    }
}

#[test]
fn radiation_cools_with_the_fourth_power() {
    // Against surroundings at absolute zero, T^-3 grows in proportion to time.
    let mut bench = Bench::new(
        USED,
        "components
            body = mass(mass = {2, 'kg'}, sp_heat = {500, 'J/(kg*K)'}, T.value = {1000, 'K'});
            shine = radiation(area = {0.5, 'm^2'}, rad_tr_coeff = {5e-8, 'W/(m^2*K^4)'});
            space = reference;
          end
          connections
            connect(body.M, shine.A);
            connect(shine.B, space.H);
          end",
    );
    let heat = heats(&mut bench, &["shine.Q", "body.Q"], 300.0);
    let rate = 3.0 * 0.5 * 5e-8 / 1e3;
    let end = (1e-9 + rate * 300.0_f64).powf(-1.0 / 3.0);
    bench.is("body.T", end, 1e-4);
    close(heat[0], 1e3 * (1000.0 - end), 0.1);
    close(heat[0] + heat[1], 0.0, 1e-6);

    // Between two temperatures it vanishes when they are equal.
    let mut bench = cooling("radiation(area = {1, 'm^2'}, rad_tr_coeff = {5e-8, 'W/(m^2*K^4)'})");
    bench.to(0.0).is("path.Q", 5e-8 * (400.0_f64.powi(4) - 300.0_f64.powi(4)), 1e-6);
    bench.to(1e4).is("body.T", 300.0, 1e-3);
}

#[test]
fn a_contact_conducts_better_under_pressure() {
    let mut bench = Bench::new(
        USED,
        "inputs
            pressure = {0, 'Pa'};
          end
          components
            hot = constant_temperature(T0 = {350, 'K'});
            joint = contact(area = {0.01, 'm^2'}, pressure = {[0, 1, 3], 'MPa'},
              conductance = {[200, 1000, 2000], 'W/(m^2*K)'});
            cold = constant_temperature(T0 = {300, 'K'});
            zero = reference;
          end
          connections
            connect(pressure, joint.P);
            connect(hot.B, joint.A);
            connect(cold.B, joint.B);
            connect(hot.A, cold.A, zero.H);
          end",
    );
    // 0.01 m^2 times 50 K, between points of the table and beyond its end.
    for (time, pressure, conductance) in [(1.0, 0.0, 200.0), (2.0, 2e6, 1500.0), (3.0, 9e6, 2000.0)]
    {
        bench.run.set_input("pressure", pressure).unwrap();
        bench.to(time).is("joint.Q", 0.5 * conductance, 1e-6);
    }
}

#[test]
fn sources_and_sensors_of_heat() {
    let mut bench = Bench::new(
        USED,
        "inputs
            power = {0, 'W'};
            wanted = {300, 'K'};
          end
          components
            body = mass(mass = {1, 'kg'}, sp_heat = {1000, 'J/(kg*K)'}, T.value = {290, 'K'});
            heater = heat_flow;
            steady = constant_heat_flow(Q0 = {100, 'W'});
            meter = foundation.thermal.sensors.heat_flow;
            shown = foundation.thermal.sensors.temperature;
            closed = perfect_insulator;
            bath = temperature;
            wall = resistance(resistance = {2, 'K/W'});
            zero = reference;
          end
          connections
            connect(power, heater.S);
            connect(wanted, bath.S);
            connect(heater.B, steady.B, meter.A);
            connect(meter.B, body.M, shown.A, closed.H);
            connect(bath.B, wall.A);
            connect(bath.A, heater.A, steady.A, shown.B, wall.B, zero.H);
          end",
    );
    bench.run.set_input_ramp("power", 0.0, 4.0).unwrap();
    bench.run.set_input_ramp("wanted", 300.0, 1.0).unwrap();
    let flows = ["heater.Q", "steady.Q", "body.Q", "closed.Q", "shown.Q"];
    let heat = heats(&mut bench, &flows, 10.0);
    // 100 W for 10 s, and 4 W/s.
    for (heat, expected) in heat.iter().zip([200.0, 1000.0, 1200.0, 0.0, 0.0]) {
        close(*heat, expected, 1e-6);
    }
    bench.is("shown.S", 291.2, 1e-8).is("meter.H", 140.0, 1e-9).is("wall.Q", 155.0, 1e-9);
}

/// A rod in ten pieces between two temperatures, as a check of the domain: the
/// heat that enters a junction leaves it.
#[test]
fn heat_is_conserved_along_a_rod() {
    let mut bench = Bench::new(
        USED,
        "components
            hot = constant_temperature(T0 = {400, 'K'});
            cold = constant_temperature(T0 = {300, 'K'});
            zero = reference;
          end
          for k = 1:9
            components
              piece(k) = mass(mass = {0.01, 'kg'}, sp_heat = {400, 'J/(kg*K)'}, T.value = {300, 'K'});
            end
          end
          for k = 1:10
            components
              gap(k) = conduction(area = {1e-4, 'm^2'}, thickness = {1, 'cm'}, th_cond = {200, 'W/(m*K)'});
            end
          end
          for k = 1:9
            connections
              connect(gap(k).B, piece(k).M, gap(k+1).A);
            end
          end
          connections
            connect(hot.B, gap(1).A);
            connect(gap(10).B, cold.B);
            connect(hot.A, cold.A, zero.H);
          end",
    );
    let heat = heats(&mut bench, &["hot.Q", "cold.Q"], 5.0);
    let stored: f64 = (1..=9).map(|k| 4.0 * (bench.value(&format!("piece({k}).T")) - 300.0)).sum();
    assert!(stored > 100.0);
    close(heat[0] + heat[1], stored, 1e-5);
    // In the end the temperature falls evenly, and 20 W pass.
    bench.to(500.0).is("piece(3).T", 370.0, 1e-6).is("cold.Q", -20.0, 1e-6);
}

#[test]
fn nothing_is_colder_than_absolute_zero() {
    let sections = |start: &str, path: &str| {
        format!(
            "components
                body = mass(mass = {{1, 'kg'}}, sp_heat = {{1, 'J/(kg*K)'}}, T.value = {{{start}, 'K'}});
                path = {path};
                zero = reference;
              end
              connections
                connect(path.B, body.M);
                connect(path.A, zero.H);
              end"
        )
    };
    let cooler = "constant_heat_flow(Q0 = {-100, 'W'})";
    let mut bench = Bench::new(USED, &sections("300", cooler));
    bench.to(2.0).is("body.T", 100.0, 1e-9);
    let message = text(&bench.run.advance(4.0).unwrap_err());
    assert!(message.contains("T must be 0 K or greater"), "{message}");
    let mut bench = Bench::new(USED, &sections("-5", "radiation"));
    let message = text(&bench.run.advance(1.0).unwrap_err());
    assert!(message.contains("at A and B must be 0 K or greater"), "{message}");
}
