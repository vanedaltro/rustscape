//! Sensors without a signal, stuck, and with a wrong scale and zero. What they
//! should show comes from the same circuit without the fault.

use crate::faults::{Case, case, check};

const IMPORTS: &str = "import foundation.signal.sources.ramp;";

struct Sensor {
    /// The sensor below `foundation`.
    path: &'static str,
    /// The outputs with their units. A bias changes the first.
    outputs: &'static [(&'static str, &'static str)],
    /// The circuit around a sensor `x`, in which the readings keep changing.
    parts: &'static str,
    nets: &'static str,
}

const SENSORS: &[Sensor] = &[
    Sensor {
        path: "electrical.sensors.current",
        outputs: &[("I", "A")],
        parts: "hand = ramp(slope = {3, 'V/s'}, start = {1, 'V'}); s = foundation.electrical.sources.controlled_voltage;
            r = foundation.electrical.elements.resistor; g = foundation.electrical.elements.reference;",
        nets: "hand.y s.vT; s.p x.p; x.n r.p; r.n s.n g.V",
    },
    Sensor {
        path: "electrical.sensors.voltage",
        outputs: &[("V", "V")],
        parts: "hand = ramp(slope = {3, 'V/s'}, start = {1, 'V'}); s = foundation.electrical.sources.controlled_voltage;
            r = foundation.electrical.elements.resistor; g = foundation.electrical.elements.reference;",
        nets: "hand.y s.vT; s.p x.p r.p; x.n r.n s.n g.V",
    },
    Sensor {
        path: "electrical.sensors.three_phase",
        outputs: &[("I(2)", "A"), ("V(2)", "V"), ("P", "W")],
        parts: "s = foundation.electrical.sources.three_phase_voltage(frequency = {0.1, 'Hz'});
            load = foundation.electrical.elements.three_phase_star_load(L = {10, 'H'}); g = foundation.electrical.elements.reference;",
        nets: "s.p x.p; x.n load.p; load.n s.n g.V",
    },
    Sensor {
        path: "magnetic.sensors.flux",
        outputs: &[("PHI", "Wb")],
        parts: "hand = ramp(slope = {30, 'A/s'}, start = {10, 'A'}); s = foundation.magnetic.sources.controlled_mmf;
            r = foundation.magnetic.elements.reluctance(len = {1, 'um'}); g = foundation.magnetic.elements.reference;",
        nets: "hand.y s.mmfT; s.N x.N; x.S r.N; r.S s.S g.N",
    },
    Sensor {
        path: "magnetic.sensors.mmf",
        outputs: &[("MMF", "A")],
        parts: "hand = ramp(slope = {30, 'A/s'}, start = {10, 'A'}); s = foundation.magnetic.sources.controlled_mmf;
            r = foundation.magnetic.elements.reluctance; g = foundation.magnetic.elements.reference;",
        nets: "hand.y s.mmfT; s.N x.N r.N; x.S r.S s.S g.N",
    },
    Sensor {
        path: "thermal.sensors.heat_flow",
        outputs: &[("H", "W")],
        parts: "hand = ramp(slope = {30, 'W/s'}, start = {10, 'W'}); s = foundation.thermal.sources.heat_flow;
            r = foundation.thermal.elements.resistance; g = foundation.thermal.elements.reference;",
        nets: "hand.y s.S; s.B x.A; x.B r.A; r.B s.A g.H",
    },
    Sensor {
        path: "thermal.sensors.temperature",
        outputs: &[("S", "K")],
        parts: "hand = ramp(slope = {30, 'W/s'}, start = {200, 'W'}); s = foundation.thermal.sources.heat_flow;
            r = foundation.thermal.elements.resistance; g = foundation.thermal.elements.reference;",
        nets: "hand.y s.S; s.B x.A r.A; x.B r.B s.A g.H",
    },
    Sensor {
        path: "mechanical.sensors.torque",
        outputs: &[("T", "N*m")],
        parts: "hand = ramp(slope = {30, 'rad/s^2'}, start = {10, 'rad/s'}); s = foundation.mechanical.sources.angular_velocity;
            r = foundation.mechanical.rotational.damper(D = {1, 'N*m*s/rad'}); g = foundation.mechanical.rotational.reference;",
        nets: "hand.y s.S; s.R x.R; x.C r.R; r.C s.C g.W",
    },
    Sensor {
        path: "mechanical.sensors.rotational_motion",
        outputs: &[("W", "rad/s"), ("A", "rad")],
        parts: "hand = ramp(slope = {30, 'rad/s^2'}, start = {10, 'rad/s'}); s = foundation.mechanical.sources.angular_velocity;
            r = foundation.mechanical.rotational.damper(D = {1, 'N*m*s/rad'}); g = foundation.mechanical.rotational.reference;",
        nets: "hand.y s.S; s.R x.R r.R; x.C r.C s.C g.W",
    },
    Sensor {
        path: "mechanical.sensors.force",
        outputs: &[("F", "N")],
        parts: "hand = ramp(slope = {3, 'm/s^2'}, start = {1, 'm/s'}); s = foundation.mechanical.sources.velocity;
            r = foundation.mechanical.translational.damper; g = foundation.mechanical.translational.reference;",
        nets: "hand.y s.S; s.R x.R; x.C r.R; r.C s.C g.V",
    },
    Sensor {
        path: "mechanical.sensors.translational_motion",
        outputs: &[("V", "m/s"), ("P", "m")],
        parts: "hand = ramp(slope = {3, 'm/s^2'}, start = {1, 'm/s'}); s = foundation.mechanical.sources.velocity;
            r = foundation.mechanical.translational.damper; g = foundation.mechanical.translational.reference;",
        nets: "hand.y s.S; s.R x.R r.R; x.C r.C s.C g.V",
    },
    Sensor {
        path: "rotational.sensors.torque",
        outputs: &[("T", "N*m")],
        parts: "hand = ramp(slope = {30, 'rad/s^2'}, start = {10, 'rad/s'}); s = foundation.rotational.sources.angular_velocity;
            r = foundation.rotational.damper(D = {1, 'N*m*s/rad'}); g = foundation.rotational.world;",
        nets: "hand.y s.S; s.R x.F; x.B r.F; r.B g.R",
    },
    Sensor {
        path: "rotational.sensors.motion",
        outputs: &[("W", "rad/s"), ("A", "rad")],
        parts: "hand = ramp(slope = {30, 'rad/s^2'}, start = {10, 'rad/s'}); s = foundation.rotational.sources.angular_velocity;
            r = foundation.rotational.damper(D = {1, 'N*m*s/rad'}); g = foundation.rotational.world;",
        nets: "hand.y s.S; s.R x.F r.F; x.B r.B g.R",
    },
    Sensor {
        path: "translational.sensors.force",
        outputs: &[("S", "N")],
        parts: "hand = ramp(slope = {3, 'm/s^2'}, start = {1, 'm/s'}); s = foundation.translational.sources.velocity;
            r = foundation.translational.damper; g = foundation.translational.world;",
        nets: "hand.y s.S; s.R x.F; x.B r.F; r.B g.R",
    },
    Sensor {
        path: "translational.sensors.motion",
        outputs: &[("V", "m/s"), ("P", "m")],
        parts: "hand = ramp(slope = {3, 'm/s^2'}, start = {1, 'm/s'}); s = foundation.translational.sources.velocity;
            r = foundation.translational.damper; g = foundation.translational.world;",
        nets: "hand.y s.S; s.R x.F r.F; x.B r.B g.R",
    },
    Sensor {
        path: "isothermal_liquid.sensors.pressure",
        outputs: &[("S", "Pa")],
        parts: "hand = ramp(slope = {1e5, 'Pa/s'}, start = {3e5, 'Pa'}); s = foundation.isothermal_liquid.elements.controlled_reservoir;
            r = foundation.isothermal_liquid.elements.local_restriction; g = foundation.isothermal_liquid.elements.reservoir;",
        nets: "hand.y s.P; s.A r.A x.A; r.B x.B g.A",
    },
    Sensor {
        path: "isothermal_liquid.sensors.flow",
        outputs: &[("M", "kg/s"), ("V", "m^3/s")],
        parts: "hand = ramp(slope = {1e5, 'Pa/s'}, start = {3e5, 'Pa'}); s = foundation.isothermal_liquid.elements.controlled_reservoir;
            r = foundation.isothermal_liquid.elements.local_restriction; g = foundation.isothermal_liquid.elements.reservoir;",
        nets: "hand.y s.P; s.A x.A; x.B r.A; r.B g.A",
    },
];

