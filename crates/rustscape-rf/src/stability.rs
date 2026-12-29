//! Whether an amplifier can oscillate, and how much it can amplify.

use rustscape_ir::Diagnostic;

use crate::matrix::{Matrix, power, size};
use crate::network::Network;

/// How safe a two-port is from oscillation with passive parts at its ports, at
/// one frequency, and its largest gains. Gains are ratios of powers.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub struct Stability {
    /// The factor `K` of Rollett. It is infinite if nothing comes back.
    pub k: f64,
    /// The size of the determinant of the S-parameters.
    pub delta: f64,
    /// The factor `mu` of Edwards and Sinsky for port 2: the distance from the
    /// centre of the Smith chart to the nearest load that can cause oscillation.
    pub mu: f64,
    /// The same for port 1 and its source.
    pub mu_source: f64,
    /// The largest gain that can be had with both ports matched. There is none
    /// if some passive parts let the two-port oscillate.
    pub available_gain: Option<f64>,
    /// The gain `|S21/S12|` that can be had if losses make `K` equal to one. It
    /// is infinite if nothing comes back.
    pub stable_gain: f64,
}

impl Stability {
    fn new(s: &Matrix) -> Self {
        let determinant = s[(0, 0)] * s[(1, 1)] - s[(0, 1)] * s[(1, 0)];
        let (p11, p22) = (power(s[(0, 0)]), power(s[(1, 1)]));
        let back = size(s[(0, 1)]);
        let forth = size(s[(1, 0)]);
        let loop_gain = back * forth;
        let above = 1.0 - p11 - p22 + power(determinant);
        let ratio = |above: f64, below: f64| {
            if below == 0.0 && above == 0.0 { f64::INFINITY } else { above / below }
        };
        let distance = |near: usize, far: usize| {
            let own = size(s[(far, far)] - determinant * s[(near, near)].conj()) + loop_gain;
            ratio(1.0 - power(s[(near, near)]), own)
        };
        let mu = distance(0, 1);
        let k = ratio(above, 2.0 * loop_gain);
        // This is |S21/S12| (K - sqrt(K^2 - 1)) without a division by S12.
        let root = (above * above - 4.0 * loop_gain * loop_gain).max(0.0).sqrt();
        let largest = if forth == 0.0 { 0.0 } else { 2.0 * forth * forth / (above + root) };
        let available_gain = (mu > 1.0).then_some(largest);
        Self {
            k,
            delta: size(determinant),
            mu,
            mu_source: distance(1, 0),
            available_gain,
            stable_gain: if back == 0.0 { f64::INFINITY } else { forth / back },
        }
    }

    /// Whether no passive parts at the ports can cause oscillation at this
    /// frequency.
    #[must_use]
    pub fn is_unconditional(&self) -> bool {
        self.mu > 1.0
    }
}

impl Network {
    /// The stability of a two-port at every frequency, for its references. With
    /// complex references, `mu` measures distances in a chart for these.
    ///
    /// # Errors
    ///
    /// Fails for other numbers of ports.
    pub fn stability(&self) -> Result<Vec<Stability>, Diagnostic> {
        self.need_two()?;
        Ok(self.matrices().iter().map(Stability::new).collect())
    }
}
