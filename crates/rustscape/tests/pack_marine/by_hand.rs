//! The default float of the package, calculated without it.

use std::f64::consts::PI;

/// Mass with the added mass at infinite frequency, buoyancy, and the memory.
pub const INERTIA: f64 = 400e3;
pub const STIFFNESS: f64 = 800e3;
const PEAK: f64 = 100e3;
const W_PEAK: f64 = 1.2;
const WIDTH: f64 = 1.2;

/// Damping by waves, and added mass of the memory, from its two equations with complex
/// numbers: `q = peak width v i w/((i w)^2 + width i w + w_peak^2)`.
pub fn radiation(w: f64) -> (f64, f64) {
    let (real, imaginary) = (W_PEAK * W_PEAK - w * w, WIDTH * w);
    let share = PEAK * WIDTH * w / (real * real + imaginary * imaginary);
    (share * imaginary, share * real / w)
}

/// Force of a wave of 1 m amplitude, from the energy that the body sends out as waves:
/// a round body in deep water meets the waves of a front of `1/k`.
pub fn force(w: f64) -> f64 {
    let (density, gravity) = (1025.0, 9.80665);
    // The most that a round body can take is the power of a front of a length/(2 pi).
    let speed = gravity / (2.0 * w);
    let power = 0.5 * density * gravity * speed * (gravity / (w * w));
    (8.0 * radiation(w).0 * power).sqrt()
}

/// Impedance of the float in heave: force by velocity.
pub fn impedance(w: f64) -> (f64, f64) {
    let (radiated, more) = radiation(w);
    (radiated, w * (INERTIA + more) - STIFFNESS / w)
}

/// Mean power that a take-off with a damping and a stiffness takes from a wave.
pub fn power(w: f64, height: f64, damping: f64, stiffness: f64) -> f64 {
    let (r, x) = impedance(w);
    0.5 * damping * speed(w, height, r + damping, x - stiffness / w).powi(2)
}

fn speed(w: f64, height: f64, real: f64, imaginary: f64) -> f64 {
    force(w) * height / real.hypot(imaginary)
}

/// Amplitude of the velocity with such a take-off.
pub fn velocity(w: f64, height: f64, damping: f64, stiffness: f64) -> f64 {
    let (r, x) = impedance(w);
    speed(w, height, r + damping, x - stiffness / w)
}

/// The float with a damper and a brake that holds it for `hold` each time that its velocity
/// crosses zero, in a wave `height cos(w t)`, by the method of Runge and Kutta with
/// steps that end at each event. Returns the mean power of the damper over the last period and the
/// height at the end.
pub fn latched(w: f64, height: f64, damping: f64, hold: f64, periods: usize) -> (f64, f64) {
    let push = force(w) * height;
    let rates = |t: f64, x: &[f64; 5], held: bool| -> [f64; 5] {
        let [z, v, q, s, _] = *x;
        let v = if held { 0.0 } else { v };
        let pull = push * (w * t).cos() - STIFFNESS * z - q - damping * v;
        [
            v,
            if held { 0.0 } else { pull / INERTIA },
            WIDTH * (PEAK * v - q) - W_PEAK * W_PEAK * s,
            q,
            damping * v * v,
        ]
    };
    let step = |t: f64, x: &[f64; 5], h: f64, held: bool| -> [f64; 5] {
        let at = |k: &[f64; 5], h: f64| -> [f64; 5] { std::array::from_fn(|i| x[i] + h * k[i]) };
        let a = rates(t, x, held);
        let b = rates(t + h / 2.0, &at(&a, h / 2.0), held);
        let c = rates(t + h / 2.0, &at(&b, h / 2.0), held);
        let d = rates(t + h, &at(&c, h), held);
        std::array::from_fn(|i| x[i] + h / 6.0 * (a[i] + 2.0 * b[i] + 2.0 * c[i] + d[i]))
    };
    let period = 2.0 * PI / w;
    let finish = period * f64::from(u32::try_from(periods).unwrap());
    let (mut t, mut x) = (0.0, [0.0; 5]);
    // Until when it is held, and the direction in which it moved.
    let (mut until, mut direction) = (None, 0.0);
    let mut before = None;
    while t < finish {
        let mut h = 1e-3_f64.min(finish - t);
        if before.is_none() && t + h > finish - period {
            h = finish - period - t;
        }
        if let Some(end) = until {
            h = h.min(end - t);
            x = step(t, &x, h, true);
            t += h;
            if t >= end - 1e-12 {
                until = None;
            }
        } else {
            let mut next = step(t, &x, h, false);
            if direction * next[1] < 0.0 {
                // The velocity crosses zero within this step.
                let (mut low, mut high) = (0.0, h);
                for _ in 0..60 {
                    let middle = f64::midpoint(low, high);
                    if direction * step(t, &x, middle, false)[1] > 0.0 {
                        low = middle;
                    } else {
                        high = middle;
                    }
                }
                h = high;
                next = step(t, &x, h, false);
                next[1] = 0.0;
                until = Some(t + h + hold);
                direction = 0.0;
            } else if next[1].abs() > 5e-3 {
                direction = next[1].signum();
            }
            x = next;
            t += h;
        }
        if before.is_none() && t >= finish - period - 1e-9 {
            before = Some(x[4]);
        }
    }
    ((x[4] - before.unwrap()) / period, x[0])
}

