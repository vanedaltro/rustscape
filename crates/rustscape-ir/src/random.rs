//! Random numbers that depend only on a seed and the number of a sequence.

/// The odd number closest to 2^64 divided by the golden ratio.
const STEP: u64 = 0x9e37_79b9_7f4a_7c15;

fn mix(mut bits: u64) -> u64 {
    bits = (bits ^ (bits >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    bits = (bits ^ (bits >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    bits ^ (bits >> 31)
}

/// One of many sequences of random numbers, the same on every computer.
///
/// The generator is `SplitMix64` (Steele, Lea and Flood 2014): a counter grows
/// by a fixed odd number, and a mixing function turns it into 64 random bits.
/// The counter of sequence `k` begins at the mixed value of
/// `seed + (k + 1) * step`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Random {
    counter: u64,
}

impl Random {
    /// The sequence with a number.
    #[must_use]
    pub fn new(seed: u64, sequence: u64) -> Self {
        Self { counter: mix(seed.wrapping_add(sequence.wrapping_add(1).wrapping_mul(STEP))) }
    }

    /// The next 64 random bits.
    pub fn bits(&mut self) -> u64 {
        self.counter = self.counter.wrapping_add(STEP);
        mix(self.counter)
    }

    /// The next number between 0 and 1. Both ends are excluded.
    pub fn number(&mut self) -> f64 {
        // 32 and 20 bits fit into a number exactly, and one half is added.
        let bits = self.bits();
        let high = u32::try_from(bits >> 32).unwrap_or(0);
        let low = u32::try_from((bits >> 12) & 0xf_ffff).unwrap_or(0);
        let whole = f64::from(high) * 2.0_f64.powi(20) + f64::from(low) + 0.5;
        whole / 2.0_f64.powi(52)
    }
}

#[cfg(test)]
mod tests {
    use super::Random;

    #[test]
    fn the_published_sequence() {
        let mut plain = Random { counter: 0 };
        assert_eq!(plain.bits(), 0xe220_a839_7b1d_cdaf);
    }
}
