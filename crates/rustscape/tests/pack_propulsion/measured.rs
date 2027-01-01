//! Cells and propellers against public measurements, whose files in
//! `packs/propulsion/data` name their sources.
//!
//! **Cell.** Everything comes from three discharges of one cell: those with 0.1C and 1C give the
//! voltage without current and how the resistance depends on the charge, and a fit to those with
//! 1C and 5C, and to the rest after the latter, gives the other values. The model then
//! predicts the discharges with 2C and 9.1C, from which nothing was taken. All began in air of about
//! 26.5 degC, so they say nothing about a cold cell.
//!
//! **Propellers.** Coefficients of one campaign or one speed predict thrust and power in others.

use std::f64::consts::PI;
use std::fmt::Write as _;
use std::path::Path;

use rustscape::analysis::{FitOptions, Measurement, Unknown};
use rustscape::session::{CompileOptions, Options, Project, Simulation, fit};

use crate::PACKS;
use crate::bench::Bench;

/// The rows of a file of the package, without remarks and names.
fn rows(name: &str) -> Vec<Vec<String>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/propulsion/data").join(name);
    let text = std::fs::read_to_string(path).unwrap();
    let lines = text.lines().filter(|line| !line.starts_with('#')).skip(1);
    lines.map(|line| line.split(',').map(str::to_owned).collect()).collect()
}

#[derive(Clone, Copy)]
struct Row {
    time: f64,
    current: f64,
    /// Charge that was taken, in A*hr.
    charge: f64,
    volts: f64,
    /// Mean of the three places on the surface, in K.
    kelvin: f64,
    /// The warmest of them, in K.
    warmest: f64,
}

/// A discharge, and the rest after it if the file has one.
fn run(name: &str) -> (Vec<Row>, Vec<Row>) {
    let mut all: Vec<Row> = Vec::new();
    for row in rows("polymer_cell.csv").iter().filter(|row| row[0] == name) {
        let own: Vec<f64> = row[1..].iter().map(|text| text.parse().unwrap()).collect();
        let places = &own[3..6];
        let charge = all.last().map_or(0.0, |last| {
            last.charge + (own[0] - last.time) * f64::midpoint(own[1], last.current) / 3600.0
        });
        all.push(Row {
            time: own[0],
            current: own[1],
            charge,
            volts: own[2],
            kelvin: places.iter().sum::<f64>() / 3.0 + 273.15,
            warmest: places.iter().fold(0.0, |most: f64, own| most.max(*own)) + 273.15,
        });
    }
    let end = all.iter().position(|row| row.current == 0.0).unwrap_or(all.len());
    let rest = all.split_off(end);
    assert!(all.len() > 50, "no data for {name} A");
    (all, rest)
}

/// A straight line between the two rows around a place, or the nearest row.
fn at(rows: &[Row], place: fn(&Row) -> f64, x: f64, value: fn(&Row) -> f64) -> f64 {
    for pair in rows.windows(2) {
        let (from, to) = (place(&pair[0]), place(&pair[1]));
        if x <= to && to > from {
            let part = ((x - from) / (to - from)).max(0.0);
            return value(&pair[0]) + part * (value(&pair[1]) - value(&pair[0]));
        }
    }
    value(rows.last().unwrap())
}

fn volts(rows: &[Row], charge: f64) -> f64 {
    at(rows, |row| row.charge, charge, |row| row.volts)
}

/// The mean current of a discharge, in A.
fn current(rows: &[Row]) -> f64 {
    rows.last().unwrap().charge * 3600.0 / rows.last().unwrap().time
}

/// States of charge of the tables.
const POINTS: [f64; 20] = [
    0.0, 0.01, 0.02, 0.03, 0.04, 0.05, 0.07, 0.1, 0.15, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9,
    0.95, 0.98, 1.0,
];

/// The change of the voltage with temperature that is the default of the cell, at [`POINTS`].
/// The discharges do not tell it.
const ENTROPY: &str = "{interp1([0, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 1], [-0.30, -0.25, -0.20, -0.15, -0.10, -0.05, 0, 0], points), 'mV/K'}";