/// The float with a cylinder of 200 mm, a rod of 90 mm, four check valves and an accumulator,
/// in a wave `cos(w t)` that grows for 8 s, in small steps. `high` and `low` are the mean pressures
/// and `flow` what the motor takes. Returns the mean power into the cylinder over the last 8 s.
pub fn pumping(w: f64, high: f64, low: f64, flow: f64) -> f64 {
    const AIR: f64 = 101_325.0;
    let (step, push) = (2e-5, force(w));
    let below = PI / 4.0 * 0.04;
    let above = below - PI / 4.0 * 0.0081;
    // The oil of the package: its bulk modulus, and 0.5 % of air.
    let yields = |p: f64| 1.0 / 1.5e9 + 0.005 / 1.4 / p * (AIR / p).powf(1.0 / 1.4);
    let valve = |dp: f64| {
        let share = ((dp - 0.2e5) / 0.8e5).clamp(0.0, 1.0);
        0.64 * 2e-3 * share * (2.0 * dp.max(0.0) / 860.0).sqrt()
    };
    // Gas of 300 l at 50 bar.
    let gas = 0.3 * 50e5 / high;
    let (mut z, mut v, mut q, mut s) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    let (mut pull, mut thrust, mut more, mut energy) = (low, low, 0.0_f64, 0.0);
    let steps = 3_200_000;
    for k in 0..steps {
        let t = step * f64::from(k);
        let p = high * (gas / (gas - more)).powf(1.4);
        let (first, second) = (valve(pull - p), valve(thrust - p));
        more += step * (first + second - flow - 0.05 * more);
        let f = pull * above - thrust * below + AIR * (below - above) + 3e3 * (v / 0.02).tanh();
        let wave = (t / 8.0).min(1.0) * push * (w * t).cos();
        v += step * (wave - STIFFNESS * z - q - f) / INERTIA;
        z += step * v;
        let leak = 0.5e-11 * (pull - thrust);
        let rate = above * v - first + valve(low - pull) - leak;
        pull += step * rate / (0.01 + above * (2.0 - z)) / yields(pull);
        let rate = -below * v - second + valve(low - thrust) + leak;
        thrust += step * rate / (0.01 + below * (2.0 + z)) / yields(thrust);
        q += step * (WIDTH * (PEAK * v - q) - W_PEAK * W_PEAK * s);
        s += step * q;
        if k >= steps - 400_000 {
            energy += step * f * v;
        }
    }
    energy / 8.0
}

/// The place at which a function with one maximum is largest.
pub fn largest(mut low: f64, mut high: f64, f: impl Fn(f64) -> f64) -> f64 {
    for _ in 0..200 {
        let (a, b) = (low + (high - low) / 3.0, high - (high - low) / 3.0);
        if f(a) < f(b) { low = a } else { high = b }
    }
    f64::midpoint(low, high)
}
