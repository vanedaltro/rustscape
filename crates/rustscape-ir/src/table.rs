//! Lookup tables: data that is interpolated.
//!
//! Between data points a table is a smooth function. At breakpoints, where one
//! piece meets the next, some derivative jumps: the first with linear
//! interpolation, the second with smooth interpolation. A derivative asked for
//! exactly at a breakpoint is that of the piece above it, and at the last
//! breakpoint that of the piece below it. Between the simplices of scattered
//! data it is that of one of the adjacent pieces, always the same one.
//!
//! Passing a breakpoint is not an event. The error control of the solver
//! shortens the steps around a kink by itself. Compared with events at the
//! breakpoints this takes about as many steps for the same tolerance, and
//! tables with many breakpoints do not interrupt the run at each of them. A
//! model that needs a located kink can use a condition instead.

mod columns;
mod delaunay;
mod gridded;
mod isoline;
mod scattered;

use std::ops::Range;
use std::sync::Arc;

use rustscape_units::{Registry, Temperature, Unit};
use serde::{Deserialize, Serialize};

use crate::diagnostic::{Diagnostic, Origin};
use crate::evaluate::Number;

use gridded::Grid;
use isoline::Lines;
use scattered::Mesh;

/// Most coordinates a table can have.
pub const MAX_AXES: usize = 4;

/// A query this far outside the data, relative to the extent of the data, still
/// counts as inside. Otherwise round-off at an edge could stop a simulation.
pub const RANGE_SLACK: f64 = 1e-9;

/// How gridded data is interpolated.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Interpolation {
    /// By a function that is linear in each coordinate. It has kinks at the
    /// breakpoints.
    Linear,
    /// By cubic polynomials with a continuous first derivative.
    ///
    /// Slopes at the data points follow H. Akima, "A new method of
    /// interpolation and smooth curve fitting based on local procedures",
    /// J. ACM 17(4), 1970, with weights modified so that flat data stays flat.
    /// They are then limited as in J. M. Hyman, "Accurate monotonicity
    /// preserving cubic interpolation", SIAM J. Sci. Stat. Comput. 4(4), 1983,
    /// so that data that only rises or only falls gives a curve that does too.
    /// Several coordinates are combined by a tensor product.
    Smooth,
}

/// What a table does outside its data.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Extrapolation {
    /// Continues with the slope at the edge.
    Linear,
    /// Keeps the value at the closest point of the edge.
    Nearest,
    /// Stops the simulation. While a step is being solved the table continues
    /// linearly, so that the moment at which the edge is crossed can be found.
    Error,
}

/// How isolines are interpolated in one coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Style {
    /// The value at the closest breakpoint; halfway between two, the one that is
    /// further from zero.
    Closest,
    /// Straight lines between breakpoints.
    #[default]
    Linear,
    /// Parabolas with a continuous slope.
    Quadratic,
    /// Cubic polynomials with a continuous slope and curvature.
    Cubic,
}

/// How isolines continue beyond one end of a coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Ending {
    /// With the value at the end. Splines have a slope of zero there.
    Constant,
    /// With the value and slope at the end. Cubic splines have no curvature
    /// there.
    #[default]
    Linear,
    /// Not at all: the simulation stops. While a step is being solved the table
    /// continues linearly.
    Error,
}

/// The rules for one coordinate of isolines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Line {
    /// Between breakpoints.
    pub style: Style,
    /// Below the first breakpoint.
    pub below: Ending,
    /// Above the last breakpoint.
    pub above: Ending,
}

/// How the data points are arranged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Layout {
    /// A value for each combination of breakpoints.
    Gridded(Interpolation),
    /// Points anywhere, joined to triangles or tetrahedra by a Delaunay
    /// triangulation and interpolated linearly in each.
    ///
    /// The triangulation is made after scaling the extent of each coordinate
    /// to one, so it does not depend on units. Where several triangulations are
    /// possible or almost so, as in a regular grid, a fixed rule chooses one.
    Scattered,
    /// Lines of data over the last coordinate for values of the others, each
    /// with breakpoints of its own. Rules beyond the number of coordinates do
    /// not matter.
    Isolines([Line; MAX_AXES]),
}

