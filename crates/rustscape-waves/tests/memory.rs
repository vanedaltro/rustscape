//! Memories against tables, convolutions and exact answers.

#![allow(clippy::cast_precision_loss)]

use std::f64::consts::PI;
use std::path::Path;

use rustscape_waves::{
    Coefficients, Complex, FitOptions, Kernel, Matrix, Memory, ReadOptions, open,
};

fn table(name: &str) -> Coefficients {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
    open(&path, &ReadOptions::default()).unwrap()
}

/// The sphere of the example without its false bands.
fn sphere() -> Coefficients {
    let own = table("../../docs/examples/water/sphere");
    own.repair(&own.check()).unwrap().coefficients
}

fn options(error: f64) -> FitOptions {
    FitOptions { error, ..FitOptions::default() }
}

/// The least eigenvalue of a symmetric matrix, by bisection with Sylvester's
/// law of inertia: how many pivots of a shifted matrix are negative.
fn least(own: &Matrix) -> f64 {
    let count = own.rows();
    let below = |shift: f64| {
        let mut list: Vec<Vec<f64>> = (0..count).map(|i| own.row(i).to_vec()).collect();
        for (i, row) in list.iter_mut().enumerate() {
            row[i] -= shift;
        }
        for k in 0..count {
            if list[k][k] < 0.0 {
                return true;
            }
            for i in k + 1..count {
                let factor = list[i][k] / list[k][k].max(1e-300);
                for j in k..count {
                    list[i][j] -= factor * list[k][j];
                }
            }
        }
        false
    };
    let size = own.values().iter().fold(0.0, |most: f64, own| most.max(own.abs()));
    let (mut low, mut high) = (-size * count as f64, size * count as f64);
    for _ in 0..80 {
        let middle = f64::midpoint(low, high);
        if below(middle) { high = middle } else { low = middle }
    }
    low
}

/// Checks the proof, and then the damping itself from very low to very high
/// frequencies.
fn passive(own: &Memory) {
    assert!(own.is_passive());
    for k in 0..400 {
        let frequency = 10.0_f64.powf(-3.0 + 7.0 * f64::from(k) / 399.0);
        let (damping, _) = own.at(frequency);
        let size = damping.values().iter().fold(0.0, |most: f64, own| most.max(own.abs()));
        assert!(least(&damping) >= -1e-9 * size, "{frequency}");
    }
}

#[test]
fn a_known_system_comes_back() {
    // Two pairs of states that act on two motions make a table without errors.
    let frequencies: Vec<f64> = (1..=200).map(|k| 0.1 * f64::from(k)).collect();
    let pairs = [(1.0, 0.9, [300.0, 150.0]), (1.9, 1.6, [-120.0, 210.0])];
    let mut own = table("tests/data/two_bodies.nc");
    let infinite = [[5000.0, 800.0], [800.0, 3000.0]];
    own.bodies.truncate(1);
    (own.directions, own.excitation, own.froude_krylov) = (Vec::new(), Vec::new(), None);
    (own.added_mass, own.damping) = (Vec::new(), Vec::new());
    for w in &frequencies {
        let (mut mass, mut damping) = (Matrix::zeros(6, 6), Matrix::zeros(6, 6));
        for i in 0..2 {
            for j in 0..2 {
                let mut sum = Complex::ZERO;
                for (place, loss, feel) in pairs {
                    let below = Complex::new(place * place - w * w, w * loss);
                    let above = Complex::new(0.0, w * feel[i] * feel[j]);
                    let value = above * below.conjugate();
                    sum = sum + value.times(1.0 / (below.size() * below.size()));
                }
                damping[(2 * i, 2 * j)] = sum.re;
                mass[(2 * i, 2 * j)] = infinite[i][j] + sum.im / w;
            }
        }
        own.added_mass.push(mass);
        own.damping.push(damping);
    }
    own.frequencies = frequencies;
    let memory = Memory::fit(&own, &[0, 2], &options(2e-3)).unwrap();
    assert!(memory.states() <= 8, "{}", memory.states());
    assert!(memory.errors.mean < 1e-3 && memory.errors.added_mass < 2e-3, "{:?}", memory.errors);
    for i in 0..2 {
        for j in 0..2 {
            let gap = memory.added_mass_infinite[(i, j)] - infinite[i][j];
            assert!(gap.abs() < 1e-3 * 5000.0);
        }
    }
    passive(&memory);
}

