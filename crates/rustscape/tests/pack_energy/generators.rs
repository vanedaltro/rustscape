//! The generator set and its controls.

use std::f64::consts::PI;

use crate::{amplitudes, bench, near};

const FULL: f64 = 1500.0 * PI / 30.0;

/// An engine with a flywheel and a constant load, whose speed the governor holds.
fn held(droop: f64, load: f64) -> (f64, f64) {
    let mut run = bench(&format!(
        "components
           engine = driveline.engines.engine;
           control = energy.generators.governor(droop = {droop});
           shaft = foundation.mechanical.rotational.inertia(inertia = {{0.7, 'kg*m^2'}}, w.value = {{1500, 'rpm'}});
           load = MS.constant_torque(t0 = {{{load}, 'N*m'}});
           motion = foundation.mechanical.sensors.rotational_motion;
         end
         connections
           connect(engine.R, shaft.I, motion.R, load.C); connect(engine.C, motion.C, load.R, *);
           connect(motion.W, control.w); connect(control.throttle, engine.throttle);
         end"
    ));
    run.to(60.0);
    (run.value("shaft.w"), run.value("control.throttle"))
}

#[test]
fn a_governor_holds_the_speed_or_lets_it_fall_with_the_load() {
    // At 1500 rpm the map gives 34 N*m at a quarter and 80 N*m at a half of the throttle.
    let (w, throttle) = held(0.0, 57.0);
    near(w, FULL, 1e-6);
    near(throttle, 0.375, 1e-6);
    let (w, throttle) = held(0.05, 57.0);
    near(w, FULL * (1.0 - 0.05 * throttle), 1e-6);
    assert!(throttle > 0.3 && throttle < 0.45, "{throttle}");
}

#[test]
fn a_voltage_control_holds_the_voltage() {
    // A generator as a lag of half a second whose voltage falls by 60 V with a load. The control
    // has to raise the field to (400 + 60)/400 of what the voltage needs without load.
    let mut run = bench(
        "components
           control = energy.generators.voltage_control;
           machine = foundation.signal.continuous.transfer_function(num = 10, den = [0.5, 1]);
           drop = SS.step(before = 0, after = -60, t_step = {1, 's'});
           sum = foundation.signal.arithmetic.add;
           gain = foundation.signal.arithmetic.gain(K = {1, 'V'});
           less = foundation.signal.arithmetic.gain(K = {1, '1/V'});
         end
         connections
           connect(control.v_field, less.u); connect(less.y, machine.u); connect(machine.y, sum.u1); connect(drop.y, sum.u2);
           connect(sum.y, gain.u); connect(gain.y, control.V);
         end",
    );
    run.to(10.0);
    run.is("control.V", 400.0, 1e-4).is("control.v_field", 46.0, 1e-4);
}

#[test]
fn a_set_holds_speed_and_voltage_and_uses_fuel_for_its_losses() {
    let mut run = amplitudes(
        "components
           set = energy.generators.generator_set;
           active = SS.step(before = {5, 'kW'}, after = {10, 'kW'}, t_step = {1, 's'});
           reactive = SS.constant(c = {3, 'kvar'});
           load = energy.converters.variable_load;
         end
         connections
           connect(active.y, load.P); connect(reactive.y, load.Q); connect(set.a, load.a); connect(set.n, *);
         end",
        &["set.machine.theta"],
        1e-6,
    );
    let mut lowest = f64::MAX;
    for step in 1..=200 {
        run.advance(0.1 * f64::from(step)).unwrap();
        if step > 10 {
            lowest = lowest.min(run.value("set.speed").unwrap());
        }
    }
    let value = |name: &str| run.value(name).unwrap_or_else(|| panic!("no `{name}`"));
    near(value("set.speed"), FULL, 1e-5);
    assert!(lowest > 0.92 * FULL && lowest < 0.98 * FULL, "{lowest}");
    near(value("set.meter.V"), 400.0, 1e-5);
    near(value("set.P"), 10_000.0, 1e-5);
    // The resistance of the stator is 0.03 V^2/S.
    let amperes = 10_000.0_f64.hypot(3000.0) / (3.0_f64.sqrt() * 400.0);
    let copper = 3.0 * amperes * amperes * 0.03 * 400.0 * 400.0 / 15_000.0;
    let torque = (10_000.0 + copper) / FULL;
    near(value("set.engine.t"), torque, 1e-4);
    near(value("set.governor.throttle"), 0.25 + 0.25 * (torque - 34.0) / 46.0, 1e-4);
    // Willans: friction and pumping cost 18 N*m, and 38 % of the fuel of 42.5 MJ/kg becomes work.
    near(value("set.fuel_flow"), (torque + 18.0) * FULL / (0.38 * 42.5e6), 1e-4);
}

#[test]
fn a_set_runs_without_a_load() {
    // Without a load from the beginning, one that vanishes suddenly, and one that arrives
    for (before, after) in [(0.0, 0.0), (1000.0, 0.0), (0.0, 5000.0)] {
        let mut run = amplitudes(
            &format!(
                "components
                   set = energy.generators.generator_set;
                   active = SS.step(before = {{{before}, 'W'}}, after = {{{after}, 'W'}}, t_step = {{0.2, 's'}});
                   reactive = SS.constant(c = {{0, 'var'}});
                   load = energy.converters.variable_load;
                 end
                 connections
                   connect(active.y, load.P); connect(reactive.y, load.Q); connect(set.a, load.a); connect(set.n, *);
                 end"
            ),
            &["set.machine.theta"],
            1e-6,
        );
        for step in 1..=100 {
            run.advance(0.1 * f64::from(step))
                .unwrap_or_else(|errors| panic!("{}", crate::bench::text(&errors)));
            if before == after {
                // The set begins with the field that it needs without a load.
                near(run.value("set.meter.V").unwrap(), 400.0, 1e-2);
            }
        }
        near(run.value("set.meter.V").unwrap(), 400.0, 1e-4);
        near(run.value("set.speed").unwrap(), FULL, 1e-4);
        assert!((run.value("set.P").unwrap() - after).abs() < 0.1);
    }
}
