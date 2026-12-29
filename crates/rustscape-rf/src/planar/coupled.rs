//! Two equal strips above a plane.
// Short names as in the publications.
#![allow(clippy::many_single_char_names)]

use std::f64::consts::{FRAC_2_PI, PI};

use rustscape_ir::Diagnostic;
use rustscape_solve::Complex;

use super::microstrip::{Bare, dispersed, effective, in_air, metal, range, steep};
use super::{Guide, Substrate, VACUUM, pair, sweep, width_for, within};
use crate::line::Line;
use crate::network::Network;
use crate::unusable;

/// Two equal strips beside each other on a board above a plane.
///
/// The formulas are those of M. Kirschning and R. H. Jansen (1984), within 0.6 % for
/// impedances at rest, 1.4 % for effective permittivities up to 25 GHz mm and 2.5 %
/// for impedances up to 20 GHz mm, for widths and gaps from 0.1 to 10 heights and
/// permittivities up to 18. A thickness of the metal counts by wider strips, as R. H.
/// Jansen (1978) proposed.
#[derive(Debug, Clone, PartialEq)]
pub struct CoupledMicrostrip {
    /// The board.
    pub substrate: Substrate,
    /// The width of each strip in metres.
    pub width: f64,
    /// The gap between them in metres.
    pub gap: f64,
}

/// What both modes need for one width in heights.
struct Strips {
    u: f64,
    g: f64,
    e: f64,
    /// The single strip.
    alone: Bare,
    still: f64,
}

impl Strips {
    fn new(u: f64, g: f64, e: f64, product: f64) -> Self {
        let own = effective(u, e);
        let still = in_air(u) / own.sqrt();
        Self { u, g, e, alone: dispersed(u, e, (still, own), product), still }
    }

    /// `Q4`, which gives the even mode in air.
    fn even_part(&self) -> f64 {
        let (u, g) = (self.u, self.g);
        let q1 = 0.8695 * libm::pow(u, 0.194);
        let q3 = 0.1975
            + libm::pow(16.6 + libm::pow(8.4 / g, 6.0), -0.387)
            + libm::log(libm::pow(g, 10.0) / (1.0 + libm::pow(g / 3.4, 10.0))) / 241.0;
        let near = libm::exp(-g);
        let sum = near * libm::pow(u, q3) + (2.0 - near) * libm::pow(u, -q3);
        2.0 * q1 / (self.far_part() * sum)
    }

    /// `Q2`.
    fn far_part(&self) -> f64 {
        1.0 + 0.7519 * self.g + 0.189 * libm::pow(self.g, 2.31)
    }

    /// `Q10`, which gives the odd mode in air.
    fn odd_part(&self) -> f64 {
        let (u, g) = (self.u, self.g);
        let q5 = 1.794 + 1.14 * libm::log(1.0 + 0.638 / (g + 0.517 * libm::pow(g, 2.43)));
        let q6 = 0.2305
            + libm::log(libm::pow(g, 10.0) / (1.0 + libm::pow(g / 5.8, 10.0))) / 281.3
            + libm::log(1.0 + 0.598 * libm::pow(g, 1.154)) / 5.1;
        let q7 = (10.0 + 190.0 * g * g) / (1.0 + 82.3 * g * g * g);
        let q8 = libm::exp(-6.5 - 0.95 * libm::log(g) - libm::pow(g / 0.15, 5.0));
        let q9 = libm::log(q7) * (q8 + 1.0 / 16.5);
        let part = libm::exp(libm::log(u) * q6 * libm::pow(u, -q9));
        self.even_part() - q5 / self.far_part() * part
    }

    /// The impedance of a mode at rest from its permittivity and its part.
    fn still(&self, permittivity: f64, part: f64) -> f64 {
        let alone = self.alone.still_permittivity;
        (alone / permittivity).sqrt() * self.still
            / (1.0 - self.still / VACUUM * alone.sqrt() * part)
    }

    /// `P1 P2`, and `P3 P4`, which both modes share.
    fn shared(&self, f: f64) -> (f64, f64) {
        let (u, e) = (self.u, self.e);
        let p1 = 0.27488 + (0.6315 + 0.525 / libm::pow(1.0 + 0.0157 * f, 20.0)) * u
            - 0.065_683 * libm::exp(-8.7513 * u);
        let p2 = 0.33622 * (1.0 - libm::exp(-0.03442 * e));
        let p3 = 0.0363 * libm::exp(-4.6 * u) * (1.0 - libm::exp(-libm::pow(f / 38.7, 4.97)));
        let p4 = 1.0 + 2.751 * (1.0 - libm::exp(-libm::pow(e / 15.916, 8.0)));
        (p1 * p2, p3 * p4)
    }