/// Which partial derivative of a table is meant: how many times it is
/// differentiated by each coordinate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Partial(pub [u8; MAX_AXES]);

impl Partial {
    /// The table itself.
    pub const VALUE: Self = Self([0; MAX_AXES]);

    /// How many times it is differentiated in total.
    #[must_use]
    pub fn total(self) -> u32 {
        self.0.iter().map(|order| u32::from(*order)).sum()
    }
}

/// Numbers with their unit.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Samples {
    /// The numbers in SI units.
    pub data: Vec<f64>,
    /// The unit they were given in.
    pub unit: Unit,
}

/// What a table is made from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Source {
    layout: Layout,
    extrapolation: Extrapolation,
    axes: Vec<Samples>,
    values: Samples,
}

#[derive(Debug)]
enum Method {
    Grid(Grid),
    Mesh(Mesh),
    Lines(Lines),
}

#[derive(Debug)]
struct Inner {
    source: Source,
    method: Method,
    /// Differs for almost all different sources.
    fingerprint: u64,
}

/// Checked data ready for interpolation. Cloning is cheap.
///
/// Tables are equal if they are made from the same data.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(try_from = "Source", into = "Source")]
pub struct Table(Arc<Inner>);

impl PartialEq for Table {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || self.0.fingerprint == other.0.fingerprint && self.0.source == other.0.source
    }
}

impl From<Table> for Source {
    fn from(table: Table) -> Self {
        table.0.source.clone()
    }
}

/// Repeats all checks, so that stored data cannot break the evaluation.
impl TryFrom<Source> for Table {
    type Error = String;

    fn try_from(source: Source) -> Result<Self, String> {
        Self::build(source).map_err(|problem| problem.message)
    }
}

/// Why data cannot be used, with advice.
struct Problem {
    message: String,
    help: Option<&'static str>,
}

fn problem(message: impl Into<String>) -> Problem {
    Problem { message: message.into(), help: None }
}

/// A hash that is the same on every platform and in every run.
fn hash(words: impl Iterator<Item = u64>) -> u64 {
    // FNV-1a over whole numbers.
    words.fold(0xcbf2_9ce4_8422_2325, |hash, word| {
        (hash ^ word).wrapping_mul(0x0100_0000_01b3).rotate_left(29)
    })
}

fn fingerprint(source: &Source) -> u64 {
    let lists = source.axes.iter().chain([&source.values]);
    hash(lists.flat_map(|samples| {
        let numbers = samples.data.iter().map(|value| value.to_bits());
        [samples.data.len() as u64].into_iter().chain(numbers)
    }))
}

impl Table {
    /// Checks and prepares data on a grid.
    ///
    /// `axes` holds the breakpoints of one to four coordinates, each with a
    /// unit; they must rise or fall strictly. `values` has one entry for each
    /// combination of breakpoints, the last coordinate changing fastest.
    /// Temperatures are points on the scale. `origin` is where the data was
    /// written.
    ///
    /// # Errors
    ///
    /// Fails if a unit is invalid, a number is not finite, there are fewer than
    /// two breakpoints (three for smooth interpolation), breakpoints are not in
    /// order, or the number of values does not match.
    pub fn gridded(
        units: &Registry,
        axes: &[(&[f64], &str)],
        values: (&[f64], &str),
        interpolation: Interpolation,
        extrapolation: Extrapolation,
        origin: &Origin,
    ) -> Result<Self, Diagnostic> {
        Self::new(units, axes, values, Layout::Gridded(interpolation), extrapolation, origin)
    }

    /// Checks and prepares data at irregular points.
    ///
    /// `coordinates` holds the first, second and possibly third coordinate of
    /// every point, and `values` the value at each. `origin` is where the data
    /// was written.
    ///
    /// # Errors
    ///
    /// Fails if a unit is invalid, a number is not finite, the lists have
    /// different lengths, two points coincide, or all points lie on one line or
    /// plane.
    pub fn scattered(
        units: &Registry,
        coordinates: &[(&[f64], &str)],
        values: (&[f64], &str),
        extrapolation: Extrapolation,
        origin: &Origin,
    ) -> Result<Self, Diagnostic> {
        Self::new(units, coordinates, values, Layout::Scattered, extrapolation, origin)
    }

