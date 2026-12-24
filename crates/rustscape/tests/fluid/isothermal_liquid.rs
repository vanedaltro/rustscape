use rustscape::results::FluidMeter;

use crate::bench::{advance, close, closes, run, text, try_run, try_run_within};

/// Moves liquid from A to B in an oscillation.
const PUMP: &str = "component pump < foundation.isothermal_liquid.branch
  equations
    mdot == {1e-5, 'kg/s'}*sin({2*pi/60, 'rad/s'}*time);
  end
end";

/// Without gas or a gain, density is an exponential function of pressure, so the
/// final pressure follows from the mass.
#[test]
fn two_chambers_reach_one_pressure() {
    // At 30 MPa, rounding of the pressures alone makes flows of 2e-12 kg/s, so
    // the tolerances of the other tests cannot be met.
    let mut run = try_run_within(
        1e-7,
        1e-9,
        &[],
        "  components
    a = foundation.isothermal_liquid.elements.constant_volume_chamber(p.value = {3e7, 'Pa'});
    b = foundation.isothermal_liquid.elements.constant_volume_chamber(volume = {2e-3, 'm^3'});
    r = foundation.isothermal_liquid.elements.flow_resistance;
  end
  connections
    connect(a.A, r.A);
    connect(b.A, r.B);
  end",
    )
    .unwrap();
    advance(&mut run, 10.0);
    let (beta, start) = (2.179e9_f64, 101_325.0_f64);
    let mean = (((3e7 - start) / beta).exp() + 2.0) / 3.0;
    let pressure = start + beta * mean.ln();
    close(run.value("a.p").unwrap(), pressure, 1e-6);
    close(run.value("b.p").unwrap(), pressure, 1e-6);
}

/// The measured point of a resistance, and a sealed loop for an hour.
#[test]
fn a_sealed_loop_keeps_its_mass_for_an_hour() {
    let mut run = run(
        &[("pump.scape", PUMP)],
        "  components
    a = foundation.isothermal_liquid.elements.constant_volume_chamber;
    b = foundation.isothermal_liquid.elements.constant_volume_chamber;
    q = pump;
    r = foundation.isothermal_liquid.elements.flow_resistance(mdot_nominal = {1e-5, 'kg/s'});
    water = foundation.isothermal_liquid.utilities.properties(air_fraction = 0.01);
  end
  connections
    connect(a.A, q.A, r.A, water.A);
    connect(b.A, q.B, r.B);
  end",
    );
    let mut meter = FluidMeter::new(run.model());
    for chamber in ["a", "b"] {
        let mass = format!("{chamber}.mass");
        meter.stores(chamber, "mdot", &[&mass], |v| v[0]).unwrap();
    }
    meter.attach(&mut run).unwrap();
    let total = |run: &rustscape::solver::Simulator| {
        run.value("a.mass").unwrap() + run.value("b.mass").unwrap()
    };
    advance(&mut run, 0.0);
    let before = total(&run);
    // 1 % of the volume is gas: 0.99*998.21 + 0.01*1.2 in kg/m^3.
    close(before, 2e-3 * (0.99 * 998.21 + 0.01 * 1.2), 1e-12);
    advance(&mut run, 3600.0);
    close(total(&run), before, 1e-6);
    closes(&meter, &run, &[], 1e-5);
}

#[test]
fn a_network_without_a_volume_is_explained() {
    let errors = try_run(
        &[],
        "  components
    r = foundation.isothermal_liquid.elements.flow_resistance;
    s = foundation.isothermal_liquid.elements.flow_resistance;
  end
  connections
    connect(r.A, s.A);
    connect(r.B, s.B);
  end",
    )
    .err()
    .unwrap();
    assert!(
        errors.contains("network has no volume") && errors.contains("stores liquid"),
        "{errors}"
    );
}

/// The density against its definition, written out here, and its derivative
/// against differences, at random points.
#[test]
fn density_and_its_derivative() {
    let mut state = 7_u64;
    let mut random = |low: f64, high: f64| {
        state =
            state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * f64::from(u32::try_from(state >> 32).unwrap()) / f64::from(u32::MAX)
    };
    for _ in 0..12 {
        let (p, gain, air) = (random(5e4, 5e7), random(1.0, 12.0), random(0.0, 0.1));
        let index = random(1.0, 1.4);
        let (p0, beta) = (101_325.0_f64, 2.179e9);
        let ratio = air / (1.0 - air);
        let volume = |p: f64| {
            (1.0 + gain * (p - p0) / beta).powf(-1.0 / gain) + ratio * (p0 / p).powf(1.0 / index)
        };
        let density = |p: f64| (998.21 + ratio * 1.2) / volume(p);
        let sections = format!(
            "  variables
    rho = {{1000, 'kg/m^3'}}; softness = {{1e-6, 'kg/(m^3*Pa)'}};
  end
  intermediates
    [r, s] = foundation.isothermal_liquid.density({{{p}, 'Pa'}}, {{101325, 'Pa'}}, ...
        {{998.21, 'kg/m^3'}}, {{2.179e9, 'Pa'}}, {gain}, {air}, {{1.2, 'kg/m^3'}}, {index});
  end
  equations
    rho == r;
    softness == s;
  end"
        );
        let mut run = run(&[], &sections);
        advance(&mut run, 0.0);
        close(run.value("rho").unwrap(), density(p), 1e-12);
        let step = 1e-3 * p;
        let slope = (density(p - 2.0 * step) - 8.0 * density(p - step) + 8.0 * density(p + step)
            - density(p + 2.0 * step))
            / (12.0 * step);
        close(run.value("softness").unwrap(), slope, 1e-6);
    }
}

