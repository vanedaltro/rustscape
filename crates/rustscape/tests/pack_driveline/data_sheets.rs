//! Parameters from the numbers of data sheets, and parts that then have them.

use std::f64::consts::PI;
use std::fmt::Write as _;

use crate::bench::{Bench, try_compile};
use crate::near;

/// A bench that shows the results of a function in SI units. A result with
/// several elements is shown by its first and its last.
fn calling(function: &str, arguments: &str, units: &[&str]) -> String {
    let names: Vec<String> = (1..=units.len()).map(|k| format!("p{k}")).collect();
    let mut text = format!(
        "parameters\n[{}] = driveline.data_sheets.{function}({arguments});\nend\nvariables\n",
        names.join(", ")
    );
    for name in &names {
        let _ = writeln!(text, "first_{name} = 0;\nlast_{name} = 0;");
    }
    text += "end\ncomponents\ni = inertia;\nend\nequations\n";
    for (name, unit) in names.iter().zip(units) {
        let _ = writeln!(text, "first_{name} == value({name}(1), '{unit}');");
        let _ = writeln!(text, "last_{name} == value({name}(end), '{unit}');");
    }
    text + "end"
}

#[track_caller]
fn gives(function: &str, arguments: &str, wanted: &[(&str, f64, f64)]) {
    let units: Vec<&str> = wanted.iter().map(|(unit, ..)| *unit).collect();
    let mut bench = Bench::new("driveline", &calling(function, arguments, &units));
    bench.to(1e-3);
    for (k, (_, first, last)) in wanted.iter().enumerate() {
        near(bench.value(&format!("first_p{}", k + 1)), *first, 1e-9);
        near(bench.value(&format!("last_p{}", k + 1)), *last, 1e-9);
    }
}

#[track_caller]
fn refuses(function: &str, units: &[&str], cases: &[(&str, &str)]) {
    for (arguments, message) in cases {
        match try_compile("driveline", &calling(function, arguments, units)) {
            Ok(_) => panic!("`{function}({arguments})` was accepted"),
            Err(errors) => assert!(errors.contains(message), "{errors}"),
        }
    }
}

#[test]
fn a_worm_gear_comes_back_from_its_efficiencies() {
    let (a, p) = (15_f64.to_radians(), 20_f64.to_radians().cos());
    let share = |f: f64| (p - f * a.tan()) / (p + f / a.tan());
    let arguments = |running: f64, starting: f64| {
        format!("{{15, 'deg'}}, {{20, 'deg'}}, {running}, {starting}")
    };
    gives("worm_gear", &arguments(share(0.04), share(0.1)), &[("1", 0.04, 0.04), ("1", 0.1, 0.1)]);
    refuses(
        "worm_gear",
        &["1", "1"],
        &[
            (&arguments(0.6, 0.7), "efficiency and starting_efficiency contradict each other"),
            (&arguments(1.2, 0.7), "efficiency must be"),
            ("{0, 'deg'}, {20, 'deg'}, 0.6, 0.5", "lead_angle must be"),
        ],
    );
}

#[test]
fn a_screw_comes_back_from_its_efficiencies() {
    // A ball screw of 20 mm with 5 mm lead and friction 0.005.
    let (l, d, f) = (5e-3, 20e-3, 0.005);
    let forward = l / (PI * d) * (PI * d - f * l) / (l + PI * f * d);
    let backward = PI * d / l * (l - PI * f * d) / (PI * d + f * l);
    let arguments = |forward: f64, backward: f64| {
        format!("{{5, 'mm/rev'}}, {{20, 'mm'}}, {{0, 'deg'}}, {forward}, {backward}")
    };
    gives("screw", &arguments(forward, backward), &[("1", f, f)]);
    // A screw with an efficiency of 30 % locks itself; it cannot be driven with 60 %.
    let locking = "{4, 'mm/rev'}, {18, 'mm'}, {15, 'deg'}, 0.3, 0";
    assert!(try_compile("driveline", &calling("screw", locking, &["1"])).is_ok());
    refuses(
        "screw",
        &["1"],
        &[
            (&arguments(0.3, 0.6), "efficiency and back_efficiency contradict each other"),
            (&arguments(0.0, 0.0), "efficiency must be"),
            ("{0, 'mm/rev'}, {20, 'mm'}, {0, 'deg'}, 0.9, 0.9", "lead and diameter must be"),
        ],
    );
}