/// What the fit finds, with where it begins, its range and the factor to SI units. The shares and the
/// influence of the temperature are not among them, because a fit cannot change what decides a table of the cell.
const UNKNOWN: [(&str, &str, [f64; 3], f64); 5] = [
    ("growth", "1", [1.0, 0.1, 10.0], 1.0),
    ("fast_time", "s", [30.0, 1.0, 100.0], 1.0),
    ("slow_time", "s", [300.0, 100.0, 2000.0], 1.0),
    ("specific_heat", "J/(kg*K)", [1000.0, 300.0, 3000.0], 1.0),
    ("cooling", "K/W", [5.0, 0.5, 50.0], 1.0),
];

struct Cell {
    capacity: f64,
    open: Vec<f64>,
    factors: Vec<f64>,
    /// In Ohm, at half the charge.
    resistance: f64,
    /// Shares of the resistance that act at once and after some seconds.
    shares: [f64; 2],
    activation: f64,
    /// Values of [`UNKNOWN`], in its units.
    values: Vec<f64>,
}

impl Cell {
    /// The tables from the two slow discharges, and the defaults of the cell for the rest.
    fn read(slow: &[Row], hour: &[Row], hard: &[Row]) -> Self {
        let capacity = slow.last().unwrap().charge;
        let end = hour.last().unwrap().charge;
        let step = current(hour) - current(slow);
        // Two currents at the same charge give the resistance. In the first 0.3 A*hr the slow part has not
        // built up, so the value after them is used. The cell is up to 3 K warmer with 1C, which the
        // default law of the temperature takes out.
        let resistance = |charge: f64| {
            let charge = charge.clamp(0.3, end);
            let kelvin = at(hour, |row| row.charge, charge, |row| row.kelvin);
            let law = 0.3 + 0.7 * f64::exp(3000.0 * (1.0 / kelvin - 1.0 / 298.15));
            (volts(slow, charge) - volts(hour, charge)) / step / law
        };
        let charges = POINTS.map(|soc| capacity * (1.0 - soc));
        let open = |charge: f64| volts(slow, charge) + current(slow) * resistance(charge);
        let raw: Vec<f64> = charges.iter().map(|q| resistance(*q)).collect();
        let half = resistance(capacity / 2.0);

        // Temperature: the resistance with 5C relative to that with 1C at the same charge, and the closest law.
        let inner: Vec<f64> = (4..=26).map(|k| 0.25 * f64::from(k)).collect();
        let warm = |rows: &[Row], q: f64| at(rows, |row| row.charge, q, |row| row.kelvin);
        let drop = |rows: &[Row], q: f64| (open(q) - volts(rows, q)) / current(rows);
        let law = |a: f64, kelvin: f64| 0.3 + 0.7 * f64::exp(a * (1.0 / kelvin - 1.0 / 298.15));
        let error = |a: f64| {
            let own = |q: &f64| {
                drop(hard, *q) / drop(hour, *q) - law(a, warm(hard, *q)) / law(a, warm(hour, *q))
            };
            inner.iter().map(|q| own(q).powi(2)).sum::<f64>()
        };
        let activation = (0..=1500)
            .map(|k| 10.0 * f64::from(k))
            .min_by(|a, b| error(*a).total_cmp(&error(*b)))
            .unwrap();

        // How the resistance builds up after the start with 5C.
        let after = |time: f64| drop(hard, current(hard) * time / 3600.0);
        let settled = (1..100).map(|t| after(f64::from(t))).fold(0.0, f64::max);
        let shares = [after(0.5) / settled, (after(10.0) - after(0.5)) / settled];
        Self {
            capacity,
            resistance: half,
            shares,
            activation,
            open: charges.iter().map(|q| open(*q)).collect(),
            factors: falling(&raw).iter().map(|own| own / half).collect(),
            values: UNKNOWN.map(|own| own.2[0]).to_vec(),
        }
    }

