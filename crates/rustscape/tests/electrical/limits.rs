//! Values that make no physical sense are refused with the valid range.

use rustscape::compiler::{Options, compile};

use crate::bench::{Bench, text};

/// Electrical parts with a wrong value, and what the message must say.
const ELECTRICAL: [(&str, &str); 50] = [
    ("elements.resistor(R = {-1, 'Ohm'})", "R must be 0 Ohm or more"),
    ("elements.capacitor(c = {0, 'F'})", "c must be greater than 0 F"),
    ("elements.capacitor(r = {-1, 'Ohm'})", "r must be 0 Ohm or more"),
    ("elements.capacitor(g = {-1, '1/Ohm'})", "g must be 0 1/Ohm or more"),
    ("elements.inductor(l = {-1, 'H'})", "l must be greater than 0 H"),
    ("elements.inductor(r = {-1, 'Ohm'})", "r must be 0 Ohm or more"),
    ("elements.inductor(g = {-1, '1/Ohm'})", "g must be 0 1/Ohm or more"),
    ("elements.potentiometer(R = {0, 'Ohm'})", "R must be greater than 0 Ohm"),
    (
        "elements.potentiometer(R_min = {9, 'kOhm'})",
        "R_min must be greater than 0 Ohm and at most half of R",
    ),
    ("elements.mutual_inductor(l1 = {0, 'H'})", "l1 must be greater than 0 H"),
    ("elements.mutual_inductor(l2 = {0, 'H'})", "l2 must be greater than 0 H"),
    ("elements.mutual_inductor(k = 1)", "k must be between -1 and 1"),
    ("elements.ideal_transformer(n = 0)", "n must be greater than 0"),
    ("elements.gyrator(g = {0, '1/Ohm'})", "g must be greater than 0 1/Ohm"),
    ("elements.band_limited_op_amp(gain = 0)", "gain must be greater than 0"),
    ("elements.band_limited_op_amp(R_in = {0, 'Ohm'})", "R_in must be greater than 0 Ohm"),
    ("elements.band_limited_op_amp(R_out = {-1, 'Ohm'})", "R_out must be 0 Ohm or more"),
    ("elements.band_limited_op_amp(bandwidth = {0, 'Hz'})", "bandwidth must be greater than 0 Hz"),
    ("elements.smooth_band_limited_op_amp(v_min = {20, 'V'})", "v_min must be less than v_max"),
    ("elements.smooth_band_limited_op_amp(softness = 0)", "softness must be greater than 0"),
    (
        "sources.pulse_voltage(t_delay = {1, 's'}, t_rise = {1e-20, 's'}, t_width = {0, 's'}, \
         t_fall = {1e-20, 's'}, t_period = {1e-18, 's'})",
        "t_period is too short to change the time",
    ),
    ("elements.diode(Vf = {-1, 'V'})", "Vf must be 0 V or more"),
    ("elements.diode(R_on = {0, 'Ohm'})", "R_on must be greater than 0 Ohm"),
    (
        "elements.diode(G_off = {9, '1/Ohm'})",
        "G_off must be greater than 0 1/Ohm and at most 1/R_on",
    ),
    ("elements.exponential_diode(I_s = {0, 'A'})", "I_s must be greater than 0 A"),
    ("elements.exponential_diode(n_e = 0)", "n_e must be greater than 0"),
    ("elements.exponential_diode(R_s = {-1, 'Ohm'})", "R_s must be 0 Ohm or more"),
    ("elements.controlled_switch(R_closed = {0, 'Ohm'})", "R_closed must be greater than 0 Ohm"),
    (
        "elements.controlled_switch(G_open = {0, '1/Ohm'})",
        "G_open must be greater than 0 1/Ohm and less",
    ),
    (
        "elements.smooth_controlled_switch(R_closed = {0, 'Ohm'})",
        "R_closed must be greater than 0 Ohm",
    ),
    ("elements.smooth_controlled_switch(G_open = {200, '1/Ohm'})", "less than 1/R_closed"),
    ("elements.smooth_controlled_switch(width = {0, 'V'})", "width must be greater than 0 V"),
    ("elements.variable_resistor(R_min = {0, 'Ohm'})", "R_min must be greater than 0 Ohm"),
    ("elements.variable_capacitor(C_min = {0, 'F'})", "C_min must be greater than 0 F"),
    ("elements.variable_capacitor(r = {-1, 'Ohm'})", "r must be 0 Ohm or more"),
    ("elements.variable_inductor(L_min = {0, 'H'})", "L_min must be greater than 0 H"),
    ("elements.variable_inductor(r = {-1, 'Ohm'})", "r must be 0 Ohm or more"),
    ("elements.rotational_converter(K = {0, 'V*s/rad'})", "K must be greater than 0 V*s/rad"),
    ("elements.translational_converter(K = {0, 'V*s/m'})", "K must be greater than 0 V*s/m"),
    ("elements.three_phase_star_load(R = {-1, 'Ohm'})", "R must be 0 Ohm or more"),
    ("elements.three_phase_star_load(L = {-1, 'H'})", "L must be 0 H or more"),
    ("elements.three_phase_delta_load(R = {0, 'Ohm'})", "R or L must be greater than 0"),
    ("sources.ac_voltage(frequency = {-1, 'Hz'})", "frequency must be 0 Hz or more"),
    ("sources.ac_current(frequency = {-1, 'Hz'})", "frequency must be 0 Hz or more"),
    ("sources.three_phase_voltage(frequency = {-1, 'Hz'})", "frequency must be 0 Hz or more"),
    ("sources.pulse_voltage(t_delay = {-1, 's'})", "t_delay must be 0 s or more"),
    ("sources.pulse_voltage(t_rise = {0, 's'})", "t_rise must be greater than 0 s"),
    ("sources.pulse_voltage(t_width = {-1, 's'})", "t_width must be 0 s or more"),
    ("sources.pulse_current(t_fall = {0, 's'})", "t_fall must be greater than 0 s"),
    ("sources.pulse_current(t_period = {0.1, 'ms'})", "t_period must be at least"),
];

