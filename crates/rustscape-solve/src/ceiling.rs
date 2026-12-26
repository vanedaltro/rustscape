//! The highest order that pays off.
//!
//! Backward differentiation formulas of the orders four and five are unstable
//! for fast waves that die out slowly, such as those along a stiff beam. A wave
//! that is far too small to matter then grows until a step is rejected, again
//! and again, and the error estimates of all orders see the same wave, so none
//! of them suggests a lower order. With the order three the instability is much
//! weaker, and steps can be several times longer.
//!
//! Whether this is so is not computed but tried: after several stretches of many
//! steps with high orders and regular rejections, the next one is made with the order
//! three at most, and the order stays so if this came further than all of them. Fewer
//! stretches say little: they can contain a moment that is hard at any order, and on
//! the way to rest, steps grow with every order, for which the low one would get the
//! credit. Nothing can be compared unless all came about equally far. The error of
//! each step is controlled in the same way with every order.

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
/// Stretches in a row that show this before a lower order is tried. With two of
/// them, short runs of fluids and drives took 5 to 40 % more steps than without
/// any limit.
const ALIKE: u32 = 4;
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
    /// The best pace of the last stretches that a lower order could have helped,
    /// and how many these are.
    suspect: Option<(f64, u32)>,
    /// Attempts in this stretch, those that were rejected, and steps with an
    /// order above [`LOW`].
    attempts: u32,
    rejected: u32,
    high: u32,
    /// How far these steps came.
    way: f64,
    /// Attempts with a low order in stretches that an event ended.
    lost: u32,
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

    /// The steps begin anew, so that this stretch says nothing. If many events let no
    /// stretch come to its end, a low order cannot prove itself and is given up.
    pub fn restart(&mut self) {
        if self.low.is_some() {
            self.lost += self.attempts;
            if self.lost >= STRETCH {
                self.free();
            }
        }
        self.begin();
    }

    /// Ends the limit.
    fn free(&mut self) {
        self.low = None;
        // A limit that has helped may do so again soon.
        let helped = self.age > 1;
        self.patience = if helped { 0 } else { (2 * self.patience).clamp(1, PATIENCE) };
        self.wait = self.patience;
        self.suspect = None;
        self.lost = 0;
    }

    fn begin(&mut self) {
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
        self.lost = 0;
        if let Some(before) = self.low {
            let is_better = pace >= BETTER * before;
            if !is_better || self.age >= LONG {
                self.free();
            }
        } else {
            let could_help = self.rejected >= REJECTED && self.high >= HIGH;
            let (best, count) = match self.suspect {
                Some((best, count)) if best.max(pace) <= STEADY * best.min(pace) => {
                    (best.max(pace), count + 1)
                }
                _ => (pace, 1),
            };
            self.suspect = could_help.then_some((best, count));
            self.wait = self.wait.saturating_sub(1);
            if could_help && count >= ALIKE && self.wait == 0 {
                self.low = Some(best);
                self.age = 0;
            }
        }
        self.begin();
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

    /// Makes as many stretches with high orders as it takes until a low one is tried.
    fn suspicious(own: &mut Ceiling) {
        for _ in 1..ALIKE {
            assert_eq!(stretch(own, 1.0, 5, 5), 5);
        }
        assert_eq!(stretch(own, 1.0, 5, 5), 3);
    }

    #[test]
    fn a_low_order_is_kept_while_it_comes_further() {
        let mut own = Ceiling::default();
        assert_eq!(stretch(&mut own, 1.0, 5, 0), 5);
        suspicious(&mut own);
        assert_eq!(own.limit(2), 2);
        for _ in 1..LONG {
            assert_eq!(stretch(&mut own, 2.0, 3, 0), 3);
        }
        // It is questioned from time to time.
        assert_eq!(stretch(&mut own, 2.0, 3, 0), 5);
        suspicious(&mut own);
    }

    /// The low order must not look good only because it follows a hard moment.
    #[test]
    fn a_low_order_is_compared_with_the_best_stretch() {
        let mut own = Ceiling::default();
        stretch(&mut own, 1.0, 5, 5);
        for _ in 1..ALIKE {
            assert_eq!(stretch(&mut own, 0.01, 5, 20), 5);
        }
        let mut own = Ceiling::default();
        stretch(&mut own, 1.0, 5, 5);
        for left in (1..ALIKE).rev() {
            assert_eq!(stretch(&mut own, 0.6, 5, 5), if left == 1 { 3 } else { 5 });
        }
        assert_eq!(stretch(&mut own, 0.8, 3, 5), 5);
    }

    /// On the way to rest, steps become longer with every order.
    #[test]
    fn a_low_order_gets_no_credit_for_steps_that_grow_anyway() {
        let mut own = Ceiling::default();
        for length in [0.04, 1.0, 1.8, 1.5] {
            assert_eq!(stretch(&mut own, length, 5, 5), 5);
        }
    }

    /// With an event in every stretch, nothing shows whether a limit helps.
    #[test]
    fn many_events_end_a_low_order() {
        let mut own = Ceiling::default();
        suspicious(&mut own);
        for _ in 0..2 {
            assert_eq!(own.limit(5), 3);
            (0..90).for_each(|_| own.accept(1.0, 3));
            own.restart();
        }
        assert_eq!(own.limit(5), 5);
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
