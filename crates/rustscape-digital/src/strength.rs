//! Strengths, and the value that several drivers give a net.

use crate::bits::Bit;

/// How strongly something drives a net, from 0 for not at all to 7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i8)]
pub enum Strength {
    /// Does not drive: `highz0`, `highz1`.
    None = 0,
    /// The charge of a `small` net.
    Small = 1,
    /// The charge of a `medium` net.
    Medium = 2,
    /// `weak0`, `weak1`
    Weak = 3,
    /// The charge of a `large` net.
    Large = 4,
    /// `pull0`, `pull1`
    Pull = 5,
    /// `strong0`, `strong1`: the usual one.
    Strong = 6,
    /// `supply0`, `supply1`
    Supply = 7,
}

impl Strength {
    const ALL: [Self; 8] = [
        Self::None,
        Self::Small,
        Self::Medium,
        Self::Weak,
        Self::Large,
        Self::Pull,
        Self::Strong,
        Self::Supply,
    ];

    fn of(level: i8) -> Self {
        Self::ALL[usize::from(level.unsigned_abs()).min(7)]
    }

    /// Two letters, as `%v` shows them.
    const fn letters(self) -> &'static str {
        match self {
            Self::None => "Hi",
            Self::Small => "Sm",
            Self::Medium => "Me",
            Self::Weak => "We",
            Self::Large => "La",
            Self::Pull => "Pu",
            Self::Strong => "St",
            Self::Supply => "Su",
        }
    }
}

/// How the drivers of a net are combined, and what it is without one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum NetKind {
    /// `wire` and `tri`: the strongest driver decides.
    #[default]
    Wire,
    /// `uwire`: like a wire with one driver.
    Single,
    /// `wand` and `triand`: zero wins against one with the same strength.
    And,
    /// `wor` and `trior`: one wins against zero with the same strength.
    Or,
    /// `tri0`: pulled to zero.
    Pulldown,
    /// `tri1`: pulled to one.
    Pullup,
    /// `supply0`
    Supply0,
    /// `supply1`
    Supply1,
    /// `trireg`: keeps its last value with the strength of its charge.
    Charge(Strength),
}

/// What the drivers of a net with a real number make together. Those that are
/// off do not count. Without any driver, the net is zero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Resolution {
    /// Only one driver is permitted. If there are several, their sum counts.
    #[default]
    Single,
    /// The sum, as for currents into a node.
    Sum,
    /// The mean value, as for equal sources with resistance.
    Average,
    /// The smallest value.
    Minimum,
    /// The largest value.
    Maximum,
}

impl Resolution {
    /// The value of a net with these drivers.
    #[must_use]
    pub fn resolve(self, drivers: impl IntoIterator<Item = f64>) -> f64 {
        let mut drivers = drivers.into_iter();
        let Some(first) = drivers.next() else { return 0.0 };
        match self {
            Self::Single | Self::Sum => drivers.fold(first, |sum, value| sum + value),
            Self::Average => {
                let (sum, count) =
                    drivers.fold((first, 1.0), |(sum, count), value| (sum + value, count + 1.0));
                sum / count
            }
            Self::Minimum => drivers.fold(first, f64::min),
            Self::Maximum => drivers.fold(first, f64::max),
        }
    }
}

/// What a driver or net may be: all levels between two. A level is a strength,
/// negative for zero and positive for one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Drive {
    low: i8,
    high: i8,
}

impl Drive {
    /// Nothing is driven.
    pub const OFF: Self = Self { low: 0, high: 0 };

    /// A driver with a value and its strengths for zero and one.
    #[must_use]
    pub const fn new(bit: Bit, zero: Strength, one: Strength) -> Self {
        let (zero, one) = (-(zero as i8), one as i8);
        match bit {
            Bit::Zero => Self { low: zero, high: zero },
            Bit::One => Self { low: one, high: one },
            Bit::X => Self { low: zero, high: one },
            Bit::Z => Self::OFF,
        }
    }

    /// The same driver if it may also be off.
    #[must_use]
    pub fn perhaps_off(self) -> Self {
        Self { low: self.low.min(0), high: self.high.max(0) }
    }

