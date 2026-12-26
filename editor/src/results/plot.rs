//! The numbers behind the drawing of curves: scales, labels and fewer points.

/// Places for lines of a grid between two values: about `count` of them, at
/// multiples of 1, 2 or 5.
pub fn ticks(low: f64, high: f64, count: f64) -> Vec<f64> {
    let raw = (high - low) / count.max(1.0);
    if !raw.is_finite() || raw <= 0.0 {
        return Vec::new();
    }
    let ten = 10_f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 5.0, 10.0].map(|own| own * ten).into_iter().find(|own| *own >= raw);
    let step = step.unwrap_or(10.0 * ten);
    let first = (low / step).ceil();
    let places = std::iter::successors(Some(first), |own| Some(own + 1.0));
    // Adding zero makes -0 an ordinary zero.
    places
        .map(|own| own * step + 0.0)
        .take_while(|own| *own <= high + step * 1e-9)
        .take(100)
        .collect()
}

/// A number with four digits that count.
pub fn number(value: f64) -> String {
    if value == 0.0 {
        return "0".to_owned();
    }
    if !value.is_finite() {
        return value.to_string();
    }
    let size = value.abs();
    if !(1e-3..1e6).contains(&size) {
        let text = format!("{value:.3e}");
        let (digits, power) = text.split_once('e').unwrap_or((&text, "0"));
        let digits = if digits.contains('.') {
            digits.trim_end_matches('0').trim_end_matches('.')
        } else {
            digits
        };
        return format!("{digits}e{power}");
    }
    #[expect(clippy::cast_possible_truncation, clippy::cast_sign_loss, reason = "0 to 6")]
    let places = (3.0 - size.log10().floor()).clamp(0.0, 6.0) as usize;
    let text = format!("{value:.places$}");
    if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        text
    }
}

/// The points of a curve without a gap, as times and values.
pub type Piece = Vec<(f64, f64)>;

/// The least and the greatest finite value.
pub fn ends<'v>(values: impl IntoIterator<Item = &'v f64>) -> Option<(f64, f64)> {
    let finite = values.into_iter().copied().filter(|own| own.is_finite());
    let (low, high) = finite
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), own| (low.min(own), high.max(own)));
    (low <= high).then_some((low, high))
}

/// The least and the greatest finite value, with room around them. Values that
/// differ only by rounding get a scale on which they are flat.
pub fn range<'v>(values: impl IntoIterator<Item = &'v f64>) -> Option<(f64, f64)> {
    let (low, high) = ends(values)?;
    let size = low.abs().max(high.abs());
    let room = if high - low > size * 1e-9 { (high - low) * 0.06 } else { (size * 0.1).max(1e-12) };
    Some((low - room, high + room))
}

/// The number of the last time that is not after `time`.
pub fn row(times: &[f64], time: f64) -> usize {
    times.partition_point(|own| *own <= time).saturating_sub(1)
}

/// The points of a curve for a drawing that is `columns` wide. Where many
/// points share a column, the first, the lowest, the highest and the last one
/// remain, so that no peak is lost. A value that is not finite ends a piece.
pub fn thinned(times: &[f64], values: &[f64], columns: f64) -> Vec<Piece> {
    let (Some(first), Some(last)) = (times.first(), times.last()) else { return Vec::new() };
    let scale = if last > first { columns / (last - first) } else { 0.0 };
    let mut pieces: Vec<Piece> = vec![Vec::new()];
    let mut group: Piece = Vec::new();
    let mut column = f64::NAN;
    let flush = |group: &mut Piece, piece: &mut Piece| {
        if group.len() <= 4 {
            piece.append(group);
            return;
        }
        let by = |a: &usize, b: &usize| group[*a].1.total_cmp(&group[*b].1);
        let low = (0..group.len()).min_by(by).unwrap_or(0);
        let high = (0..group.len()).max_by(by).unwrap_or(0);
        let mut keep = [0, low.min(high), low.max(high), group.len() - 1].to_vec();
        keep.dedup();
        piece.extend(keep.into_iter().map(|own| group[own]));
        group.clear();
    };
    for (time, value) in times.iter().copied().zip(values.iter().copied()) {
        let own = ((time - first) * scale).floor();
        if own != column || !value.is_finite() {
            if let Some(piece) = pieces.last_mut() {
                flush(&mut group, piece);
            }
            column = own;
        }
        if value.is_finite() {
            group.push((time, value));
        } else if pieces.last().is_some_and(|own| !own.is_empty()) {
            pieces.push(Vec::new());
        }
    }
    if let Some(piece) = pieces.last_mut() {
        flush(&mut group, piece);
    }
    pieces.retain(|own| !own.is_empty());
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_of_the_grid_are_at_round_values() {
        assert_eq!(ticks(0.0, 10.0, 5.0), [0.0, 2.0, 4.0, 6.0, 8.0, 10.0]);
        assert_eq!(ticks(-0.3, 0.3, 3.0), [-0.2, 0.0, 0.2]);
        assert_eq!(ticks(1.0, 1.0, 5.0), [0.0; 0]);
        assert_eq!(ticks(0.0, f64::NAN, 5.0), [0.0; 0]);
        assert!(ticks(1e15, 1e15 + 0.2, 5.0).len() <= 100);
    }

    #[test]
    fn numbers_are_short() {
        let cases = [
            (0.0, "0"),
            (0.1 + 0.2, "0.3"),
            (-12.345_67, "-12.35"),
            (240.0, "240"),
            (123_456.7, "123457"),
            (1e6, "1e6"),
            (0.000_123_4, "1.234e-4"),
            (0.001, "0.001"),
            (f64::NAN, "NaN"),
        ];
        for (value, text) in cases {
            assert_eq!(number(value), text);
        }
    }

    #[test]
    fn a_scale_has_room_and_leaves_out_what_is_not_finite() {
        let (low, high) = range(&[1.0, f64::NAN, 3.0, f64::INFINITY]).unwrap();
        assert!(low < 1.0 && high > 3.0 && high < 4.0);
        let (low, high) = range(&[5.0, 5.0 + 1e-14]).unwrap();
        assert!(high - low > 0.9);
        assert!(range(&[f64::NAN]).is_none());
        let (low, high) = range(&[0.0]).unwrap();
        assert!(low < 0.0 && high > 0.0);
    }

    #[test]
    fn peaks_stay_when_points_are_left_out() {
        let times: Vec<f64> = (0..10_000).map(f64::from).collect();
        let mut values = vec![0.0; times.len()];
        values[4321] = 7.0;
        values[8000] = f64::NAN;
        let pieces = thinned(&times, &values, 100.0);
        assert_eq!(pieces.len(), 2);
        let points: Vec<_> = pieces.concat();
        assert!(points.len() < 500 && points.contains(&(4321.0, 7.0)));
        assert_eq!((points[0], points[points.len() - 1]), ((0.0, 0.0), (9999.0, 0.0)));
        assert!(points.windows(2).all(|own| own[0].0 < own[1].0));
        assert_eq!(thinned(&[1.0], &[2.0], 100.0), [[(1.0, 2.0)]]);
    }

    #[test]
    fn rows_are_found_by_time() {
        let times = [0.0, 1.0, 1.0, 2.0];
        assert_eq!([-1.0, 0.5, 1.0, 9.0].map(|time| row(&times, time)), [0, 0, 2, 3]);
    }
}
