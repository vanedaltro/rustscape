//! Moist air. Numbers named after `CoolProp` come from version 8.1.0. Its model
//! of humid air is that of ASHRAE research project 1485.

use rustscape::results::FluidMeter;
use rustscape::solver::Simulator;

use crate::bench::{advance, close, run, text, try_run, try_run_within};

const FLOWS: [(&str, &str); 4] =
    [("mdot", "mass"), ("mdot_w", "mass_w"), ("mdot_g", "mass_g"), ("energy", "energy")];

fn after(time: f64, sections: &str, names: &[&str]) -> Vec<f64> {
    let mut run = run(&[], sections);
    advance(&mut run, time);
    names.iter().map(|name| run.value(name).unwrap()).collect()
}

/// The published values contain the interaction of the molecules, which makes
/// saturated air hold about 0.5 % more water than ideal gases do.
#[test]
fn humid_air_agrees_with_published_psychrometric_values() {
    // Temperature, relative humidity; humidity ratio, enthalpy and volume per
    // mass of dry air, counted from dry air and water at 0 degC (`CoolProp`)
    let cases = [
        (293.15, 1.0, [0.014_760_5, 57_559.17, 0.849_788_6]),
        (298.15, 1.0, [0.020_173_4, 76_504.53, 0.871_643_2]),
        (313.15, 0.5, [0.023_638_3, 101_092.39, 0.920_547_4]),
        (308.15, 0.3, [0.010_589_9, 62_378.58, 0.887_567_1]),
    ];
    for (t, rh, expected) in cases {
        let sections = format!(
            "  components
    a = foundation.moist_air.elements.reservoir(T0 = {{{t}, 'K'}}, RH0 = {rh});
    m = foundation.moist_air.sensors.moisture;
    p = foundation.moist_air.sensors.properties;
  end
  connections
    connect(a.A, m.A, p.A);
  end"
        );
        let found = after(0.0, &sections, &["m.W", "p.H", "p.RHO", "m.RH"]);
        close(found[0], expected[0], 6e-3);
        close(found[1] * (1.0 + found[0]), expected[1], 6e-3);
        close((1.0 + found[0]) / found[2], expected[2], 1e-3);
        close(found[3], rh, 1e-9);
    }
}

#[test]
fn humidity_can_be_given_in_four_ways() {
    for (spec, name, value) in [
        ("specific_humidity", "x_w0", 0.02),
        ("mole_fraction", "y_w0", 0.031_762_56),
        ("humidity_ratio", "W0", 0.020_408_163),
    ] {
        let sections = format!(
            "  components
    a = foundation.moist_air.elements.reservoir({name} = {value}, ...
        humidity_spec = foundation.enum.humidity_spec.{spec});
  end"
        );
        close(after(0.0, &sections, &["a.A.x_w"])[0], 0.02, 1e-5);
    }
}

/// A sealed vessel of 1 m^3 that is cooled from 293.15 K to 280 K, and warmed
/// up again if `back`.
fn cooled(droplets: u8, back: bool) -> String {
    format!(
        "  components
    v = foundation.moist_air.elements.constant_volume_chamber(volume = {{1, 'm^3'}}, RH0 = 0.9);
    air = foundation.moist_air.utilities.properties(enable_droplets = {droplets});
    r = foundation.thermal.elements.resistance(resistance = {{0.1, 'K/W'}});
    c = foundation.thermal.sources.temperature;
    s = foundation.signal.sources.ramp(start = {{293.15, 'K'}}, slope = {{-0.02, 'K/s'}}, ...
        t_stop = {{657.5, 's'}});
    u = foundation.signal.sources.ramp(start = {{0, 'K'}}, slope = {{{}, 'K/s'}}, ...
        t_start = {{4000, 's'}}, t_stop = {{4657.5, 's'}});
    a = foundation.signal.arithmetic.add;
    z = foundation.thermal.elements.reference;
  end
  variables
    heat = {{value = {{0, 'J'}}, priority = priority.high}};
    drained = {{value = {{0, 'kg'}}, priority = priority.high}};
    carried = {{value = {{0, 'J'}}, priority = priority.high}};
    humidity = 0;
  end
  equations
    der(heat) == v.Q;
    der(drained) == v.W;
    der(carried) == v.W*v.A.h_d;
    humidity == v.A.RH;
  end
  connections
    connect(v.A, air.A);
    connect(s.y, a.u1);
    connect(u.y, a.u2);
    connect(a.y, c.S);
    connect(c.A, z.H);
    connect(c.B, r.A);
    connect(r.B, v.H);
  end",
        if back { 0.02 } else { 0.0 }
    )
}