    /// Checks and prepares data on isolines, in any order.
    ///
    /// `axes` holds the first to at most fourth coordinate of every point with
    /// its unit and rules, and `values` the value at each. Points with exactly
    /// the same first coordinate form a line over the second, and so on.
    /// Interpolation begins with the last coordinate. `origin` is where the data
    /// was written.
    ///
    /// # Errors
    ///
    /// Fails if a unit is invalid, a number is not finite, the lists have
    /// different lengths, a line has fewer than two breakpoints, or a point
    /// occurs with two values.
    pub fn isolines(
        units: &Registry,
        axes: &[(&[f64], &str, Line)],
        values: (&[f64], &str),
        origin: &Origin,
    ) -> Result<Self, Diagnostic> {
        let mut rules = [Line::default(); MAX_AXES];
        rules.iter_mut().zip(axes).for_each(|(rule, axis)| *rule = axis.2);
        let used = &rules[..axes.len().min(MAX_AXES)];
        let fails = used.iter().any(|r| r.below == Ending::Error || r.above == Ending::Error);
        let extrapolation = if fails { Extrapolation::Error } else { Extrapolation::Linear };
        let axes: Vec<(&[f64], &str)> = axes.iter().map(|(data, unit, _)| (*data, *unit)).collect();
        Self::new(units, &axes, values, Layout::Isolines(rules), extrapolation, origin)
    }

    fn new(
        units: &Registry,
        axes: &[(&[f64], &str)],
        values: (&[f64], &str),
        layout: Layout,
        extrapolation: Extrapolation,
        origin: &Origin,
    ) -> Result<Self, Diagnostic> {
        let samples = |(data, unit): &(&[f64], &str)| {
            let unit = units.parse(unit).map_err(|e| {
                Diagnostic::error("invalid-unit", e.to_string()).at(origin, (*unit).to_owned())
            })?;
            let data = data.iter().map(|v| unit.to_si(*v, Temperature::Absolute)).collect();
            Ok(Samples { data, unit })
        };
        let axes = axes.iter().map(samples).collect::<Result<_, Diagnostic>>()?;
        let source = Source { layout, extrapolation, axes, values: samples(&values)? };
        Self::build(source).map_err(|Problem { message, help }| {
            let error = Diagnostic::error("invalid-table", message).at(origin, "this table");
            if let Some(help) = help { error.help(help) } else { error }
        })
    }

    /// Checks and prepares data in SI units on a grid; see [`Table::gridded`].
    /// The result of a failure is a message and advice.
    pub(crate) fn from_samples(
        axes: Vec<Samples>,
        values: Samples,
        interpolation: Interpolation,
        extrapolation: Extrapolation,
    ) -> Result<Self, (String, Option<&'static str>)> {
        let layout = Layout::Gridded(interpolation);
        let table = Self::build(Source { layout, extrapolation, axes, values });
        table.map_err(|Problem { message, help }| (message, help))
    }

    fn build(mut source: Source) -> Result<Self, Problem> {
        let allowed: Range<usize> = match source.layout {
            Layout::Gridded(_) | Layout::Isolines(_) => 1..MAX_AXES + 1,
            Layout::Scattered => 2..4,
        };
        if !allowed.contains(&source.axes.len()) {
            return Err(problem(format!(
                "this kind of table has {} to {} coordinates, not {}",
                allowed.start,
                allowed.end - 1,
                source.axes.len()
            )));
        }
        for (index, axis) in source.axes.iter().enumerate() {
            check_finite(&format!("coordinate {}", index + 1), &axis.data)?;
        }
        check_finite("the values", &source.values.data)?;
        // Negative zero would make equal tables look different.
        for samples in source.axes.iter_mut().chain([&mut source.values]) {
            samples.data.iter_mut().for_each(|value| *value += 0.0);
        }
        let method = match source.layout {
            Layout::Gridded(interpolation) => {
                gridded::normalise(&mut source.axes, &mut source.values.data, interpolation)?;
                let axes = source.axes.iter().map(|axis| axis.data.clone()).collect();
                let smooth = interpolation == Interpolation::Smooth;
                let hold = source.extrapolation == Extrapolation::Nearest;
                Method::Grid(Grid::new(axes, &source.values.data, smooth, hold)?)
            }
            Layout::Scattered => {
                let axes: Vec<&[f64]> = source.axes.iter().map(|a| a.data.as_slice()).collect();
                let hold = source.extrapolation == Extrapolation::Nearest;
                Method::Mesh(Mesh::new(&axes, &source.values.data, hold)?)
            }
            Layout::Isolines(rules) => {
                let axes: Vec<&[f64]> = source.axes.iter().map(|a| a.data.as_slice()).collect();
                Method::Lines(Lines::new(&axes, &source.values.data, &rules)?)
            }
        };
        let fingerprint = fingerprint(&source);
        Ok(Self(Arc::new(Inner { source, method, fingerprint })))
    }

