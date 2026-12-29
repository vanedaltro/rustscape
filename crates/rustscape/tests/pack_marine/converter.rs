//! The converter that makes a generator follow a wanted force.

use crate::{audit, fine, near, run, value};

/// A generator that is driven with a steady speed, and a wanted force.
fn steady(force: &str, line: &str, converter: &str) -> String {
    format!(
        "components
           hand = MS.constant_velocity(v0 = {{0.5, 'm/s'}}); want = SS.constant(c = {force});
           x = M.generators.linear_generator(travel = {{50, 'm'}});
           y = M.converters.force_converter({converter}); line = ES.dc_voltage(v0 = {line});
         end
         connections
           connect(hand.R, x.R); connect(hand.C, x.C, *); connect(want.y, y.F);
           connect(x.p, y.p); connect(x.n, y.n, y.N, line.n, *); connect(y.P, line.p);
         end"
    )
}

#[test]
fn the_generator_gets_the_force_and_the_line_the_rest() {
    // Braking, and pushing with power from the line.
    for (force, i) in [("{300, 'kN'}", 150.0), ("{-300, 'kN'}", -150.0)] {
        let own = run(&steady(force, "{2000, 'V'}", ""), &fine(1.0));
        let voltage = 1000.0 - 0.1 * i;
        let heat = 200.0 + 2.0 * 150.0 + 5e-3 * 150.0 * 150.0;
        near(value(&own, "y.i"), i, 1e-6);
        near(value(&own, "x.absorbed"), f64::midpoint(2000.0 * i, 2000.0 * 1000.0 / 300.0), 1e-6);
        near(value(&own, "y.delivered"), voltage * i - heat, 1e-6);
        near(value(&own, "y.heat"), heat, 1e-6);
        near(value(&own, "line.i"), (voltage * i - heat) / 2000.0, 1e-6);
        audit(&own, if i > 0.0 { &["hand"] } else { &["line"] });
        assert!(own.warnings().is_empty(), "{:?}", own.warnings());
    }
}

/// With a rotary generator, the numbers count for the angle, as the component says.
#[test]
fn a_rotary_generator_gets_a_torque() {
    let own = run(
        "components
           hand = MS.constant_angular_velocity(w0 = {0.2, 'rad/s'}); want = SS.constant(c = {300, 'kN'});
           x = M.generators.rotary_generator(R_iron = {1e9, 'Ohm'});
           y = M.converters.force_converter(K = {5000, 'N/A'}); line = ES.dc_voltage(v0 = {2000, 'V'});
         end
         connections
           connect(hand.R, x.R); connect(hand.C, x.C, *); connect(want.y, y.F);
           connect(x.p, y.p); connect(x.n, y.n, y.N, line.n, *); connect(y.P, line.p);
         end",
        &fine(1.0),
    );
    near(value(&own, "y.i"), 60.0, 1e-6);
    near(value(&own, "x.absorbed"), 300e3 * 0.2, 1e-6);
    audit(&own, &["hand"]);
}

#[test]
fn the_current_has_a_limit_and_the_line_a_voltage() {
    let own = run(&steady("{900, 'kN'}", "{2000, 'V'}", "i_max = {200, 'A'}"), &fine(1.0));
    near(value(&own, "y.i"), 200.0, 1e-6);
    let own = run(&steady("{100, 'kN'}", "{500, 'V'}", ""), &fine(1.0));
    let warnings = own.warnings();
    assert!(warnings.iter().any(|own| own.message.contains("more voltage than the line")));
    let message = std::panic::catch_unwind(|| {
        run(&steady("{100, 'kN'}", "{0, 'V'}", ""), &fine(1.0));
    });
    let message = message.unwrap_err();
    let message = message.downcast_ref::<String>().unwrap();
    assert!(message.contains("the line at P has no voltage"), "{message}");
}

/// The current settles as two equal time constants of `2/bandwidth` demand.
#[test]
fn the_current_follows_with_the_bandwidth() {
    let text = "components
           rest = MS.constant_velocity(v0 = {0, 'm/s'}); want = SS.constant(c = {200, 'kN'});
           x = M.generators.linear_generator(R_winding = {1e-6, 'Ohm'}); y = M.converters.force_converter(bandwidth = {100, '1/s'});
           line = ES.dc_voltage(v0 = {2000, 'V'});
         end
         connections
           connect(rest.R, x.R); connect(rest.C, x.C, *); connect(want.y, y.F);
           connect(x.p, y.p); connect(x.n, y.n, y.N, line.n, *); connect(y.P, line.p);
         end";
    // i = I (1 - (1 - b t/2) exp(-b t/2)) for L i'' + b L i' + b^2 L/4 i = b L I' + b^2 L/4 I.
    let own = run(text, &fine(0.03));
    let s = 100.0 * 0.03 / 2.0_f64;
    near(value(&own, "y.i"), 100.0 * (1.0 - (1.0 - s) * (-s).exp()), 1e-4);
}
