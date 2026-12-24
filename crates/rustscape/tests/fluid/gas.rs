use rustscape::results::FluidMeter;

use crate::bench::{advance, close, closes, run, text, try_run};

/// Moves gas from A to B in an oscillation, and keeps its enthalpy.
const PUMP: &str = "component pump < foundation.gas.branch
  equations
    mdot == {1e-4, 'kg/s'}*sin({2*pi, 'rad/s'}*time);
  end
end";

const PAIR: &str = "  components
    a = foundation.gas.elements.constant_volume_chamber(p.value = {3e5, 'Pa'}, T.value = {350, 'K'});
    b = foundation.gas.elements.constant_volume_chamber(volume = {2e-3, 'm^3'});
    r = foundation.gas.elements.flow_resistance(port_area = {1e-9, 'm^2'});
  end
  connections
    connect(a.A, r.A);
    connect(b.A, r.B);
  end";

fn metered(meter: &mut FluidMeter, chambers: &[&str]) {
    for chamber in chambers {
        for (quantity, content) in [("mdot", "mass"), ("energy", "energy")] {
            let variable = format!("{chamber}.{content}");
            meter.stores(chamber, quantity, &[&variable], |v| v[0]).unwrap();
        }
    }
}

/// The sum of p*V is the energy apart from a constant, so it is kept. What stays
/// in the emptying chamber expands without heat exchange.
#[test]
fn two_chambers_reach_one_pressure() {
    let mut run = run(&[], PAIR);
    let mut meter = FluidMeter::new(run.model());
    metered(&mut meter, &["a", "b"]);
    meter.attach(&mut run).unwrap();
    advance(&mut run, 60.0);
    let pressure = (3e5 * 1e-3 + 101_325.0 * 2e-3) / 3e-3;
    close(run.value("a.p").unwrap(), pressure, 1e-7);
    close(run.value("b.p").unwrap(), pressure, 1e-7);
    let temperature = 350.0 * (pressure / 3e5_f64).powf(287.117 / 1004.7);
    close(run.value("a.T").unwrap(), temperature, 1e-5);
    closes(&meter, &run, &[], 1e-6);
}

#[test]
fn mass_and_energy_close_while_the_flow_reverses() {
    let sections = "  components
    a = foundation.gas.elements.constant_volume_chamber(T.value = {350, 'K'});
    b = foundation.gas.elements.constant_volume_chamber;
    c = foundation.gas.elements.constant_volume_chamber;
    q = pump;
    r = foundation.gas.elements.flow_resistance;
    s = foundation.gas.elements.flow_resistance;
  end
  connections
    connect(a.A, q.A);
    connect(q.B, r.A);
    connect(r.B, b.A, s.A);
    connect(s.B, c.A);
  end";
    let mut run = run(&[("pump.scape", PUMP)], sections);
    let mut meter = FluidMeter::new(run.model());
    metered(&mut meter, &["a", "b", "c"]);
    meter.attach(&mut run).unwrap();
    advance(&mut run, 0.25);
    assert!(run.value("r.mdot").unwrap() > 9e-5);
    advance(&mut run, 0.75);
    assert!(run.value("r.mdot").unwrap() < -9e-5);
    advance(&mut run, 5.0);
    closes(&meter, &run, &[], 1e-6);
}

#[test]
fn a_network_without_a_volume_is_explained() {
    let sections = "  components
    r = foundation.gas.elements.flow_resistance;
    s = foundation.gas.elements.flow_resistance;
  end
  connections
    connect(r.A, s.A);
    connect(r.B, s.B);
  end";
    let errors = try_run(&[], sections).err().unwrap();
    for part in ["network has no volume", "constant_volume_chamber"] {
        assert!(errors.contains(part), "{errors}");
    }
}

/// The policy for leaving the range, with a chamber that is heated.
fn heated(policy: &str) -> String {
    format!(
        "  components
    tank = foundation.gas.elements.constant_volume_chamber;
    fire = foundation.thermal.sources.constant_heat_flow(Q0 = {{10, 'W'}});
    zero = foundation.thermal.elements.reference;
    air = foundation.gas.utilities.properties(T_max = {{400, 'K'}}, ...
        range_check = foundation.enum.range_check.{policy});
  end
  connections
    connect(tank.A, air.A);
    connect(fire.A, zero.H);
    connect(fire.B, tank.H);
  end"
    )
}