    /// How the data is arranged.
    #[must_use]
    pub fn layout(&self) -> Layout {
        self.0.source.layout
    }

    /// What happens outside the data. For isolines it is an error if it is for
    /// one of their ends; [`Table::layout`] has all rules.
    #[must_use]
    pub fn extrapolation(&self) -> Extrapolation {
        self.0.source.extrapolation
    }

    /// The breakpoints of each coordinate, rising, or the coordinates of
    /// scattered points.
    #[must_use]
    pub fn axes(&self) -> &[Samples] {
        &self.0.source.axes
    }

    /// The values, with the last coordinate changing fastest.
    #[must_use]
    pub fn values(&self) -> &Samples {
        &self.0.source.values
    }

    /// The numbers at the points of a grid from which it is interpolated, or
    /// `None` for scattered points and isolines.
    ///
    /// These are the values. With smooth interpolation, each point has all
    /// products of slopes instead: entry `m` is differentiated once by each
    /// coordinate whose bit is set in `m`.
    #[must_use]
    pub fn nodes(&self) -> Option<&[f64]> {
        match &self.0.method {
            Method::Grid(grid) => Some(grid.nodes()),
            Method::Mesh(_) | Method::Lines(_) => None,
        }
    }

    /// The smallest and largest value of a coordinate in the data.
    ///
    /// # Panics
    ///
    /// Panics if there is no such coordinate.
    #[must_use]
    pub fn range(&self, axis: usize) -> (f64, f64) {
        extent(&self.0.source.axes[axis].data)
    }

    pub(crate) fn fingerprint(&self) -> u64 {
        self.0.fingerprint
    }

    /// The next derivative by one coordinate, or `None` if it is zero
    /// everywhere.
    pub(crate) fn raise(&self, mut partial: Partial, axis: usize) -> Option<Partial> {
        partial.0[axis] += 1;
        let exists = match (self.layout(), self.extrapolation()) {
            (Layout::Gridded(Interpolation::Linear), _) => partial.0[axis] <= 1,
            (Layout::Gridded(Interpolation::Smooth), _) => partial.0[axis] <= 3,
            (Layout::Scattered, Extrapolation::Nearest) => partial.total() <= 1,
            // Outside the data the slope itself changes along the edge.
            (Layout::Scattered, _) => partial.total() <= 2,
            (Layout::Isolines(rules), _) => isoline::raise(partial, axis, &rules),
        };
        exists.then_some(partial)
    }

    /// The value or a partial derivative at a point in SI units, one number
    /// for each coordinate. `NaN` if the number of coordinates is wrong.
    #[must_use]
    pub fn evaluate(&self, partial: Partial, point: &[f64]) -> f64 {
        self.evaluate_with(partial, point)
    }

    /// Like [`Table::evaluate`], with another kind of number. The real parts
    /// decide which piece of the table is used.
    pub fn evaluate_with<T: Number>(&self, partial: Partial, point: &[T]) -> T {
        if point.len() != self.axes().len() {
            return T::from_f64(f64::NAN);
        }
        if partial.0[point.len()..].iter().any(|order| *order > 0) {
            return T::from_f64(0.0);
        }
        match &self.0.method {
            Method::Grid(grid) => grid.evaluate(partial, point),
            Method::Mesh(mesh) => mesh.evaluate(partial, point),
            Method::Lines(lines) => lines.evaluate(&partial.0, point, &self.rules()),
        }
    }