/// A leak in a component shows in its account of mass.
#[test]
fn a_leak_is_found() {
    let leak = "component leak
  nodes
    A = foundation.isothermal_liquid.isothermal_liquid;
    B = foundation.isothermal_liquid.isothermal_liquid;
  end
  variables
    a = {0, 'kg/s'}; b = {0, 'kg/s'};
  end
  branches
    a : A.mdot -> *;
    b : * -> B.mdot;
  end
  equations
    a == {1e-7, 'kg/(s*Pa)'}*(A.p - B.p);
    b == 0.999*a;
  end
end";
    let mut run = run(
        &[("leak.scape", leak)],
        "  components
    a = foundation.isothermal_liquid.elements.constant_volume_chamber(p.value = {3e5, 'Pa'});
    b = foundation.isothermal_liquid.elements.constant_volume_chamber;
    x = leak;
  end
  connections
    connect(a.A, x.A);
    connect(b.A, x.B);
  end",
    );
    let mut meter = FluidMeter::new(run.model());
    for chamber in ["a", "b"] {
        meter.stores(chamber, "mdot", &[&format!("{chamber}.mass")], |v| v[0]).unwrap();
    }
    meter.attach(&mut run).unwrap();
    advance(&mut run, 1.0);
    let report = meter.report(&run).unwrap();
    let open = report.open(&[], 1e-5);
    assert_eq!(open.len(), 1, "{report}");
    assert_eq!((open[0].component.as_str(), open[0].quantity.as_str()), ("x", "mdot"));
    // It keeps 0.1 % of what enters, which is 1/1.999 of what passes its ports.
    close(-open[0].created() / open[0].exchanged, 0.001 / 1.999, 1e-6);
}

/// A pressure difference of 1 kPa moves so little water that the mass must be
/// known almost to the last digit for the account to close.
#[test]
fn the_account_of_mass_closes_for_tiny_changes() {
    let mut run = run(
        &[],
        "  components
    a = foundation.isothermal_liquid.elements.constant_volume_chamber(p.value = {102325, 'Pa'});
    b = foundation.isothermal_liquid.elements.constant_volume_chamber;
    r = foundation.isothermal_liquid.elements.flow_resistance;
  end
  connections
    connect(a.A, r.A);
    connect(b.A, r.B);
  end",
    );
    let mut meter = FluidMeter::new(run.model());
    for chamber in ["a", "b"] {
        meter.stores(chamber, "mdot", &[&format!("{chamber}.mass")], |v| v[0]).unwrap();
    }
    meter.attach(&mut run).unwrap();
    advance(&mut run, 1.0);
    let report = closes(&meter, &run, &[], 1e-6);
    // Half of the difference passes: V*rho/beta*500 Pa.
    let moved = 1e-3 * 998.21 / 2.179e9 * 500.0;
    close(report.account("b", "mdot").unwrap().received, moved, 1e-5);
}

/// Each network keeps its own liquid, also where another one is connected to
/// the same component.
#[test]
fn separate_circuits_use_their_own_liquids() {
    let mut run = run(
        &[],
        "  components
    a = foundation.isothermal_liquid.elements.constant_volume_chamber(p.value = {3e5, 'Pa'});
    b = foundation.isothermal_liquid.elements.constant_volume_chamber;
    r = foundation.isothermal_liquid.elements.flow_resistance;
    c = foundation.isothermal_liquid.elements.constant_volume_chamber;
    oil = foundation.isothermal_liquid.utilities.properties(rho_L_atm = {850, 'kg/m^3'});
  end
  connections
    connect(a.A, r.A, oil.A);
    connect(b.A, r.B);
  end",
    );
    advance(&mut run, 0.0);
    close(run.value("b.mass").unwrap(), 0.85, 1e-12);
    close(run.value("c.mass").unwrap(), 0.99821, 1e-12);
}

/// Without a check of the range, a pump that empties a vessel once went on to a
/// negative mass without a word.
#[test]
fn no_choice_leads_to_a_negative_absolute_pressure() {
    let pull = "component pull < foundation.isothermal_liquid.branch
  equations
    mdot == {1e-3, 'kg/s'};
  end
end";
    for (policy, gas) in [("warn", 0.01), ("limit", 0.01), ("limit", 0.0)] {
        let sections = format!(
            "  components
    x = foundation.isothermal_liquid.elements.constant_volume_chamber;
    y = foundation.isothermal_liquid.elements.constant_volume_chamber(volume = {{1, 'm^3'}});
    q = pull;
    water = foundation.isothermal_liquid.utilities.properties(air_fraction = {gas}, ...
        range_check = foundation.enum.range_check.{policy});
  end
  connections
    connect(x.A, q.A, water.A);
    connect(y.A, q.B);
  end"
        );
        let mut run = try_run_within(1e-6, 1e-9, &[("pull.scape", pull)], &sections).unwrap();
        let message = text(&run.advance(1200.0).unwrap_err());
        for part in ["`x.A` requires", "must stay above 0 Pa"] {
            assert!(message.contains(part), "{policy} {gas}: {message}");
        }
        let mass = run.value("x.mass").unwrap();
        // The equation of the mass holds within the absolute tolerance.
        assert!(mass >= -1e-8, "{policy} {gas}: {mass:e}");
    }
}