/// `CoolProp`: vapour stays at the pressure of saturation. The heat is what the
/// air, the vapour and the water lose, integrated over the way down.
#[test]
fn cooling_condenses_water_and_releases_its_heat() {
    let names = ["v.T", "v.mass_w", "drained", "heat", "carried", "v.energy", "humidity", "v.mass"];
    let start = after(0.0, &cooled(0, false), &names);
    let found = after(4_000.0, &cooled(0, false), &names);
    close(start[1], 0.015_561_56, 2e-4);
    close(found[0], 280.0, 1e-6);
    close(found[1], 0.007_675_14, 2e-4);
    close(found[2], 0.007_886_42, 4e-4);
    close(found[3], -29_780.4, 2e-3);
    assert!((found[6] - 1.0).abs() < 1e-3, "{}", found[6]);
    // Mass and energy that left are those that are missing.
    close(found[2], start[7] - found[7], 1e-6);
    close(found[3] - found[4], found[5] - start[5], 1e-6);
}

/// Without a drain the droplets take part in the heat, and evaporate again.
#[test]
fn droplets_stay_in_the_air_and_evaporate_again() {
    let names = ["v.mass_w", "v.mass_d", "heat", "drained", "v.energy", "v.T"];
    let start = after(0.0, &cooled(1, true), &names);
    let mut run = run(&[], &cooled(1, true));
    advance(&mut run, 4_000.0);
    let cold: Vec<f64> = names.iter().map(|name| run.value(name).unwrap()).collect();
    close(cold[1], 0.007_886_42, 4e-4);
    close(cold[0] + cold[1], start[0], 1e-7);
    close(cold[2], -29_987.5, 2e-3);
    assert!(cold[3].abs() < 1e-12);
    advance(&mut run, 9_000.0);
    let warm: Vec<f64> = names.iter().map(|name| run.value(name).unwrap()).collect();
    close(warm[5], 293.15, 1e-6);
    close(warm[0], start[0], 1e-6);
    assert!(warm[1].abs() < 1e-7 * start[0], "{}", warm[1]);
    assert!(warm[2].abs() < 1e-3, "{}", warm[2]);
    assert!(run.statistics().events < 20, "{}", run.statistics().events);
}

/// Water at the thermodynamic wet-bulb temperature that just saturates a flow of
/// air brings the air to this temperature (`CoolProp`).
#[test]
fn evaporating_water_cools_air_to_its_wet_bulb_temperature() {
    let dry = 1e-3 / 1.010_589_9;
    let water = dry * (0.016_242_85 - 0.010_589_89);
    let sections = format!(
        "  components
    a = foundation.moist_air.elements.reservoir(T0 = {{308.15, 'K'}}, RH0 = 0.3);
    q = foundation.moist_air.sources.constant_mass_flow(work_model = foundation.enum.source_work.none);
    v = foundation.moist_air.elements.constant_volume_chamber(RH0 = 0.3);
    s = foundation.moist_air.sources.constant_moisture(mdot0 = {{{water}, 'kg/s'}}, ...
        T0 = {{294.666, 'K'}}, phase = foundation.enum.moisture_phase.liquid);
    o = foundation.moist_air.elements.local_restriction(area = {{100, 'mm^2'}});
    b = foundation.moist_air.elements.reservoir;
    m = foundation.moist_air.sensors.moisture;
  end
  connections
    connect(a.A, q.A);
    connect(q.B, v.A, s.A, o.A, m.A);
    connect(o.B, b.A);
  end"
    );
    let found = after(60.0, &sections, &["v.T", "m.RH", "o.mdot", "v.W"]);
    assert!((found[0] - 294.666).abs() < 0.1, "{}", found[0]);
    assert!((found[1] - 1.0).abs() < 0.01, "{}", found[1]);
    close(found[2] + found[3], 1e-3 + water, 1e-6);
}

