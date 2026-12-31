//! Curves of tests, for somebody who wants to see why one failed.

use super::super::question::{Names, Scale};
use super::super::{Measure, MeasureKind, Outcome, Simulation};
use super::curve::Curve;
use super::report::TestCheck;
use super::run::{OwnCurve, OwnLimit};
use crate::Diagnostic;

/// To which axis of a curve the limits of a check belong.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LimitAxis {
    /// They are values of the curve.
    Value,
    /// They are times, such as those of `reaches(x, 3 m) <= 2 s`.
    Time,
    /// They cannot be drawn, such as those of an integral.
    Neither,
}

impl LimitAxis {
    /// `value`, `time` or `neither`.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Value => "value",
            Self::Time => "time",
            Self::Neither => "neither",
        }
    }
}

/// A stored curve with how far a run may be away from it.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct StoredCurve {
    /// Times in seconds.
    pub times: Vec<f64>,
    /// Values in the unit of the [`TestCurve`].
    pub values: Vec<f64>,
    /// How far values may be away, in the same unit.
    pub near: f64,
    /// How far times may be away, in seconds.
    pub near_time: f64,
}

/// The curve that a check of a test is about.
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub struct TestCurve {
    /// What the test wanted and what came, as in its report.
    pub check: TestCheck,
    /// Times in seconds.
    pub times: Vec<f64>,
    /// The values of the variable.
    pub values: Vec<f64>,
    /// Their unit. That of the check can be another one, such as that of a time.
    pub unit: String,
    /// What the limits of the check are about.
    pub axis: LimitAxis,
    /// The lower and the upper limit on that axis: values in the unit of the curve, or
    /// times in seconds.
    pub limits: (Option<f64>, Option<f64>),
    /// The time and the value that the check measured, if it is a point of the curve.
    pub point: Option<(f64, f64)>,
    /// The value that a measure such as `reaches(x, 3 m)` looks for.
    pub level: Option<f64>,
    /// The stored curve, for a check about one.
    pub stored: Option<StoredCurve>,
}

/// The values of a variable at the times of the results and at the end.
pub(super) fn column(run: &Simulation, name: &str) -> Outcome<(Vec<f64>, Vec<f64>)> {
    let results = run.results();
    let mut times = results.times()?.to_vec();
    let mut values = results.column(name)?.to_vec();
    // The end need not be a multiple of the interval.
    if times.last().is_none_or(|last| *last < run.time()) {
        times.push(run.time());
        values.push(run.value(name, None)?);
    }
    Ok((times, values))
}

/// The curve that a limit is about.
pub(super) fn of_limit(
    own: &OwnLimit<'_>,
    (check, came): (&TestCheck, Option<f64>),
    names: &Names,
    run: &Simulation,
) -> Outcome<TestCurve> {
    let Measure { variable, kind, .. } = &own.limit.measure;
    let (mut times, mut values) = column(run, variable)?;
    let usual = names.scale(variable)?;
    let (axis, scale): (_, &Scale) = match kind {
        MeasureKind::End | MeasureKind::Largest | MeasureKind::Smallest | MeasureKind::Mean => {
            (LimitAxis::Value, &own.scale)
        }
        MeasureKind::Reaches { .. } => (LimitAxis::Time, &usual),
        _ => (LimitAxis::Neither, &usual),
    };
    for value in &mut values {
        *value = scale.show(*value);
    }
    // An extreme can be between two recorded times.
    if let (LimitAxis::Value, Some(time), Some(value)) = (axis, check.time, check.value) {
        let next = times.partition_point(|own| *own < time);
        if times.get(next) != Some(&time) {
            times.insert(next, time);
            values.insert(next, value);
        }
    }
    let level = match kind {
        MeasureKind::Reaches { level, .. } => Some(scale.show(*level)),
        _ => None,
    };
    let (limits, point) = match axis {
        LimitAxis::Value => {
            let is_end = matches!(kind, MeasureKind::End);
            let time = check.time.or(times.last().copied().filter(|_| is_end));
            ((check.lower, check.upper), time.zip(check.value))
        }
        LimitAxis::Time => ((own.limit.lower, own.limit.upper), came.zip(level)),
        LimitAxis::Neither => ((None, None), None),
    };
    let (check, unit) = (check.clone(), scale.unit.clone());
    Ok(TestCurve { check, times, values, unit, axis, limits, point, level, stored: None })
}

/// A curve beside the stored one.
pub(super) fn of_curve(
    own: &OwnCurve<'_>,
    check: &TestCheck,
    run: Curve<'_>,
    stored: Curve<'_>,
) -> TestCurve {
    let show = |values: &[f64]| values.iter().map(|own_value| own.scale.show(*own_value)).collect();
    let stored = StoredCurve {
        times: stored.times.to_vec(),
        values: show(stored.values),
        near: own.scale.difference(own.value),
        near_time: own.time,
    };
    TestCurve {
        check: check.clone(),
        times: run.times.to_vec(),
        values: show(run.values),
        unit: own.scale.unit.clone(),
        axis: LimitAxis::Neither,
        limits: (None, None),
        point: None,
        level: None,
        stored: Some(stored),
    }
}

/// Why a limit has no curve.
pub(super) fn constant(own: &OwnLimit<'_>) -> Diagnostic {
    let text =
        format!("`{}` does not change in a run, so it has no curve", own.limit.measure.variable);
    Diagnostic::error("invalid-test", text)
}
