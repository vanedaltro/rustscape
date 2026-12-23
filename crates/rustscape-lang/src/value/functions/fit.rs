//! Polynomials and interpolation.

use super::arguments::Call;
use super::linear;
use crate::value::array::Array;
use crate::value::data::Value;
use crate::value::evaluator::Evaluator;
use crate::value::measure::Quantity;
use crate::value::number::magnitude;
use crate::value::problem::Problem;

type Computed = Result<Value, Problem>;

pub(super) fn polyval(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let (coefficients, unit) = call.linear(0)?;
    if !coefficients.is_vector() && !coefficients.is_empty() {
        return Err(call
            .wrong(0, "a vector of coefficients")
            .on(0, format!("is {}", call.arguments[0].describe())));
    }
    let points = call.pure(1)?;
    evaluator.work(&[coefficients.len(), points.len()])?;
    // Starting from zero would multiply it by an infinite position.
    let (first, rest) = coefficients.items().split_first().unwrap_or((&0.0, &[]));
    let evaluate = |x: &f64| rest.iter().fold(*first, |sum, c| sum * x + c);
    Ok(linear(points.map(evaluate), unit))
}

pub(super) fn polyfit(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let x = call.pure(0)?;
    let (y, unit) = call.linear(1)?;
    let degree = call.integer(2)?;
    let degree = usize::try_from(degree)
        .map_err(|_| call.wrong(2, "a whole number from zero").on(2, format!("is {degree}")))?;
    if x.len() != y.len() {
        return Err(Problem::new("`polyfit` needs as many values as positions")
            .on(0, format!("has {} elements", x.len()))
            .on(1, format!("has {} elements", y.len())));
    }
    let count = degree.saturating_add(1);
    if x.len() < count {
        return Err(Problem::new(format!(
            "a polynomial of degree {degree} needs at least {count} points, not {}",
            x.len()
        )));
    }
    evaluator.reserve(&[x.len(), count])?;
    evaluator.work(&[x.len(), count, count])?;
    // One column for each power, the highest first. Positions around one keep
    // the columns similar in size.
    let scale = magnitude(x.items());
    let mut columns = vec![vec![1.0; x.len()]];
    for _ in 0..degree {
        let last = &columns[columns.len() - 1];
        columns.push(last.iter().zip(x.items()).map(|(power, x)| power * (x / scale)).collect());
    }
    let items = columns.into_iter().rev().flatten().collect();
    let powers = Array::build(vec![x.len(), count], items);
    let solution = evaluator.least_squares(&powers, &Array::column(y.into_items()), 0);
    let mut coefficients = solution.into_items();
    let mut divisor = 1.0;
    for coefficient in coefficients.iter_mut().rev() {
        *coefficient /= divisor;
        divisor *= scale;
    }
    Ok(linear(Array::row(coefficients), unit))
}

/// Straight lines between points in one dimension.
pub(super) fn interp1(evaluator: &mut Evaluator<'_>, call: &Call<'_>) -> Computed {
    let implicit = call.len() == 2;
    let (table, query) = if implicit { (0, 1) } else { (1, 2) };
    let Quantity { values: table_values, measure } = call.quantity(table)?;
    let (points, at) = if implicit {
        let count = table_values.len();
        let points = (0..count).map(|i| crate::value::number::from_size(i + 1)).collect();
        (Array::row(points), call.pure(query)?)
    } else {
        let (points, at) = (call.quantity(0)?, call.quantity(query)?);
        evaluator.comparable("combine", (0, query), &points.measure, &at.measure)?;
        let at = at.converted(&points.measure);
        (points.values, at)
    };
    if !points.is_vector() || !table_values.is_vector() || points.len() != table_values.len() {
        return Err(Problem::new("`interp1` needs one value for each position, both as vectors")
            .on(0, format!("is {}", call.arguments[0].describe()))
            .on(table, format!("is {}", call.arguments[table].describe())));
    }
    if points.len() < 2 {
        return Err(Problem::new("`interp1` needs at least two points")
            .on(0, format!("is {}", call.arguments[0].describe())));
    }
    let mut pairs: Vec<(f64, f64)> =
        points.items().iter().copied().zip(table_values.items().iter().copied()).collect();
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    let unusable = pairs.iter().any(|(x, _)| !x.is_finite())
        || pairs.windows(2).any(|pair| pair[0].0 == pair[1].0);
    if unusable {
        return Err(Problem::new("the positions of `interp1` must be finite and different")
            .on(0, "has equal or infinite elements"));
    }
    let mut method = 3;
    if call.arguments.get(method).and_then(Value::as_text).as_deref() == Some("linear") {
        method += 1;
    }
    let outside = match call.arguments.get(method) {
        None => Outside::Fill(f64::NAN),
        Some(option) => match option.as_text() {
            Some(text) if text == "extrap" => Outside::Extend,
            Some(text) => {
                return Err(call.option(method, &text).help("only 'linear' is supported"));
            }
            None => {
                let fill = call.quantity(method)?;
                evaluator.comparable("combine", (table, method), &measure, &fill.measure)?;
                let fill = fill.converted(&measure).single().copied();
                Outside::Fill(fill.ok_or_else(|| call.wrong(method, "a single number"))?)
            }
        },
    };
    let values = at.map(|x| interpolate(&pairs, *x, &outside));
    Ok(Value::Real(Quantity { values, measure }))
}

/// What to do outside the range of the points.
enum Outside {
    Extend,
    Fill(f64),
}

fn interpolate(pairs: &[(f64, f64)], x: f64, outside: &Outside) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    let (first, last) = (pairs[0].0, pairs[pairs.len() - 1].0);
    if (x < first || x > last)
        && let Outside::Fill(value) = outside
    {
        return *value;
    }
    let above = pairs.partition_point(|(point, _)| *point <= x).clamp(1, pairs.len() - 1);
    let ((x0, y0), (x1, y1)) = (pairs[above - 1], pairs[above]);
    if x == x0 {
        y0
    } else if x == x1 {
        y1
    } else {
        y0 + (y1 - y0) * ((x - x0) / (x1 - x0))
    }
}