/// What is missing from the air at the end of a cold pipe has left it as water,
/// and the wall has got the heat.
#[test]
fn a_cold_pipe_takes_water_and_heat_out_of_the_air() {
    let sections = "  components
    a = foundation.moist_air.elements.reservoir(T0 = {313.15, 'K'}, RH0 = 0.8);
    q = foundation.moist_air.sources.constant_mass_flow(mdot0 = {2e-5, 'kg/s'}, ...
        work_model = foundation.enum.source_work.none);
    i = foundation.moist_air.elements.pipe(length = {0.1, 'm'}, T_start = {313.15, 'K'});
    b = foundation.moist_air.elements.reservoir;
    w = foundation.thermal.sources.constant_temperature(T0 = {293.15, 'K'});
    z = foundation.thermal.elements.reference;
  end
  connections
    connect(a.A, q.A);
    connect(q.B, i.A);
    connect(i.B, b.A);
    connect(w.A, z.H);
    connect(w.B, i.H);
  end";
    let names = [
        "a.mdot_w",
        "b.mdot_w",
        "i.W",
        "a.Phi",
        "b.Phi",
        "w.Q",
        "i.cell.T",
        "i.cell.p",
        "i.cell.x_w",
    ];
    let flows = after(200.0, sections, &names);
    let &[water_in, water_out, film, energy_in, energy_out, heat, t, p, x] = flows.as_slice()
    else {
        panic!("{flows:?}");
    };
    let air =
        after(0.0, &same_air(t, p, x), &["h_d", "h_w", "s.K", "s.CP", "s.RHO", "m.RH", "m.Y"]);
    let &[liquid, vapour, conductivity, cp, rho, humidity, mole] = air.as_slice() else {
        panic!("{air:?}");
    };
    assert!(film > 1e-8);
    close(-water_in - water_out, film, 1e-6);
    close(-energy_in - energy_out + heat, film * liquid, 1e-4);
    // Laminar flow: Nu = 3.66, and for the vapour the same with Le^(2/3)
    assert!(humidity < 0.99, "fog: {humidity}");
    let coefficient = 3.66 * conductivity / 0.01 * std::f64::consts::PI * 0.01 * 0.1;
    let diffusivity = 2.475e-5 * (t / 293.15).powf(1.81) * 101_325.0 / p;
    let lewis = conductivity / (rho * cp * diffusivity);
    // Saturated vapour at the wall of 293.15 K: 2339.2 Pa (IAPWS)
    let lost = x / mole * (mole - 2_339.2 / p);
    close(film, coefficient / (cp * lewis.powf(2.0 / 3.0)) * lost, 1e-3);
    close(heat, coefficient * (293.15 - t) - film * (vapour - liquid), 1e-3);
}

/// Sensors at air of a given state
fn same_air(t: f64, p: f64, x: f64) -> String {
    format!(
        "  components
    a = foundation.moist_air.elements.reservoir(T0 = {{{t}, 'K'}}, p0 = {{{p}, 'Pa'}}, x_w0 = {x}, ...
        humidity_spec = foundation.enum.humidity_spec.specific_humidity);
    s = foundation.moist_air.sensors.properties;
    m = foundation.moist_air.sensors.moisture;
  end
  variables
    h_d = {{0, 'J/kg'}};
    h_w = {{0, 'J/kg'}};
  end
  equations
    h_d == a.A.h_d;
    h_w == a.A.h_w;
  end
  connections
    connect(a.A, s.A, m.A);
  end"
    )
}