    /// The state that a net with this drive has.
    #[must_use]
    pub const fn bit(self) -> Bit {
        match self {
            Self { low: 0, high: 0 } => Bit::Z,
            Self { high: ..0, .. } => Bit::Zero,
            Self { low: 1.., .. } => Bit::One,
            _ => Bit::X,
        }
    }

    /// Both together on a net of some kind.
    ///
    /// Each driver is at one of its levels. For each pair of levels the
    /// stronger one wins; with opposite levels of the same strength, the kind
    /// of net decides or nothing is known between them. The result is the
    /// range of all that can happen.
    #[must_use]
    pub fn with(self, other: Self, kind: NetKind) -> Self {
        if self == Self::OFF || self == other && self.low == self.high {
            return other;
        }
        if other == Self::OFF {
            return self;
        }
        let mut result: Option<Self> = None;
        for a in self.low..=self.high {
            for b in other.low..=other.high {
                let both = match a.abs().cmp(&b.abs()) {
                    std::cmp::Ordering::Greater => Self { low: a, high: a },
                    std::cmp::Ordering::Less => Self { low: b, high: b },
                    std::cmp::Ordering::Equal if a == b => Self { low: a, high: a },
                    std::cmp::Ordering::Equal => match kind {
                        NetKind::And => Self { low: -a.abs(), high: -a.abs() },
                        NetKind::Or => Self { low: a.abs(), high: a.abs() },
                        _ => Self { low: -a.abs(), high: a.abs() },
                    },
                };
                let before = result.unwrap_or(both);
                result =
                    Some(Self { low: before.low.min(both.low), high: before.high.max(both.high) });
            }
        }
        result.unwrap_or(Self::OFF)
    }

    /// What a net of some kind is with all of its drivers. `kept` is the value
    /// that a `trireg` had before.
    #[must_use]
    pub fn resolve(drivers: impl IntoIterator<Item = Self>, kind: NetKind, kept: Bit) -> Self {
        let own = |bit, strength| Self::new(bit, strength, strength);
        let start = match kind {
            NetKind::Pulldown => own(Bit::Zero, Strength::Pull),
            NetKind::Pullup => own(Bit::One, Strength::Pull),
            NetKind::Supply0 => own(Bit::Zero, Strength::Supply),
            NetKind::Supply1 => own(Bit::One, Strength::Supply),
            _ => Self::OFF,
        };
        let result = drivers.into_iter().fold(start, |all, driver| all.with(driver, kind));
        match kind {
            NetKind::Charge(strength) if result == Self::OFF => own(kept, strength),
            // It may still have its old value, or be driven.
            NetKind::Charge(strength) if result.low <= 0 && result.high >= 0 => {
                let kept = own(kept, strength);
                let low = if result.low == 0 { kept.low } else { result.low.min(kept.low) };
                let high = if result.high == 0 { kept.high } else { result.high.max(kept.high) };
                Self { low, high }
            }
            _ => result,
        }
    }