    /// The impedance at a frequency, the permittivity there, and both at rest.
    fn even(&self, f: f64) -> [f64; 4] {
        let (u, g, e) = (self.u, self.g, self.e);
        let v = u * (20.0 + g * g) / (10.0 + g * g) + g * libm::exp(-g);
        let e0 = effective(v, e);
        let z0 = self.still(e0, self.even_part());

        let (first, second) = self.shared(f);
        let p5 = 0.334 * libm::exp(-3.3 * libm::pow(e / 15.0, 3.0)) + 0.746;
        let p6 = p5 * libm::exp(-libm::pow(f / 18.0, 0.368));
        let p7 = 1.0
            + 4.069
                * p6
                * libm::pow(g, 0.479)
                * libm::exp(-1.347 * libm::pow(g, 0.595) - 0.17 * libm::pow(g, 2.5));
        let change = first * libm::pow((second + 0.1844 * p7) * f, 1.5763);
        let now = e - (e - e0) / (1.0 + change);

        let q11 = 0.893 * (1.0 - 0.3 / (1.0 + 0.7 * (e - 1.0)));
        let fast = libm::pow(f / 20.0, 4.91);
        let q12 = 2.121 * fast / (1.0 + q11 * fast) * libm::exp(-2.87 * g) * libm::pow(g, 0.902);
        let q13 = 1.0 + 0.038 * libm::pow(e / 8.0, 5.1);
        let fourth = libm::pow(e / 15.0, 4.0);
        let q14 = 1.0 + 1.203 * fourth / (1.0 + fourth);
        let q15 = 1.887 * libm::exp(-1.5 * libm::pow(g, 0.84)) * libm::pow(g, q14)
            / (1.0
                + 0.41 * libm::pow(f / 15.0, 3.0) * libm::pow(u, 2.0 / q13)
                    / (0.125 + libm::pow(u, 1.626 / q13)));
        let q16 = q15 * (1.0 + 9.0 / (1.0 + 0.403 * (e - 1.0) * (e - 1.0)));
        let q17 = 0.394
            * (1.0 - libm::exp(-1.47 * libm::pow(u / 7.0, 0.672)))
            * (1.0 - libm::exp(-4.25 * libm::pow(f / 20.0, 1.87)));
        let q18 = 0.61 * (1.0 - libm::exp(-2.13 * libm::pow(u / 8.0, 1.593)))
            / (1.0 + 6.544 * libm::pow(g, 4.17));
        let q19 = 0.21 * g * g * g * g
            / ((1.0 + 0.18 * libm::pow(g, 4.9))
                * (1.0 + 0.1 * u * u)
                * (1.0 + libm::pow(f / 24.0, 3.0)));
        let q20 = q19 * (0.09 + 1.0 / (1.0 + 0.1 * libm::pow(e - 1.0, 2.7)));
        let wide = libm::pow(u, 2.5);
        let q21 = (1.0
            - 42.54 * libm::pow(g, 0.133) * libm::exp(-0.812 * g) * wide / (1.0 + 0.033 * wide))
            .abs();
        let r = libm::pow(f / 28.843, 12.0);
        let q = 0.016 + libm::pow(0.0514 * e * q21, 4.524);
        let p = 4.766 * libm::exp(-3.228 * libm::pow(u, 0.641));
        let d = 5.086 * q * r / (0.3838 + 0.386 * q)
            * libm::exp(-(22.2 * libm::pow(u, 1.92)).min(700.0))
            / (1.0 + 1.2992 * r)
            * steep(e);
        let c = 1.0
            + 1.275
                * (1.0
                    - libm::exp(
                        -0.004_625 * p * libm::pow(e, 1.674) * libm::pow(f / 18.365, 2.745),
                    ))
            - q12
            + q16
            - q17
            + q18
            + q20;
        let own = &self.alone;
        let above = 0.9408 * libm::pow(own.permittivity, c) - 0.9603;
        let below = (0.9408 - d) * libm::pow(own.still_permittivity, c) - 0.9603;
        [z0 * libm::pow(above / below, own.power), now, z0, e0]
    }

