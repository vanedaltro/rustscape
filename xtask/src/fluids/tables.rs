//! Tables of a fluid that evaporates, as a library function.

use std::fmt::Write;

use super::equation::{Fluid, State};

/// What a table covers. All values are in SI units.
pub struct Plan {
    /// The name of the function.
    pub name: &'static str,
    /// What the comments say about the fluid, and where its properties come from.
    pub title: &'static str,
    pub sources: &'static [&'static str],
    pub fluid: Fluid,
    pub pressures: (f64, f64),
    /// The lowest and highest specific internal energy.
    pub energies: (f64, f64),
    /// Guesses of temperature and liquid density at the lowest pressure.
    pub start: (f64, f64),
}

/// Points along the pressure and in both phases.
const PRESSURES: usize = 36;
const LIQUID: usize = 13;
const VAPOUR: usize = 16;

/// `count` numbers from 0 to 1.
fn steps(count: usize) -> impl Iterator<Item = f64> {
    let last = u32::try_from(count - 1).unwrap_or(u32::MAX);
    (0..=last).map(move |k| f64::from(k) / f64::from(last))
}

/// The states of a fluid at the points of its tables.
pub struct Tables {
    pub pressures: Vec<f64>,
    /// From -1 at the lowest energy to 0 at saturation.
    pub liquid: Vec<f64>,
    /// From 1 at saturation to 2 at the highest energy.
    pub vapour: Vec<f64>,
    /// For each pressure the states in the liquid and in the vapour.
    pub below: Vec<Vec<State>>,
    pub above: Vec<Vec<State>>,
}

impl Tables {
    pub fn new(plan: &Plan) -> Result<Self, String> {
        let fluid = &plan.fluid;
        let (low, high) = (plan.pressures.0.ln(), plan.pressures.1.ln());
        // The saturation curves bend most near the critical point.
        let pressures: Vec<f64> = steps(PRESSURES)
            .map(|s| (low + (high - low) * (1.0 - (1.0 - s).powf(1.5))).exp())
            .collect();
        let liquid: Vec<f64> = steps(LIQUID).map(|s| 0.0 - (1.0 - s).powf(1.5)).collect();
        let vapour: Vec<f64> = steps(VAPOUR).map(|s| 1.0 + s.powf(1.5)).collect();
        let (temperature, density) = plan.start;
        let gas = plan.pressures.0 / (fluid.gas_constant * temperature);
        let mut saturated = (fluid.state(density, temperature), fluid.state(gas, temperature));
        let (mut below, mut above) = (Vec::new(), Vec::new());
        for pressure in &pressures {
            saturated = fluid.saturated(*pressure, &saturated.0, &saturated.1)?;
            let mut state = saturated.0;
            let width = state.energy - plan.energies.0;
            let mut line = vec![state];
            for x in liquid.iter().rev().skip(1) {
                state = fluid.next(&state, *pressure, saturated.0.energy + x * width)?;
                line.push(state);
            }
            line.reverse();
            below.push(line);
            state = saturated.1;
            let width = plan.energies.1 - state.energy;
            let mut line = vec![state];
            for x in &vapour[1..] {
                state = fluid.next(&state, *pressure, saturated.1.energy + (x - 1.0) * width)?;
                line.push(state);
            }
            above.push(line);
        }
        Ok(Self { pressures, liquid, vapour, below, above })
    }
}

/// Numbers with some significant digits, as short as possible.
fn number(value: f64, digits: usize) -> String {
    let rounded: f64 = format!("{value:.*e}", digits - 1).parse().unwrap_or(value);
    let (plain, short) = (format!("{rounded}"), format!("{rounded:e}"));
    if plain.len() <= short.len() { plain } else { short }
}

/// Rows of numbers in brackets, broken into lines.
fn matrix(rows: &[Vec<f64>], digits: usize) -> String {
    let mut text = String::from("[");
    let mut column = 4;
    for (r, row) in rows.iter().enumerate() {
        for (k, value) in row.iter().enumerate() {
            let value = number(*value, digits);
            let separator = match (r, k) {
                (0, 0) => "",
                (_, 0) => ";",
                _ => ",",
            };
            text.push_str(separator);
            if column + value.len() > 92 {
                text.push_str(" ...\n        ");
                column = 8;
            } else if !separator.is_empty() {
                text.push(' ');
            }
            text.push_str(&value);
            column += value.len() + 2;
        }
    }
    text.push(']');
    text
}