#[test]
fn a_harmonic_drive_comes_back_from_two_points() {
    let units = ["N*m/rad", "N*m/rad^3"];
    let torque = |x: f64| 1.6e4 * x + 9e8 * x.powi(3);
    let arguments = |t_1: f64, x_1: f64, t_2: f64, x_2: f64| {
        format!("{{{t_1}, 'N*m'}}, {{{x_1}, 'rad'}}, {{{t_2}, 'N*m'}}, {{{x_2}, 'rad'}}")
    };
    gives(
        "harmonic_drive",
        &arguments(torque(9e-4), 9e-4, torque(2.2e-3), 2.2e-3),
        &[(units[0], 1.6e4, 1.6e4), (units[1], 9e8, 9e8)],
    );
    refuses(
        "harmonic_drive",
        &units,
        &[
            (&arguments(10.0, 1e-3, 15.0, 2e-3), "a drive becomes stiffer under load"),
            (&arguments(1.0, 1e-3, 100.0, 1.1e-3), "no stiffness would be left"),
            (&arguments(10.0, 1e-3, 9.0, 2e-3), "t_2 and twist_2 must be greater"),
            (&arguments(-1.0, 1e-3, 9.0, 2e-3), "must be greater than 0"),
        ],
    );
}

#[test]
fn a_centrifugal_clutch_has_the_torque_of_its_data_sheet() {
    let shoes = "3, {30, 'mm'}, {40, 'mm'}, 0.3";
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "parameters
                m = driveline.data_sheets.centrifugal_clutch({{8, 'N*m'}}, {{4000, 'rpm'}}, {{2000, 'rpm'}}, {shoes});
             end
             components
                drive = constant_angular_velocity(w0 = {{4000, 'rpm'}});
                clutch = driveline.clutches.centrifugal_clutch(shoes = 3, mass = m, engage = {{2000, 'rpm'}});
             end
             connections
                connect(drive.R, clutch.R); connect(clutch.C, drive.C, *);
             end"
        ),
    );
    bench.to(0.1).is("clutch.t", 8.0, 1e-9);
    refuses(
        "centrifugal_clutch",
        &["kg"],
        &[
            (
                &format!("{{8, 'N*m'}}, {{1500, 'rpm'}}, {{2000, 'rpm'}}, {shoes}"),
                "w_rated and w_engage contradict each other",
            ),
            (
                &format!("{{0, 'N*m'}}, {{4000, 'rpm'}}, {{2000, 'rpm'}}, {shoes}"),
                "must be greater than 0",
            ),
        ],
    );
}

#[test]
fn a_coupling_loses_the_share_of_its_data_sheet() {
    // A slow swing at the frequency for which the damping was found: what a cycle turns into
    // heat is 0.8 of the largest energy of the spring.
    let mut bench = Bench::new(
        "driveline",
        "parameters
            c = driveline.data_sheets.flexible_coupling({3000, 'N*m/rad'}, 0.8, 7.85, {100, 'rad/s'});
         end
         components
            wave = foundation.signal.sources.sine(amp = {1, 'rad/s'}, frequency = {50/pi, 'Hz'});
            swing = angular_velocity;
            coupling = driveline.couplings.flexible_coupling(damping = c);
         end
         connections
            connect(wave.y, swing.S); connect(swing.R, coupling.R); connect(swing.C, coupling.C, *);
         end",
    );
    // The angle runs from 0 to 2/100 rad and back; its swing has the amplitude 0.01 rad.
    bench.to(2.0 * PI / 100.0);
    let heat = bench.audit(&["swing"]).account("coupling").unwrap().dissipated;
    near(heat, 0.8 * 3000.0 * 1e-4 / 2.0, 1e-5);
    let arguments = |share: f64, factor: f64| {
        format!("{{3000, 'N*m/rad'}}, {share}, {factor}, {{100, 'rad/s'}}")
    };
    refuses(
        "flexible_coupling",
        &["N*m*s/rad"],
        &[
            (&arguments(0.8, 4.0), "relative_damping and resonance_factor contradict each other"),
            (&arguments(0.0, 4.0), "must be greater than 0"),
        ],
    );
}

