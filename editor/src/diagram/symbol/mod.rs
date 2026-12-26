//! The drawings in blocks, made for this program from simple strokes. Circuit
//! symbols follow the general forms of IEC 60617, those of fluids the ones of
//! ISO 1219, and the others say in a few lines what a part does. Parts of the
//! same kind have the same symbol in every domain, whose colour the ports have.

mod strokes;

use super::{Side, Spot};

pub use strokes::strokes;

/// What is drawn in a block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symbol {
    // Sources of any domain: of a voltage, pressure or speed, and of a current,
    // flow or force. A diamond follows a signal or another part.
    Potential,
    Flow,
    PotentialBySignal,
    FlowBySignal,
    Waves,
    Pulses,
    Cell,
    Solar,
    // Sensors.
    Meter,
    // Circuits.
    Resistor,
    VariableResistor,
    CurvedResistor,
    Capacitor,
    VariableCapacitor,
    Inductor,
    VariableInductor,
    Transformer,
    Diode,
    LightDiode,
    PhotoDiode,
    ZenerDiode,
    Transistor,
    Amplifier,
    Switch,
    Fuse,
    Converter,
    Machine,
    Ground,
    Gap,
    // Mechanics.
    Inertia,
    Mass,
    Damper,
    Spring,
    Friction,
    Stop,
    Frame,
    FreeEnd,
    Gear,
    Planets,
    Belt,
    Rack,
    Screw,
    Lever,
    Wheel,
    Clutch,
    Brake,
    Bearing,
    Freewheel,
    Fan,
    Vehicle,
    // Heat.
    Conduction,
    Convection,
    Radiation,
    Warmth,
    Insulator,
    // Fluids.
    Pipe,
    Restriction,
    VariableRestriction,
    CheckValve,
    ReliefValve,
    TwoPositions,
    ThreePositions,
    Tank,
    Chamber,
    Accumulator,
    Cap,
    Cylinder,
    Pump,
    Motor,
    Exchanger,
    Filter,
    Drop,
    // Signals.
    Gain,
    Integral,
    Rate,
    Lag,
    Swing,
    Fraction,
    Delay,
    Stairs,
    Constant,
    Step,
    Ramp,
    Sine,
    PulseTrain,
    Noise,
    Clock,
    Curve,
    Table,
    Chooser,
    Saturation,
    DeadZone,
    Hysteresis,
}

/// The edge of a drawing, where the lines from the ports end.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outline {
    /// Half of its width and height.
    Box(f32, f32),
    /// Its radius.
    Round(f32),
    /// The block itself is the edge.
    Block,
}

/// What stands in blocks whose usual sign is a word or a letter.
const SIGNS: [(&str, &str); 26] = [
    ("signal.arithmetic.add", "+"),
    ("signal.arithmetic.subtract", "u1 - u2"),
    ("signal.arithmetic.multiply", "u1 * u2"),
    ("signal.arithmetic.divide", "u1 / u2"),
    ("signal.arithmetic.weighted_sum", "sum"),
    ("signal.continuous.pi_controller", "PI"),
    ("signal.continuous.pid_controller", "PID"),
    ("signal.discrete.counter", "123"),
    ("signal.functions.absolute", "|u|"),
    ("signal.functions.angle_of", "angle"),
    ("signal.functions.cosine_of", "cos"),
    ("signal.functions.exponential", "exp"),
    ("signal.functions.larger", "max"),
    ("signal.functions.natural_logarithm", "ln"),
    ("signal.functions.sign_of", "sign"),
    ("signal.functions.sine_of", "sin"),
    ("signal.functions.smaller", "min"),
    ("signal.functions.square_root", "sqrt"),
    ("signal.logic.and_gate", "&"),
    ("signal.logic.is_greater", ">"),
    ("signal.logic.is_less", "<"),
    ("signal.logic.latch", "S R"),
    ("signal.logic.not_gate", "not"),
    ("signal.logic.or_gate", "or"),
    ("signal.logic.xor_gate", "xor"),
    ("signal.periodic_operators.average", "mean"),
];

/// What stands in the block of a component without a symbol.
pub fn sign(component: &str) -> &str {
    let own = component.strip_prefix("foundation.").unwrap_or(component);
    let sign = SIGNS.iter().find(|(name, _)| *name == own);
    sign.map_or_else(|| super::short(component), |(_, sign)| sign)
}

/// Whether a word is one of those that a name with `_` has.
fn has(name: &str, word: &str) -> bool {
    name.split('_').any(|own| own == word)
}