/// The formula of Saint-Venant and Wantzel with the mixture of ideal gases.
#[test]
fn moist_air_chokes_like_its_mixture() {
    let flow = |back: f64| {
        let sections = format!(
            "  components
    a = foundation.moist_air.elements.reservoir(p0 = {{3, 'bar'}}, T0 = {{320, 'K'}}, ...
        humidity_spec = foundation.enum.humidity_spec.specific_humidity, x_w0 = 0.03);
    b = foundation.moist_air.elements.reservoir(p0 = {{{back}, 'bar'}});
    o = foundation.moist_air.elements.local_restriction(area = {{1, 'mm^2'}}, Cd = 1);
  end
  connections
    connect(a.A, o.A);
    connect(b.A, o.B);
  end"
        );
        after(0.0, &sections, &["o.mdot", "o.mdot_w"])
    };
    close(flow(1.0)[0], 6.708_151e-4, 2e-4);
    close(flow(1.0)[1], 0.03 * 6.708_151e-4, 2e-4);
    close(flow(0.5)[0], flow(1.5)[0], 1e-11);
    assert!(flow(2.0)[0] < 0.99 * flow(1.5)[0]);
}

/// Dry air as an ideal gas from 1 to 3 bar at constant entropy (`CoolProp`)
#[test]
fn a_source_does_the_work_of_an_ideal_compressor() {
    let sections = "  components
    a = foundation.moist_air.elements.reservoir(p0 = {1, 'bar'}, T0 = {300, 'K'}, RH0 = 0);
    b = foundation.moist_air.elements.reservoir(p0 = {3, 'bar'}, T0 = {300, 'K'}, RH0 = 0);
    q = foundation.moist_air.sources.constant_mass_flow(mdot0 = {0.01, 'kg/s'});
  end
  connections
    connect(a.A, q.A);
    connect(q.B, b.A);
  end";
    let found = after(0.0, sections, &["q.work", "a.Phi", "b.Phi", "q.T_AB"]);
    close(found[0], 1_111.196, 1e-3);
    close(found[3], 410.110_1, 2e-4);
    close(found[1] + found[2], found[0], 1e-9);
}

#[test]
fn a_ventilated_room_reaches_the_share_of_its_trace_gas() {
    let room = |model: &str| {
        let sections = format!(
            "  components
    a = foundation.moist_air.elements.reservoir(T0 = {{300, 'K'}}, RH0 = 0);
    q = foundation.moist_air.sources.constant_mass_flow(mdot0 = {{9e-4, 'kg/s'}});
    v = foundation.moist_air.elements.constant_volume_chamber(RH0 = 0);
    s = foundation.moist_air.sources.constant_trace_gas(mdot0 = {{1e-4, 'kg/s'}}, T0 = {{300, 'K'}});
    o = foundation.moist_air.elements.local_restriction(area = {{1000, 'mm^2'}});
    b = foundation.moist_air.elements.reservoir;
    m = foundation.moist_air.sensors.moisture;
    p = foundation.moist_air.sensors.properties;
    air = foundation.moist_air.utilities.properties(...
        trace_gas_model = foundation.enum.trace_gas_model.{model});
  end
  connections
    connect(a.A, q.A, air.A);
    connect(q.B, v.A, s.A, o.A, m.A, p.A);
    connect(o.B, b.A);
  end"
        );
        after(100.0, &sections, &["m.XG", "m.YG", "p.RHO", "p.CP"])
    };
    // 0.1 kg of carbon dioxide in 1 kg, at 300 K and 101325 Pa (`CoolProp`)
    let found = room("track_properties");
    close(found[0], 0.1, 1e-5);
    close(found[1], 0.068_130_4, 1e-4);
    close(found[2], 1.218_005, 2e-4);
    close(found[3], 989.097, 1e-3);
    let found = room("track_fraction");
    close(found[0], 0.1, 1e-5);
    close(found[2], 101_325.0 / (287.117 * 300.0), 2e-4);
}

