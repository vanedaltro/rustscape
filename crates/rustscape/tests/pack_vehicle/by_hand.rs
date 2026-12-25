//! What the car needs on a cycle, calculated backwards from the road.
//!
//! The car has exactly the speed of the cycle. For short pieces of time, the
//! forces at the road give the torque of the machine. The currents are found by
//! a search for the smallest ones, the losses of the inverter by adding up its
//! three phases over a turn, and the current of the battery from its power. This
//! shares no code with the package and reads nothing from the simulation. All
//! numbers are the defaults of the package, written down again.

use std::f64::consts::PI;

const MASS: f64 = 1600.0;
const DRAG: f64 = 0.6 * 0.65;
const RADIUS: f64 = 0.31;
/// Inertia of the wheels of one axle.
const WHEELS: f64 = 1.8;
const RATIO: f64 = 9.0;
const TEETH: f64 = 0.98 * 0.98;
const ROTOR: f64 = 0.03;
/// Friction of the machine and of the bearings in the gear.
const FRICTION: f64 = 2e-3;
const POLES: f64 = 4.0;
const R_S: f64 = 0.01;
const L_D: f64 = 0.15e-3;
const L_Q: f64 = 0.35e-3;
const AUX: f64 = 300.0;
const STEP: f64 = 0.05;

/// Energies in joules.
#[derive(Debug, Default)]
pub struct Energies {
    /// What leaves the terminals of the battery.
    pub battery: f64,
    pub aux: f64,
    pub joints: f64,
    pub inverter: f64,
    pub machine: f64,
    pub gears: f64,
    pub tyres: f64,
    pub brakes: f64,
    pub air: f64,
}

/// A straight line through the points of a table.
fn table(points: &[(f64, f64)], at: f64) -> f64 {
    let above = points.iter().position(|(x, _)| *x > at).unwrap_or(points.len() - 1).max(1);
    let ((x0, y0), (x1, y1)) = (points[above - 1], points[above]);
    y0 + (y1 - y0) * (at - x0) / (x1 - x0)
}

/// Voltages and energies of the devices at 25 and 150 degC: switch, diode, and
/// the energy of all three edges in mJ at 600 V.
const CURRENTS: [f64; 6] = [0.0, 10.0, 50.0, 100.0, 200.0, 400.0];
const SWITCH: [[f64; 6]; 2] =
    [[0.0, 0.85, 1.15, 1.35, 1.7, 2.3], [0.0, 0.75, 1.15, 1.45, 2.0, 3.0]];
const DIODE: [[f64; 6]; 2] = [[0.0, 0.85, 1.2, 1.45, 1.8, 2.35], [0.0, 0.65, 1.05, 1.35, 1.8, 2.5]];
const EDGES: [[f64; 6]; 2] =
    [[0.0, 3.5, 11.0, 20.5, 39.0, 77.0], [0.0, 6.0, 18.5, 34.0, 62.0, 117.0]];

fn device(rows: &[[f64; 6]; 2], current: f64, celsius: f64) -> f64 {
    let value = |row: &[f64; 6]| {
        let points: Vec<(f64, f64)> = CURRENTS.into_iter().zip(*row).collect();
        table(&points, current)
    };
    let warm = (celsius - 25.0) / 125.0;
    value(&rows[0]) * (1.0 - warm) + value(&rows[1]) * warm
}

/// Losses of the inverter for voltages and currents along the axes of the rotor:
/// the sum of three half bridges, on average over a turn.
pub fn inverter_loss(v: [f64; 2], i: [f64; 2], v_dc: f64, celsius: f64) -> f64 {
    const TURN: u32 = 60;
    let mut loss = 0.0;
    for k in 0..TURN {
        // The three phases pass the same angles, one after the other.
        let (sin, cos) = (2.0 * PI * (f64::from(k) + 0.5) / f64::from(TURN)).sin_cos();
        let phase = |x: [f64; 2]| f64::sqrt(2.0 / 3.0) * (x[0] * cos - x[1] * sin);
        let (voltage, current) = (phase(v), phase(i));
        // How long the phase is connected to the side on which a switch carries it.
        let share = 0.5 + voltage * current.signum() / v_dc;
        let size = current.abs();
        loss += size
            * (share * device(&SWITCH, size, celsius)
                + (1.0 - share) * device(&DIODE, size, celsius));
        loss += 1e4 * 1e-3 * device(&EDGES, size, celsius) * v_dc / 600.0;
    }
    3.0 * loss / f64::from(TURN)
}

/// The smallest currents for a torque whose voltage is possible.
pub fn currents(torque: f64, w: f64, v_dc: f64) -> [f64; 2] {
    let psi = f64::sqrt(1.5) * 0.075;
    let across = |i_d: f64| torque / (POLES * (psi + (L_D - L_Q) * i_d));
    let size = |i_d: f64| i_d.hypot(across(i_d));
    let (mut low, mut high) = (-600.0, 0.0);
    for _ in 0..60 {
        let (a, b) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
        if size(a) < size(b) { high = b } else { low = a }
    }
    let most = 0.92 * f64::sqrt(1.5) * v_dc / 2.0;
    let possible = |i_d: f64| POLES * w * (psi + L_D * i_d).hypot(L_Q * across(i_d)) <= most;
    if !possible(high) {
        // More field against the magnets lowers the voltage.
        let (mut too_little, mut enough) = (high, -600.0);
        assert!(possible(enough), "{torque} N*m at {w} rad/s need too much voltage");
        for _ in 0..60 {
            let middle = f64::midpoint(too_little, enough);
            if possible(middle) { enough = middle } else { too_little = middle }
        }
        high = enough;
    }
    [high, across(high)]
}

