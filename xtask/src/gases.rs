//! Tables of dry air, water vapour and carbon dioxide for the library.
//!
//! `cargo xtask gases update` computes them from published correlations and
//! writes them as functions without arguments. `cargo xtask gases` says whether
//! the files are what the correlations give.

mod air;
mod carbon_dioxide;
mod water;

use std::fmt::Write as _;
use std::fs;

/// A pressure in Pa at which air is an ideal gas.
const THIN: f64 = 1e-3;

const LIBRARY: &str = "crates/rustscape-lang/library/foundation";

/// Writes the files, or compares them.
pub fn run(update: bool) -> Result<(), String> {
    for (name, text) in [("gas/dry_air.scape", dry_air()), ("moist_air/species.scape", species())] {
        let path = format!("{LIBRARY}/{name}");
        if update {
            fs::write(&path, text).map_err(|error| format!("cannot write {path}: {error}"))?;
            continue;
        }
        let found =
            fs::read_to_string(&path).map_err(|error| format!("cannot read {path}: {error}"))?;
        if found != text {
            return Err(format!("{path} is out of date; run `cargo xtask gases update`"));
        }
    }
    Ok(())
}

/// `name = {[...], 'unit'};` with a row for each inner list.
fn array(name: &str, unit: &str, rows: &[Vec<f64>], digits: usize) -> String {
    let mut text = format!("    {name} = {{[...");
    for (number, row) in rows.iter().enumerate() {
        text.push_str(if number > 0 { "; ...\n       " } else { "\n       " });
        let mut width = 7;
        for (place, value) in row.iter().enumerate() {
            let item = short(*value, digits);
            if width + item.len() > 88 {
                text.push_str(" ...\n       ");
                width = 7;
            }
            let comma = if place + 1 < row.len() { "," } else { "" };
            let _ = write!(text, " {item}{comma}");
            width += item.len() + 2;
        }
    }
    let _ = writeln!(text, "], '{unit}'}};");
    text
}

/// A number with so many significant digits, without needless zeros.
fn short(value: f64, digits: usize) -> String {
    let rounded: f64 = format!("{value:.*e}", digits - 1).parse().unwrap_or(value);
    if rounded == 0.0 || (1e-3..1e9).contains(&rounded.abs()) {
        format!("{rounded}")
    } else {
        format!("{rounded:e}")
    }
}

fn steps(from: f64, step: f64, to: f64) -> Vec<f64> {
    let mut found = vec![from];
    while let Some(last) = found.last().copied().filter(|last| last + step / 2.0 < to) {
        found.push(last + step);
    }
    found
}

