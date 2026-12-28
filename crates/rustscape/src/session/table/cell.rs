//! What one cell of a table says: a number, a time of the clock, or nothing.

/// What stands for a value that is missing, in small letters.
const MISSING: [&str; 13] =
    ["", "nan", "na", "n/a", "#n/a", "#na", "null", "none", "-", "--", "---", "?", "."];

/// Whether a cell says that there is no value.
pub(super) fn is_missing(text: &str, others: &[String]) -> bool {
    MISSING.iter().any(|own| own.eq_ignore_ascii_case(text)) || others.iter().any(|own| own == text)
}

/// What the marks in a number say about the sign for decimals.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Marks {
    /// There are none, or none that helps.
    None,
    /// This one begins the decimals.
    Decimal(char),
    /// `1,234` is a number with three decimals or one above a thousand.
    Open(char),
}

/// Marks between groups of three digits, besides points and commas.
fn is_gap(c: char) -> bool {
    matches!(c, ' ' | '\u{a0}' | '\u{2009}' | '\u{202f}' | '\'' | '\u{2019}')
}

/// The digits of a number before its power of ten, and this power.
fn parts(text: &str) -> (&str, Option<&str>) {
    let digits = text.strip_prefix(['+', '-', '\u{2212}']).unwrap_or(text);
    match digits.split_once(['e', 'E', 'd', 'D']) {
        Some((digits, power)) => (digits, Some(power)),
        None => (digits, None),
    }
}

/// Whether text before the decimals has only digits, in groups of three if `mark`
/// divides them.
fn is_whole(text: &str, mark: impl Fn(char) -> bool) -> bool {
    let mut groups = text.split(mark);
    let first = groups.next().unwrap_or_default();
    let digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    let mut divided = false;
    let others = groups.all(|own| {
        divided = true;
        own.len() == 3 && digits(own)
    });
    others && digits(first) && (!divided || (1..=3).contains(&first.len()))
}

/// Looks at the points and commas of a cell, if it can be a number.
pub(super) fn marks(text: &str) -> Marks {
    let (digits, power) = parts(text);
    let count = |mark: char| digits.matches(mark).count();
    let (commas, points) = (count(','), count('.'));
    let is_number = |decimal| number(text, decimal).is_some();
    match (commas, points) {
        (0, 0) => Marks::None,
        (0, 1) | (1, 0) => {
            let mark = if commas == 1 { ',' } else { '.' };
            if !is_number(mark) {
                return Marks::None;
            }
            let other = if mark == ',' { '.' } else { ',' };
            // No group of thousands begins with a zero.
            let grouped = is_number(other) && !digits.starts_with('0') && power.is_none();
            if grouped { Marks::Open(mark) } else { Marks::Decimal(mark) }
        }
        _ => match (is_number('.'), is_number(',')) {
            (true, false) => Marks::Decimal('.'),
            (false, true) => Marks::Decimal(','),
            _ => Marks::None,
        },
    }
}

/// Reads a number whose decimals begin with `decimal`, which is a point or a comma. The
/// other one can divide groups of three digits.
pub(super) fn number(text: &str, decimal: char) -> Option<f64> {
    let (digits, power) = parts(text);
    let is_negative = text.starts_with(['-', '\u{2212}']);
    let (whole, decimals) = match digits.split_once(decimal) {
        Some((whole, decimals)) => (whole, decimals),
        None => (digits, ""),
    };
    let is_plain = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
    if whole.is_empty() && decimals.is_empty() || !is_plain(decimals) {
        return None;
    }
    // `5.` is usual, but the comma of `5, 6` stands between two numbers.
    if decimal == ',' && digits.ends_with(',') {
        return None;
    }
    let other = if decimal == ',' { '.' } else { ',' };
    let mark = whole.chars().find(|c| !c.is_ascii_digit());
    if mark.is_some_and(|mark| !(is_gap(mark) || mark == other))
        || !is_whole(whole, |c| Some(c) == mark)
    {
        return None;
    }
    let mut plain = String::with_capacity(text.len() + 2);
    plain.extend(is_negative.then_some('-'));
    plain.extend(whole.chars().filter(char::is_ascii_digit));
    plain.push('.');
    plain.push_str(decimals);
    if let Some(power) = power {
        let size = power.strip_prefix(['+', '-']).unwrap_or(power);
        if size.is_empty() || !is_plain(size) {
            return None;
        }
        plain.push('e');
        plain.push_str(power);
    }
    plain.parse().ok().filter(|value: &f64| value.is_finite())
}