/// The same for magnetic parts.
const MAGNETIC: [(&str, &str); 11] = [
    ("elements.fundamental_reluctance(R = {0, 'A/Wb'})", "R must be greater than 0 A/Wb"),
    ("elements.reluctance(len = {0, 'm'})", "len must be greater than 0 m"),
    ("elements.reluctance(area = {0, 'm^2'})", "area must be greater than 0 m^2"),
    ("elements.reluctance(mu_r = 0)", "mu_r must be greater than 0"),
    ("elements.variable_reluctance(len_min = {0, 'm'})", "len_min must be greater than 0 m"),
    ("elements.saturating_reluctance(len = {0, 'm'})", "len must be greater than 0 m"),
    (
        "elements.saturating_reluctance(B_table = {[0, 1, 1, 1.3, 1.4, 1.5, 2], 'T'})",
        "B_table must rise from each",
    ),
    (
        "elements.saturating_reluctance(B_table = {[0.1, 1, 1.1, 1.3, 1.4, 1.5, 2], 'T'})",
        "must start at 0",
    ),
    ("elements.reluctance_force_actuator(x_min = {0, 'm'})", "x_min must be greater than 0 m"),
    ("elements.smooth_reluctance_force_actuator(w = {0, 'm'})", "w must be greater than 0 m"),
    ("elements.electromagnetic_converter(n_turns = 0)", "n_turns must be greater than 0"),
];

/// Connections that give each network of a part a reference. Only the rules
/// for its values count here, not whether the circuit makes sense.
fn grounded(domain: &str, kind: &str) -> &'static str {
    if kind.contains("three_phase") {
        return "";
    }
    match kind {
        "elements.mutual_inductor" | "elements.ideal_transformer" | "elements.gyrator" => {
            "connect(x.p1, x.p2, *);"
        }
        "elements.electromagnetic_converter" => "connect(x.p, *); connect(x.N, *);",
        "elements.rotational_converter" | "elements.translational_converter" => {
            "connect(x.p, *); connect(x.R, *);"
        }
        _ if kind.contains("force_actuator") => "connect(x.N, *); connect(x.R, *);",
        _ if domain == "magnetic" => "connect(x.N, *);",
        _ => "connect(x.p, *);",
    }
}

#[test]
fn values_out_of_range_are_refused_with_the_valid_range() {
    let electrical = ELECTRICAL.map(|case| ("electrical", case));
    for (domain, (part, wanted)) in electrical.into_iter().chain(MAGNETIC.map(|c| ("magnetic", c)))
    {
        let ground = grounded(domain, part.split('(').next().unwrap());
        let circuit = format!(
            "components\n x = foundation.{domain}.{part};\nend\nconnections\n {ground}\nend"
        );
        let bench = Bench::with(&circuit, &[]).unwrap_or_else(|errors| panic!("{}", text(&errors)));
        let message = text(&compile(&bench.model, &Options::default()).err().unwrap_or_default());
        assert!(message.contains(wanted), "{part}: {message}");
        assert!(message.contains(".scape:"), "{message}");
    }
}