fn dry_air() -> String {
    let mut temperatures = steps(200.0, 20.0, 300.0);
    temperatures.push(325.0);
    temperatures.extend(steps(350.0, 50.0, 600.0));
    temperatures.extend(steps(700.0, 100.0, 1_000.0));
    let pressures = [1e3, 1e5, 5e5, 1e6, 2e6, 3e6, 4e6, 6e6, 8e6, 1e7];
    let thin: Vec<air::Air> = temperatures.iter().map(|t| air::at(THIN, *t)).collect();
    let dense: Vec<Vec<air::Air>> =
        pressures.iter().map(|p| temperatures.iter().map(|t| air::at(*p, *t)).collect()).collect();
    let line = |of: fn(&air::Air) -> f64| vec![thin.iter().map(of).collect::<Vec<_>>()];
    let grid = |of: fn(&air::Air) -> f64| -> Vec<Vec<f64>> {
        dense.iter().map(|row| row.iter().map(of).collect()).collect()
    };
    let mut text = String::from(
        "function [T, h_T, s_T, cp_T, mu_T, k_T, p, Z_pT, h_pT, sigma_pT, cp_pT, kappa_pT, mu_pT, k_pT] = dry_air()
% Tables of dry air
% Made by `cargo xtask gases update`; do not edit. Temperatures T and properties at
% zero pressure over them, with the entropy s_T at 1 atm; then pressures p, and
% properties with a row for each pressure. sigma_pT is the entropy + R*log(p/1 atm),
% and kappa_pT = a^2*rho/p the isentropic exponent. The equation of state is that of
% E. W. Lemmon et al., J. Phys. Chem. Ref. Data 29, 331 (2000). Viscosity and
% conductivity are those of K. Kadoya et al., J. Phys. Chem. Ref. Data 14, 947 (1985).
  definitions
",
    );
    text += &array("T", "K", std::slice::from_ref(&temperatures), 7);
    text += &array("h_T", "J/kg", &line(|a| a.enthalpy), 8);
    text += &array("s_T", "J/(kg*K)", &line(air::Air::reduced_entropy), 7);
    text += &array("cp_T", "J/(kg*K)", &line(|a| a.heat_capacity), 7);
    text += &array("mu_T", "Pa*s", &line(|a| a.viscosity), 6);
    text += &array("k_T", "W/(m*K)", &line(|a| a.conductivity), 6);
    text += &array("p", "Pa", &pressures.map(|p| vec![p]), 7);
    text += &array("Z_pT", "1", &grid(air::Air::compressibility), 7);
    text += &array("h_pT", "J/kg", &grid(|a| a.enthalpy), 8);
    text += &array("sigma_pT", "J/(kg*K)", &grid(air::Air::reduced_entropy), 7);
    text += &array("cp_pT", "J/(kg*K)", &grid(|a| a.heat_capacity), 6);
    text += &array("kappa_pT", "1", &grid(air::Air::isentropic_exponent), 7);
    text += &array("mu_pT", "Pa*s", &grid(|a| a.viscosity), 5);
    text += &array("k_pT", "W/(m*K)", &grid(|a| a.conductivity), 5);
    text + "  end\nend\n"
}

fn species() -> String {
    let temperatures = steps(223.15, 5.0, 473.15);
    let line =
        |of: &dyn Fn(f64) -> f64| vec![temperatures.iter().map(|t| of(*t)).collect::<Vec<_>>()];
    let zero = air::at(THIN, 273.15).enthalpy;
    let mut text = String::from(
        "function [T, h_a, cp_a, mu_a, k_a, h_w, cp_w, mu_w, k_w, h_g, cp_g, mu_g, k_g, p_ws, h_d] = species()
% Tables of dry air (a), water vapour (w), carbon dioxide (g) and liquid water (d)
% Made by `cargo xtask gases update`; do not edit. The gases are ideal gases. The
% enthalpies of air and carbon dioxide are zero at 0 degC, and that of liquid water is
% nearly zero there. p_ws is the pressure of saturated vapour over liquid water, also
% below 0 degC. The sources are in `docs/references.md`.
  definitions
",
    );
    text += &array("T", "K", std::slice::from_ref(&temperatures), 7);
    text += &array("h_a", "J/kg", &line(&|t| air::at(THIN, t).enthalpy - zero), 7);
    text += &array("cp_a", "J/(kg*K)", &line(&|t| air::at(THIN, t).heat_capacity), 6);
    text += &array("mu_a", "Pa*s", &line(&|t| air::at(THIN, t).viscosity), 5);
    text += &array("k_a", "W/(m*K)", &line(&|t| air::at(THIN, t).conductivity), 5);
    text += &array("h_w", "J/kg", &line(&water::vapour_enthalpy), 8);
    text += &array("cp_w", "J/(kg*K)", &line(&water::vapour_heat_capacity), 6);
    text += &array("mu_w", "Pa*s", &line(&water::vapour_viscosity), 5);
    text += &array("k_w", "W/(m*K)", &line(&water::vapour_conductivity), 5);
    text += &array("h_g", "J/kg", &line(&carbon_dioxide::enthalpy), 7);
    text += &array("cp_g", "J/(kg*K)", &line(&carbon_dioxide::heat_capacity), 6);
    text += &array("mu_g", "Pa*s", &line(&carbon_dioxide::viscosity), 5);
    text += &array("k_g", "W/(m*K)", &line(&carbon_dioxide::conductivity), 5);
    text += &array("p_ws", "Pa", &line(&water::saturation_pressure), 7);
    text += &array("h_d", "J/kg", &line(&water::liquid_enthalpy), 7);
    text + "  end\nend\n"
}