    fn odd(&self, f: f64) -> [f64; 4] {
        let (u, g, e) = (self.u, self.g, self.e);
        let alone = self.alone.still_permittivity;
        let half = f64::midpoint(e, 1.0);
        let a = 0.7287 * (alone - half) * (1.0 - libm::exp(-0.179 * u));
        let b = 0.747 * e / (0.15 + e);
        let c = b - (b - 0.207) * libm::exp(-0.414 * u);
        let d = 0.593 + 0.694 * libm::exp(-0.562 * u);
        let e0 = (half + a - alone) * libm::exp(-c * libm::pow(g, d)) + alone;
        let z0 = self.still(e0, self.odd_part());

        let (first, second) = self.shared(f);
        let p8 = 0.7168 * (1.0 + 1.076 / (1.0 + 0.0576 * (e - 1.0)));
        let p9 = p8
            - 0.7913
                * (1.0 - libm::exp(-libm::pow(f / 20.0, 1.424)))
                * libm::atan(2.481 * libm::pow(e / 8.0, 0.946));
        let p10 = 0.242 * libm::pow(e - 1.0, 0.55);
        let p11 = FRAC_2_PI
            * (libm::exp(-0.3401 * f) - 1.0)
            * libm::atan(1.263 * libm::pow(u / 3.0, 1.629));
        let p12 = p9 + (1.0 - p9) / (1.0 + 1.183 * libm::pow(u, 1.376));
        let p13 = 1.695 * p10 / (0.414 + 1.605 * p10);
        let p14 = 0.8928 + 0.1072 * (1.0 - libm::exp(-0.42 * libm::pow(f / 20.0, 3.215)));
        let p15 =
            (1.0 - 0.8928 * (1.0 + p11) * libm::exp(-p13 * libm::pow(g, 1.092)) * p12 / p14).abs();
        let change = first * libm::pow((second + 0.1844) * f * p15, 1.5763);
        let now = e - (e - e0) / (1.0 + change);

        let high = libm::pow((e - 1.0) / 13.0, 12.0);
        let q29 = 15.16 / (1.0 + 0.196 * (e - 1.0) * (e - 1.0));
        let cube = libm::pow(e - 1.0, 3.0);
        let q28 = 0.149 * cube / (94.5 + 0.038 * cube);
        let root = libm::pow(e - 1.0, 1.5);
        let q27 = 0.4 * libm::pow(g, 0.84) * (1.0 + 2.5 * root / (5.0 + root));
        let q26 = 30.0 - 22.2 * high / (1.0 + 3.0 * high) - q29;
        let square = (e - 1.0) * (e - 1.0);
        let q25 = 0.3 * f * f / (10.0 + f * f) * (1.0 + 2.333 * square / (5.0 + square));
        let wide = libm::pow(u, 0.894);
        let q24 =
            2.506 * q28 * wide / (3.575 + wide) * libm::pow((1.0 + 1.3 * u) * f / 99.25, 4.29);
        let q23 = 1.0
            + 0.005 * f * q27 / ((1.0 + 0.812 * libm::pow(f / 15.0, 1.9)) * (1.0 + 0.025 * u * u));
        let q22 = 0.925 * libm::pow(f / q26, 1.536) / (1.0 + 0.3 * libm::pow(f / 30.0, 1.536));
        let single = self.alone.impedance;
        let above = z0 * libm::pow(now / e0, q22) - single * q23;
        let z = single + above / (1.0 + q24 + libm::pow(0.46 * g, 2.2) * q25);
        [z, now, z0, e0]
    }
}

impl CoupledMicrostrip {
    /// Two strips with a width and a gap in metres.
    ///
    /// # Errors
    ///
    /// Fails if a dimension is not above zero, or a number of the board has no
    /// meaning.
    pub fn new(substrate: Substrate, width: f64, gap: f64) -> Result<Self, Diagnostic> {
        substrate.check(&[("width of the strips", width), ("gap between the strips", gap)])?;
        Ok(Self { substrate, width, gap })
    }