#[test]
fn a_torque_converter_has_the_k_factor_of_its_data_sheet() {
    let curves = "[0, 0.5, 0.9], {[2000, 2100, 3000], 'rpm'}/sqrt({100, 'N*m'}), [2.1, 1.5, 1]";
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "parameters
                [s, c, r] = driveline.data_sheets.torque_converter({curves});
             end
             components
                pump = constant_angular_velocity(w0 = {{2100, 'rpm'}});
                converter = driveline.couplings.torque_converter(speed_ratios = s, capacity = c, torque_ratio = r);
                turbine = constant_angular_velocity(w0 = {{1050, 'rpm'}});
             end
             connections
                connect(pump.R, converter.S); connect(converter.O, turbine.R);
                connect(pump.C, turbine.C, *);
             end"
        ),
    );
    // At half the speed, 2100 rpm belong to 100 N*m.
    bench.to(0.1).is("converter.t_S", 100.0, 1e-9).is("converter.t_O", -150.0, 1e-9);
    refuses(
        "torque_converter",
        &["1"],
        &[
            (&curves.replace("1.5", "2.1"), "ratios and torque_ratios contradict each other"),
            // 2 at half the speed is just possible, but not together with the points beside it.
            (&curves.replace("1.5", "2"), "at the points or between them"),
            (&curves.replace("0.9]", "1]"), "end below 1"),
            (&curves.replace("[0, 0.5", "[0.1, 0.5"), "begin with 0"),
            (&curves.replace("2100", "-2100"), "K must be greater than 0"),
            (&curves.replace(", 1]", "]"), "the same number of points"),
        ],
    );
}

#[test]
fn a_propeller_has_the_thrust_and_power_of_its_test() {
    let test = |thrust: f64, power: f64| {
        format!(
            "{{{thrust}, 'N'}}, {{{power}, 'W'}}, {{6000, 'rpm'}}, {{254, 'mm'}}, {{1.225, 'kg/m^3'}}, [1, 0.6, 0], [2, 1.5, 0.5]"
        )
    };
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "parameters
                [a, b] = driveline.data_sheets.propeller({});
             end
             components
                calm = foundation.signal.sources.constant(c = {{0, 'm/s'}});
                shaft = constant_angular_velocity(w0 = {{6000, 'rpm'}});
                blade = driveline.loads.propeller(advance = [0, 0.4, 0.8], C_T = a, C_P = b);
             end
             connections
                connect(calm.y, blade.wind); connect(shaft.R, blade.A); connect(shaft.C, *);
                connect(blade.P, *);
             end",
            test(6.0, 65.0)
        ),
    );
    bench.to(0.1).is("blade.F", 6.0, 1e-9).is("blade.wake", 65.0, 1e-8);
    // An ideal disk of 254 mm needs 41.7 W for 6 N.
    let ideal = 6_f64.powf(1.5) / f64::sqrt(2.0 * 1.225 * PI * 0.127 * 0.127);
    refuses(
        "propeller",
        &["1", "1"],
        &[
            (&test(6.0, 0.999 * ideal), "thrust, power and diameter contradict each other"),
            (&test(-1.0, 65.0), "must be greater than 0"),
            (&test(6.0, 65.0).replace("[1,", "[0,"), "C_T_shape and C_P_shape must begin"),
        ],
    );
    assert!(
        try_compile("driveline", &calling("propeller", &test(6.0, 1.001 * ideal), &["1"])).is_ok()
    );
}

/// Parameters from a function, and a bench that uses them.
fn using(parameters: &str, rest: &str) -> Bench {
    Bench::new("driveline", &format!("parameters\n{parameters};\nend\n{rest}"))
}