/// The height of the sphere after a drop from one metre, from the table alone:
/// the equation of Cummins, which is an algebraic one for each frequency.
fn exact(own: &Coefficients, mass: f64, infinite: f64, times: &[f64]) -> Vec<f64> {
    let stiffness = own.bodies[0].stiffness.as_ref().unwrap()[(2, 2)];
    let last = own.frequencies.len() - 1;
    let step = 1e-3;
    // The real part of the transform of the velocity. Above the table there is
    // only the added mass at infinite frequency.
    let transform: Vec<(f64, f64)> = (1..200_000)
        .map(|k| {
            let w = step * f64::from(k);
            let above = own.frequencies.partition_point(|own| *own <= w);
            let (added, damping) = if above > last {
                (infinite, 0.0)
            } else if above == 0 {
                let part = w / own.frequencies[0];
                (own.added_mass[0][(2, 2)], own.damping[0][(2, 2)] * part)
            } else {
                let (a, b) = (own.frequencies[above - 1], own.frequencies[above]);
                let part = (w - a) / (b - a);
                let mix = |list: &[Matrix]| {
                    list[above - 1][(2, 2)] * (1.0 - part) + list[above][(2, 2)] * part
                };
                (mix(&own.added_mass), mix(&own.damping))
            };
            // v = -K/(i*w) / (i*w*(m + a) + b + K/(i*w)) for a drop of one metre.
            let under = Complex::new(stiffness - w * w * (mass + added), w * damping);
            (w, -stiffness * under.re / (under.size() * under.size()))
        })
        .collect();
    // The height is one plus the integral of the velocity.
    times
        .iter()
        .map(|time| {
            let sum: f64 = transform.iter().map(|(w, own)| own * (w * time).sin() / w).sum();
            1.0 + 2.0 / PI * step * (sum + 0.5 * -time)
        })
        .collect()
}

/// The same drop with the memory, by the classic method of Runge and Kutta. Also
/// checks that the energy never grows.
fn drop(own: &Coefficients, memory: &Memory, mass: f64, times: &[f64]) -> Vec<f64> {
    let stiffness = own.bodies[0].stiffness.as_ref().unwrap()[(2, 2)];
    let inertia = mass + memory.added_mass_infinite[(0, 0)];
    let count = memory.states();
    let slope = |y: &[f64]| -> Vec<f64> {
        let mut own = vec![y[1], -stiffness * y[0]];
        for i in 0..count {
            own[1] -= memory.input[(i, 0)] * y[2 + i];
            let row: f64 = memory.state.row(i).iter().zip(&y[2..]).map(|(a, b)| a * b).sum();
            own.push(row + memory.input[(i, 0)] * y[1]);
        }
        own[1] /= inertia;
        own
    };
    let energy = |y: &[f64]| {
        let states: f64 = y[2..].iter().map(|own| own * own).sum();
        0.5 * (stiffness * y[0] * y[0] + inertia * y[1] * y[1] + states)
    };
    let add = |y: &[f64], k: &[f64], h: f64| -> Vec<f64> {
        y.iter().zip(k).map(|(a, b)| a + h * b).collect()
    };
    let step = 0.005;
    let mut now = vec![0.0; 2 + count];
    now[0] = 1.0;
    let (mut time, mut found, mut last) = (0.0, Vec::new(), energy(&now));
    for wanted in times {
        while time < wanted - 1e-9 {
            let a = slope(&now);
            let b = slope(&add(&now, &a, 0.5 * step));
            let c = slope(&add(&now, &b, 0.5 * step));
            let d = slope(&add(&now, &c, step));
            for i in 0..now.len() {
                now[i] += step / 6.0 * (a[i] + 2.0 * b[i] + 2.0 * c[i] + d[i]);
            }
            time += step;
            let left = energy(&now);
            assert!(left <= last * (1.0 + 1e-9), "{time}");
            last = left;
        }
        found.push(now[0]);
    }
    found
}

/// Heights of the example after a drop from one metre, every two seconds. The
/// test of the example in `rustscape-cli` has them too.
const HEIGHTS: [f64; 10] =
    [-0.82665, 0.51696, -0.28495, 0.13055, -0.02684, -0.03805, 0.0705, -0.08216, 0.08015, -0.07065];

#[test]
fn a_dropped_sphere_follows_the_exact_answer() {
    // The scenario of the specification: within 1 percent of the drop.
    let own = sphere();
    let mass = own.density * own.bodies[0].volume.unwrap();
    let times: Vec<f64> = (0..=80).map(|k| 0.25 * f64::from(k)).collect();
    for error in [0.03, 0.01] {
        let memory = Memory::fit(&own, &[2], &options(error)).unwrap();
        assert!(memory.reached, "{:?}", memory.errors);
        assert!(memory.states() <= if error > 0.02 { 4 } else { 10 }, "{}", memory.states());
        passive(&memory);
        let exact = exact(&own, mass, memory.added_mass_infinite[(0, 0)], &times);
        for (k, known) in HEIGHTS.iter().enumerate() {
            assert!((exact[8 * k + 8] - known).abs() < 2e-4);
        }
        let found = drop(&own, &memory, mass, &times);
        let worst = exact.iter().zip(&found).fold(0.0, |most: f64, (a, b)| most.max((a - b).abs()));
        assert!(worst < 0.01, "{error} {worst}");
    }
}