/// What the numbers in a date such as `01/02/2026` or `26-01-02` are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DateOrder {
    /// The day, as in `31/12/2026`.
    DayFirst,
    /// The month, as in `12/31/2026`.
    MonthFirst,
    /// The year, as in `26-12-31`.
    YearFirst,
}

impl DateOrder {
    pub(super) const ALL: [Self; 3] = [Self::DayFirst, Self::MonthFirst, Self::YearFirst];

    /// Its name, as `TableReading::set` takes it.
    pub(super) const fn name(self) -> &'static str {
        match self {
            Self::DayFirst => "day first",
            Self::MonthFirst => "month first",
            Self::YearFirst => "year first",
        }
    }
}

/// What a time with two numbers such as `12:30` has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ClockForm {
    /// Hours and minutes.
    HoursMinutes,
    /// Minutes and seconds.
    MinutesSeconds,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Date {
    /// Days since a fixed one.
    Known(i64),
    /// Its days if the day, the month or the year is the first number, as far as there
    /// is such a date.
    Open([Option<i64>; 3]),
}

/// A time of the clock, perhaps with a date.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Clock {
    date: Option<Date>,
    /// Numbers between colons. The first two are whole.
    first: f64,
    second: f64,
    third: Option<f64>,
    /// Twelve hours for the afternoon.
    half: Option<f64>,
    /// Seconds that the clock is ahead of UTC.
    zone: Option<f64>,
    /// Whether the last number has decimals, as only seconds have.
    has_decimals: bool,
}

const MONTHS: [&str; 12] =
    ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

/// Days since the first of March of year 0, in the calendar of today.
fn days(year: u32, month: u32, day: u32) -> Option<i64> {
    let is_leap = year.is_multiple_of(4) && !year.is_multiple_of(100) || year.is_multiple_of(400);
    let length = match month {
        2 => 28 + u32::from(is_leap),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => return None,
    };
    if !(1..=length).contains(&day) {
        return None;
    }
    // Years begin with March, so that the day of a leap year is the last one.
    let (year, month) =
        if month > 2 { (year, month - 3) } else { (year.checked_sub(1)?, month + 9) };
    let before = 365 * year + year / 4 - year / 100 + year / 400;
    Some(i64::from(before + (153 * month + 2) / 5 + day - 1))
}

fn whole(text: &str, longest: usize) -> Option<u32> {
    let fits = (1..=longest).contains(&text.len()) && text.bytes().all(|own| own.is_ascii_digit());
    fits.then(|| text.parse().ok()).flatten()
}

fn date(text: &str) -> Option<Date> {
    let mark = text.chars().find(|c| !c.is_ascii_alphanumeric())?;
    if !matches!(mark, '-' | '/' | '.' | ' ') {
        return None;
    }
    let parts: Vec<&str> = text.split(mark).collect();
    let [a, b, c] = parts.as_slice() else { return None };
    if a.len() == 4 {
        return days(whole(a, 4)?, whole(b, 2)?, whole(c, 2)?).map(Date::Known);
    }
    let year = match c.len() {
        4 => whole(c, 4)?,
        2 => 2000 + whole(c, 2)?,
        _ => return None,
    };
    let letters = b.to_ascii_lowercase();
    if let Some(month) = (1..).zip(MONTHS).find(|(_, name)| *name == letters).map(|(k, _)| k) {
        return days(year, month, whole(a, 2)?).map(Date::Known);
    }
    let (a, b) = (whole(a, 2)?, whole(b, 2)?);
    if mark == '.' {
        return days(year, b, a).map(Date::Known);
    }
    // `26-01-02` can also be a short form of `2026-01-02`.
    let is_short = mark == '-' && c.len() == 2 && parts[0].len() == 2;
    let last = if is_short { days(2000 + a, b, year - 2000) } else { None };
    let all = [days(year, b, a), days(year, a, b), last];
    all.iter().any(Option::is_some).then_some(Date::Open(all))
}