#[test]
fn a_simulated_worm_gear_has_the_efficiencies_of_its_data_sheet() {
    // A gear of 40 to 1 that keeps 70 % while it runs and 52 % when it starts.
    let gear = "[f, s] = driveline.data_sheets.worm_gear({8, 'deg'}, {20, 'deg'}, 0.7, 0.52)";
    let part =
        "driveline.gears.worm_gear(lead_angle = {8, 'deg'}, friction = f, static_friction = s)";
    let mut run = using(
        gear,
        &format!(
            "components
               drive = constant_angular_velocity(w0 = {{150, 'rad/s'}});
               gear = {part};
               load = constant_torque(t0 = {{-60, 'N*m'}});
             end
             connections
               connect(drive.R, gear.S); connect(gear.O, load.R); connect(drive.C, load.C, *);
             end"
        ),
    );
    run.to(0.1);
    near(60.0 * run.value("gear.O.w") / (run.value("gear.t_S") * 150.0), 0.7, 1e-9);
    // At rest, 60 N*m/40 have to be only 52 % of the torque of the worm.
    let needed = 60.0 / 40.0 / 0.52;
    for (share, starts) in [(0.999, false), (1.001, true)] {
        let mut run = using(
            gear,
            &format!(
                "components
                   push = constant_torque(t0 = {{{}, 'N*m'}});
                   rotor = inertia(inertia = {{0.001, 'kg*m^2'}});
                   gear = {part};
                   load = constant_torque(t0 = {{-60, 'N*m'}});
                 end
                 connections
                   connect(push.R, rotor.I); connect(rotor.J, gear.S); connect(gear.O, load.R);
                   connect(push.C, load.C, *);
                 end",
                share * needed
            ),
        );
        run.to(0.1);
        assert_eq!(run.value("gear.w") > 1.0, starts, "{share}: {}", run.value("gear.w"));
    }
}

#[test]
fn a_simulated_screw_has_the_efficiencies_of_its_data_sheet() {
    // A ball screw of 20 mm with 5 mm lead: 90 % forward, and backward 2 - 1/0.9 = 88.9 % for
    // small angles. The data sheet says 88 %.
    let power = |speed: f64| {
        let mut run = using(
            "f = driveline.data_sheets.screw({5, 'mm/rev'}, {20, 'mm'}, {0, 'deg'}, 0.9, 0.88)",
            &format!(
                "components
                   drive = constant_angular_velocity(w0 = {{{speed}, 'rad/s'}});
                   screw = driveline.gears.ball_screw(lead = {{5, 'mm/rev'}}, diameter = {{20, 'mm'}}, friction = f, static_friction = f);
                   load = constant_force(f0 = {{-5000, 'N'}});
                 end
                 connections
                   connect(drive.R, screw.S); connect(screw.P, load.R); connect(drive.C, *); connect(load.C, *);
                 end"
            ),
        );
        run.to(0.1);
        (run.value("screw.t") * speed, 5000.0 * run.value("screw.v"))
    };
    let (given, arrives) = power(50.0);
    near(arrives / given, 0.9, 1e-9);
    let (back, load) = power(-50.0);
    near(back / load, 0.88, 0.02);
}

#[test]
fn a_simulated_harmonic_drive_twists_as_its_data_sheet_says() {
    // 1.3e4 N*m/rad up to 14 N*m, and 1.9e4 N*m/rad from there to 48 N*m.
    let points = [(14.0, 14.0 / 1.3e4), (48.0, 14.0 / 1.3e4 + 34.0 / 1.9e4)];
    for (torque, twist) in points {
        let mut run = using(
            &format!(
                "[k, more] = driveline.data_sheets.harmonic_drive({{14, 'N*m'}}, {{{}, 'rad'}}, {{48, 'N*m'}}, {{{}, 'rad'}})",
                points[0].1, points[1].1
            ),
            &format!(
                "components
                   motor = constant_angular_velocity(w0 = {{0, 'rad/s'}});
                   drive = driveline.gears.harmonic_drive(stiffness = k, stiffening = more);
                   load = constant_torque(t0 = {{{torque}, 'N*m'}});
                   angle = foundation.mechanical.sensors.rotational_motion;
                 end
                 connections
                   connect(motor.R, drive.S); connect(drive.O, load.R, angle.R);
                   connect(motor.C, load.C, angle.C, *);
                 end"
            ),
        );
        run.to(1.0);
        near(run.value("angle.A"), twist, 1e-6);
    }
}
