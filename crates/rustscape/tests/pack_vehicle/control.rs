//! Driver, brakes and currents.

use std::fmt::Write as _;

use rustscape::solver::Settings;

use crate::bench::Bench;
use crate::{PACKS, by_hand};

/// Runs a part with constant signals at its inputs.
fn alone(part: &str, inputs: &[(&str, &str)], time: f64) -> Bench {
    let (mut parts, mut wires) = (format!("part = vehicle.control.{part};\n"), String::new());
    for (name, value) in inputs {
        let _ = writeln!(parts, "for_{name} = foundation.signal.sources.constant(c = {value});");
        let _ = writeln!(wires, "connect(for_{name}.y, part.{name});");
    }
    let mut bench = Bench::new(PACKS, &format!("components\n{parts}end\nconnections\n{wires}end"));
    bench.to(time);
    bench
}

/// The least currents come from a search, once with and once without a limit of
/// the voltage, for both directions of the power.
#[test]
fn currents_are_the_smallest_that_give_the_torque() {
    for (torque, w, v_dc) in [
        (100.0, 100.0, 360.0),
        (-80.0, 300.0, 380.0),
        (200.0, 330.0, 360.0),
        (50.0, 800.0, 360.0),
        (-60.0, 760.0, 380.0),
        (2.0, 730.0, 360.0),
    ] {
        let inputs = [
            ("torque", format!("{{{torque}, 'N*m'}}")),
            ("w", format!("{{{w}, 'rad/s'}}")),
            ("v_dc", format!("{{{v_dc}, 'V'}}")),
        ];
        let inputs = inputs.each_ref().map(|(name, value)| (*name, value.as_str()));
        let mut bench = alone("current_reference", &inputs, 1.0);
        let i = by_hand::currents(torque, w, v_dc);
        let allowed = 1e-3 * i[0].hypot(i[1]);
        bench.is("part.i(1)", i[0], allowed).is("part.i(2)", i[1], allowed);
    }
}

/// 80 kW at 700 rad/s, and 220 N*m below 364 rad/s.
#[test]
fn torque_ends_at_the_limits_of_the_drive() {
    let inputs = [("torque", "{500, 'N*m'}"), ("w", "{700, 'rad/s'}"), ("v_dc", "{380, 'V'}")];
    let mut bench = alone("current_reference", &inputs, 1.0);
    bench.is("part.most", 80e3 / 700.0, 1e-3);
    let i = by_hand::currents(80e3 / 700.0, 700.0, 380.0);
    bench.is("part.i(1)", i[0], 0.5).is("part.i(2)", i[1], 0.5);
    let inputs = [("torque", "{-500, 'N*m'}"), ("w", "{200, 'rad/s'}"), ("v_dc", "{380, 'V'}")];
    let mut bench = alone("current_reference", &inputs, 1.0);
    let i = by_hand::currents(-220.0, 200.0, 380.0);
    bench.is("part.i(1)", i[0], 0.5).is("part.i(2)", i[1], 0.5);
}

/// The torque at the wheels is 0.31 m times the force. 5.76e-4 N*m/Pa turn the
/// rest into a pressure.
#[test]
fn brakes_do_what_the_machine_cannot() {
    for (options, force, w, torque, brakes) in [
        ("", 3000.0, 200.0, 930.0 / 9.0, 0.0),
        ("", -3000.0, 200.0, -930.0 / 9.0, 0.0),
        // 220 N*m are 1980 N*m at the wheels, of 3100 N*m.
        ("", -10_000.0, 200.0, -220.0, 1120.0),
        // 50 kW at 500 rad/s are 100 N*m.
        ("", -10_000.0, 500.0, -100.0, 2200.0),
        // Halfway between 25 and 75 rad/s.
        ("", -10_000.0, 50.0, -110.0, 2110.0),
        ("", -10_000.0, 10.0, 0.0, 3100.0),
        ("(share = 0)", -3000.0, 200.0, 0.0, 930.0),
    ] {
        let (force, w) = (format!("{{{force}, 'N'}}"), format!("{{{w}, 'rad/s'}}"));
        let part = format!("brake_blending{options}");
        let mut bench = alone(&part, &[("force", &force), ("w", &w)], 2.0);
        bench.is("part.torque", torque, 1e-6).is("part.p", brakes / 5.76e-4, 1e-2);
    }
}

