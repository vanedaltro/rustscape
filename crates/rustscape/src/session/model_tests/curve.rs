//! Curves in files, and how far a run is away from them.

use std::collections::VecDeque;
use std::fmt::Write;

/// The part of a run by which times may always differ, since the same moment is
/// computed in several ways.
const SAME_TIME: f64 = 1e-9;

/// A moment at which a run is not near a stored curve.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Deviation {
    /// The time in seconds.
    pub time: f64,
    /// The stored value.
    pub stored: f64,
    /// The value of the run.
    pub value: f64,
    /// How far they are apart, if times may differ as the test allows.
    pub difference: f64,
}

/// Values at times that never fall. Between them, the curve is a straight line, and
/// two values at one time are a jump.
#[derive(Debug, Clone, Copy)]
pub struct Curve<'a> {
    pub times: &'a [f64],
    pub values: &'a [f64],
}

/// How a run differs from a stored curve.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Difference {
    pub first: Option<Deviation>,
    pub largest: Option<Deviation>,
    /// The times at which the stored curve and the run end, if they differ.
    pub ends: Option<(f64, f64)>,
}

impl Curve<'_> {
    fn end(&self) -> f64 {
        self.times.last().copied().unwrap_or(0.0)
    }

    /// The value at a time. At a jump, it is the last one.
    fn at(&self, time: f64) -> f64 {
        let next = self.times.partition_point(|own| *own <= time);
        let Some(before) = next.checked_sub(1) else {
            return self.values.first().copied().unwrap_or(f64::NAN);
        };
        let (t0, v0) = (self.times[before], self.values[before]);
        if next == self.times.len() || t0 == time {
            return v0;
        }
        let part = (time - t0) / (self.times[next] - t0);
        v0 + part * (self.values[next] - v0)
    }
}

/// The smallest and largest value of a curve near a time that only grows.
struct Window<'a> {
    curve: Curve<'a>,
    /// The next row that is not in the window yet.
    next: usize,
    /// Rows whose values are smaller than all after them, and larger.
    low: VecDeque<usize>,
    high: VecDeque<usize>,
}

impl<'a> Window<'a> {
    fn new(curve: Curve<'a>) -> Self {
        Self { curve, next: 0, low: VecDeque::new(), high: VecDeque::new() }
    }

    fn range(&mut self, from: f64, to: f64) -> (f64, f64) {
        let Curve { times, values } = self.curve;
        while times.get(self.next).is_some_and(|time| *time <= to) {
            let value = values[self.next];
            while self.low.back().is_some_and(|row| values[*row] >= value) {
                self.low.pop_back();
            }
            while self.high.back().is_some_and(|row| values[*row] <= value) {
                self.high.pop_back();
            }
            self.low.push_back(self.next);
            self.high.push_back(self.next);
            self.next += 1;
        }
        for list in [&mut self.low, &mut self.high] {
            while list.front().is_some_and(|row| times[*row] < from) {
                list.pop_front();
            }
        }
        let ends = [self.curve.at(from), self.curve.at(to)];
        let rows = [self.low.front(), self.high.front()];
        let all = ends.into_iter().chain(rows.into_iter().flatten().map(|row| values[*row]));
        all.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), own| {
            (low.min(own), high.max(own))
        })
    }
}