    /// The cell in air of 26.5 degC, the temperature after each rest, with a constant current that ends at some time.
    fn simulation(&self, current: f64, end: f64, start: f64, stop: f64) -> Simulation {
        let list =
            |own: &[f64]| own.iter().map(|x| format!("{x:e}")).collect::<Vec<_>>().join(", ");
        let mut parameters = String::new();
        for ((name, unit, ..), value) in UNKNOWN.iter().zip(&self.values) {
            let _ = writeln!(parameters, "{name} = {{{value:e}, '{unit}'}};");
        }
        let text = format!(
            "component measured_cell
              parameters
                {parameters}
                points = [{points}];
              end
              components
                cell = propulsion.batteries.polymer_cell(capacity = {{{capacity:e}, 'A*hr'}},
                  discharge_rate = 15, soc_points = points, ocv = {{[{open}], 'V'}},
                  entropy = {ENTROPY}, resistance_factors = [{factors}], resistance = {{{resistance:e}, 'Ohm'}},
                  at_once = {at_once}, fast_share = {fast_share}, growth = growth, fast_time = fast_time,
                  slow_time = slow_time, activation = {{{activation}, 'K'}}, v_max = {{4.35, 'V'}},
                  v_min = {{3, 'V'}}, T_start = {{{start:e}, 'K'}}, mass = {{121, 'g'}},
                  specific_heat = specific_heat, cooling_resistance = cooling);
                profile = foundation.signal.sources.time_table(
                  t_table = {{[0, {end:e}, {after:e}, 1e6], 's'}},
                  y_table = {{[{current:e}, {current:e}, 0, 0], 'A'}});
                load = foundation.electrical.sources.controlled_current;
                ground = foundation.electrical.elements.reference;
                air = foundation.thermal.sources.constant_temperature(T0 = {{299.65, 'K'}});
                zero = foundation.thermal.elements.reference;
              end
              connections
                connect(profile.y, load.iT);
                connect(cell.p, load.p);
                connect(cell.n, load.n, ground.V);
                connect(cell.H, air.B);
                connect(air.A, zero.H);
              end
            end",
            points = list(&POINTS),
            capacity = self.capacity,
            open = list(&self.open),
            factors = list(&self.factors),
            resistance = self.resistance,
            at_once = self.shares[0],
            fast_share = self.shares[1],
            activation = self.activation,
            after = end + 0.01,
        );
        let mut project = Project::from_text("measured_cell.scape", &text);
        for pack in PACKS.split_whitespace() {
            let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs");
            project.add_path(packs.join(pack).join("models")).unwrap();
        }
        let model = project.model(Some("measured_cell"), &[]).unwrap_or_else(|own| panic!("{own}"));
        let model = model.compile(&CompileOptions::adjustable(&UNKNOWN.map(|own| own.0)));
        let options = Options { rtol: 1e-6, atol: 1e-6, ..Options::until(stop) };
        model.unwrap().simulate(&options).unwrap_or_else(|own| panic!("{own}"))
    }

    /// Finds [`UNKNOWN`] from the discharges with 1C and 5C and the rest after the latter.
    /// The voltage counts with 10 mV and the temperature with 1 K.
    fn fit(&mut self, hour: &[Row], hard: &[Row], rest: &[Row]) {
        let times = |rows: &[Row]| {
            let steps = (1..=34).map(|k| 0.2 * f64::from(k) * 3600.0 / current(rows));
            let mut times = vec![1.0, 3.0, 10.0];
            times.extend(steps.filter(|time| *time > 10.0));
            times
        };
        let measured = |rows: &[Row], times: &[f64]| {
            let points = |value: fn(&Row) -> f64| {
                times.iter().map(|t| (*t, at(rows, |row| row.time, *t, value))).collect::<Vec<_>>()
            };
            vec![
                Measurement {
                    deviation: Some(0.01),
                    ..Measurement::new("cell.cell_v", points(|row| row.volts))
                },
                Measurement {
                    deviation: Some(1.0),
                    ..Measurement::new("cell.T", points(|row| row.kelvin))
                },
            ]
        };
        let (slow_end, hard_end) = (hour.last().unwrap().time, hard.last().unwrap().time);
        let first = self.simulation(current(hour), slow_end, hour[0].kelvin, slow_end);
        let stop = rest.last().unwrap().time;
        let second = self.simulation(current(hard), hard_end, hard[0].kelvin, stop);
        let with_rest = [hard, rest].concat();
        let mut until_cool = times(hard);
        until_cool.extend([10.0, 30.0, 100.0, 300.0, 600.0, 1200.0, 1790.0].map(|t| hard_end + t));
        let trials =
            [(&first, measured(hour, &times(hour))), (&second, measured(&with_rest, &until_cool))];
        let unknown = UNKNOWN.map(|(name, _, [from, low, high], si)| {
            Unknown::new(name).from(from * si).within(low * si, high * si)
        });
        let found =
            fit(&trials, &unknown, &FitOptions { tolerance: 1e-6, ..FitOptions::default() })
                .unwrap();
        assert!(found.converged && found.undetermined.is_empty(), "{:?}", found.warnings);
        for ((value, own), (name, unit, _, si)) in
            self.values.iter_mut().zip(&found.parameters).zip(UNKNOWN)
        {
            *value = own.value / si;
            assert!(!own.is_at_bound, "`{name}` is {value} {unit}");
        }
    }
}