#[test]
fn the_force_is_that_of_the_convolution() {
    let own = sphere();
    let memory = Memory::fit(&own, &[2], &options(0.01)).unwrap();
    let kernel = Kernel::new(&own, &[2]);
    let (step, count) = (0.05, 600);
    let list: Vec<f64> = (0..count).map(|k| kernel.at(step * k as f64)[(0, 0)]).collect();
    let shape = memory.response(step, count);
    let velocity = |time: f64| (1.1 * time).sin() + 0.5 * (2.3 * time).sin();
    let force = |own: &dyn Fn(usize) -> f64, at: usize| -> f64 {
        (0..=at)
            .map(|k| {
                let end = if k == 0 || k == at { 0.5 } else { 1.0 };
                end * step * own(k) * velocity(step * (at - k) as f64)
            })
            .sum()
    };
    let (mut most, mut worst) = (0.0_f64, 0.0_f64);
    for at in (0..count).step_by(7) {
        let table = force(&|k| list[k], at);
        most = most.max(table.abs());
        worst = worst.max((table - force(&|k| shape[k][(0, 0)], at)).abs());
    }
    assert!(worst < 0.01 * most, "{worst} {most}");
    // The kernel gives the damping back.
    let damping: f64 = (0..count)
        .map(|k| {
            let end = if k == 0 { 0.5 } else { 1.0 };
            end * step * list[k] * (1.2 * step * k as f64).cos()
        })
        .sum();
    let table = kernel.damping(1.2).unwrap()[(0, 0)];
    assert!((damping / table - 1.0).abs() < 0.01, "{damping} {table}");
}

#[test]
fn two_bodies_are_passive_together() {
    let own = table("tests/data/two_bodies.nc");
    let memory = Memory::fit(&own, &[2, 8], &options(0.02)).unwrap();
    assert!(memory.errors.damping < 0.05 && memory.errors.mean < 0.03, "{:?}", memory.errors);
    // Its force between the bodies is not small, and is the same both ways.
    let (damping, _) = memory.at(1.0);
    assert!(damping[(0, 1)] > 0.3 * (damping[(0, 0)] * damping[(1, 1)]).sqrt());
    assert!((damping[(0, 1)] / damping[(1, 0)] - 1.0).abs() < 1e-9);
    passive(&memory);

    // All motions of both. The spheres turn about points near their centres, so
    // yaw causes no waves.
    let all: Vec<usize> = (0..12).collect();
    let memory = Memory::fit(&own, &all, &options(0.1)).unwrap();
    passive(&memory);
    assert!(memory.errors.mean < 0.1, "{:?}", memory.errors);
    let still = |column: usize| (0..memory.states()).all(|k| memory.input[(k, column)] == 0.0);
    assert!(still(5) && still(11) && !still(0));
    // Motions along the wave and across it do not act on each other, so they have
    // states of their own.
    let along = |k: usize| memory.input[(k, 0)] != 0.0;
    let across = |k: usize| memory.input[(k, 1)] != 0.0;
    assert!((0..memory.states()).all(|k| !(along(k) && across(k))));
}

#[test]
fn a_fit_needs_a_good_table() {
    let raw = table("../../docs/examples/water/sphere");
    let error = Memory::fit(&raw, &[2], &FitOptions::default()).unwrap_err();
    assert!(error.to_string().contains("heave"), "{error}");
    let accept = FitOptions { accept: true, ..options(0.05) };
    passive(&Memory::fit(&raw, &[2], &accept).unwrap());

    let own = sphere();
    for places in [&[][..], &[2, 2], &[9]] {
        assert!(Memory::fit(&own, places, &FitOptions::default()).is_err());
    }
    assert!(Memory::fit(&own, &[2], &options(0.0)).is_err());
    let keep = FitOptions { keep_infinite: true, ..FitOptions::default() };
    assert!(Memory::fit(&own, &[2], &keep).is_err());
    // A motion without waves has no states, and its added mass is that of the
    // table.
    let still = Memory::fit(&own, &[0], &FitOptions::default()).unwrap();
    assert!(still.states() == 0 && still.is_passive() && still.reached);
}

#[test]
fn a_fit_has_the_same_bits_everywhere() {
    let memory = Memory::fit(&sphere(), &[2], &options(0.03)).unwrap();
    assert_eq!(memory.added_mass_infinite[(0, 0)].to_bits(), 4_683_759_013_292_764_071);
}