/// Compares a run with a stored curve: each point of one must be near the other.
/// `value` and `time` say how near.
pub fn compare(stored: Curve<'_>, run: Curve<'_>, value: f64, time: f64) -> Difference {
    let time = time.max(SAME_TIME * stored.end().abs().max(run.end().abs()));
    let mut found = Difference::default();
    if (stored.end() - run.end()).abs() > time {
        found.ends = Some((stored.end(), run.end()));
    }
    // What only one of them has is not compared.
    let end = stored.end().min(run.end()) + time;
    let mut note = |own: Deviation| {
        if found.first.is_none_or(|first| own.time < first.time) {
            found.first = Some(own);
        }
        // What is no number is farther away than everything else.
        let size =
            |own: &Deviation| if own.difference.is_nan() { f64::INFINITY } else { own.difference };
        if found.largest.is_none_or(|most| size(&own) > size(&most)) {
            found.largest = Some(own);
        }
    };
    for (points, other, is_stored) in [(stored, run, true), (run, stored, false)] {
        let mut window = Window::new(other);
        for (at, own) in points.times.iter().zip(points.values) {
            if *at > end {
                break;
            }
            let (low, high) = window.range(at - time, at + time);
            let difference = if own.is_finite() && low <= high {
                (low - own).max(own - high).max(0.0)
            } else {
                f64::NAN
            };
            if difference <= value {
                continue;
            }
            let there = other.at(*at);
            let (stored, value) = if is_stored { (*own, there) } else { (there, *own) };
            note(Deviation { time: *at, stored, value, difference });
        }
    }
    found
}

/// Curves of several variables at the same times.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stored {
    pub times: Vec<f64>,
    /// Name, unit and values.
    pub columns: Vec<(String, String, Vec<f64>)>,
}

fn quote(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_owned()
    }
}

/// The fields of a line of CSV.
fn fields(line: &str) -> Vec<String> {
    let (mut found, mut quoted) = (vec![String::new()], false);
    let mut letters = line.chars().peekable();
    while let Some(letter) = letters.next() {
        let last = found.len() - 1;
        match letter {
            '"' if quoted && letters.peek() == Some(&'"') => {
                letters.next();
                found[last].push('"');
            }
            '"' => quoted = !quoted,
            ',' if !quoted => found.push(String::new()),
            _ => found[last].push(letter),
        }
    }
    found
}

impl Stored {
    /// The text of a file, in the same form as the results of `rustscape run`.
    pub fn write(&self) -> String {
        let mut text = "time [s]".to_owned();
        for (name, unit, _) in &self.columns {
            let _ = write!(text, ",{}", quote(&format!("{name} [{unit}]")));
        }
        text.push('\n');
        for (row, time) in self.times.iter().enumerate() {
            let _ = write!(text, "{time:?}");
            for (_, _, values) in &self.columns {
                let _ = write!(text, ",{:?}", values[row]);
            }
            text.push('\n');
        }
        text
    }