/// The closest values that do not rise, by least squares: neighbours in the wrong order get their
/// mean. The cell takes no others.
fn falling(values: &[f64]) -> Vec<f64> {
    let mut groups: Vec<Vec<f64>> = Vec::new();
    let mean = |own: &[f64]| own.iter().sum::<f64>() / own.iter().map(|_| 1.0).sum::<f64>();
    for value in values {
        let mut own = vec![*value];
        while let Some(last) = groups.pop_if(|last| mean(last) < mean(&own)) {
            own.extend(last);
        }
        groups.push(own);
    }
    groups.iter().flat_map(|own| vec![mean(own); own.len()]).collect()
}

/// How far the cell is from a discharge, up to 95 % of its charge.
struct Error {
    /// Mean without sign, and largest, in mV.
    volts: [f64; 2],
    /// The same in K, against the mean of the three places.
    kelvin: [f64; 2],
    /// Charge down to 3.0 V relative to the measured one, less one.
    charge: f64,
    /// Temperature at the end less that of the warmest place, in K.
    warmest: f64,
}

impl Cell {
    fn compare(&self, rows: &[Row]) -> Error {
        let (amps, last) = (current(rows), rows.last().unwrap());
        let mut run = self.simulation(amps, 1e5, rows[0].kelvin, 1e5);
        let (mut volts, mut kelvin) = (Vec::new(), Vec::new());
        let mut time = 0.0;
        for k in 1..=95 {
            time = 0.01 * f64::from(k) * last.time;
            run.advance_to(time).unwrap();
            let value = |name: &str| run.value(name, None).unwrap();
            volts.push(
                1e3 * (value("cell.cell_v") - at(rows, |row| row.time, time, |row| row.volts)),
            );
            kelvin.push(value("cell.T") - at(rows, |row| row.time, time, |row| row.kelvin));
        }
        while run.value("cell.cell_v", None).unwrap() > 3.0 {
            time += 1e-4 * last.time;
            run.advance_to(time).unwrap();
        }
        let size = |errors: &[f64]| {
            let mean = errors.iter().map(|own| own.abs()).sum::<f64>() / 95.0;
            [mean, errors.iter().fold(0.0, |most: f64, own| most.max(own.abs()))]
        };
        Error {
            volts: size(&volts),
            kelvin: size(&kelvin),
            charge: time / last.time - 1.0,
            warmest: run.value("cell.T", None).unwrap() - last.warmest,
        }
    }
}

/// The limits were set after the first comparison, a little above what it gave. Two things were changed after
/// it: the range of the fast time, at whose end the fit had stopped, and the number of points, for a
/// shorter run. The mean error with 9.1C was between 10 mV and 14 mV each time.
#[test]
fn a_cell_predicts_discharges_with_other_currents() {
    let (slow, _) = run("0.65");
    let (hour, _) = run("6.5");
    let (hard, rest) = run("32.5");
    let mut cell = Cell::read(&slow, &hour, &hard);
    cell.fit(&hour, &hard, &rest);
    eprintln!("{} Ohm, {:?}, {} K", cell.resistance, cell.shares, cell.activation);
    eprintln!("{:?} of {:?}", cell.values, UNKNOWN.map(|own| own.0));
    for (name, used) in [("6.5", true), ("32.5", true), ("13", false), ("59", false)] {
        let error = cell.compare(&run(name).0);
        let Error { volts, kelvin, charge, warmest } = error;
        let line = format!(
            "{name} A, used: {used}: {volts:.1?} mV, {kelvin:.2?} K, charge {:.2} %, {warmest:.1} K \
             from the warmest place",
            100.0 * charge
        );
        eprintln!("{line}");
        let close = volts[0] < 16.0 && volts[1] < 55.0 && kelvin[1] < 2.0;
        assert!(close && charge.abs() < 0.003 && warmest.abs() < 7.0, "{line}");
    }
}

