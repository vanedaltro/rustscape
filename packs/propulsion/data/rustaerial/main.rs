//! Flies drives in the flight simulator rustaerial with the throttle, speed and density of the air
//! from a table, and writes `flight.csv` beside this file without its first lines.
//!
//! ```text
//! fly FLIGHT.csv DRIVE.xml[:FULL:EMPTY] ...
//! ```
//!
//! The table has a row each second with time, throttle, speed in m/s and density in kg/m^3. FULL and
//! EMPTY are the voltages of the battery without current, which a file cannot state.

use std::error::Error;
use std::ops::Range;

use rustaerial_dynamics::{Workspace, step};
use rustaerial_flight::{Propulsion, propeller_load};
use rustaerial_math::{Quat, Vec3};
use rustaerial_model::{
    ActuatorSpec, BatterySpec, BodyHandle, CoefficientSpec, Model, ModelBuilder, MountSpec,
    RotorCommand, RotorDrive, RotorSpec, Spin, StageKind, Stages, State,
};

type Outcome<T> = Result<T, Box<dyn Error>>;

/// Only every so many seconds are written.
const EVERY: usize = 5;

fn main() -> Outcome<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (flight, drives) = arguments.split_first().ok_or("name a flight and some drives")?;
    let text = std::fs::read_to_string(flight)?;
    let rows = text.lines().skip(1).map(|line| line.split(',').map(str::parse).collect());
    let rows = rows.collect::<Result<Vec<Vec<f64>>, _>>()?;
    let results = drives.iter().map(|drive| fly(&load(drive)?, &rows));
    let results = results.collect::<Outcome<Vec<_>>>()?;
    for (second, row) in rows.iter().enumerate().skip(1).filter(|(k, _)| k % EVERY == 0) {
        print!("{},{},{},{:.7}", row[0], row[1], row[2], row[3]);
        for [thrust, current, voltage] in results.iter().map(|own| own[second - 1]) {
            print!(",{thrust:.5},{current:.5},{voltage:.5}");
        }
        println!();
    }
    Ok(())
}

fn load(drive: &str) -> Outcome<Model<f64>> {
    let parts: Vec<&str> = drive.split(':').collect();
    let loaded = rustaerial_format::load_file(parts[0])?;
    eprint!("{}", loaded.warnings);
    match parts[1..] {
        [full, empty] => with_voltages(&loaded.model, full.parse()?, empty.parse()?),
        _ => Ok(loaded.model),
    }
}

/// The same drive with other voltages of the battery.
fn with_voltages(file: &Model<f64>, full: f64, empty: f64) -> Outcome<Model<f64>> {
    let (rotor, battery) = (&file.rotors()[0], &file.batteries()[0]);
    let RotorDrive::Motor { motor, .. } = rotor.drive else { return Err("no motor".into()) };
    let table = |points: &Range<usize>| {
        let points = file.curve_points()[points.clone()].iter();
        CoefficientSpec::Table(points.map(|point| [point.ratio, point.value]).collect())
    };
    let mut builder = ModelBuilder::new();
    builder.options = file.options().clone();
    let battery = builder.add_battery(BatterySpec {
        name: String::new(),
        full_voltage: full,
        empty_voltage: empty,
        capacity: battery.capacity,
        resistance: battery.resistance,
    });
    let actuator = builder.add_actuator(ActuatorSpec::default());
    let (position, attitude) = (Vec3::ZERO, Quat::IDENTITY);
    builder.add_rotor(RotorSpec {
        name: String::new(),
        actuator,
        place: Some(MountSpec { body: BodyHandle::WORLD, position, attitude }),
        spin: Spin::Counterclockwise,
        command: RotorCommand::Throttle,
        diameter: rotor.diameter,
        inertia: rotor.inertia,
        thrust: table(&rotor.thrust),
        power: table(&rotor.power),
        drive: RotorDrive::Motor { motor, battery },
    });
    Ok(builder.build()?)
}

/// Thrust, current and voltage at the end of each second.
fn fly(model: &Model<f64>, rows: &[Vec<f64>]) -> Outcome<Vec<[f64; 3]>> {
    let mut stages = Stages::new();
    stages.add(StageKind::Propulsion, Propulsion::new(model).ok_or("no rotor")?);
    let (mut state, mut workspace) = (State::new(model), Workspace::new(model));
    let options = model.options();
    let mut results = Vec::new();
    for pair in rows.windows(2) {
        let steps = ((pair[1][0] - pair[0][0]) / options.timestep).round();
        let mut count = 0.0;
        while count < steps {
            count += 1.0;
            // A step is implicit, so it gets the values at its end.
            let at = |k: usize| pair[0][k] + (pair[1][k] - pair[0][k]) * count / steps;
            state.controls[0] = at(1);
            state.variation.wind = Vec3::new(0.0, 0.0, -at(2));
            state.variation.density = at(3) / options.air_density;
            step(model, &stages, &mut state, &mut workspace)?;
        }
        let load = propeller_load(model, &model.rotors()[0], state.rotors[0].speed, pair[1][2]);
        let battery = state.batteries[0];
        results.push([load.thrust * state.variation.density, battery.current, battery.voltage]);
    }
    let (left, outside) =
        (model.batteries()[0].charge_left(&state.batteries[0]), state.rotors[0].steps_outside);
    eprintln!("{left:.5} of the charge is left; {outside} steps were outside of the table");
    Ok(results)
}