fn source(area: &str, name: &str) -> Symbol {
    let flows = ["current", "flow", "torque", "force", "flux", "moisture", "gas"];
    // Of two controlled by each other, the last word says what the source gives.
    let last = name.rsplit('_').next().unwrap_or(name);
    let flows = flows.contains(&last);
    let follows = if area.starts_with("electrical.") || area.starts_with("magnetic.") {
        has(name, "controlled")
    } else {
        !name.starts_with("constant_")
    };
    match (name, flows, follows) {
        ("ac_voltage" | "three_phase_voltage", ..) => Symbol::Waves,
        ("pulse_voltage", ..) => Symbol::Pulses,
        (_, false, false) => Symbol::Potential,
        (_, true, false) => Symbol::Flow,
        (_, false, true) => Symbol::PotentialBySignal,
        (_, true, true) => Symbol::FlowBySignal,
    }
}

fn signal(name: &str) -> Option<Symbol> {
    Some(match name {
        "gain" => Symbol::Gain,
        "integrator" | "discrete_integrator" => Symbol::Integral,
        "filtered_derivative" => Symbol::Rate,
        "first_order" => Symbol::Lag,
        "second_order" => Symbol::Swing,
        "transfer_function" | "discrete_transfer_function" => Symbol::Fraction,
        "transport_delay" | "variable_delay" | "unit_delay" => Symbol::Delay,
        "sample_and_hold" | "triggered_sample" | "quantizer" => Symbol::Stairs,
        "constant" => Symbol::Constant,
        "step" => Symbol::Step,
        "ramp" | "rate_limiter" => Symbol::Ramp,
        "sine" => Symbol::Sine,
        "pulse_train" => Symbol::PulseTrain,
        "normal_noise" | "uniform_noise" => Symbol::Noise,
        "clock" => Symbol::Clock,
        "time_table" | "polynomial" | "power_of" => Symbol::Curve,
        "table_1d" | "table_2d" | "table_3d" | "scattered_table" => Symbol::Table,
        "select_by_condition" | "select_by_number" => Symbol::Chooser,
        "saturation" => Symbol::Saturation,
        "dead_zone" => Symbol::DeadZone,
        "relay" => Symbol::Hysteresis,
        _ => return None,
    })
}