/// A name, the media that have such a sensor, and its outputs with their units.
type Shared = (&'static str, &'static [&'static str], &'static [(&'static str, &'static str)]);

/// Sensors of the media that also carry heat.
const MEDIA: &[Shared] = &[
    ("pressure", &["thermal_liquid", "gas", "moist_air", "two_phase_fluid"], &[("S", "Pa")]),
    ("temperature", &["thermal_liquid", "gas", "moist_air"], &[("S", "K")]),
    (
        "flow",
        &["thermal_liquid", "gas", "two_phase_fluid"],
        &[("M", "kg/s"), ("V", "m^3/s"), ("E", "W")],
    ),
    (
        "flow",
        &["moist_air"],
        &[("M", "kg/s"), ("V", "m^3/s"), ("E", "W"), ("MW", "kg/s"), ("MG", "kg/s")],
    ),
    (
        "moisture",
        &["moist_air"],
        &[("RH", "1"), ("X", "1"), ("Y", "1"), ("W", "1"), ("XG", "1"), ("YG", "1")],
    ),
];

/// The three faults of a sensor, which begin at 1 s and are looked at after 2 s.
fn faulty(path: &str, outputs: &[(&str, &str)], parts: &str, nets: &str) -> Vec<Case> {
    let made = |fault: &str, choice: &str| {
        let parts = format!("{parts} x = foundation.{path};");
        case(&format!("{path}.{fault}"), &parts, nets, &format!("x.{choice}"), 2.0)
    };
    let (first, unit) = outputs[0];
    // An offset of a thousand in a unit is always seen.
    let (unit, offset) = if unit == "1" { (String::new(), 0.5) } else { (format!(" {unit}"), 1e3) };
    let (value, gain) = if first == "I(2)" {
        (format!("{{[0, {offset}, 0], 'A'}}"), "[1, 1.3, 1]")
    } else {
        (format!("{offset}{unit}"), "1.3")
    };
    let bias = format!("biased(from = 1 s, gain = {gain}, offset = {value}, growth = 2 s)");
    let mut cases = [
        made("no_signal", "no_signal(from = 1 s)"),
        made("stuck", "stuck(from = 1 s)"),
        made("biased", &bias).healthy(&format!("x.{first}"), [2.0, 1.15, offset / 2.0], 1e-6),
    ];
    for (output, _) in outputs {
        let name = format!("x.{output}");
        cases = match cases {
            [none, stuck, biased] => {
                [none.is(&name, 0.0, 0.0), stuck.healthy(&name, [1.0, 1.0, 0.0], 1e-9), biased]
            }
        };
    }
    cases.into()
}

pub fn cases() -> Vec<Case> {
    let mut cases = Vec::new();
    for sensor in SENSORS {
        cases.extend(faulty(sensor.path, sensor.outputs, sensor.parts, sensor.nets));
    }
    for (kind, media, outputs) in MEDIA {
        for medium in *media {
            let (extra, mut nets) = match *medium {
                "moist_air" => (
                    "wet = ramp(slope = {0.1, '1/s'}, start = 0.2); foul = ramp(slope = {0.001, '1/s'}, start = 0.002);
                     air = foundation.moist_air.utilities.properties(...
                        trace_gas_model = foundation.enum.trace_gas_model.track_properties);",
                    "wet.y s.U; foul.y s.G; air.A s.A;".to_owned(),
                ),
                _ => ("", String::new()),
            };
            nets += match *kind {
                "flow" => "s.A x.A; x.B r.A; r.B g.A",
                "pressure" => "s.A r.A x.A; r.B x.B g.A",
                _ => "s.A r.A x.A; r.B g.A",
            };
            let parts = format!(
                "hand = ramp(slope = {{1e5, 'Pa/s'}}, start = {{3e5, 'Pa'}}); warm = ramp(slope = {{5, 'K/s'}}, start = {{295, 'K'}});
                 s = foundation.{medium}.elements.controlled_reservoir; g = foundation.{medium}.elements.reservoir;
                 r = foundation.{medium}.elements.local_restriction; {extra}"
            );
            let nets = format!("hand.y s.P; warm.y s.S; {nets}");
            cases.extend(faulty(&format!("{medium}.sensors.{kind}"), outputs, &parts, &nets));
        }
    }
    cases
}

#[test]
fn faults_of_sensors_do_what_they_say() {
    check("", IMPORTS, &cases());
}