#[test]
fn leaving_the_range_names_component_value_and_limit() {
    let mut stopped = run(&[], &heated("error"));
    let message = text(&stopped.advance(100.0).unwrap_err());
    for part in ["error", "above the range of the gas", "`tank", "400 K", "limit"] {
        assert!(message.contains(part), "`{part}` is not in {message}");
    }
    // The gas takes up m*cv*(T - T0) at constant volume.
    let mass = 101_325.0 * 1e-3 / (287.117 * 293.15);
    close(stopped.time(), mass * (1004.7 - 287.117) * (400.0 - 293.15) / 10.0, 1e-6);

    let mut warned = run(&[], &heated("warn"));
    advance(&mut warned, 12.0);
    assert!(text(warned.warnings()).contains("above the range"), "{}", text(warned.warnings()));
    let mut silent = run(&[], &heated("limit"));
    advance(&mut silent, 12.0);
    assert!(silent.warnings().is_empty(), "{}", text(silent.warnings()));
}

/// Without a flow, a resistance conducts k*A/L times the difference of the
/// temperatures; with a large one, it carries the enthalpy from upstream.
#[test]
fn what_a_flow_carries() {
    let carried = |flow: f64| {
        let sections = format!(
            "  variables
    x = {{0, 'W'}};
  end
  equations
    x == foundation.fluid.upwind({{{flow}, 'kg/s'}}, {{5e5, 'J/kg'}}, {{3e5, 'J/kg'}}, {{1e-6, 'kg/s'}});
  end"
        );
        let mut run = run(&[], &sections);
        advance(&mut run, 0.0);
        run.value("x").unwrap()
    };
    close(carried(0.0), 0.2, 1e-12);
    close(carried(1.0), 5e5, 1e-9);
    close(carried(-1.0), -3e5, 1e-9);
    // Where the flow is twice the exchange, the root is 2*sqrt(2) times it.
    close(carried(2e-6), 0.8 + 0.2 * 2.0_f64.sqrt(), 1e-12);
}

/// Two circuits with their own gases: mass and internal energy of each by hand.
#[test]
fn separate_circuits_use_their_own_gases() {
    let mut run = run(
        &[],
        "  components
    a = foundation.gas.elements.constant_volume_chamber;
    b = foundation.gas.elements.constant_volume_chamber;
    helium = foundation.gas.utilities.properties(R_gas = {2077, 'J/(kg*K)'}, ...
        cp_ref = {5193, 'J/(kg*K)'}, h_ref = {0, 'J/kg'});
  end
  connections
    connect(a.A, helium.A);
  end",
    );
    advance(&mut run, 0.0);
    let mass = |constant: f64| 101_325.0 * 1e-3 / (constant * 293.15);
    close(run.value("a.mass").unwrap(), mass(2077.0), 1e-9);
    close(run.value("b.mass").unwrap(), mass(287.117), 1e-9);
    // At the reference temperature the enthalpy is zero, which leaves -p*V.
    close(run.value("a.energy").unwrap(), -101.325, 1e-9);
    close(run.value("b.energy").unwrap(), mass(287.117) * 293.4e3 - 101.325, 1e-9);
}

/// Viscosity and conductivity hold at the temperature that the domain states,
/// against `CoolProp` 8.1.0 for air at 293.15 K and 101325 Pa.
#[test]
fn the_default_air_holds_at_its_reference_temperature() {
    let mut run = run(
        &[],
        "  components
    tank = foundation.gas.elements.constant_volume_chamber;
  end
  variables
    mu = {1e-5, 'Pa*s'}; k = {1e-2, 'W/(m*K)'}; T = {300, 'K'};
  end
  equations
    mu == tank.A.mu_ref;
    k == tank.A.k_ref;
    T == tank.A.T_ref;
  end",
    );
    advance(&mut run, 0.0);
    close(run.value("T").unwrap(), 293.15, 1e-12);
    close(run.value("mu").unwrap(), 1.820_568e-5, 7e-3);
    close(run.value("k").unwrap(), 2.587_383e-2, 7e-3);
}