/// What a name says in every folder.
#[expect(clippy::too_many_lines, reason = "a table")]
fn general(name: &str) -> Option<Symbol> {
    Some(match name {
        "resistor"
        | "resistance"
        | "bleed_resistor"
        | "fundamental_reluctance"
        | "reluctance"
        | "impedance_load"
        | "power_load"
        | "three_phase_star_load"
        | "three_phase_delta_load"
        | "line" => Symbol::Resistor,
        "variable_resistor" | "potentiometer" | "variable_reluctance" | "variable_load" => {
            Symbol::VariableResistor
        }
        "thermistor" | "varistor" | "light_dependent_resistor" | "saturating_reluctance" => {
            Symbol::CurvedResistor
        }
        "capacitor" | "supercapacitor" => Symbol::Capacitor,
        "variable_capacitor" => Symbol::VariableCapacitor,
        "inductor" | "solenoid_coil" => Symbol::Inductor,
        "variable_inductor" => Symbol::VariableInductor,
        "transformer" | "ideal_transformer" | "mutual_inductor" => Symbol::Transformer,
        "diode" | "exponential_diode" => Symbol::Diode,
        "led" => Symbol::LightDiode,
        "photodiode" => Symbol::PhotoDiode,
        "transient_suppressor" => Symbol::ZenerDiode,
        "mosfet" | "igbt" => Symbol::Transistor,
        "op_amp" | "band_limited_op_amp" | "smooth_band_limited_op_amp" => Symbol::Amplifier,
        "controlled_switch" | "smooth_controlled_switch" | "breaker" | "relay" | "hall_switch" => {
            Symbol::Switch
        }
        "fuse" => Symbol::Fuse,
        "open_circuit" => Symbol::Gap,
        "cell" | "lfp_cell" | "module" | "pack" | "battery_pack" | "battery_holder" => Symbol::Cell,
        "grid" | "droop_source" => Symbol::Waves,
        "rotational_converter" | "translational_converter" => Symbol::Machine,
        "current_shunt" | "power_meter" | "electricity_meter" | "accelerometer" | "gyroscope" => {
            Symbol::Meter
        }
        "inertia" | "flywheel" => Symbol::Inertia,
        "mass" | "weighted_mass" => Symbol::Mass,
        "damper" => Symbol::Damper,
        "spring" | "flexible_coupling" | "flexible_shaft" => Symbol::Spring,
        "friction" => Symbol::Friction,
        "hard_stop" | "backlash" => Symbol::Stop,
        "world" => Symbol::Frame,
        "free_end" => Symbol::FreeEnd,
        "gear_box" | "simple_gear" | "worm_gear" | "harmonic_drive" | "differential" => {
            Symbol::Gear
        }
        "planetary_gear" => Symbol::Planets,
        "belt_drive" | "toothed_belt" | "chain" | "conveyor" => Symbol::Belt,
        "rack_pinion" => Symbol::Rack,
        "ball_screw" | "lead_screw" => Symbol::Screw,
        "lever" => Symbol::Lever,
        "wheel_axle" | "tyre" | "winch" => Symbol::Wheel,
        "disk_clutch" | "cone_clutch" | "dog_clutch" | "centrifugal_clutch" => Symbol::Clutch,
        "band_brake" | "disk_brake" => Symbol::Brake,
        "rolling_bearing" => Symbol::Bearing,
        "freewheel" => Symbol::Freewheel,
        "fan" | "propeller" | "turbine" => Symbol::Fan,
        "vehicle_body" | "electric_car" => Symbol::Vehicle,
        "conduction" | "contact" => Symbol::Conduction,
        "convection" => Symbol::Convection,
        "radiation" => Symbol::Radiation,
        "perfect_insulator" => Symbol::Insulator,
        "pipe" => Symbol::Pipe,
        "local_restriction" | "flow_resistance" => Symbol::Restriction,
        "variable_local_restriction" | "throttle" | "speed_controller" | "flow_control_valve" => {
            Symbol::VariableRestriction
        }
        "check_valve" | "pilot_check_valve" => Symbol::CheckValve,
        "relief_valve"
        | "pressure_relief_valve"
        | "sequence_valve"
        | "reducing_valve"
        | "counterbalance_valve"
        | "regulator" => Symbol::ReliefValve,
        "valve_2_2" | "valve_3_2" | "valve_4_2" | "valve_5_2" => Symbol::TwoPositions,
        "valve_4_3" => Symbol::ThreePositions,
        "tank" | "reservoir" | "controlled_reservoir" => Symbol::Tank,
        "constant_volume_chamber" => Symbol::Chamber,
        "accumulator" => Symbol::Accumulator,
        "cap" => Symbol::Cap,
        "cylinder" | "double_acting_cylinder" | "translational_mechanical_converter" => {
            Symbol::Cylinder
        }
        "pump"
        | "compressor"
        | "fixed_displacement_pump"
        | "variable_pump"
        | "compensated_pump" => Symbol::Pump,
        "fixed_displacement_motor" | "variable_motor" | "rotational_mechanical_converter" => {
            Symbol::Motor
        }
        "heat_exchanger" | "condenser" | "evaporator" => Symbol::Exchanger,
        "filter" => Symbol::Filter,
        "oil" | "water" | "r134a" | "constant_properties" | "hydrogen_gas" | "oxygen_gas" => {
            Symbol::Drop
        }
        "three_phase_reference" => Symbol::Ground,
        _ => return None,
    })
}

impl Symbol {
    /// The symbol of a component, by its full name.
    pub fn of(component: &str) -> Option<Self> {
        let (area, name) = component.rsplit_once('.')?;
        let own = area.strip_prefix("foundation.").unwrap_or(area);
        let is_library = own.len() < area.len();
        if own.starts_with("signal.") {
            return signal(name);
        }
        let folder = own.rsplit('.').next().unwrap_or(own);
        match folder {
            "sensors" if is_library => return Some(Self::Meter),
            "sources" if is_library => return Some(source(own, name)),
            "converters" if name != "pulse_generator" && !name.starts_with("perturb") => {
                return Some(general(name).unwrap_or(Self::Converter));
            }
            "machines" if own.starts_with("electrical") => return Some(Self::Machine),
            "motors" => return Some(Self::Machine),
            "drivers" => return Some(Self::Converter),
            "solar" if name != "nominal_temperature" => return Some(Self::Solar),
            "utilities" if name == "properties" => return Some(Self::Drop),
            _ => {}
        }
        match name {
            "reference" if own.contains("mechanical") => Some(Self::Frame),
            "reference" if is_library => Some(Self::Ground),
            "mass" if own.starts_with("thermal") => Some(Self::Warmth),
            _ => general(name),
        }
    }