/// A propeller in the air, with curves over the advance ratio.
fn propeller(curves: &[[f64; 3]], turns: f64, speed: f64) -> Bench {
    let column =
        |k: usize| curves.iter().map(|own| own[k].to_string()).collect::<Vec<_>>().join(", ");
    let sections = format!(
        "components
            shaft = constant_angular_velocity(w0 = {{{w:e}, 'rad/s'}});
            blade = propulsion.air.propeller(diameter = {{{DIAMETER}, 'm'}}, advance = [{}],
              C_T = [{}], C_P = [{}]);
            body = constant_velocity(v0 = {{{speed:e}, 'm/s'}});
          end
          connections
            connect(shaft.R, blade.A); connect(blade.P, body.R);
            connect(shaft.C, *); connect(body.C, *);
          end",
        column(0),
        column(1),
        column(2),
        w = 2.0 * PI * turns,
    );
    let mut bench = Bench::new(PACKS, &sections);
    bench.to(0.1);
    bench
}

/// Of the propeller with three blades, in m.
const DIAMETER: f64 = 0.3;
/// Of the air at the sea, in kg/m^3.
const SEA: f64 = 1.225;

/// The curves of one campaign predict thrust, power and efficiency of the same propeller in another one,
/// at other advance ratios and the same speed of the shaft. This compares the meaning of the coefficients,
/// the straight lines between their points and both campaigns with each other. It says nothing about
/// a propeller without measured curves.
#[test]
fn a_propeller_repeats_in_another_campaign() {
    let (mut curves, mut others) = (Vec::new(), Vec::new());
    for row in rows("propeller_advance.csv") {
        let own: Vec<f64> = row[1..5].iter().map(|text| text.parse().unwrap()).collect();
        if row[0] == "1" { curves.push([own[0], own[1], own[2]]) } else { others.push(own) }
    }
    assert_eq!((curves.len(), others.len()), (9, 4));
    let turns = 7050.0 / 60.0;
    // The last advance ratio is 0.007 beyond the curves, whose end holds there, and much of the thrust is gone.
    for (own, limits) in
        others.iter().zip([[0.01; 3], [0.03, 0.01, 0.02], [0.02; 3], [0.1, 0.03, 0.1]])
    {
        let [advance, thrust, power, efficiency] = own[..] else { panic!("{own:?}") };
        let bench = propeller(&curves, turns, advance * turns * DIAMETER);
        let force = thrust * SEA * turns.powi(2) * DIAMETER.powi(4);
        let watts = power * SEA * turns.powi(3) * DIAMETER.powi(5);
        let errors = [("thrust", force), ("power", watts), ("efficiency", efficiency)]
            .map(|(name, measured)| bench.value(&format!("blade.{name}")) / measured - 1.0);
        eprintln!("J = {advance}: {force:.2} N, {watts:.0} W, errors {errors:.4?}");
        assert!(errors.iter().zip(limits).all(|(own, most)| own.abs() < most), "{errors:?}");
    }
}