fn loop_of(source: &str) -> String {
    format!(
        "  components
    v = foundation.moist_air.elements.constant_volume_chamber(T.value = {{320, 'K'}}, RH0 = 0.4, x_g0 = 0.02);
    u = foundation.moist_air.elements.constant_volume_chamber(RH0 = 0.1);
    i = foundation.moist_air.elements.pipe(segments = 2, RH0 = 0.2);
    q = foundation.moist_air.sources.mass_flow;
    s = {source};
    o = foundation.moist_air.elements.local_restriction;
    air = foundation.moist_air.utilities.properties(...
        trace_gas_model = foundation.enum.trace_gas_model.track_properties);
  end
  variables
    drained = {{value = {{0, 'kg'}}, priority = priority.high, nominal = {{1e-3, 'kg'}}}};
  end
  equations
    der(drained) == v.W + u.W + i.W;
  end
  connections
    connect(s.y, q.S);
    connect(v.A, q.A, air.A);
    connect(q.B, i.A);
    connect(i.B, u.A, o.A);
    connect(o.B, v.A);
  end"
    )
}

#[test]
fn accounts_of_every_gas_close_while_the_flow_reverses() {
    let source = "foundation.signal.sources.sine(amp = {2e-4, 'kg/s'}, frequency = {0.5, 'Hz'})";
    let mut run = run(&[], &loop_of(source));
    let mut meter = FluidMeter::new(run.model());
    for volume in ["v", "u", "i.cell(1)", "i.cell(2)"] {
        for (quantity, content) in FLOWS {
            let variable = format!("{volume}.{content}");
            meter.stores(volume, quantity, &[&variable], |v| v[0]).unwrap();
        }
    }
    meter.attach(&mut run).unwrap();
    advance(&mut run, 10.0);
    // Without droplets their accounts hold nothing but rounding.
    let mut report = meter.report(&run).unwrap();
    report.accounts.retain(|account| account.quantity != "mdot_d" || account.exchanged > 1e-20);
    // Each volume swaps only some 1e-5 kg, which the tolerance of the run limits.
    let open = report.open(&["q"], 5e-6);
    assert!(open.is_empty(), "{open:?}\n{report}");
    for account in &report.accounts {
        let sum = report.at_junctions(&account.quantity);
        assert!(sum.abs() <= 1e-9 * account.exchanged.max(1e-6), "{sum:e}\n{report}");
    }
    assert!(run.statistics().events <= 2, "{}", run.statistics().events);
}

/// Vapour and droplets turn into each other. With what drains their sum stays.
#[test]
fn fog_that_moves_through_a_loop_keeps_its_water() {
    let source = "foundation.signal.sources.sine(amp = {2e-4, 'kg/s'}, frequency = {0.5, 'Hz'})";
    let sections = loop_of(source)
        .replace("RH0 = 0.4, x_g0 = 0.02", "RH0 = 1, x_g0 = 0.02, r_d0 = 0.02")
        .replace("track_properties);", "track_properties, enable_droplets = 1);");
    // The default tolerances; with those of the other tests it takes minutes.
    let mut run = try_run_within(1e-6, 1e-9, &[], &sections).unwrap();
    let water = |run: &Simulator, what: &str| -> f64 {
        let volumes = ["v", "u", "i.cell(1)", "i.cell(2)"];
        volumes.iter().map(|volume| run.value(&format!("{volume}.{what}")).unwrap()).sum()
    };
    advance(&mut run, 0.0);
    let (vapour, drops) = (water(&run, "mass_w"), water(&run, "mass_d"));
    advance(&mut run, 1.5);
    let (vapour_now, drops_now) = (water(&run, "mass_w"), water(&run, "mass_d"));
    assert!(vapour_now - vapour > 0.01 * drops, "{vapour} {vapour_now}");
    assert!(run.value("u.mass_d").unwrap() > 1e-9);
    // The film on the wall of the pipe runs out of the loop.
    let drained = run.value("drained").unwrap();
    assert!(drained > 1e-8, "{drained}");
    close(vapour_now + drops_now + drained, vapour + drops, 1e-6);
}