/// A car on a slope of 5 degrees, whose driver wants to stand for 2 s.
fn uphill(speed: f64, slope: f64) -> Bench {
    let sections = format!(
        "components
            plan = foundation.signal.sources.step(after = {{{speed}, 'm/s'}}, t_step = {{2, 's'}});
            hill = foundation.signal.sources.constant(c = {{{slope}, 'deg'}});
            car = vehicle.cars.electric_car;
            coolant = foundation.thermal.sources.constant_temperature(T0 = {{298.15, 'K'}});
          end
          connections
            connect(plan.y, car.wanted);
            connect(hill.y, car.slope);
            connect(car.H, coolant.B);
            connect(coolant.A, *);
          end"
    );
    let settings =
        Settings { relative_tolerance: 1e-5, absolute_tolerance: 1e-8, ..Settings::default() };
    Bench::with(PACKS, &sections, settings, &[])
}

/// The tyres hold 1600 kg on the slope with a slip of F/(19 load), which is a speed
/// of 0.5 m/s times this. All axles brake, so the slip is about that of the whole car.
#[test]
fn the_driver_holds_the_car_and_starts_uphill() {
    let mut bench = uphill(10.0, 5.0);
    bench.to(1.9);
    let creep = 0.5 * f64::to_radians(5.0).tan() / 19.0;
    let v = bench.value("car.v");
    assert!(v < 0.0 && v > -1.5 * creep, "{v} m/s, expected about {}", -creep);
    bench.to(20.0).is("car.v", 10.0, 0.05);
    // The weight, the tyres and the air take 1368, 156 and 39 N at 10 m/s. The gears pass
    // on 96 %, and machine and inverter need a little more.
    let power = 10.0 * (1368.0 + 156.0 + 39.0) / 0.9604;
    let more = (bench.value("car.P") - 300.0) / power;
    assert!(more > 1.0 && more < 1.1, "{more}");
}

/// On 15 degrees, the weight pulls with 4062 N and thus more than the 3000 N of
/// `hold`. The driver has to press harder, or the car runs away. It then stands but for
/// the creep of its tyres, as above, and also starts again after that.
#[test]
fn the_driver_holds_the_car_on_a_steep_hill() {
    for slope in [15.0, -15.0] {
        let mut bench = uphill(0.0, slope);
        bench.to(20.0);
        let creep = 0.5 * f64::to_radians(15.0).tan() / 19.0;
        let v = bench.value("car.v") * -slope.signum();
        assert!(v > 0.0 && v < 1.5 * creep, "{v} m/s on {slope} degrees, expected about {creep}");
        let distance = bench.value("car.distance").abs();
        assert!(distance < 1.0, "the car rolled {distance} m on {slope} degrees");
        // 930 N*m for 3000 N, as in the test of the brakes.
        let force = bench.value("car.blending.p") * 5.76e-4 / 0.31;
        assert!(force > 4062.0 && force < 12_000.0, "the brakes hold with {force} N");
    }
    let mut bench = uphill(5.0, 15.0);
    bench.to(12.0).is("car.v", 5.0, 0.05);
}

/// At 20 m/s against a wind of 5 m/s, the drag is 0.39 N s^2/m^2 times 25 m/s squared.
/// From behind, 15 m/s are left.
#[test]
fn wind_from_the_front_adds_to_the_drag() {
    for (wind, relative) in [("5", 25.0), ("-5", 15.0)] {
        let sections = format!(
            "components
                plan = foundation.signal.sources.constant(c = {{20, 'm/s'}});
                storm = foundation.signal.sources.constant(c = {{{wind}, 'm/s'}});
                car = vehicle.cars.electric_car(v_start = {{20, 'm/s'}});
                coolant = foundation.thermal.sources.constant_temperature(T0 = {{298.15, 'K'}});
              end
              connections
                connect(plan.y, car.wanted);
                connect(storm.y, car.wind);
                connect(car.H, coolant.B);
                connect(coolant.A, *);
              end"
        );
        let mut bench = Bench::with(PACKS, &sections, Settings::default(), &[]);
        bench.to(30.0).is("car.v", 20.0, 1e-3);
        bench.is("car.body.air_drag", 0.39 * relative * relative, 0.05);
    }
}

/// The limits of the pedals and of the drive must not leave the driver with a
/// large integral part.
#[test]
fn a_large_step_hardly_overshoots() {
    let mut bench = uphill(20.0, 0.0);
    let mut highest: f64 = 0.0;
    for step in 1..=150 {
        highest = highest.max(bench.to(f64::from(step) * 0.1).value("car.v"));
    }
    assert!(highest < 22.0, "{highest} m/s");
    bench.is("car.v", 20.0, 0.2);
}