/// Seconds that a zone such as `Z` or `+02:00` is ahead of UTC.
fn zone(text: &str) -> Option<f64> {
    if text.eq_ignore_ascii_case("z") || text.eq_ignore_ascii_case("utc") {
        return Some(0.0);
    }
    let sign = if text.starts_with('-') { -1.0 } else { 1.0 };
    let rest = text.strip_prefix(['+', '-'])?;
    let (hours, minutes) = match rest.split_once(':') {
        Some(own) => own,
        None => rest.split_at_checked(2)?,
    };
    let minutes = if minutes.is_empty() { 0 } else { whole(minutes, 2)? };
    Some(sign * f64::from(60 * whole(hours, 2)? + minutes) * 60.0)
}

impl Clock {
    /// Reads `12:30:05.25`, `2026-12-31T12:30`, `31.12.2026 12:30` and the like.
    pub fn read(text: &str) -> Option<Self> {
        // Most cells are numbers.
        if !text.contains([':', '-', '/', '.', ' ']) || text.len() > 64 {
            return None;
        }
        let nothing = Self {
            date: None,
            first: 0.0,
            second: 0.0,
            third: None,
            half: None,
            zone: None,
            has_decimals: false,
        };
        let Some(colon) = text.find(':') else {
            return date(text).map(|date| Self { date: Some(date), ..nothing });
        };
        // The digits before the first colon belong to the time.
        let begin = text[..colon].trim_end_matches(|c: char| c.is_ascii_digit()).len();
        let before = text[..begin].trim_end_matches(['T', ' ', ',']);
        let known = if before.is_empty() { None } else { Some(date(before)?) };
        if known.is_none() && begin > 0 {
            return None;
        }
        let mut rest = text[begin..].trim_end();
        let mut half = None;
        for (word, hours) in [("am", 0.0), ("pm", 12.0)] {
            let own = rest.len().checked_sub(2).filter(|at| rest.is_char_boundary(*at));
            if let Some(at) = own
                && rest[at..].eq_ignore_ascii_case(word)
            {
                (half, rest) = (Some(hours), rest[..at].trim_end());
            }
        }
        let end = rest.find(|c: char| !(c.is_ascii_digit() || matches!(c, ':' | '.' | ',')));
        let ahead = match end.map(|end| rest.split_at(end)) {
            Some((time, name)) => {
                rest = time;
                Some(zone(name.trim())?)
            }
            None => None,
        };
        let parts: Vec<&str> = rest.split(':').collect();
        let seconds = |text: &str| -> Option<f64> {
            let (own, decimals) = text.split_once(['.', ',']).unwrap_or((text, "0"));
            whole(own, 2)?;
            let value: f64 = format!("{own}.{decimals}").parse().ok()?;
            decimals.bytes().all(|own| own.is_ascii_digit()).then_some(value)
        };
        let (first, second, third) = match parts.as_slice() {
            [a, b] => (whole(a, 6)?, seconds(b)?, None),
            [a, b, c] => (whole(a, 6)?, f64::from(whole(b, 2)?), Some(seconds(c)?)),
            _ => return None,
        };
        // The last minute of some days has 61 seconds.
        if second >= 60.0 || third.is_some_and(|own| own >= 61.0) {
            return None;
        }
        let has_decimals = rest.contains(['.', ',']);
        // `12:30.5` has minutes and seconds, which no time of a day has alone.
        if has_decimals && third.is_none() && (known.is_some() || half.is_some()) {
            return None;
        }
        if known.is_some() && first > 24 || half.is_some() && !(1..=12).contains(&first) {
            return None;
        }
        let first = first.into();
        Some(Self { date: known, first, second, third, half, zone: ahead, has_decimals })
    }