    /// Reads such a file, or says what is wrong with it.
    pub fn read(text: &str) -> Result<Self, String> {
        let mut lines = text.lines();
        let titles = fields(lines.next().unwrap_or_default());
        if titles[0] != "time [s]" {
            return Err("its first column is not `time [s]`".to_owned());
        }
        let mut own = Self::default();
        for title in &titles[1..] {
            let parts = title.strip_suffix(']').and_then(|own| own.rsplit_once(" ["));
            let (name, unit) = parts.ok_or_else(|| format!("`{title}` has no unit"))?;
            own.columns.push((name.to_owned(), unit.to_owned(), Vec::new()));
        }
        for (line, number) in lines.zip(2..) {
            if line.is_empty() {
                continue;
            }
            let numbers: Option<Vec<f64>> =
                line.split(',').map(|own| own.trim().parse().ok()).collect();
            let numbers = numbers.filter(|own| own.len() == titles.len());
            let numbers = numbers.ok_or_else(|| format!("line {number} cannot be read"))?;
            if !numbers[0].is_finite() || own.times.last().is_some_and(|last| *last > numbers[0]) {
                return Err(format!("the time in line {number} is before the one above it"));
            }
            own.times.push(numbers[0]);
            for ((_, _, values), number) in own.columns.iter_mut().zip(&numbers[1..]) {
                values.push(*number);
            }
        }
        if own.times.is_empty() { Err("it has no values".to_owned()) } else { Ok(own) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RAMP: Curve<'_> = Curve { times: &[0.0, 1.0, 2.0], values: &[0.0, 1.0, 2.0] };

    #[test]
    fn other_steps_are_no_difference() {
        let run = Curve { times: &[0.0, 0.3, 1.9, 2.0], values: &[0.0, 0.3, 1.9, 2.0] };
        assert_eq!(compare(RAMP, run, 1e-12, 0.0), Difference::default());
    }

    #[test]
    fn the_first_and_the_largest_difference_are_found() {
        let run = Curve { times: &[0.0, 0.5, 1.0, 1.5, 2.0], values: &[0.0, 0.6, 1.0, 1.9, 2.05] };
        let found = compare(RAMP, run, 0.08, 0.0);
        let first = found.first.unwrap();
        assert_eq!((first.time, first.stored, first.value), (0.5, 0.5, 0.6));
        let most = found.largest.unwrap();
        assert_eq!((most.time, most.stored, most.value), (1.5, 1.5, 1.9));
        // Times may differ a little in any case.
        assert!((most.difference - 0.4).abs() < 1e-8);
        assert_eq!(found.ends, None);
    }

    #[test]
    fn a_peak_between_stored_times_counts() {
        let run =
            Curve { times: &[0.0, 0.49, 0.5, 0.51, 2.0], values: &[0.0, 0.49, 9.0, 0.51, 2.0] };
        assert_eq!(compare(RAMP, run, 0.1, 0.0).largest.unwrap().time, 0.5);
        // And one that only the stored curve has.
        assert_eq!(compare(run, RAMP, 0.1, 0.0).largest.unwrap().stored, 9.0);
    }

    #[test]
    fn a_jump_may_move_within_the_time() {
        let jump = |time: f64| ([0.0, time, time, 2.0], [0.0, 0.0, 5.0, 5.0]);
        let (a, b) = (jump(1.0), jump(1.01));
        let (a, b) = (Curve { times: &a.0, values: &a.1 }, Curve { times: &b.0, values: &b.1 });
        assert_eq!(compare(a, b, 0.1, 0.011), Difference::default());
        let found = compare(a, b, 0.1, 0.009);
        assert_eq!(found.first.unwrap().time, 1.0);
        assert!((found.largest.unwrap().difference - 5.0).abs() < 1e-9);
        // Another height is not excused by the time.
        let higher = Curve { times: b.times, values: &[0.0, 0.0, 6.0, 6.0] };
        assert!(compare(a, higher, 0.1, 0.011).first.is_some());
    }

    #[test]
    fn ends_and_values_that_are_no_numbers_count() {
        let short = Curve { times: &[0.0, 1.0], values: &[0.0, 1.0] };
        let found = compare(RAMP, short, 0.1, 0.0);
        assert_eq!((found.ends, found.first), (Some((2.0, 1.0)), None));
        let broken = Curve { times: RAMP.times, values: &[0.0, f64::NAN, 2.0] };
        assert_eq!(compare(RAMP, broken, 0.1, 0.0).first.unwrap().time, 1.0);
        assert_eq!(compare(broken, RAMP, 0.1, 0.0).first.unwrap().time, 1.0);
    }

    #[test]
    fn files_are_read_as_they_were_written() {
        let own = Stored {
            times: vec![0.0, 0.1, 0.1],
            columns: vec![
                ("cell(1,2).T".into(), "degC".into(), vec![1.0, 1e-300, 0.1 + 0.2]),
                ("w".into(), "1".into(), vec![-0.0, 2.0, 3.0]),
            ],
        };
        assert_eq!(Stored::read(&own.write()).unwrap(), own);
        assert_eq!(Stored::read(&own.write().replace('\n', "\r\n")).unwrap(), own);
        for wrong in ["", "time [s]\n", "t,a\n1,2", "time [s],a\n", "time [s],a [V]\n1\n"] {
            assert!(Stored::read(wrong).is_err(), "{wrong}");
        }
        assert!(Stored::read("time [s],a [V]\n1,1\n0,1\n").unwrap_err().contains("line 3"));
    }
}
