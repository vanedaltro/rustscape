//! The highest order that pays off.
//!
//! Backward differentiation formulas of the orders four and five are unstable
//! for fast waves that die out slowly, such as those along a stiff beam. A wave
//! that is far too small to matter then grows until a step is rejected, again
//! and again, and the error estimates of all orders see the same wave, so none
//! of them suggests a lower order. With the order three the instability is much
//! weaker, and steps can be several times longer.
//!
//! Whether this is so is not computed but tried: after two stretches of many steps
//! with high orders and regular rejections, the next one is made with the order
//! three at most, and the order stays so if this came further than both. A single
//! stretch says little, since it can contain a moment that is hard at any order,
//! and nothing can be compared unless both came about equally far. The error of each
//! step is controlled in the same way with every order.

/// The highest order that is tried instead.
const LOW: usize = 3;
/// Attempts in a stretch.
const STRETCH: u32 = 100;
/// Rejected attempts in a stretch from which on a lower order is tried.
const REJECTED: u32 = 3;
/// Steps of high order in a stretch from which on this is tried.
const HIGH: u32 = 15;
/// How much further the low order must come to be kept.
const BETTER: f64 = 1.05;
/// How different two stretches can be that are compared with a third one.
const STEADY: f64 = 2.0;
/// Stretches after which a low order is questioned.
const LONG: u32 = 30;
/// The most stretches to wait after a trial in vain.
const PATIENCE: u32 = 64;

/// What is known about the use of high orders.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Ceiling {
    /// Whether the order is limited, and the way in time for each attempt that
    /// this must beat.
    low: Option<f64>,
    /// The pace of the stretch before, if a lower order could have helped it.
    suspect: Option<f64>,
    /// Attempts in this stretch, those that were rejected, and steps with an
    /// order above [`LOW`].
    attempts: u32,
    rejected: u32,
    high: u32,
    /// How far these steps came.
    way: f64,
    /// Stretches since the limit began or ended.
    age: u32,
    /// Stretches to wait before the next trial, and after one in vain.
    wait: u32,
    patience: u32,
}

impl Ceiling {
    /// The highest order to use if `most` is allowed.
    pub fn limit(&self, most: usize) -> usize {
        if self.low.is_some() { most.min(LOW) } else { most }
    }

    /// The steps begin anew, so that this stretch says nothing.
    pub fn restart(&mut self) {
        (self.attempts, self.rejected, self.high, self.way) = (0, 0, 0, 0.0);
    }

    pub fn reject(&mut self) {
        self.attempts += 1;
        self.rejected += 1;
    }

    /// Notes a step.
    pub fn accept(&mut self, length: f64, order: usize) {
        self.attempts += 1;
        self.high += u32::from(order > LOW);
        self.way += length;
        if self.attempts < STRETCH {
            return;
        }
        let pace = self.way / f64::from(self.attempts);
        self.age += 1;
        if let Some(before) = self.low {
            let is_better = pace >= BETTER * before;
            if !is_better || self.age >= LONG {
                self.low = None;
                // A limit that has helped may do so again soon.
                let helped = self.age > 1;
                self.patience = if helped { 0 } else { (2 * self.patience).clamp(1, PATIENCE) };
                self.wait = self.patience;
                self.suspect = None;
            }
        } else {
            let could_help = self.rejected >= REJECTED && self.high >= HIGH;
            let suspect = self.suspect.take();
            self.suspect = could_help.then_some(pace);
            self.wait = self.wait.saturating_sub(1);
            if let (Some(before), Some(pace), 0) = (suspect, self.suspect, self.wait)
                && before.max(pace) <= STEADY * before.min(pace)
            {
                self.low = Some(before.max(pace));
                self.age = 0;
            }
        }
        self.restart();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Makes a stretch of steps and returns the highest order afterwards.
    fn stretch(own: &mut Ceiling, length: f64, order: usize, rejected: u32) -> usize {
        (0..rejected).for_each(|_| own.reject());
        (rejected..STRETCH).for_each(|_| own.accept(length, order));
        own.limit(5)
    }

    #[test]
    fn a_low_order_is_kept_while_it_comes_further() {
        let mut own = Ceiling::default();
        assert_eq!(stretch(&mut own, 1.0, 5, 0), 5);
        assert_eq!(stretch(&mut own, 1.0, 5, 5), 5);
        assert_eq!(stretch(&mut own, 1.0, 5, 5), 3);
        assert_eq!(own.limit(2), 2);
        for _ in 1..LONG {
            assert_eq!(stretch(&mut own, 2.0, 3, 0), 3);
        }
        // It is questioned from time to time.
        assert_eq!(stretch(&mut own, 2.0, 3, 0), 5);
        assert_eq!(stretch(&mut own, 1.0, 5, 5), 5);
        assert_eq!(stretch(&mut own, 1.0, 5, 5), 3);
    }

    /// The low order must not look good only because it follows a hard moment.
    #[test]
    fn a_low_order_is_compared_with_the_better_stretch() {
        let mut own = Ceiling::default();
        stretch(&mut own, 1.0, 5, 5);
        assert_eq!(stretch(&mut own, 0.01, 5, 20), 5);
        stretch(&mut own, 1.0, 5, 5);
        assert_eq!(stretch(&mut own, 0.6, 5, 20), 3);
        assert_eq!(stretch(&mut own, 0.8, 3, 5), 5);
    }

    #[test]
    fn trials_in_vain_become_rare() {
        let mut own = Ceiling::default();
        let trials = (0..1000).filter(|_| {
            let low = own.limit(5) == LOW;
            stretch(&mut own, 1.0, if low { 3 } else { 5 }, 5);
            low
        });
        let trials = trials.count();
        assert!((5..30).contains(&trials), "{trials}");
    }

    #[test]
    fn rejected_steps_of_low_order_are_no_reason() {
        let mut own = Ceiling::default();
        assert_eq!(stretch(&mut own, 1.0, 3, 20), 5);
        // Neither are few steps between events.
        for _ in 0..50 {
            (0..5).for_each(|_| own.reject());
            (0..90).for_each(|_| own.accept(1.0, 5));
            own.restart();
        }
        assert_eq!(own.limit(5), 5);
    }
}