    /// Three characters as `%v` shows them: a strength and `0`, `1`, `X`, `Z`,
    /// `L` for zero or off, or `H` for one or off. If the strengths differ,
    /// two digits stand for them.
    #[must_use]
    pub fn letters(self) -> String {
        let letter = match (self.low, self.high) {
            (0, 0) => return "HiZ".to_owned(),
            (_, ..0) => '0',
            (1.., _) => '1',
            (_, 0) => 'L',
            (0, _) => 'H',
            _ => 'X',
        };
        let (low, high) = (self.low.abs(), self.high.abs());
        if low == high || letter == 'L' || letter == 'H' {
            format!("{}{letter}", Strength::of(low.max(high)).letters())
        } else {
            format!("{low}{high}{letter}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATES: [Bit; 4] = [Bit::Zero, Bit::One, Bit::X, Bit::Z];

    fn strong(bit: Bit) -> Drive {
        Drive::new(bit, Strength::Strong, Strength::Strong)
    }

    /// Rows and columns are 0, 1, x and z.
    fn table(kind: NetKind, expected: [&str; 4]) {
        for (a, row) in STATES.into_iter().zip(expected) {
            for (b, result) in STATES.into_iter().zip(row.chars()) {
                let found = Drive::resolve([strong(a), strong(b)], kind, Bit::X).bit();
                assert_eq!(found.letter(), result, "{kind:?} {a:?} {b:?}");
            }
        }
    }

    /// The tables of the net types for two drivers of the usual strength.
    #[test]
    fn resolves_two_drivers() {
        table(NetKind::Wire, ["0xx0", "x1x1", "xxxx", "01xz"]);
        table(NetKind::And, ["0000", "01x1", "0xxx", "01xz"]);
        table(NetKind::Or, ["01x0", "1111", "x1xx", "01xz"]);
        table(NetKind::Pulldown, ["0xx0", "x1x1", "xxxx", "01x0"]);
        table(NetKind::Pullup, ["0xx0", "x1x1", "xxxx", "01x1"]);
        table(NetKind::Supply0, ["0000"; 4]);
        table(NetKind::Supply1, ["1111"; 4]);
    }

    #[test]
    fn the_stronger_driver_wins() {
        for (index, a) in Strength::ALL.into_iter().enumerate() {
            for (other, b) in Strength::ALL.into_iter().enumerate() {
                let both =
                    Drive::new(Bit::Zero, a, a).with(Drive::new(Bit::One, b, b), NetKind::Wire);
                let expected = match index.cmp(&other) {
                    std::cmp::Ordering::Greater => Bit::Zero,
                    std::cmp::Ordering::Less => Bit::One,
                    std::cmp::Ordering::Equal if index == 0 => Bit::Z,
                    std::cmp::Ordering::Equal => Bit::X,
                };
                assert_eq!(both.bit(), expected, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_driver_that_may_be_off_leaves_others_in_doubt() {
        let maybe = strong(Bit::One).perhaps_off();
        let pull = |bit| Drive::new(bit, Strength::Pull, Strength::Pull);
        assert_eq!((maybe.bit(), maybe.letters()), (Bit::X, "StH".to_owned()));
        assert_eq!(maybe.with(pull(Bit::One), NetKind::Wire).bit(), Bit::One);
        assert_eq!(maybe.with(pull(Bit::Zero), NetKind::Wire).bit(), Bit::X);
        assert_eq!(maybe.with(pull(Bit::Zero), NetKind::Wire).letters(), "56X");
        let supply = Drive::new(Bit::Zero, Strength::Supply, Strength::Supply);
        assert_eq!(maybe.with(supply, NetKind::Wire), supply);
        assert_eq!(strong(Bit::Zero).perhaps_off().letters(), "StL");
    }

    #[test]
    fn keeps_a_charge() {
        let kind = NetKind::Charge(Strength::Small);
        for bit in [Bit::Zero, Bit::One, Bit::X] {
            let kept = Drive::resolve([strong(Bit::Z)], kind, bit);
            assert_eq!(kept.bit(), bit);
            assert_eq!(kept.letters(), format!("Sm{}", bit.letter().to_ascii_uppercase()));
        }
        let maybe = strong(Bit::One).perhaps_off();
        assert_eq!(Drive::resolve([maybe], kind, Bit::One).bit(), Bit::One);
        assert_eq!(Drive::resolve([maybe], kind, Bit::Zero).bit(), Bit::X);
        assert_eq!(Drive::resolve([strong(Bit::Zero)], kind, Bit::One).bit(), Bit::Zero);
    }

    fn all() -> Vec<Drive> {
        let levels = -7..=7_i8;
        levels.flat_map(|low| (low..=7).map(move |high| Drive { low, high })).collect()
    }

    /// The order of the drivers does not matter.
    #[test]
    fn combines_in_any_order() {
        for kind in [NetKind::Wire, NetKind::And, NetKind::Or] {
            for a in all() {
                for b in all() {
                    let both = a.with(b, kind);
                    assert_eq!(both, b.with(a, kind), "{kind:?} {a:?} {b:?}");
                    for c in all().into_iter().step_by(7) {
                        let state = both.with(c, kind).bit();
                        assert_eq!(state, a.with(b.with(c, kind), kind).bit(), "{a:?} {b:?} {c:?}");
                    }
                }
            }
        }
    }
}
