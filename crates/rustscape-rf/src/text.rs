//! Writes a passive model as a component in Scape.

use std::fmt::Write as _;

use rustscape_ir::Diagnostic;

use crate::fit::Rational;
use crate::unusable;

/// How many numbers a line of a list has.
const LINE: usize = 5;

impl Rational {
    /// The text of a component `name` in Scape, with a node for each port, `p1`,
    /// `p2` and so on, and a common node `n`. `source` says where the numbers come
    /// from, such as the name of a file.
    ///
    /// # Errors
    ///
    /// Fails if a component cannot have this name.
    pub fn text(&self, name: &str, source: &str) -> Result<String, Diagnostic> {
        check_name(name)?;
        let mut text = String::new();
        self.write(&mut text, name, source).map_err(|_| unusable("the text cannot be written"))?;
        Ok(text)
    }

    fn write(&self, text: &mut String, name: &str, source: &str) -> std::fmt::Result {
        let ports = self.ports();
        let source = short(source);
        let states = self.states() / ports;
        writeln!(
            text,
            "component {name}
    % Network with {ports} ports from {source}
    % Made by rustscape.
    %
    % Assumptions: it is linear, and it never gives out more energy than it got.
    % Its S-parameters differ from the data by at most {:.2e}, from {} Hz to {} Hz.
    % Beyond these frequencies nothing supports the model.
    % Equations: for each port, u = v + R*i is what comes in and v - R*i what goes
    % out. The states x answer to u as fractions with common poles.

    nodes",
            self.error, self.band.0, self.band.1
        )?;
        for k in 1..=ports {
            let side = if k % 2 == 1 { "left" } else { "right" };
            writeln!(text, "        p{k} = foundation.electrical.electrical;   % {k}:{side}")?;
        }
        writeln!(
            text,
            "        n = foundation.electrical.electrical;   % -:bottom
    end

    parameters (Access = private)"
        )?;
        let mut direct = Vec::new();
        for i in 0..ports {
            for j in 0..ports {
                direct.push(self.across(i, j) * self.direct[(i, j)].re);
            }
        }
        list(text, "direct", &direct, ports, "1")?;
        if states > 0 {
            self.lists(text, states)?;
        }
        writeln!(text, "    end\n\n    variables")?;
        for k in 1..=ports {
            writeln!(text, "        v{k} = {{0, 'V'}};   % Voltage of p{k} above n")?;
            writeln!(text, "        i{k} = {{0, 'A'}};   % Current into p{k}")?;
        }
        writeln!(text, "    end\n")?;
        if states > 0 {
            writeln!(text, "    variables (Access = private)")?;
            for k in 1..=ports {
                writeln!(
                    text,
                    "        x{k} = {{value = {{zeros({states}, 1), 'V'}}, priority = \
                     priority.high}};   % Memory of what came in at p{k}"
                )?;
            }
            writeln!(text, "    end\n")?;
        }
        writeln!(text, "    branches")?;
        for k in 1..=ports {
            writeln!(text, "        i{k} : p{k}.i -> n.i;")?;
        }
        writeln!(text, "    end\n\n    equations")?;
        let wave = |k: usize, sign: char| {
            format!("v{} {sign} {{{:?}, 'Ohm'}}*i{}", k + 1, self.references[k], k + 1)
        };
        for k in 1..=ports {
            writeln!(text, "        v{k} == p{k}.v - n.v;")?;
        }
        let all = |sign: char| {
            (0..ports).map(|k| wave(k, sign)).collect::<Vec<_>>().join("; ...\n            ")
        };
        write!(text, "        [{}] == direct*[{}]", all('-'), all('+'))?;
        if states > 0 {
            for k in 1..=ports {
                write!(text, " ...\n            + give{k}*x{k}")?;
            }
        }
        writeln!(text, ";")?;
        if states > 0 {
            for k in 0..ports {
                writeln!(
                    text,
                    "        der(x{0}) == change*x{0} + feel*({1});",
                    k + 1,
                    wave(k, '+')
                )?;
            }
        }
        writeln!(text, "    end\nend")
    }

    /// What voltages have beyond waves: the root of the ratio of the references.
    fn across(&self, i: usize, j: usize) -> f64 {
        (self.references[i] / self.references[j]).sqrt()
    }

    /// The matrices of the states. They have the unit of a voltage, so each is
    /// multiplied by the size of its pole.
    fn lists(&self, text: &mut String, states: usize) -> std::fmt::Result {
        let ports = self.ports();
        let mut change = vec![0.0; states * states];
        let mut feel = vec![0.0; states];
        let mut at = 0;
        for pole in &self.poles {
            let place = pole.place;
            let rate = libm::hypot(place.re, place.im);
            change[at * (states + 1)] = place.re;
            feel[at] = rate;
            if place.im > 0.0 {
                feel[at] = 2.0 * rate;
                change[(at + 1) * (states + 1)] = place.re;
                change[at * states + at + 1] = place.im;
                change[(at + 1) * states + at] = -place.im;
                at += 1;
            }
            at += 1;
        }
        list(text, "change", &change, states, "1/s")?;
        list(text, "feel", &feel, 1, "1/s")?;
        for j in 0..ports {
            let mut give = Vec::new();
            for i in 0..ports {
                for pole in &self.poles {
                    let rate = libm::hypot(pole.place.re, pole.place.im);
                    let own = pole.residues[(i, j)] * (self.across(i, j) / rate);
                    give.push(own.re);
                    if pole.place.im > 0.0 {
                        give.push(own.im);
                    }
                }
            }
            list(text, &format!("give{}", j + 1), &give, states, "1")?;
        }
        Ok(())
    }
}

/// Fails if a component cannot have a name.
pub(crate) fn check_name(name: &str) -> Result<(), Diagnostic> {
    let mut letters = name.chars();
    let good = letters.next().is_some_and(|own| own.is_ascii_alphabetic())
        && letters.all(|own| own.is_ascii_alphanumeric() || own == '_');
    if good { Ok(()) } else { Err(unusable(format!("`{name}` cannot be the name of a component"))) }
}

/// Where numbers come from, fit for one line of a comment.
pub(crate) fn short(source: &str) -> String {
    source.chars().filter(|own| !own.is_control()).take(80).collect()
}

/// A parameter with a matrix, whose rows have `columns` numbers.
pub(crate) fn list(
    text: &mut String,
    name: &str,
    values: &[f64],
    columns: usize,
    unit: &str,
) -> std::fmt::Result {
    write!(text, "        {name} = {{[")?;
    for (row, part) in values.chunks(columns).enumerate() {
        if row > 0 {
            write!(text, "; ...\n            ")?;
        }
        for (k, own) in part.iter().enumerate() {
            match k {
                0 => {}
                k if k % LINE == 0 => write!(text, ", ...\n            ")?,
                _ => write!(text, ", ")?,
            }
            // Not `-0.0`.
            write!(text, "{:?}", own + 0.0)?;
        }
    }
    writeln!(text, "], '{unit}'}};")
}
