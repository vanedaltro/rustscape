//! The currents of a brushless motor within a step of its bridge, integrated in small pieces. It is a reference
//! for the averages of `propulsion.motors.commutation`, whose equations it does not use: it has no assumption about
//! the shape of the currents.

use std::f64::consts::PI;

/// Voltage of the diodes.
const V_DIODE: f64 = 0.8;

/// A motor at a constant speed.
pub struct Steps {
    /// Inductance and resistance of a winding with its switch.
    pub l: f64,
    pub r: f64,
    pub w: f64,
    pub pairs: f64,
    /// Voltage of two windings by the rotation.
    pub e: f64,
}

/// Averages over two steps.
#[derive(Debug, Default, Clone, Copy)]
pub struct Averages {
    /// Current that makes the torque, which is the torque divided by 2 K.
    pub torque: f64,
    /// Current of the supply.
    pub supply: f64,
    /// Size of the largest current of the three.
    pub measured: f64,
    /// Sum of the squares of the three currents.
    pub squares: f64,
    /// Current in the diodes.
    pub diodes: f64,
}

impl Steps {
    /// With the average voltage `given` between two windings, from the supply `volts`.
    pub fn at(&self, given: f64, volts: f64) -> Averages {
        const PIECES: u32 = 400;
        let step = PI / (3.0 * self.pairs * self.w);
        let dt = step / f64::from(PIECES);
        let drive = given - self.e;
        // 1 if the motor drives, and -1 if it brakes.
        let way = if drive < 0.0 { -1.0 } else { 1.0 };
        let share = given / volts;
        let mut stays = drive.abs() / (2.0 * self.r);
        let settled = 20.0 * self.l / (self.r * step) + 4.0;
        let rounds = 2 * (1..1000).find(|pairs| f64::from(2 * pairs) >= settled).unwrap();
        let mut sum = Averages::default();
        for round in 0..rounds + 2 {
            // In turns, a winding of the lower side ends at the upper diode, which gives to the supply, and the other way.
            let upper = round % 2 == 1;
            let size = if upper { 2.0 * volts - given } else { given } + 2.0 * V_DIODE;
            let mut old = stays;
            for piece in 0..PIECES {
                let now = (f64::from(piece) + 0.5) / f64::from(PIECES);
                let slope = |x: f64| {
                    -((size + way * self.e * (1.0 - 2.0 * now)) / 3.0 + self.r * x) / self.l
                };
                let next = if old > 0.0 {
                    (old + dt * slope(old + dt / 2.0 * slope(old))).max(0.0)
                } else {
                    0.0
                };
                let x = f64::midpoint(old, next);
                // 2 L j' + 2 R j = V - E + R x + L x'
                let push = (drive.abs() + self.r * x + self.l * (next - old) / dt) / 2.0;
                let rate = |j: f64| (push - self.r * j) / self.l;
                let after = stays + dt * rate(stays + dt / 2.0 * rate(stays));
                let j = f64::midpoint(stays, after);
                (old, stays) = (next, after);
                if round >= rounds {
                    let part = 0.5 / f64::from(PIECES);
                    // The voltage of the old winding goes from one end to the other.
                    sum.torque += part * way * (j - now * x);
                    sum.measured += part * j;
                    sum.squares += part * (j * j + (j - x) * (j - x) + x * x);
                    sum.diodes += part * x;
                    // The pulses are on the upper side: there the old winding is missing if it came from there.
                    let missing = if upper == (way < 0.0) { x } else { 0.0 };
                    sum.supply +=
                        part * (share * way * (j - missing) - if upper { x } else { 0.0 });
                }
            }
        }
        sum
    }
}