/// The battery: 36 rows of 96 cells of 5 A*hr at 25 degC, and the cables.
struct Battery {
    soc: f64,
    /// Voltages of the two pairs of a cell.
    pairs: [f64; 2],
}

impl Battery {
    /// Voltage of all cells without a current now, and the resistance R0 of all.
    fn state(&self) -> (f64, f64) {
        let ocv = table(&[(0.8, 4.03), (0.9, 4.09), (1.0, 4.19)], self.soc);
        (96.0 * (ocv + self.pairs[0] + self.pairs[1]), 0.022 * 96.0 / 36.0)
    }

    /// Gives a power for one step. Returns the voltage and the current.
    fn give(&mut self, power: f64) -> (f64, f64) {
        let (inside, resistance) = self.state();
        let all = resistance + 0.01;
        let current = (inside - f64::sqrt(inside * inside - 4.0 * all * power)) / (2.0 * all);
        let cell = -current / 36.0;
        self.soc += cell * STEP / 18_000.0;
        for (pair, capacitance) in self.pairs.iter_mut().zip([1000.0, 50_000.0]) {
            *pair += (cell - *pair / 0.011) * STEP / capacitance;
        }
        (inside - all * current, current)
    }
}

/// Torque that all wheels together need from the car, and the speed of the front
/// wheels. Adds the losses at the road.
fn road(v: f64, a: f64, sum: &mut Energies) -> (f64, f64) {
    let air = DRAG * v * v;
    let pull = MASS * a + air;
    let front = (MASS * 9.81 * 1.5 - 0.55 * pull) / 2.6;
    let rear = MASS * 9.81 - front;
    let roll = 0.01 + 1.6e-6 * v * v;
    let rear_force = -roll * rear - WHEELS * a / RADIUS / RADIUS;
    let front_force = pull - rear_force;
    // Small slips follow the start of the curve of the tyre.
    let slip = |force: f64, load: f64| force / (10.0 * 1.9 * load);
    let wheel = v * (1.0 + slip(front_force, front)) / RADIUS;
    let torque = front_force * RADIUS + roll * front * RADIUS + WHEELS * a / RADIUS;
    sum.air += air * v * STEP;
    sum.tyres += STEP
        * v
        * (roll * (front + rear)
            + front_force * slip(front_force, front)
            + rear_force * slip(rear_force, rear));
    (torque, wheel)
}

/// Torque of the field for a torque at the wheels, and what the brakes have to do.
fn shaft(needed: f64, wheel: f64, a: f64, sum: &mut Energies) -> f64 {
    let w = RATIO * wheel;
    let turning = ROTOR * RATIO * a / RADIUS;
    let mut torque = needed / RATIO;
    if torque < 0.0 {
        // The machine brakes less and less below 75 rad/s, and not below 25 rad/s.
        let most = ((w - 25.0) / 50.0).clamp(0.0, 1.0) * f64::min(220.0, 50e3 / w.max(25.0));
        let electric = f64::max(torque * TEETH, -most);
        sum.brakes += STEP * wheel * (electric / TEETH - torque) * RATIO;
        torque = electric / TEETH;
    }
    let passed = if torque > 0.0 { torque / TEETH } else { torque * TEETH };
    sum.gears += STEP * w * (passed - torque).abs() + STEP * 1e-3 * w * w;
    passed + turning + FRICTION * w
}

/// Follows a cycle, given as the speed and the acceleration at a time.
pub fn follow(cycle: impl Fn(f64) -> (f64, f64), duration: f64) -> Energies {
    let mut sum = Energies::default();
    let mut battery = Battery { soc: 0.9, pairs: [0.0; 2] };
    let (mut v_dc, mut warmth) = (battery.state().0, 0.0);
    let mut time = STEP / 2.0;
    while time < duration {
        let (v, a) = cycle(time);
        let (mut power, mut lost) = (0.0, 0.0);
        if v > 0.0 {
            let (needed, wheel) = road(v, a, &mut sum);
            let torque = shaft(needed, wheel, a, &mut sum);
            let w = RATIO * wheel;
            let i = currents(torque, w, v_dc);
            let psi = f64::sqrt(1.5) * 0.075;
            let u =
                [R_S * i[0] - POLES * w * L_Q * i[1], R_S * i[1] + POLES * w * (L_D * i[0] + psi)];
            let copper = R_S * (i[0] * i[0] + i[1] * i[1]);
            lost = inverter_loss(u, i, v_dc, 25.0 + warmth);
            power = torque * w + copper + lost;
            sum.machine += STEP * (copper + 1e-3 * w * w);
        }
        warmth += STEP * (lost - warmth / 0.02) / 3000.0;
        let (voltage, current) = battery.give(power + AUX);
        v_dc = voltage;
        sum.inverter += STEP * lost;
        sum.joints += STEP * 0.01 * current * current;
        sum.battery += STEP * (power + AUX);
        sum.aux += STEP * AUX;
        time += STEP;
    }
    sum
}