    /// The strips that have impedances of the even and the odd mode in ohms at a
    /// frequency in Hz.
    ///
    /// # Errors
    ///
    /// Fails if widths and gaps from 0.1 to 10 heights do not have them.
    pub fn with_impedances(
        substrate: Substrate,
        (even, odd): (f64, f64),
        frequency: f64,
    ) -> Result<Self, Diagnostic> {
        let wanted = [("impedance of the even mode", even), ("impedance of the odd mode", odd)];
        substrate.check(&wanted)?;
        let range = (0.1 * substrate.height, 10.0 * substrate.height);
        let of = |width: f64, gap: f64| {
            let own = Self { substrate: substrate.clone(), width, gap }.at(frequency);
            (own.0.impedance, own.1.impedance)
        };
        // The width sets the mean of both, the gap how far they are apart.
        let mean = |own: (f64, f64)| (own.0 * own.1).sqrt();
        let width = |gap: f64| width_for(mean((even, odd)), range, |width| mean(of(width, gap)));
        let apart = |gap: f64| width(gap).map(|own| of(own, gap)).map(|own| own.0 / own.1);
        let (mut low, mut high) = range;
        if !(apart(high)?..=apart(low)?).contains(&(even / odd)) {
            let text = format!("no gap on this board gives {even} and {odd} ohms");
            return Err(unusable(text).help("gaps from 0.1 to 10 heights were tried"));
        }
        for _ in 0..50 {
            let middle = (low * high).sqrt();
            if apart(middle)? > even / odd { low = middle } else { high = middle }
        }
        let gap = (low * high).sqrt();
        Ok(Self { width: width(gap)?, gap, substrate })
    }

    /// The widths in heights of very thin strips that are like these, for the even and
    /// the odd mode.
    fn widths(&self) -> (f64, f64) {
        let own = &self.substrate;
        let (h, t, w) = (own.height, own.thickness, self.width);
        if t == 0.0 {
            return (w / h, w / h);
        }
        let around = if w > h / (2.0 * PI) { 2.0 * h } else { 4.0 * PI * w };
        let wider = t / PI * (1.0 + libm::log(around / t));
        let sides = 2.0 * t * h / (self.gap * own.permittivity);
        let even = w + wider * (1.0 - 0.5 * libm::exp(-0.69 * wider / sides));
        (even / h, (even + sides) / h)
    }

    /// The even and the odd mode at a frequency in Hz. Both strips have the same voltage
    /// in the first and opposite ones in the second, and each impedance is that of one
    /// strip.
    #[must_use]
    pub fn at(&self, frequency: f64) -> (Guide, Guide) {
        let own = &self.substrate;
        let (h, e) = (own.height, own.permittivity);
        let product = 1e-6 * frequency * h;
        let (even, odd) = self.widths();
        let strips = |u: f64| Strips::new(u, self.gap / h, e, product);
        let guide = |[impedance, permittivity, still, slow]: [f64; 4]| Guide {
            impedance,
            permittivity,
            conductor: metal(own, self.width, impedance, still * slow.sqrt(), frequency),
            dielectric: own.dielectric(permittivity, frequency),
        };
        (guide(strips(even).even(product)), guide(strips(odd).odd(product)))
    }

    /// The line that this one is at a frequency in Hz, as for
    /// [`Microstrip::line`](super::Microstrip::line).
    ///
    /// # Errors
    ///
    /// Fails if the losses fit no line.
    pub fn line(&self, frequency: f64) -> Result<Line, Diagnostic> {
        let (even, odd) = self.at(frequency);
        pair(&even, &odd, frequency)
    }

    /// The S-parameters of a piece with a length in metres, with its dispersion. Ports 1
    /// and 2 are the ends of the first strip, 3 and 4 those of the second.
    ///
    /// # Errors
    ///
    /// Fails like [`Line::network`].
    pub fn network(
        &self,
        length: f64,
        frequencies: &[f64],
        references: [Complex; 4],
    ) -> Result<Network, Diagnostic> {
        sweep(|own| self.line(own), length, frequencies, &references)
    }

    /// Where the formulas are not known to hold, between two frequencies in Hz.
    #[must_use]
    pub fn warnings(&self, lowest: f64, highest: f64) -> Vec<Diagnostic> {
        let mut list = Vec::new();
        let own = &self.substrate;
        range(own, self.width, highest, &mut list);
        let of = "formula for two strips";
        if highest <= 0.0 {
            within(&mut list, "the width in heights", self.width / own.height, (0.1, 10.0), of);
            within(&mut list, "the permittivity of the board", own.permittivity, (1.0, 18.0), of);
        }
        within(&mut list, "the gap in heights", self.gap / own.height, (0.1, 10.0), of);
        let product = 1e-6 * highest * own.height;
        within(&mut list, "the frequency times the height in GHz mm", product, (0.0, 20.0), of);
        if own.thickness > 0.0 {
            let what = "the thickness of the metal in gaps";
            within(&mut list, what, own.thickness / self.gap, (0.0, 0.1), "correction for it");
        }
        own.skin_warning(lowest, &mut list);
        list
    }
}