/// Coefficients from one speed of the shaft predict the thrust and the torque at all others, in still air. The source
/// does not state the diameter; any one gives the same answer, because it cancels. The limit is a little above the
/// largest difference, 7.5 %. The source shows jumps of up to 8 % between neighbouring speeds, which no smooth curve follows.
#[test]
fn one_speed_predicts_the_others_in_still_air() {
    for (blades, speed) in [("4", 8900.0), ("5", 8300.0)] {
        let rows: Vec<[f64; 3]> = rows("propeller_hover.csv")
            .iter()
            .filter(|row| row[0] == blades)
            .map(|row| [1, 2, 3].map(|k: usize| row[k].parse().unwrap()))
            .collect();
        let [_, thrust, torque] = *rows.iter().find(|own| own[0] == speed).unwrap();
        let turns = speed / 60.0;
        let c_t = thrust / (SEA * turns.powi(2) * DIAMETER.powi(4));
        let c_p = 2.0 * PI * torque / (SEA * turns.powi(2) * DIAMETER.powi(5));
        let mut worst = [0.0_f64; 2];
        let mut sums = [0.0; 2];
        for own in &rows {
            let bench = propeller(&[[0.0, c_t, c_p], [0.01, c_t, c_p]], own[0] / 60.0, 0.0);
            let errors = [
                bench.value("blade.thrust") / own[1] - 1.0,
                bench.value("blade.torque") / own[2] - 1.0,
            ];
            for k in 0..2 {
                worst[k] = worst[k].max(errors[k].abs());
                sums[k] += errors[k].abs();
            }
        }
        let count = f64::from(u32::try_from(rows.len()).unwrap() - 1);
        eprintln!("{blades} blades: largest {worst:.4?}, mean {:.4?}", sums.map(|own| own / count));
        assert!(worst.iter().all(|own| *own < 0.08), "{blades} blades: {worst:?}");
    }
}

/// Curves over the speed of the shaft, from every second measured speed, predict the speeds between them in still air.
/// The limit was set after the first comparison. The largest difference is the torque of four blades at 6500 rpm, where
/// the coefficient of the source itself is 7 % to 8 % below those at its neighbours.
#[test]
fn curves_over_the_speed_predict_the_speeds_between() {
    for blades in ["4", "5"] {
        let rows: Vec<[f64; 3]> = rows("propeller_hover.csv")
            .iter()
            .filter(|row| row[0] == blades)
            .map(|row| [1, 2, 3].map(|k: usize| row[k].parse().unwrap()))
            .collect();
        let list = |value: &dyn Fn(&[f64; 3]) -> f64| {
            rows.iter().step_by(2).map(|own| value(own).to_string()).collect::<Vec<_>>().join(", ")
        };
        let scale = |own: &[f64; 3]| SEA * (own[0] / 60.0).powi(2) * DIAMETER.powi(4);
        let c_t = list(&|own| own[1] / scale(own));
        let c_p = list(&|own| 2.0 * PI * own[2] / (scale(own) * DIAMETER));
        let speeds = list(&|own| own[0]);
        let (mut errors, end) = (Vec::new(), rows.len() - 1);
        for own in rows[..end].iter().skip(1).step_by(2) {
            let sections = format!(
                "components
                    shaft = constant_angular_velocity(w0 = {{{w:e}, 'rad/s'}});
                    blade = propulsion.air.propeller(diameter = {{{DIAMETER}, 'm'}}, axes = propulsion.air.curve_axes.speed,
                      advance = [0, 0.01], speed_points = {{[{speeds}], 'rpm'}}, C_T_tips = [{c_t}; {c_t}], C_P_tips = [{c_p}; {c_p}]);
                    body = constant_velocity(v0 = {{0, 'm/s'}});
                  end
                  connections
                    connect(shaft.R, blade.A); connect(blade.P, body.R);
                    connect(shaft.C, *); connect(body.C, *);
                  end",
                w = 2.0 * PI * own[0] / 60.0,
            );
            let mut bench = Bench::new(PACKS, &sections);
            bench.to(0.1);
            errors.push([
                bench.value("blade.thrust") / own[1] - 1.0,
                bench.value("blade.torque") / own[2] - 1.0,
            ]);
        }
        eprintln!("{blades} blades, {} speeds: {errors:.4?}", errors.len());
        let mean = [0, 1].map(|k| {
            errors.iter().map(|own| own[k].abs()).sum::<f64>()
                / errors.iter().map(|_| 1.0).sum::<f64>()
        });
        eprintln!("mean {mean:.4?}");
        assert!(errors.len() >= 5 && errors.iter().flatten().all(|own| own.abs() < 0.09));
        assert!(mean.iter().all(|own| *own < 0.03), "{mean:?}");
    }
}
