//! A DC motor against its transfer function and its step response, and a
//! controlled one that becomes warm.

use rustscape::analysis::linearise;
use rustscape::compiler::{Options, compile};
use rustscape::language::model::Project;
use rustscape::results::EnergyMeter;
use rustscape::solver::{Complex, Simulator};

use crate::bench::{account, supplied, text, tight};

/// Resistance, inductance, constant, inertia and damping.
const DATA: [f64; 5] = [0.8, 0.03, 0.15, 3e-3, 2e-3];

const MOTOR: &str = "
import foundation.electrical.elements.*;
import foundation.mechanical.rotational.*;
component motor
  inputs
    u = {0, 'V'};
  end
  outputs
    speed = {0, 'rad/s'};
  end
  components
    source = foundation.electrical.sources.controlled_voltage;
    winding = resistor(R = {0.8, 'Ohm'});
    coil = inductor(l = {0.03, 'H'});
    machine = rotational_converter(K = {0.15, 'V*s/rad'});
    rotor = inertia(inertia = {3e-3, 'kg*m^2'});
    bearing = damper(D = {2e-3, 'N*m*s/rad'});
    sensor = foundation.mechanical.sensors.rotational_motion;
    ground = foundation.electrical.elements.reference;
    frame = foundation.mechanical.rotational.reference;
  end
  connections
    connect(u, source.vT);
    connect(source.p, winding.p);
    connect(winding.n, coil.p);
    connect(coil.n, machine.p);
    connect(machine.n, source.n, ground.V);
    connect(machine.R, rotor.I, bearing.R, sensor.R);
    connect(machine.C, bearing.C, sensor.C, frame.W);
    connect(sensor.W, speed);
  end
end";

fn motor() -> Simulator {
    simulator("motor", MOTOR)
}

fn simulator(name: &str, source: &str) -> Simulator {
    let project = Project::new().source(format!("{name}.scape"), source);
    let model = project.model(name, &[]).unwrap_or_else(|errors| panic!("{}", text(&errors)));
    let compiled = compile(&model, &Options::default()).unwrap();
    Simulator::new(compiled.into(), tight()).unwrap()
}

#[test]
fn a_dc_motor_has_its_transfer_function() {
    let [r, l, k, j, b] = DATA;
    let mut run = motor();
    run.advance(0.01).unwrap();
    let linear = linearise(&run, &["u"], &["speed", "coil.i_L"]).unwrap();
    for frequency in [0.01, 1.0, 20.0, 300.0, 5000.0] {
        let found = linear.transfer(Complex { re: 0.0, im: frequency }).unwrap();
        // w/u = K / ((L s + R) (J s + b) + K^2) and i/u = (J s + b) / (...)
        let (re, im) = (r * b + k * k - l * j * frequency * frequency, (l * b + r * j) * frequency);
        let size = re * re + im * im;
        let speed = (k * re / size, -k * im / size);
        let current = ((b * re + j * frequency * im) / size, (j * frequency * re - b * im) / size);
        for (found, wanted) in found.iter().zip([speed, current]) {
            let error = f64::hypot(found.re - wanted.0, found.im - wanted.1);
            assert!(error < 1e-9 * f64::hypot(wanted.0, wanted.1), "{frequency}: {found:?}");
        }
    }
    // Its poles are the roots of the denominator. The angle that the sensor
    // counts is one more state, at zero.
    let (half, product) = (f64::midpoint(r / l, b / j), (r * b + k * k) / (l * j));
    for pole in linear.poles().unwrap() {
        let value = f64::hypot(
            pole.re * pole.re - pole.im * pole.im + 2.0 * half * pole.re + product,
            2.0 * pole.re * pole.im + 2.0 * half * pole.im,
        );
        let counter = f64::hypot(pole.re, pole.im) < 1e-9;
        assert!(counter || value < 1e-7 * product, "{pole:?}");
    }
}

#[test]
fn a_dc_motor_starts_like_its_step_response() {
    let [r, l, k, j, b] = DATA;
    let mut run = motor();
    run.set_input("u", 12.0).unwrap();
    let meter = EnergyMeter::new(run.model());
    meter.attach(&mut run).unwrap();
    let until = 0.05;
    run.advance(until).unwrap();
    // Both poles are complex for these values.
    let (decay, product) = (f64::midpoint(r / l, b / j), (r * b + k * k) / (l * j));
    let turn = (product - decay * decay).sqrt();
    let end = 12.0 * k / (r * b + k * k);
    let (sin, cos) = (turn * until).sin_cos();
    let w = end * (1.0 - f64::exp(-decay * until) * (cos + decay / turn * sin));
    let speed = run.value("speed").unwrap();
    assert!((speed - w).abs() < 1e-5 * end, "{speed} instead of {w}");

    let report = meter.report(&run).unwrap();
    assert!(report.accounts.iter().all(|account| account.resolved), "{report}");
    let i = run.value("coil.i_L").unwrap();
    account(&report, "machine", 0.0, 0.0);
    account(&report, "rotor", j / 2.0 * w * w, 0.0);
    account(&report, "coil", l / 2.0 * i * i, 0.0);
    let lost = ["winding", "bearing"].map(|part| report.account(part).unwrap().dissipated);
    let stored = j / 2.0 * w * w + l / 2.0 * i * i;
    supplied(&report, "source", stored + lost[0] + lost[1]);
    assert!(report.imbalance().abs() < 1e-9, "{report}");
}

/// The example of the library that joins signals, electrical, rotational and
/// thermal parts, against its equations written out and solved separately.
#[test]
fn a_controlled_motor_drive_follows_its_equations() {
    let source =
        include_str!("../../../rustscape-lang/library/examples/mechanical/motor_drive.scape");
    let mut run = simulator("motor_drive", source);
    // Current, speed, integral part of the controller, and temperature.
    let rates = |[i, w, x, temperature]: [f64; 4]| {
        let error = 100.0 - w;
        [
            (0.2 * error + x - i - 0.1 * w) / 1e-3,
            (0.1 * i - 0.005 * w) / 0.01,
            0.2 * error / 0.1,
            (i * i - (temperature - 293.15) / 2.0) / (0.02 * 385.0),
        ]
    };
    let after = |state: [f64; 4], rate: [f64; 4], time: f64| {
        std::array::from_fn(|k| rate[k].mul_add(time, state[k]))
    };
    let step = 1e-5;
    let mut state = [0.0, 0.0, 0.0, 293.15];
    for count in 1..=200_000_u32 {
        let first = rates(state);
        let second = rates(after(state, first, step / 2.0));
        let third = rates(after(state, second, step / 2.0));
        let fourth = rates(after(state, third, step));
        let mean =
            std::array::from_fn(|k| (first[k] + 2.0 * (second[k] + third[k]) + fourth[k]) / 6.0);
        state = after(state, mean, step);
        if [300, 5000, 30_000, 200_000].contains(&count) {
            run.advance(f64::from(count) * step).unwrap();
            let names = ["coil.i_L", "rotor.w", "controller.x", "copper.T"];
            for (name, wanted) in names.into_iter().zip(state) {
                let found = run.value(name).unwrap();
                let near = (found - wanted).abs() < 1e-6 * wanted.abs().max(1.0);
                assert!(near, "{name} after {count} steps: {found} instead of {wanted}");
            }
        }
    }
}