#[test]
fn a_sealed_loop_keeps_all_its_gases_for_an_hour() {
    let mut run = run(&[], &loop_of("foundation.signal.sources.constant(c = {1e-6, 'kg/s'})"));
    let sum = |run: &Simulator, what: &str| -> f64 {
        ["v", "u", "i.cell(1)", "i.cell(2)"]
            .iter()
            .map(|volume| run.value(&format!("{volume}.{what}")).unwrap())
            .sum()
    };
    advance(&mut run, 0.0);
    let before = ["mass", "mass_w", "mass_g"].map(|what| sum(&run, what));
    advance(&mut run, 3_600.0);
    for (what, before) in ["mass", "mass_w", "mass_g"].iter().zip(before) {
        close(sum(&run, what), before, 1e-6);
    }
}

/// The energy of the air grows by the work of piston and environment.
#[test]
fn pistons_and_vanes_give_their_work_to_the_air() {
    let sections = "  components
    c = foundation.moist_air.elements.translational_mechanical_converter(x.value = {0.1, 'm'}, RH0 = 0);
    s = foundation.mechanical.sources.constant_velocity(v0 = {-0.01, 'm/s'});
    w = foundation.mechanical.translational.reference;
    k = foundation.moist_air.elements.rotational_mechanical_converter(angle.value = {1, 'rad'}, RH0 = 0);
    n = foundation.mechanical.sources.constant_angular_velocity(w0 = {-0.1, 'rad/s'});
    r = foundation.mechanical.rotational.reference;
  end
  variables
    push = {value = {0, 'J'}, priority = priority.high};
    turn = {value = {0, 'J'}, priority = priority.high};
  end
  equations
    der(push) == -c.p*c.area*c.v;
    der(turn) == -k.p*k.displacement*k.w;
  end
  connections
    connect(s.R, c.R);
    connect(s.C, c.C, w.V);
    connect(n.R, k.R);
    connect(n.C, k.C, r.W);
  end";
    let names = ["c.energy", "k.energy", "push", "turn", "c.f", "k.t", "c.p", "k.p", "c.T", "k.T"];
    let start = after(0.0, sections, &names);
    let found = after(5.0, sections, &names);
    close(found[0] - start[0], found[2], 1e-6);
    close(found[1] - start[1], found[3], 1e-6);
    close(found[4], -(found[6] - 101_325.0) * 1e-3, 1e-9);
    close(found[5], -(found[7] - 101_325.0) * 1e-4, 1e-9);
    // Dry air is nearly a perfect gas with kappa = 1.4 here.
    let shrink: f64 = 11e-5 / 6e-5;
    close(found[8], 293.15 * shrink.powf(0.4), 5e-3);
    close(found[9], 293.15 * shrink.powf(0.4), 5e-3);
}