    /// The steps from the left to the right, before it is turned.
    pub fn width(self) -> i32 {
        if matches!(self, Self::Ground | Self::Frame) { 4 } else { 8 }
    }

    /// Where the lines from the ports end.
    pub fn outline(self) -> Outline {
        match self {
            Self::Potential
            | Self::Flow
            | Self::Waves
            | Self::Pulses
            | Self::Meter
            | Self::Pump
            | Self::Motor
            | Self::Machine
            | Self::Fan
            | Self::Wheel
            | Self::Bearing
            | Self::Freewheel => Outline::Round(1.4),
            Self::Resistor | Self::VariableResistor | Self::CurvedResistor | Self::Fuse => {
                Outline::Box(2.2, 0.76)
            }
            Self::Inductor | Self::VariableInductor => Outline::Box(2.4, 0.6),
            Self::Capacitor | Self::VariableCapacitor => Outline::Box(0.3, 1.2),
            Self::Cell => Outline::Box(0.9, 1.2),
            Self::Diode
            | Self::LightDiode
            | Self::PhotoDiode
            | Self::ZenerDiode
            | Self::Mass
            | Self::Warmth
            | Self::Conduction
            | Self::Clutch
            | Self::Brake => Outline::Box(0.9, 1.1),
            Self::Ground | Self::Frame | Self::Insulator => Outline::Box(0.0, 1.2),
            Self::Inertia => Outline::Box(0.6, 1.5),
            Self::Cap | Self::FreeEnd => Outline::Box(0.2, 0.9),
            Self::Damper | Self::Friction | Self::Stop | Self::CheckValve => Outline::Box(1.2, 1.0),
            Self::Restriction | Self::VariableRestriction => Outline::Box(1.4, 0.9),
            Self::Spring | Self::Pipe | Self::Switch | Self::Gap | Self::Screw => {
                Outline::Box(2.0, 0.8)
            }
            Self::PotentialBySignal | Self::FlowBySignal | Self::Filter => Outline::Box(1.6, 1.5),
            Self::Gear => Outline::Box(1.1, 1.5),
            Self::Tank | Self::Chamber | Self::Accumulator | Self::ReliefValve => {
                Outline::Box(1.3, 1.3)
            }
            Self::TwoPositions => Outline::Box(2.4, 1.2),
            Self::Solar | Self::Converter | Self::Exchanger => Outline::Box(1.8, 1.4),
            Self::Convection | Self::Radiation => Outline::Box(1.5, 1.0),
            Self::Transformer | Self::Transistor | Self::Amplifier => Outline::Box(1.7, 1.5),
            _ => Outline::Block,
        }
    }
}

/// A line through these places, in steps of the grid. The middle of the block
/// is `(0, 0)`.
pub type Stroke = Vec<Spot>;

/// Turns a stroke clockwise by some quarters.
pub fn turned(stroke: Stroke, quarters: u8) -> Stroke {
    let turn = |(x, y): Spot| match quarters {
        1 => (-y, x),
        2 => (-x, -y),
        3 => (y, -x),
        _ => (x, y),
    };
    stroke.into_iter().map(turn).collect()
}

/// A port as a line to it sees it, before its block is turned.
#[derive(Clone, Copy, Debug)]
pub struct Pin {
    /// `Left` or `Right`.
    pub side: Side,
    /// Steps down from the middle of the block.
    pub down: f32,
    /// Whether it is a signal.
    pub signal: bool,
}

