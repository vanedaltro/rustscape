//! Writes a line over time as a component in Scape.

use std::fmt::Write as _;

use rustscape_ir::Diagnostic;

use super::model::{LineModel, Part};
use crate::text::{check_name, list, short};
use crate::unusable;

impl LineModel {
    /// The text of a component `name` in Scape. Its nodes are `p1` and `p2` for the near
    /// and the far end of the first conductor, `p3` and `p4` for the second and so on,
    /// and `n` for the return. `source` says where the numbers come from.
    ///
    /// The component also works in analyses over frequency, with the
    /// [error](Self::error) of the model. It has the thermal noise of its losses at the
    /// temperature `noise_temperature`.
    ///
    /// # Errors
    ///
    /// Fails if a component cannot have this name.
    pub fn text(&self, name: &str, source: &str) -> Result<String, Diagnostic> {
        check_name(name)?;
        let mut text = String::new();
        self.write(&mut text, name, &short(source))
            .map_err(|_| unusable("the text cannot be written"))?;
        Ok(text)
    }

    fn write(&self, text: &mut String, name: &str, source: &str) -> std::fmt::Result {
        let count = self.conductors();
        let losses = self.states() > 0;
        let conductors =
            if count == 1 { "one conductor".to_owned() } else { format!("{count} conductors") };
        let quality = if losses {
            format!(
                "it never gives out more energy than it got. Its\n    % S-parameters differ from the \
                 line by at most {:.2e} up to {} Hz.",
                self.error, self.highest
            )
        } else {
            "the line has no losses, and is exact.".to_owned()
        };
        writeln!(
            text,
            "component {name}
    % Line with {conductors} from {source}
    % Made by rustscape.
    %
    % Assumptions: {quality}
    % All currents return through n. At the start no wave is on the line.
    % Equations: for each mode, u = v + Z*i goes in and w = v - Z*i comes out. What
    % comes out is what came back from the near end at once, and what arrives from
    % the far end and its echo after one and two delays.

    nodes"
        )?;
        for k in 1..=2 * count {
            let side = if k % 2 == 1 { "left" } else { "right" };
            writeln!(text, "        p{k} = foundation.electrical.electrical;   % {k}:{side}")?;
        }
        writeln!(text, "        n = foundation.electrical.electrical;   % -:bottom\n    end\n")?;
        if losses {
            writeln!(
                text,
                "    parameters\n        noise_temperature = {{290, 'K'}};   % Temperature for its \
                 thermal noise\n    end\n"
            )?;
        }
        writeln!(text, "    parameters (Access = private)")?;
        for (k, part) in self.parts.iter().enumerate() {
            part.lists(text, k + 1)?;
        }
        writeln!(text, "    end\n\n    variables")?;
        for k in 1..=2 * count {
            writeln!(text, "        v{k} = {{0, 'V'}};   % Voltage of p{k} above n")?;
            writeln!(text, "        i{k} = {{0, 'A'}};   % Current into p{k}")?;
        }
        writeln!(text, "    end\n\n    variables (Access = private)")?;
        for (k, part) in self.parts.iter().enumerate() {
            let mode = k + 1;
            for (end, place) in [(1, "near"), (2, "far")] {
                writeln!(
                    text,
                    "        u{mode}{end} = {{0, 'V'}};   % Wave into mode {mode}, {place} end"
                )?;
                let states = part.states();
                if states > 0 {
                    writeln!(
                        text,
                        "        x{mode}{end} = {{value = {{zeros({states}, 1), 'V'}}, priority = \
                         priority.high}};   % Memory of this wave"
                    )?;
                }
            }
        }
        writeln!(text, "    end\n\n    branches")?;
        for k in 1..=2 * count {
            writeln!(text, "        i{k} : p{k}.i -> n.i;")?;
        }
        writeln!(text, "    end\n\n    equations")?;
        if losses {
            writeln!(
                text,
                "        assert(noise_temperature >= {{0, 'K'}}, 'noise_temperature must be at least 0 K');"
            )?;
        }
        for k in 1..=2 * count {
            writeln!(text, "        v{k} == p{k}.v - n.v;")?;
        }
        for (k, part) in self.parts.iter().enumerate() {
            self.equations(text, k, part)?;
        }
        writeln!(text, "    end\nend")
    }