#[test]
fn wrong_choices_are_explained() {
    let refused = |parts: &str| {
        let sections = format!(
            "  components
    v = foundation.moist_air.elements.constant_volume_chamber;
    {parts}
  end
  connections
    connect(v.A, x.A);
  end"
        );
        match try_run(&[], &sections) {
            Ok(mut run) => run.advance(1.0).err().map(|errors| text(&errors)).unwrap_or_default(),
            Err(message) => message,
        }
    };
    let message = refused("x = foundation.moist_air.elements.reservoir(x_g0 = 0.1);");
    assert!(message.contains("the network has no trace gas"), "{message}");
    let message = refused("x = foundation.moist_air.elements.reservoir(r_d0 = 0.1);");
    assert!(message.contains("the network has no droplets"), "{message}");
    let message = refused(
        "x = foundation.moist_air.utilities.properties(T_TLU = {[223.15, 300, 473.15], 'K'}, \
         h_a_T = {[-5e4, 3e5, 2e5], 'J/kg'}, cp_a_T = {[1, 1, 1]*1e3, 'J/(kg*K)'}, \
         mu_a_T = {[1, 1, 1]*1e-5, 'Pa*s'}, k_a_T = {[1, 1, 1]*0.02, 'W/(m*K)'}, \
         h_w_T = {[24, 25, 28]*1e5, 'J/kg'}, cp_w_T = {[2, 2, 2]*1e3, 'J/(kg*K)'}, \
         mu_w_T = {[1, 1, 1]*1e-5, 'Pa*s'}, k_w_T = {[1, 1, 1]*0.02, 'W/(m*K)'}, \
         h_g_T = {[-5e4, 3e4, 2e5], 'J/kg'}, cp_g_T = {[1, 1, 1]*1e3, 'J/(kg*K)'}, \
         mu_g_T = {[1, 1, 1]*1e-5, 'Pa*s'}, k_g_T = {[1, 1, 1]*0.02, 'W/(m*K)'}, \
         p_ws_T = {[6, 3e3, 1e6], 'Pa'}, h_d_T = {[-2e5, 1e5, 8e5], 'J/kg'});",
    );
    assert!(message.contains("out of order at element 3"), "{message}");
}

#[test]
fn a_node_outside_the_range_is_named() {
    let message = |arguments: &str| {
        let sections = format!(
            "  components
    a = foundation.moist_air.elements.reservoir({arguments});
    v = foundation.moist_air.elements.constant_volume_chamber;
    o = foundation.moist_air.elements.local_restriction;
  end
  connections
    connect(a.A, o.A);
    connect(o.B, v.A);
  end"
        );
        match try_run(&[], &sections) {
            Ok(mut run) => run.advance(1.0).err().map(|errors| text(&errors)).unwrap_or_default(),
            Err(message) => message,
        }
    };
    let hot =
        message("T0 = {500, 'K'}, humidity_spec = foundation.enum.humidity_spec.specific_humidity");
    assert!(hot.contains("above the range of the air") && hot.contains("a.A"), "{hot}");
    // Half of 4.8 bar
    let steam = message("T0 = {150, 'degC'}");
    assert!(steam.contains("more water vapour than the pressure allows"), "{steam}");
}

/// Also where much of the air is trace gas, by Dalton's law
#[test]
fn humidity_is_exact_beside_a_trace_gas() {
    let shares = |arguments: &str| {
        let sections = format!(
            "  components
    a = foundation.moist_air.elements.reservoir(T0 = {{340, 'K'}}, x_g0 = 0.5, {arguments});
    m = foundation.moist_air.sensors.moisture;
    air = foundation.moist_air.utilities.properties(...
        trace_gas_model = foundation.enum.trace_gas_model.track_properties);
  end
  connections
    connect(a.A, m.A, air.A);
  end"
        );
        after(0.0, &sections, &["m.RH", "m.Y", "m.X"])
    };
    close(shares("RH0 = 0.8")[0], 0.8, 1e-9);
    let found = shares("humidity_spec = foundation.enum.humidity_spec.mole_fraction, y_w0 = 0.3");
    close(found[1], 0.3, 1e-9);
    // Moles for each kg: water x/M_w, trace gas 0.5/M_g, dry air (0.5 - x)/M_a
    let (water, trace, air) = (461.518, 188.924, 287.117);
    let x = 0.3 * 0.5 * (trace + air) / (water - 0.3 * (water - air));
    close(found[2], x, 1e-9);
}