/// The lines from the ports to a symbol in a block with half of this width.
///
/// The only port of a side that is no signal leads to the end of the symbol, and
/// all others to the nearest place of its edge. Signals that are in the way of it
/// end at once.
pub fn leads(outline: Outline, pins: &[Pin], half: f32) -> Vec<Stroke> {
    let (wide, high) = match outline {
        Outline::Box(wide, high) => (wide, high),
        Outline::Round(radius) => (radius, radius),
        Outline::Block => return Vec::new(),
    };
    let main = |side| {
        let mut own = pins.iter().filter(|own| own.side == side && !own.signal);
        own.next().filter(|_| own.next().is_none()).map(|own| own.down)
    };
    let mains = [main(Side::Left), main(Side::Right)];
    let mut beside = [0.0_f32; 2];
    let lead = |own: &Pin| {
        let right = own.side == Side::Right;
        let out = if right { 1.0 } else { -1.0 };
        let port = (out * half, own.down);
        let is_main = !own.signal && mains[usize::from(right)] == Some(own.down);
        let many = pins.iter().filter(|other| other.side == own.side).count() > 2;
        if own.signal && many && mains[usize::from(right)].is_some_and(|own| own != 0.0) {
            // The line of the main port would cross it.
            return vec![port, (out * (half - 0.7), own.down)];
        }
        if own.down == 0.0 {
            return vec![port, (out * wide, 0.0)];
        }
        if is_main && !matches!(outline, Outline::Round(_)) {
            let bend = out * f32::midpoint(wide, half);
            return vec![port, (bend, own.down), (bend, 0.0), (out * wide, 0.0)];
        }
        let edge = |x: f32| match outline {
            Outline::Round(radius) => (radius * radius - x * x).max(0.0).sqrt(),
            _ => high,
        };
        if own.down.abs() < high {
            let x = match outline {
                Outline::Round(_) => edge(own.down),
                _ => wide,
            };
            return vec![port, (out * x, own.down)];
        }
        // Several of them come from above or below, each nearer to the middle.
        let nearer = &mut beside[usize::from(right)];
        *nearer += 1.0;
        let x = out * wide * (1.0 - 0.3 * *nearer).max(0.1);
        vec![port, (x, own.down), (x, own.down.signum() * edge(x))]
    };
    pins.iter().map(lead).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strokes_turn_clockwise() {
        // From the left to the top, and on to the right.
        let turned = |quarters| turned(vec![(-1.0, 0.5)], quarters)[0];
        assert_eq!([turned(0), turned(1)], [(-1.0, 0.5), (-0.5, -1.0)]);
        assert_eq!([turned(2), turned(3)], [(1.0, -0.5), (0.5, 1.0)]);
    }

    #[test]
    fn names_have_the_symbols_of_their_kind() {
        let of = |name: &str| Symbol::of(&format!("foundation.{name}"));
        assert_eq!(of("electrical.elements.resistor"), Some(Symbol::Resistor));
        assert_eq!(of("electrical.elements.reference"), Some(Symbol::Ground));
        assert_eq!(of("mechanical.rotational.reference"), Some(Symbol::Frame));
        assert_eq!(of("thermal.elements.mass"), Some(Symbol::Warmth));
        assert_eq!(of("mechanical.translational.mass"), Some(Symbol::Mass));
        assert_eq!(of("electrical.sources.dc_voltage"), Some(Symbol::Potential));
        let source = "electrical.sources.voltage_controlled_current";
        assert_eq!(of(source), Some(Symbol::FlowBySignal));
        assert_eq!(of("mechanical.sources.constant_force"), Some(Symbol::Flow));
        assert_eq!(of("mechanical.sources.velocity"), Some(Symbol::PotentialBySignal));
        assert_eq!(of("gas.sensors.pressure"), Some(Symbol::Meter));
        assert_eq!(of("signal.nonlinear.relay"), Some(Symbol::Hysteresis));
        assert_eq!(Symbol::of("electronics.protection.relay"), Some(Symbol::Switch));
        assert_eq!(Symbol::of("resistor"), None, "a part of somebody");
        assert_eq!(sign("foundation.signal.logic.or_gate"), "or");
        assert_eq!(sign("vehicle.control.driver"), "driver");
    }

    #[test]
    fn every_port_has_its_line() {
        let pin = |side, down, signal| Pin { side, down, signal };
        let pins = [
            pin(Side::Left, -1.0, false),
            pin(Side::Left, 1.0, true),
            pin(Side::Right, -4.0, false),
            pin(Side::Right, -2.0, false),
            pin(Side::Right, 0.0, false),
        ];
        for outline in [Outline::Box(2.2, 0.7), Outline::Round(1.4)] {
            let lines = leads(outline, &pins, 4.0);
            for (own, line) in pins.iter().zip(&lines) {
                let out = if own.side == Side::Right { 4.0 } else { -4.0 };
                assert_eq!(line[0], (out, own.down));
                let level = |own: &[Spot]| own[0].0 == own[1].0 || own[0].1 == own[1].1;
                assert!(line.windows(2).all(level), "{line:?}");
                let (x, y) = line[line.len() - 1];
                assert!(x.abs() <= 2.2 && y.abs() <= 1.4, "{line:?}");
            }
            assert_ne!(lines[2][1], lines[3][1], "they do not lie upon each other");
        }
        assert_eq!(leads(Outline::Block, &pins, 4.0), Vec::<Stroke>::new());
    }
}
