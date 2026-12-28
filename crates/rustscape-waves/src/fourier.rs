//! The discrete Fourier transform of lists of any length.

use std::f64::consts::PI;

use crate::numbers::{Complex, real};

/// The sums of `list[n]*exp(-2*pi*i*k*n/count)` for each `k`.
///
/// Lists with a power of two are split in halves. Others go through a
/// convolution with such a list (Bluestein).
pub(crate) fn transform(list: &[Complex]) -> Vec<Complex> {
    let count = list.len();
    if count.is_power_of_two() {
        let mut own = list.to_vec();
        halves(&mut own);
        return own;
    }
    if count == 0 {
        return Vec::new();
    }
    // The square of n is taken modulo 2*count, so that angles stay small.
    let turn = |n: usize| {
        let square = (n as u128 * n as u128) % (2 * count as u128);
        Complex::polar(1.0, -PI * real(usize::try_from(square).unwrap_or(0)) / real(count))
    };
    let turns: Vec<Complex> = (0..count).map(turn).collect();
    let size = (2 * count - 1).next_power_of_two();
    let mut own = vec![Complex::ZERO; size];
    let mut other = own.clone();
    for (n, turn) in turns.iter().enumerate() {
        own[n] = list[n] * *turn;
        other[n] = turn.conjugate();
        other[(size - n) % size] = turn.conjugate();
    }
    halves(&mut own);
    halves(&mut other);
    // The way back is the conjugate of the way there.
    for (own, other) in own.iter_mut().zip(&other) {
        *own = (*own * *other).conjugate();
    }
    halves(&mut own);
    let back = 1.0 / real(size);
    own.iter().zip(&turns).map(|(own, turn)| own.conjugate().times(back) * *turn).collect()
}

fn halves(own: &mut [Complex]) {
    let count = own.len();
    if count < 2 {
        return;
    }
    let bits = count.trailing_zeros();
    for n in 0..count {
        let other = n.reverse_bits() >> (usize::BITS - bits);
        if n < other {
            own.swap(n, other);
        }
    }
    let turns: Vec<Complex> =
        (0..count / 2).map(|n| Complex::polar(1.0, -2.0 * PI * real(n) / real(count))).collect();
    let mut width = 2;
    while width <= count {
        for part in own.chunks_mut(width) {
            let (low, high) = part.split_at_mut(width / 2);
            for (n, (a, b)) in low.iter_mut().zip(high).enumerate() {
                let more = *b * turns[n * (count / width)];
                (*a, *b) = (*a + more, *a - more);
            }
        }
        width *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agrees_with_the_sums() {
        for count in [1, 2, 3, 8, 12, 17, 64, 100] {
            let list: Vec<Complex> =
                (0..count).map(|n| Complex::new(real(n * n % 7), real(n % 3))).collect();
            for (k, own) in transform(&list).iter().enumerate() {
                let sum = list.iter().enumerate().fold(Complex::ZERO, |sum, (n, value)| {
                    let angle = -2.0 * PI * real(k * n % count) / real(count);
                    sum + *value * Complex::polar(1.0, angle)
                });
                assert!((*own - sum).size() < 1e-10, "{count} {k}");
            }
        }
    }
}
