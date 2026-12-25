//! A hundred cycles: charge, energy and capacity.

use std::sync::Arc;

use rustscape::solver::{Sample, Settings, Simulator};

use crate::bench::{text, try_compile};

fn cycled(parameters: &str, count: u32) -> Simulator {
    let sections = format!(
        "components
            cell = battery.cells.cell({parameters});
            cycler = battery.testing.cycler(count = {count}, charge_current = {{5, 'A'}},
              discharge_current = {{10, 'A'}});
            ground = foundation.electrical.elements.reference;
          end
          connections
            connect(cell.p, cycler.p);
            connect(cell.n, cycler.n, ground.V);
          end"
    );
    let model = try_compile("battery", &sections).unwrap_or_else(|errors| panic!("{errors}"));
    let settings =
        Settings { relative_tolerance: 1e-7, absolute_tolerance: 1e-9, ..Settings::default() };
    Simulator::new(Arc::new(model), settings).unwrap_or_else(|e| panic!("{}", text(&e)))
}

/// Integrates current, power and heat along the run: charge in and out, energy
/// in and out, heat, and the change of the state of charge.
fn count(run: &mut Simulator) {
    let model = run.model();
    let place = |name: &str| {
        let mut all = 0..model.symbol_count();
        all.find(|k| model.name(model.symbol_at(*k)) == name).unwrap()
    };
    let (v, i, heat) = (place("cell.v"), place("cycler.i"), place("cell.heat"));
    let health = place("cell.health");
    let tally = move |samples: &[Sample<'_>], totals: &mut [f64]| {
        for sample in samples {
            // The current of the cycler is positive if the cell is discharged.
            let current = -sample.values[i];
            let side = usize::from(current < 0.0);
            totals[side] += sample.weight * current.abs();
            totals[2 + side] += sample.weight * (current * sample.values[v]).abs();
            totals[4] += sample.weight * sample.values[heat];
            totals[5] += sample.weight * current / (18_000.0 * sample.values[health]);
        }
    };
    run.set_tally(6, Arc::new(tally));
}

fn advance(run: &mut Simulator, hours: f64) {
    run.advance(hours * 3600.0).unwrap_or_else(|errors| panic!("{}", text(&errors)));
}

fn value(run: &Simulator, name: &str) -> f64 {
    run.value(name).unwrap()
}

/// Work to charge the default cell without losses from empty to a soc: the area
/// below the table of its voltage, in joules.
fn work(soc: f64) -> f64 {
    let points = [0.0, 0.05, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0];
    let volts = [2.80, 3.20, 3.36, 3.50, 3.57, 3.63, 3.71, 3.83, 3.93, 4.03, 4.09, 4.19];
    let mut area = 0.0;
    for k in 1..points.len() {
        let slope = (volts[k] - volts[k - 1]) / (points[k] - points[k - 1]);
        // The first and the last line go on beyond 0 and 1.
        let to = if k == points.len() - 1 { soc } else { soc.min(points[k]) };
        if k == 1 || to > points[k - 1] {
            let width = to - points[k - 1];
            area += width * (volts[k - 1] + slope * width / 2.0);
        }
    }
    area * 18_000.0
}

#[test]
fn charge_and_energy_are_balanced_over_100_cycles() {
    assert!((work(1.0) / 18_000.0 - 3.7205).abs() < 1e-12, "{}", work(1.0));
    // Without the heat of the entropy, which is not a loss.
    let zero = "entropy = {zeros(1, 12), 'mV/K'}, soc.value = 0.3";
    let mut run = cycled(zero, 100);
    count(&mut run);
    let mut hours = 0.0;
    while value(&run, "cycler.cycles") < 100.0 {
        hours += 10.0;
        assert!(hours < 1000.0, "the cycles do not end");
        advance(&mut run, hours);
    }
    let totals = run.totals().to_vec();
    let [charged, discharged, taken, given, heat, _] = totals[..] else { panic!("six totals") };
    // Nearly 5 A*hr in each cycle.
    assert!(discharged > 100.0 * 16_000.0 && discharged < 100.0 * 18_500.0, "{discharged} C");
    let soc = value(&run, "cell.soc");
    let change = (soc - 0.3) * 18_000.0;
    assert!((charged - discharged - change).abs() < 1e-6 * charged, "{charged} {discharged}");
    // Energy taken - energy given = growth of the store + capacitors + heat.
    let pairs =
        500.0 * value(&run, "cell.fast.u").powi(2) + 25_000.0 * value(&run, "cell.slow.u").powi(2);
    let stored = work(soc) - work(0.3) + pairs;
    let missing = taken - given - stored - heat;
    eprintln!("taken {taken} J, given {given} J, stored {stored} J, heat {heat} J");
    assert!(missing.abs() < 1e-6 * taken, "{missing} J of {taken} J are missing");
    let efficiency = given / taken;
    assert!((0.85..0.96).contains(&efficiency), "{efficiency}");
}

#[test]
fn the_capacity_never_rises_over_100_cycles() {
    let mut run = cycled("ageing = true, cycle_life = 500, soc.value = 0.3", 100);
    count(&mut run);
    let (mut hours, mut health) = (0.0, 1.0);
    while value(&run, "cycler.cycles") < 100.0 {
        hours += 0.5;
        assert!(hours < 1000.0, "the cycles do not end");
        advance(&mut run, hours);
        let now = value(&run, "cell.health");
        assert!(now < health, "{now} after {health} at {hours} hr");
        health = now;
    }
    let totals = run.totals().to_vec();
    // Charge in both directions, divided by twice the capacity, over the life of 500
    // cycles, and the square root of the time over 70000 hours.
    let cycles = (totals[0] + totals[1]) / 36_000.0;
    let law = |x: f64| f64::sqrt((x + 1.0) / 70_000.0) - f64::sqrt(1.0 / 70_000.0);
    let expected = 1.0 - 0.2 * cycles / 500.0 - 0.2 * law(hours) / law(70_000.0);
    eprintln!("{cycles} full cycles in {hours} hr leave {health} of the capacity");
    assert!((health - expected).abs() < 1e-5, "{health} instead of {expected}");
    // The charge is that of the capacity that is left.
    let soc = value(&run, "cell.soc");
    assert!((soc - 0.3 - totals[5]).abs() < 1e-6 * cycles, "{soc} and {}", totals[5]);
    let charge = value(&run, "cell.charge");
    assert!((charge / (soc * health * 18_000.0) - 1.0).abs() < 1e-9, "{charge} C");
}