    pub fn has_date(&self) -> bool {
        self.date.is_some()
    }

    pub fn has_zone(&self) -> bool {
        self.zone.is_some()
    }

    /// Whether it can only be minutes and seconds, as in `12:30.0`.
    pub fn is_short(&self) -> bool {
        self.third.is_none() && self.has_decimals
    }

    /// Whether it is not clear what its two numbers are.
    pub fn is_open(&self) -> bool {
        self.third.is_none()
            && !self.has_decimals
            && self.date.is_none()
            && self.half.is_none()
            && self.zone.is_none()
            && (self.first, self.second) != (0.0, 0.0)
    }

    /// The day for each of `DateOrder::ALL` that its date can have, or nothing if it is
    /// clear.
    pub fn dates(&self) -> Option<[Option<i64>; 3]> {
        match self.date {
            Some(Date::Open(all)) => Some(all),
            _ => None,
        }
    }

    /// The day and the seconds since its begin.
    pub fn moment(&self, order: DateOrder, form: ClockForm) -> Option<(i64, f64)> {
        let day = match self.date {
            None => 0,
            Some(Date::Known(day)) => day,
            Some(Date::Open([day, month, year])) => match order {
                DateOrder::DayFirst => day?,
                DateOrder::MonthFirst => month?,
                DateOrder::YearFirst => year?,
            },
        };
        let is_short = self.is_short() || self.is_open() && form == ClockForm::MinutesSeconds;
        let seconds = if is_short {
            60.0 * self.first + self.second
        } else {
            let hours = match self.half {
                Some(half) => self.first % 12.0 + half,
                None => self.first,
            };
            3600.0 * hours + 60.0 * self.second + self.third.unwrap_or(0.0)
        };
        Some((day, seconds - self.zone.unwrap_or(0.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Clock, ClockForm, DateOrder, Marks, is_missing, marks, number};

    #[test]
    fn numbers_are_read_in_both_ways() {
        for (text, decimal, expected) in [
            ("1.5", '.', Some(1.5)),
            ("-1,5", ',', Some(-1.5)),
            ("\u{2212}1,5e-3", ',', Some(-1.5e-3)),
            ("1.234,5", ',', Some(1234.5)),
            ("1,234,567.5", '.', Some(1_234_567.5)),
            ("12 345,5", ',', Some(12345.5)),
            ("12'345.5", '.', Some(12345.5)),
            ("1.5D+02", '.', Some(150.0)),
            (".5", '.', Some(0.5)),
            ("5.", '.', Some(5.0)),
            ("+7", '.', Some(7.0)),
            ("0.1", '.', Some(0.1)),
            ("9007199254740993", '.', Some(9_007_199_254_740_992.0)),
            ("1,5", '.', None),
            ("12,34,567", '.', None),
            ("1234,567.0", '.', None),
            ("1 234,567.0", '.', None),
            ("1.5 V", '.', None),
            ("1e", '.', None),
            ("1e999", '.', None),
            ("inf", '.', None),
            (".", '.', None),
            ("", '.', None),
            ("0x10", '.', None),
            ("--5", '.', None),
            ("\u{661}", '.', None),
        ] {
            assert_eq!(number(text, decimal), expected, "{text}");
        }
    }

    #[test]
    fn a_mark_can_have_two_meanings() {
        for (text, expected) in [
            ("1,234", Marks::Open(',')),
            ("-12.345", Marks::Open('.')),
            ("0,234", Marks::Decimal(',')),
            ("1,23", Marks::Decimal(',')),
            ("1234,567", Marks::Decimal(',')),
            ("1,234e2", Marks::Decimal(',')),
            ("1,234.5", Marks::Decimal('.')),
            ("1.234.567", Marks::Decimal(',')),
            ("1.234,567", Marks::Decimal(',')),
            ("1234", Marks::None),
            ("1,2,3", Marks::None),
            ("a,b", Marks::None),
        ] {
            assert_eq!(marks(text), expected, "{text}");
        }
    }

    #[test]
    fn missing_values_have_many_forms() {
        for text in ["", "NaN", "N/A", "-", "null"] {
            assert!(is_missing(text, &[]), "{text}");
        }
        assert!(!is_missing("0", &[]) && !is_missing("-999", &[]));
        assert!(is_missing("-999", &["-999".to_owned()]));
    }

    fn moment(text: &str) -> Option<(i64, f64)> {
        Clock::read(text)?.moment(DateOrder::DayFirst, ClockForm::HoursMinutes)
    }

    #[test]
    fn times_of_the_clock_are_read() {
        for (text, seconds) in [
            ("12:30:05", 45005.0),
            ("12:30:05.25", 45005.25),
            ("12:30:05,25", 45005.25),
            ("0:01", 60.0),
            ("1:30.5", 90.5),
            ("1:30.0", 90.0),
            ("100:00:01", 360_001.0),
            ("12:30 am", 1800.0),
            ("1:30:00 PM", 48600.0),
        ] {
            assert_eq!(moment(text), Some((0, seconds)), "{text}");
        }
        let own = Clock::read("12:30").unwrap();
        assert!(own.is_open() && !Clock::read("12:30:00").unwrap().is_open());
        let short = own.moment(DateOrder::DayFirst, ClockForm::MinutesSeconds);
        assert_eq!(short, Some((0, 750.0)));
        for text in ["12:60:00", "1.5", "12", "a:b", "12:30:05 V", "1:2:3:4", "12:30:-5", "é:12"] {
            assert_eq!(moment(text), None, "{text}");
        }
    }

    #[test]
    fn dates_are_read() {
        let (first, _) = moment("2024-02-29").unwrap();
        for text in [
            "2024-03-01 00:00:10",
            "2024-03-01T00:00:10",
            "2024/03/01 0:00:10",
            "2024-03-01T02:00:10+02:00",
            "2024-02-29T22:30:10-0130",
            "2024-03-01T00:00:10Z",
            "01.03.2024 00:00:10",
            "1/3/24 00:00:10",
            "1-Mar-2024 00:00:10",
        ] {
            let (day, seconds) = moment(text).unwrap();
            let days = f64::from(i32::try_from(day - first - 1).unwrap());
            assert_eq!(86400.0 * days + seconds, 10.0, "{text}");
        }
        let (year, _) = moment("2025-03-01").unwrap();
        assert_eq!(year - first, 366);
        for text in ["2023-02-29", "2024-13-01", "32.01.2024", "13/13/2024", "2024-01-01 25:00:00"]
        {
            assert_eq!(moment(text), None, "{text}");
        }
        let orders = |text| Clock::read(text).unwrap().dates().unwrap().map(|own| own.is_some());
        assert_eq!(orders("13/01/2024"), [true, false, false]);
        assert_eq!(orders("01/13/2024"), [false, true, false]);
        assert_eq!(orders("02/01/2024"), [true, true, false]);
        assert_eq!(orders("24-01-02"), [true, false, true]);
        assert_eq!(orders("24-01-31"), [true, false, true]);
        assert_eq!(orders("24/01/02"), [true, false, false]);
        assert!(Clock::read("2024-01-02").unwrap().dates().is_none());
        let [day, month, _] = Clock::read("05/05/2024").unwrap().dates().unwrap();
        assert_eq!(day, month);
        // Minutes and seconds have no date.
        assert_eq!(moment("2024-01-02 12:30.5"), None);
    }
}