/// The library file with the tables of a fluid.
pub fn file(plan: &Plan) -> Result<String, String> {
    let tables = Tables::new(plan)?;
    let fluid = &plan.fluid;
    let mut values: Vec<(&str, &str, String)> = Vec::new();
    let mut single = |name, unit, value: f64| values.push((name, unit, number(value, 9)));
    single("p_min", "Pa", plan.pressures.0);
    single("p_max", "Pa", plan.pressures.1);
    single("u_min", "J/kg", plan.energies.0);
    single("u_max", "J/kg", plan.energies.1);
    single("p_critical", "Pa", fluid.critical_pressure);
    let mut line = |name, unit, line: Vec<f64>| values.push((name, unit, matrix(&[line], 9)));
    line("log_p", "1", tables.pressures.iter().map(|p| p.ln()).collect());
    line("x_liquid", "1", tables.liquid.clone());
    line("x_vapour", "1", tables.vapour.clone());
    let edge = |states: &[Vec<State>], last: bool| -> Vec<f64> {
        let at = |line: &Vec<State>| if last { line.last() } else { line.first() }.copied();
        states.iter().filter_map(at).map(|state| state.energy).collect()
    };
    line("u_liquid", "J/kg", edge(&tables.below, true));
    line("u_vapour", "J/kg", edge(&tables.above, false));
    let mut sheet = |name, unit, states: &[Vec<State>], digits, of: &dyn Fn(&State) -> f64| {
        let rows: Vec<Vec<f64>> = states.iter().map(|line| line.iter().map(of).collect()).collect();
        values.push((name, unit, matrix(&rows, digits)));
    };
    let viscosity = |s: &State| (fluid.viscosity)(s.density, s.temperature);
    let conductivity = |s: &State| (fluid.conductivity)(s.density, s.temperature);
    let prandtl = |s: &State| s.cp * viscosity(s) / conductivity(s);
    sheet("v_liquid", "m^3/kg", &tables.below, 9, &|s| s.density.recip());
    sheet("pv_vapour", "J/kg", &tables.above, 9, &|s| s.pressure / s.density);
    sheet("T_liquid", "K", &tables.below, 9, &|s| s.temperature);
    sheet("T_vapour", "K", &tables.above, 9, &|s| s.temperature);
    sheet("mu_liquid", "Pa*s", &tables.below, 5, &viscosity);
    sheet("mu_vapour", "Pa*s", &tables.above, 5, &viscosity);
    sheet("k_liquid", "W/(m*K)", &tables.below, 5, &conductivity);
    sheet("k_vapour", "W/(m*K)", &tables.above, 5, &conductivity);
    sheet("Pr_liquid", "1", &tables.below, 5, &prandtl);
    sheet("Pr_vapour", "1", &tables.above, 5, &prandtl);

    let names: Vec<&str> = values.iter().map(|(name, ..)| *name).collect();
    let results: Vec<String> = names.chunks(6).map(|names| names.join(", ")).collect();
    let results = results.join(", ...\n    ");
    let mut text = format!("function [{results}] = {}()\n% {}\n", plan.name, plan.title);
    text.push_str("% Made by `cargo xtask fluids update`. Change xtask/src/fluids instead.\n");
    for source in plan.sources {
        let _ = writeln!(text, "% {source}");
    }
    text.push_str("  definitions\n");
    for (name, unit, value) in values {
        let _ = writeln!(text, "    {name} = {{{value}, '{unit}'}};");
    }
    text.push_str("  end\nend\n");
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_short() {
        assert_eq!(number(1005.0, 9), "1005");
        assert_eq!(number(0.001_000_123_456, 7), "0.001000123");
        assert_eq!(number(1.234_567_89e-6, 5), "1.2346e-6");
        let text = matrix(&[vec![1.0, 2.0], vec![3.0, 4.0]], 3);
        assert_eq!(text, "[1, 2; 3, 4]");
    }
}
