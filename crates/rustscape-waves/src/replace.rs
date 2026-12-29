//! Another sea for a model that has one already.

use rustscape_ir::Diagnostic;

use crate::floating::{numbers, rows_of_three};
use crate::{Coefficients, Motion, Sea, Wave, unusable};

/// A row or rows of numbers with a unit, as the value of a parameter in Scape.
fn value(values: &[f64], in_threes: bool, unit: &str) -> Result<String, Diagnostic> {
    let mut text = String::from("{[");
    let written = if in_threes {
        rows_of_three(&mut text, values)
    } else {
        numbers(&mut text, values, usize::MAX)
    };
    written.map_err(|_| unusable("the text cannot be written"))?;
    Ok(text + "], '" + unit + "'}")
}

impl Sea {
    /// The parameters that put this sea in the place of another one, with their values
    /// as texts in Scape.
    ///
    /// Both [`Heave`](crate::Heave) and [`Floating`](crate::Floating) write a sea as
    /// parameters: `frequencies`, `heights` and `phases` of its waves, `soft_start`, and
    /// the `forces` and `delays` for each wave. Those of `Floating` have rows of three
    /// numbers, `directions`, and `moments` with `moment_delays` if a body can turn. Any
    /// other part whose parameters have these names works as well. `has` tells which of
    /// them there are.
    ///
    /// `pushed` has the coefficients and the numbers of the bodies in them, which are
    /// needed if there are `forces` with `delays`. A part that has only `forces` computes them.
    ///
    /// # Errors
    /// Fails if the parameters cannot hold this sea, such as one from the side without
    /// `directions`, or if the coefficients have no force for one of its waves.
    pub fn settings(
        &self,
        has: impl Fn(&str) -> bool,
        pushed: Option<(&Coefficients, &[usize])>,
    ) -> Result<Vec<(&'static str, String)>, Diagnostic> {
        for name in ["frequencies", "heights", "phases"] {
            if !has(name) {
                return Err(unusable(format!("there is no parameter `{name}` for the waves")));
            }
        }
        let (whole, forced) = (has("directions"), has("forces") && has("delays"));
        if !whole && !forced && self.waves.iter().any(|own| own.direction != 0.0) {
            let why = "the sea has a direction, but there is no parameter `directions` for it";
            return Err(unusable(why));
        }
        let part = |pick: fn(&Wave) -> f64| self.waves.iter().map(pick).collect::<Vec<_>>();
        let mut found = vec![
            ("frequencies", value(&part(|own| own.frequency), false, "rad/s")?),
            ("heights", value(&part(|own| own.amplitude), false, "m")?),
            ("phases", value(&part(|own| own.phase), false, "rad")?),
        ];
        if whole {
            found.push(("directions", value(&part(|own| own.direction), false, "rad")?));
        }
        if has("soft_start") {
            found.push(("soft_start", format!("{{{:?}, 's'}}", self.soft_start)));
        } else if self.soft_start > 0.0 {
            return Err(unusable("there is no parameter `soft_start`, so the waves cannot grow")
                .help("write the body again with `--soft-start`"));
        }
        if !forced {
            return Ok(found);
        }
        let Some((coefficients, bodies)) = pushed else {
            return Err(unusable("the forces of the waves need the coefficients of the body"));
        };
        let heave = [Motion::Heave];
        let rows: Vec<(&str, &str, &str, &[Motion])> = if whole {
            let mut rows: Vec<(_, _, _, &[Motion])> =
                vec![("forces", "delays", "N", &[Motion::Surge, Motion::Sway, Motion::Heave])];
            if has("moments") {
                let turns = &[Motion::Roll, Motion::Pitch, Motion::Yaw];
                rows.push(("moments", "moment_delays", "N*m", turns));
            }
            rows
        } else {
            vec![("forces", "delays", "N", &heave)]
        };
        for (size, angle, unit, motions) in rows {
            let (mut sizes, mut angles) = (Vec::new(), Vec::new());
            for body in bodies {
                let mut columns = Vec::new();
                for motion in motions {
                    let place = Coefficients::place(*body, *motion);
                    // A joint holds the body in motions that the file does not have.
                    let known = !whole || coefficients.has(place);
                    columns.push(known.then(|| self.force(coefficients, place)).transpose()?);
                }
                for wave in 0..self.waves.len() {
                    for own in &columns {
                        let own = own.as_ref().map(|own| own[wave]);
                        sizes.push(own.map_or(0.0, |own| own.amplitude));
                        angles.push(own.map_or(0.0, |own| own.phase));
                    }
                }
            }
            found.push((size, value(&sizes, whole, unit)?));
            found.push((angle, value(&angles, whole, "rad")?));
        }
        Ok(found)
    }
}