    fn equations(&self, text: &mut String, k: usize, part: &Part) -> std::fmt::Result {
        let mode = k + 1;
        let count = self.conductors();
        for end in 1..=2 {
            let sum = |letter: char, factor: &dyn Fn(usize) -> f64| {
                let mut own = String::new();
                for conductor in 0..count {
                    let factor = factor(conductor);
                    if factor == 0.0 {
                        continue;
                    }
                    let name = format!("{letter}{}", 2 * conductor + end);
                    let sign = if own.is_empty() { "" } else { " + " };
                    let _ = if factor == 1.0 {
                        write!(own, "{sign}{name}")
                    } else {
                        write!(own, "{sign}({factor:?})*{name}")
                    };
                }
                own
            };
            let volts = sum('v', &|j| self.modes.inverse.at(k, j));
            let amperes = sum('i', &|j| self.modes.voltages.at(j, k));
            let other = 3 - end;
            writeln!(text, "        u{mode}{end} == {volts} + Z{mode}*({amperes});")?;
            write!(text, "        {volts} - Z{mode}*({amperes}) == ...\n            ")?;
            if part.states() == 0 {
                writeln!(text, "delay(u{mode}{other}, travel{mode});")?;
                continue;
            }
            writeln!(
                text,
                "at_once{mode}*u{mode}{end} + near{mode}*x{mode}{end} ...
            + delay(passes{mode}*u{mode}{other} + through{mode}*x{mode}{other}, travel{mode}) ...
            - delay(returns{mode}*u{mode}{end} + echo{mode}*x{mode}{end}, 2*travel{mode});
        der(x{mode}{end}) == change{mode}*x{mode}{end} + feel{mode}*u{mode}{end};"
            )?;
        }
        Ok(())
    }
}

impl Part {
    /// States at one end.
    fn states(&self) -> usize {
        self.poles.iter().map(|own| if own.im > 0.0 { 2 } else { 1 }).sum()
    }

    fn lists(&self, text: &mut String, mode: usize) -> std::fmt::Result {
        writeln!(
            text,
            "        Z{mode} = {{{:?}, 'Ohm'}};   % Impedance of mode {mode}",
            self.impedance
        )?;
        writeln!(text, "        travel{mode} = {{{:?}, 's'}};   % Its delay", self.delay)?;
        let states = self.states();
        if states == 0 {
            return Ok(());
        }
        for (name, own) in ["at_once", "passes", "returns"].iter().zip(self.direct) {
            writeln!(text, "        {name}{mode} = {own:?};")?;
        }
        let mut change = vec![0.0; states * states];
        let mut feel = vec![0.0; states];
        let mut give: [Vec<f64>; 3] = Default::default();
        let mut at = 0;
        for (place, residues) in self.poles.iter().zip(&self.residues) {
            // The states have the unit of a voltage.
            let rate = libm::hypot(place.re, place.im);
            let pair = place.im > 0.0;
            change[at * (states + 1)] = place.re;
            feel[at] = if pair { 2.0 * rate } else { rate };
            if pair {
                change[(at + 1) * (states + 1)] = place.re;
                change[at * states + at + 1] = place.im;
                change[(at + 1) * states + at] = -place.im;
            }
            for (own, residue) in give.iter_mut().zip(residues) {
                own.push(residue.re / rate);
                if pair {
                    own.push(residue.im / rate);
                }
            }
            at += if pair { 2 } else { 1 };
        }
        list(text, &format!("change{mode}"), &change, states, "1/s")?;
        list(text, &format!("feel{mode}"), &feel, 1, "1/s")?;
        for (name, own) in ["near", "through", "echo"].iter().zip(&give) {
            list(text, &format!("{name}{mode}"), own, states, "1")?;
        }
        Ok(())
    }
}