    fn rules(&self) -> [Line; MAX_AXES] {
        match self.layout() {
            Layout::Isolines(rules) => rules,
            _ => [Line::default(); MAX_AXES],
        }
    }

    /// Whether a point lies within the data, apart from [`RANGE_SLACK`]. For
    /// isolines, it may also lie beyond an end where data may be continued.
    #[must_use]
    pub fn contains(&self, point: &[f64]) -> bool {
        point.len() == self.axes().len()
            && match &self.0.method {
                Method::Grid(grid) => grid.contains(point),
                Method::Mesh(mesh) => mesh.contains(point),
                Method::Lines(lines) => lines.allows(point, &self.rules()),
            }
    }

    /// A number of the size that the value or a derivative typically has, for an
    /// analysis that must not depend on where the table is evaluated.
    ///
    /// It is zero only if the table is zero everywhere or, for a derivative, if
    /// all values are equal. Different points and different tables give
    /// slightly different numbers, so that nothing cancels by accident.
    #[must_use]
    pub fn typical(&self, partial: Partial, point: &[f64]) -> f64 {
        let (low, high) = extent(&self.values().data);
        let spans = (0..self.axes().len()).map(|axis| {
            let (low, high) = self.range(axis);
            (high - low).powi(i32::from(partial.0[axis]))
        });
        let size = if partial == Partial::VALUE {
            if high.abs() >= low.abs() { high } else { low }
        } else {
            spans.fold(high - low, |size, span| size / span)
        };
        let words = point.iter().map(|x| x.to_bits()).chain([self.0.fingerprint]);
        // The bits of one, with others after the point: a number from one to two.
        size * f64::from_bits(1.0_f64.to_bits() | hash(words) >> 12)
    }

    /// Describes a point and the data next to each other, in the units of the
    /// data.
    #[must_use]
    pub fn describe(&self, point: &[f64]) -> String {
        let show = |unit: &Unit, value: f64| {
            // Conversion must not make a limit look like 4.999999999999999.
            let value = unit.from_si(value, Temperature::Absolute);
            format!("{value:.12e}").parse::<f64>().unwrap_or(value)
        };
        let parts: Vec<String> = self
            .axes()
            .iter()
            .zip(point)
            .enumerate()
            .map(|(index, (axis, value))| {
                let ((low, high), unit) = (self.range(index), &axis.unit);
                format!(
                    "coordinate {} is {} [{unit}] and the table covers {} to {} [{unit}]",
                    index + 1,
                    show(unit, *value),
                    show(unit, low),
                    show(unit, high)
                )
            })
            .collect();
        let mut text = parts.join("; ");
        if self.layout() == Layout::Scattered {
            text.push_str("; only the region between the data points counts as covered");
        }
        if matches!(self.layout(), Layout::Isolines(_)) && self.axes().len() > 1 {
            text.push_str("; each line of the data has a range of its own");
        }
        text
    }
}

fn extent(data: &[f64]) -> (f64, f64) {
    data.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), value| {
        (low.min(*value), high.max(*value))
    })
}

fn check_finite(what: &str, data: &[f64]) -> Result<(), Problem> {
    if let Some(position) = data.iter().position(|value| !value.is_finite()) {
        return Err(problem(format!(
            "{what} must be finite numbers, but number {} is {}",
            position + 1,
            data[position]
        )));
    }
    let (low, high) = extent(data);
    if !data.is_empty() && !(high - low).is_finite() {
        return Err(problem(format!("{what} are too far apart")));
    }
    Ok(())
}

/// `sum of a * b` for generic numbers.
fn dot<T: Number>(pairs: impl IntoIterator<Item = (T, T)>) -> T {
    use crate::graph::BinaryOp::{Add, Multiply};
    pairs
        .into_iter()
        .map(|(a, b)| a.binary(Multiply, b))
        .reduce(|sum, term| sum.binary(Add, term))
        .unwrap_or_else(|| T::from_f64(0.0))
}
