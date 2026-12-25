//! The torque converter, along its curves and beyond them.

use crate::bench::Bench;

/// Pump and turbine at given speeds.
fn converter(pump: f64, turbine: f64) -> Bench {
    let mut bench = Bench::new(
        "driveline",
        &format!(
            "components
                a = constant_angular_velocity(w0 = {{{pump}, 'rad/s'}});
                c = driveline.couplings.torque_converter;
                b = constant_angular_velocity(w0 = {{{turbine}, 'rad/s'}});
              end
              connections
                connect(a.R, c.S); connect(c.O, b.R); connect(a.C, b.C, *);
              end"
        ),
    );
    bench.to(1.0);
    bench
}

#[test]
fn a_converter_follows_its_curves() {
    for (pump, turbine, capacity, ratio) in [
        // Standing, at two points of the curves, and between two.
        (200.0, 0.0, 2.8e-3, 2.0),
        (200.0, 80.0, 2.75e-3, 1.56),
        (300.0, 210.0, 2.5e-3, 1.2),
        (200.0, 100.0, 2.7e-3, 1.44),
        (200.0, 195.0, 0.4e-3, 1.0),
        // A turbine that turns backward counts as standing.
        (200.0, -50.0, 2.8e-3, 2.0),
    ] {
        let mut bench = converter(pump, turbine);
        let taken = capacity * pump * pump;
        bench.is("c.t_S", taken, 1e-9).is("c.t_O", -ratio * taken, 1e-9);
        bench.is("c.heat", taken * (pump - ratio * turbine), 1e-6);
        assert!(bench.value("c.heat") >= 0.0);
        bench.audit(&["a", "b"]);
    }
    converter(200.0, 200.0).is("c.t_S", 0.0, 0.0).is("c.t_O", 0.0, 0.0);
    converter(0.0, 0.0).is("c.t_S", 0.0, 0.0);
    converter(-10.0, -20.0).is("c.t_S", 0.0, 0.0);
}

#[test]
fn a_faster_turbine_drives_the_pump() {
    // The engine brakes: pump and turbine change their places, and nothing is multiplied.
    let mut bench = converter(160.0, 200.0);
    let torque = 2.2e-3 * 40_000.0;
    bench.is("c.t_S", -torque, 1e-9).is("c.t_O", torque, 1e-9);
    bench.audit(&["a", "b"]);
}

/// The turbine overtakes the pump without a jump of the torque.
#[test]
fn power_can_change_its_direction() {
    let mut bench = Bench::new(
        "driveline",
        "components
            wave = foundation.signal.sources.sine(amp = {60, 'N*m'}, frequency = {0.5, 'Hz'});
            push = torque;
            a = inertia(inertia = {0.2, 'kg*m^2'}, w.value = {150, 'rad/s'});
            c = driveline.couplings.torque_converter;
            b = inertia(inertia = {0.5, 'kg*m^2'}, w.value = {150, 'rad/s'});
          end
          connections
            connect(wave.y, push.S); connect(push.R, a.I); connect(a.J, c.S); connect(c.O, b.I);
            connect(push.C, *);
          end",
    );
    let mut turned = [false; 2];
    for k in 1..=40 {
        let torque = bench.to(0.1 * f64::from(k)).value("c.t_S");
        turned[usize::from(torque > 0.0)] = true;
    }
    assert_eq!(turned, [true; 2]);
    bench.audit(&["push"]);
}
