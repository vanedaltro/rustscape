//! Writes moorings as items of a mechanism in text.

use rustscape_ir::Diagnostic;

use crate::floating::{numbers, rows_of_three};
use crate::numbers::real;
use crate::write::is_name;
use crate::{Holding, MooredLine, unusable};

fn unwritable(_: std::fmt::Error) -> Diagnostic {
    unusable("the text cannot be written")
}

fn check_names(names: &[&str]) -> Result<(), Diagnostic> {
    match names.iter().find(|own| !is_name(own)) {
        Some(own) => Err(unusable(format!("`{own}` cannot be a name in a mechanism"))),
        None => Ok(()),
    }
}

/// A setting with numbers in one row, or with rows of three.
fn setting(name: &str, values: &[f64], rows: bool, unit: &str) -> Result<String, Diagnostic> {
    let mut text = format!(", ...\n{name} = {{[");
    let written = if rows {
        rows_of_three(&mut text, values)
    } else {
        numbers(&mut text, values, usize::MAX)
    };
    written.map_err(unwritable)?;
    Ok(text + "], '" + unit + "'}")
}

impl Holding {
    /// The item `mooring` with this matrix, for the section `contacts` of a mechanism.
    /// `rest` is the place that [`Self::new`] had, where the origin of the body rests.
    ///
    /// # Errors
    /// Fails if `name` or `body` cannot be names.
    pub fn text(&self, name: &str, body: &str, rest: [f64; 3]) -> Result<String, Diagnostic> {
        check_names(&[name, body])?;
        let part = |row, column| self.stiffness.block(row, column, 3, 3);
        let mut text = format!("{name} = mooring({body}");
        text += &setting("stiffness", part(0, 0).values(), true, "N/m")?;
        text += &setting("coupling", part(0, 3).values(), true, "N/rad")?;
        text += &setting("turning", part(3, 3).values(), true, "N*m/rad")?;
        text += &setting("force", &self.force, false, "N")?;
        text += &setting("moment", &self.moment, false, "N*m")?;
        text += &setting("rest", &rest, false, "m")?;
        Ok(text + ");\n")
    }
}

/// The table of one line for the item `mooring_table` of a mechanism.
#[derive(Debug, Clone, PartialEq)]
pub struct LineTable {
    /// The line, from which the table is made.
    pub line: MooredLine,
    /// The level distances from the anchor in m.
    pub distances: Vec<f64>,
    /// The heights above the anchor in m.
    pub heights: Vec<f64>,
    /// The force towards the anchor in N, for each height a value for each distance.
    pub level: Vec<f64>,
    /// The force downwards in N, in the same order.
    pub down: Vec<f64>,
}

impl LineTable {
    /// The table for a body that moves by up to `reach` to all sides, and up and down,
    /// from where the line holds it at rest. It has `points` distances, and half as many
    /// heights. An anchor at the height `-depth` is on the seabed, below which the
    /// table does not go.
    ///
    /// # Errors
    /// Fails if the reach is not above zero, if there are fewer than 5 points, or if the
    /// line has no position of rest at one of the points.
    pub fn new(
        line: MooredLine,
        depth: f64,
        reach: f64,
        points: usize,
    ) -> Result<Self, Diagnostic> {
        if !(reach > 0.0 && reach.is_finite() && (5..=10_000).contains(&points)) {
            return Err(unusable(
                "a table of a line needs a reach above zero, and from 5 to 10000 points",
            ));
        }
        let [x, y, up]: [f64; 3] = std::array::from_fn(|k| line.fairlead[k] - line.anchor[k]);
        let far = libm::hypot(x, y);
        let on_seabed = line.on_seabed(depth)?;
        if on_seabed && up < 0.0 {
            return Err(unusable("the line ends below the seabed on which its anchor is"));
        }
        let lowest = if on_seabed { (up - reach).max(0.0) } else { up - reach };
        let even = |from: f64, to: f64, count: usize| -> Vec<f64> {
            let step = (to - from) / real(count - 1);
            (0..count).map(|k| if k + 1 == count { to } else { from + step * real(k) }).collect()
        };
        let distances = even((far - reach).max(0.0), far + reach, points);
        let heights = even(lowest, up + reach, points.div_ceil(2));
        let [level, down] = line.line.table(&distances, &heights, on_seabed)?;
        Ok(Self { line, distances, heights, level, down })
    }

    /// The item `mooring_table`, for the section `contacts` of a mechanism. The origin
    /// of the body rests at `rest`.
    ///
    /// # Errors
    /// Fails if `name` or `body` cannot be names.
    pub fn text(&self, name: &str, body: &str, rest: [f64; 3]) -> Result<String, Diagnostic> {
        check_names(&[name, body])?;
        let at: [f64; 3] = std::array::from_fn(|k| self.line.fairlead[k] - rest[k]);
        let mut text = format!("{name} = mooring_table({body}");
        text += &setting("anchor", &self.line.anchor, false, "m")?;
        text += &setting("distances", &self.distances, false, "m")?;
        text += &setting("level", &self.level, false, "N")?;
        text += &setting("heights", &self.heights, false, "m")?;
        text += &setting("down", &self.down, false, "N")?;
        text += &setting("at", &at, false, "m")?;
        Ok(text + ");\n")
    }
}