/// `RH0` describes the start. Later the vessel may be so hot that vapour of
/// this humidity would need more than the whole pressure.
#[test]
fn a_vessel_may_get_hotter_than_its_first_humidity_allows() {
    let mut run = run(
        &[],
        "  components
    v = foundation.moist_air.elements.constant_volume_chamber;
    o = foundation.moist_air.elements.local_restriction;
    r = foundation.moist_air.elements.reservoir;
    f = foundation.thermal.sources.constant_heat_flow(Q0 = {5, 'W'});
    z = foundation.thermal.elements.reference;
  end
  connections
    connect(v.A, o.A);
    connect(o.B, r.A);
    connect(f.A, z.H);
    connect(f.B, v.H);
  end",
    );
    advance(&mut run, 30.0);
    // Half of the pressure of saturation exceeds 1 atm from 394 K on.
    assert!(run.value("v.T").unwrap() > 394.0);
}

/// Water condenses, evaporates and condenses again while air flows through, and
/// no water or energy is lost on the way.
#[test]
fn condensation_begins_and_ends_again_and_again() {
    for droplets in [0, 1] {
        let sections = format!(
            "  components
    r = foundation.moist_air.elements.reservoir(T0 = {{310, 'K'}}, RH0 = 0.6);
    q = foundation.moist_air.sources.constant_mass_flow(mdot0 = {{1e-4, 'kg/s'}}, ...
        work_model = foundation.enum.source_work.none);
    v = foundation.moist_air.elements.constant_volume_chamber;
    o = foundation.moist_air.elements.local_restriction;
    b = foundation.moist_air.elements.reservoir;
    c = foundation.thermal.sources.temperature;
    z = foundation.thermal.elements.reference;
    s = foundation.signal.sources.sine(amp = {{15, 'K'}}, frequency = {{0.1, 'Hz'}}, offset = {{293.15, 'K'}});
    w = foundation.thermal.elements.resistance(resistance = {{0.5, 'K/W'}});
    air = foundation.moist_air.utilities.properties(enable_droplets = {droplets});
  end
  variables
    water = {{value = {{0, 'kg'}}, priority = priority.high, nominal = {{1e-5, 'kg'}}}};
    heat = {{value = {{0, 'J'}}, priority = priority.high, nominal = {{100, 'J'}}}};
    humidity = 0;
  end
  equations
    der(water) == r.mdot_w + b.mdot_w + r.mdot_d + b.mdot_d + v.W;
    der(heat) == r.Phi + b.Phi + v.W*v.A.h_d - v.Q;
    humidity == v.A.RH;
  end
  connections
    connect(s.y, c.S);
    connect(c.A, z.H);
    connect(c.B, w.A);
    connect(w.B, v.H);
    connect(r.A, q.A, air.A);
    connect(q.B, v.A, o.A);
    connect(o.B, b.A);
  end"
        );
        let mut run = try_run_within(1e-6, 1e-9, &[], &sections).unwrap();
        advance(&mut run, 0.0);
        let sum = |run: &Simulator, names: [&str; 3]| -> f64 {
            names.iter().map(|name| run.value(name).unwrap()).sum()
        };
        let water = ["water", "v.mass_w", "v.mass_d"];
        let energy = |run: &Simulator| run.value("heat").unwrap() + run.value("v.energy").unwrap();
        let start = (sum(&run, water), energy(&run));
        // The wall is coldest at 7.5 s of every 10 s, and hottest at 2.5 s.
        for cycle in 0..3 {
            advance(&mut run, 10.0 * f64::from(cycle) + 3.0);
            assert!(run.value("humidity").unwrap() < 0.9);
            advance(&mut run, 10.0 * f64::from(cycle) + 7.5);
            assert!(run.value("humidity").unwrap() > 1.0);
            assert!(run.value("v.condensed").unwrap() > 1e-7);
        }
        close(sum(&run, water), start.0, 1e-6);
        let created = energy(&run) - start.1;
        assert!(created.abs() < 1e-4, "{created}");
        assert_eq!(run.statistics().events, 0);
    }
}
