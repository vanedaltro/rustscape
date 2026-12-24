//! Ordinary water.
//!
//! - Thermodynamic properties: IAPWS R6-95(2018), the formulation of W. Wagner
//!   and A. Pruss, J. Phys. Chem. Ref. Data 31, 387 (2002).
//! - Viscosity: IAPWS R12-08 without the critical enhancement.
//! - Thermal conductivity: IAPWS R15-11 without the critical enhancement.

use super::equation::{Fluid, Term, powers};
use super::jet::{Jet, sum};

pub const FLUID: Fluid = Fluid {
    critical_temperature: T_C,
    critical_pressure: 22.064e6,
    critical_density: RHO_C,
    gas_constant: 461.518_05,
    ideal,
    residual,
    viscosity,
    conductivity,
};

const T_C: f64 = 647.096;
const RHO_C: f64 = 322.0;

/// Factors and exponents of the ideal part.
const VIBRATIONS: [(f64, f64); 5] = [
    (0.012_436, 1.287_289_67),
    (0.973_15, 3.537_342_22),
    (1.279_50, 7.740_737_08),
    (0.969_56, 9.244_377_96),
    (0.248_73, 27.507_510_5),
];

const TERMS: [Term; 51] = [
    (0.125_335_479_355_23e-1, 1.0, -0.5, 0),
    (0.789_576_347_228_28e1, 1.0, 0.875, 0),
    (-0.878_032_033_035_61e1, 1.0, 1.0, 0),
    (0.318_025_093_454_18, 2.0, 0.5, 0),
    (-0.261_455_338_593_58, 2.0, 0.75, 0),
    (-0.781_997_516_879_81e-2, 3.0, 0.375, 0),
    (0.880_894_931_021_34e-2, 4.0, 1.0, 0),
    (-0.668_565_723_079_65, 1.0, 4.0, 1),
    (0.204_338_109_509_65, 1.0, 6.0, 1),
    (-0.662_126_050_396_87e-4, 1.0, 12.0, 1),
    (-0.192_327_211_560_02, 2.0, 1.0, 1),
    (-0.257_090_430_034_38, 2.0, 5.0, 1),
    (0.160_748_684_862_51, 3.0, 4.0, 1),
    (-0.400_928_289_258_07e-1, 4.0, 2.0, 1),
    (0.393_434_226_032_54e-6, 4.0, 13.0, 1),
    (-0.759_413_770_881_44e-5, 5.0, 9.0, 1),
    (0.562_509_793_518_88e-3, 7.0, 3.0, 1),
    (-0.156_086_522_571_35e-4, 9.0, 4.0, 1),
    (0.115_379_964_229_51e-8, 10.0, 11.0, 1),
    (0.365_821_651_442_04e-6, 11.0, 4.0, 1),
    (-0.132_511_800_746_68e-11, 13.0, 13.0, 1),
    (-0.626_395_869_124_54e-9, 15.0, 1.0, 1),
    (-0.107_936_009_089_32, 1.0, 7.0, 2),
    (0.176_114_910_087_52e-1, 2.0, 1.0, 2),
    (0.221_322_951_675_46, 2.0, 9.0, 2),
    (-0.402_476_697_635_28, 2.0, 10.0, 2),
    (0.580_833_999_857_59, 3.0, 10.0, 2),
    (0.499_691_469_908_06e-2, 4.0, 3.0, 2),
    (-0.313_587_007_125_49e-1, 4.0, 7.0, 2),
    (-0.743_159_297_103_41, 4.0, 10.0, 2),
    (0.478_073_299_154_80, 5.0, 10.0, 2),
    (0.205_279_408_959_48e-1, 6.0, 6.0, 2),
    (-0.136_364_351_103_43, 6.0, 10.0, 2),
    (0.141_806_344_006_17e-1, 7.0, 10.0, 2),
    (0.833_265_048_807_13e-2, 9.0, 1.0, 2),
    (-0.290_523_360_095_85e-1, 9.0, 2.0, 2),
    (0.386_150_855_742_06e-1, 9.0, 3.0, 2),
    (-0.203_934_865_137_04e-1, 9.0, 4.0, 2),
    (-0.165_540_500_637_34e-2, 9.0, 8.0, 2),
    (0.199_555_719_795_41e-2, 10.0, 6.0, 2),
    (0.158_703_083_241_57e-3, 10.0, 9.0, 2),
    (-0.163_885_683_425_30e-4, 12.0, 8.0, 2),
    (0.436_136_157_238_11e-1, 3.0, 16.0, 3),
    (0.349_940_054_637_65e-1, 4.0, 22.0, 3),
    (-0.767_881_978_446_21e-1, 4.0, 23.0, 3),
    (0.224_462_773_320_06e-1, 5.0, 23.0, 3),
    (-0.626_897_104_146_85e-4, 14.0, 10.0, 4),
    (-0.557_111_185_656_45e-9, 3.0, 50.0, 6),
    (-0.199_057_183_544_08, 6.0, 44.0, 6),
    (0.317_774_973_307_38, 6.0, 46.0, 6),
    (-0.118_411_824_259_81, 6.0, 50.0, 6),
];

fn ideal(d: Jet, t: Jet) -> Jet {
    let vibrations = VIBRATIONS.iter().map(|&(n, g)| ((t * -g).exp() * -1.0 + 1.0).ln() * n);
    d.ln() + t * 6.683_210_527_593_2 + t.ln() * 3.006_32 + sum(vibrations) + -8.320_446_483_749_7
}

fn residual(d: Jet, t: Jet) -> Jet {
    let square = |x: Jet, middle: f64| (x + -middle) * (x + -middle);
    let bells = [
        (-0.313_062_603_234_35e2, 0.0, 150.0, 1.21),
        (0.315_461_402_377_81e2, 1.0, 150.0, 1.21),
        (-0.252_131_543_416_95e4, 4.0, 250.0, 1.25),
    ];
    let bells = bells.iter().map(|&(n, power, beta, gamma)| {
        let bell = (square(d, 1.0) * -20.0 - square(t, gamma) * beta).exp();
        d.power(3.0) * t.power(power) * bell * n
    });
    let critical =
        [(0.85, -0.148_746_408_567_24, 28.0, 700.0), (0.95, 0.318_061_108_784_44, 32.0, 800.0)];
    let critical = critical.iter().map(|&(b, n, c, e)| {
        let far = square(d, 1.0);
        let theta = far.power(1.0 / 0.6) * 0.32 - t + 1.0;
        let distance = theta * theta + far.power(3.5) * 0.2;
        distance.power(b) * d * (far * -c - square(t, 1.0) * e).exp() * n
    });
    powers(&TERMS, d, t) + sum(bells) + sum(critical)
}

/// `exp(d * sum of factor(i, j) * (1/t - 1)^i * (d - 1)^j)`, which both
/// transport properties use for the influence of the density.
fn dense(terms: &[(i32, i32, f64)], d: f64, t: f64) -> f64 {
    let (x, y) = (1.0 / t - 1.0, d - 1.0);
    let sum: f64 = terms.iter().map(|&(i, j, factor)| factor * x.powi(i) * y.powi(j)).sum();
    (d * sum).exp()
}

/// The root of the temperature over a polynomial in its inverse.
fn dilute(factors: &[f64], t: f64) -> f64 {
    t.sqrt() / factors.iter().rev().fold(0.0, |sum, factor| sum / t + factor)
}

fn viscosity(density: f64, temperature: f64) -> f64 {
    const DILUTE: [f64; 4] = [1.677_52, 2.204_62, 0.636_656_4, -0.241_605];
    const DENSE: [(i32, i32, f64); 21] = [
        (0, 0, 5.200_94e-1),
        (1, 0, 8.508_95e-2),
        (2, 0, -1.083_74),
        (3, 0, -2.895_55e-1),
        (0, 1, 2.225_31e-1),
        (1, 1, 9.991_15e-1),
        (2, 1, 1.887_97),
        (3, 1, 1.266_13),
        (5, 1, 1.205_73e-1),
        (0, 2, -2.813_78e-1),
        (1, 2, -9.068_51e-1),
        (2, 2, -7.724_79e-1),
        (3, 2, -4.898_37e-1),
        (4, 2, -2.570_40e-1),
        (0, 3, 1.619_13e-1),
        (1, 3, 2.573_99e-1),
        (0, 4, -3.253_72e-2),
        (3, 4, 6.984_52e-2),
        (4, 5, 8.721_02e-3),
        (3, 6, -4.356_73e-3),
        (5, 6, -5.932_64e-4),
    ];
    let (d, t) = (density / RHO_C, temperature / T_C);
    100e-6 * dilute(&DILUTE, t) * dense(&DENSE, d, t)
}

fn conductivity(density: f64, temperature: f64) -> f64 {
    const DILUTE: [f64; 5] =
        [2.443_221e-3, 1.323_095e-2, 6.770_357e-3, -3.454_586e-3, 4.096_266e-4];
    const DENSE: [(i32, i32, f64); 28] = [
        (0, 0, 1.603_973_57),
        (0, 1, -0.646_013_523),
        (0, 2, 0.111_443_906),
        (0, 3, 0.102_997_357),
        (0, 4, -0.050_412_363_4),
        (0, 5, 0.006_098_592_58),
        (1, 0, 2.337_718_42),
        (1, 1, -2.788_437_78),
        (1, 2, 1.536_161_67),
        (1, 3, -0.463_045_512),
        (1, 4, 0.083_282_701_9),
        (1, 5, -0.007_192_012_45),
        (2, 0, 2.196_505_29),
        (2, 1, -4.545_807_85),
        (2, 2, 3.557_772_44),
        (2, 3, -1.409_449_78),
        (2, 4, 0.275_418_278),
        (2, 5, -0.020_593_881_6),
        (3, 0, -1.210_513_78),
        (3, 1, 1.608_129_89),
        (3, 2, -0.621_178_141),
        (3, 3, 0.071_637_322_4),
        (4, 0, -2.720_337_0),
        (4, 1, 4.575_863_31),
        (4, 2, -3.183_692_45),
        (4, 3, 1.116_834_8),
        (4, 4, -0.192_683_05),
        (4, 5, 0.012_913_842),
    ];
    let (d, t) = (density / RHO_C, temperature / T_C);
    1e-3 * dilute(&DILUTE, t) * dense(&DENSE, d, t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fluids::close;

    /// Table 6 of IAPWS R6-95(2018), at 500 K and 838.025 kg/m^3.
    #[test]
    fn helmholtz_energy_and_its_derivatives() {
        let (d, t) = (Jet::density(838.025 / RHO_C), Jet::temperature(T_C / 500.0));
        let (o, r) = (ideal(d, t), residual(d, t));
        for (found, expected) in [
            (o.value, 2.047_977_33),
            (o.d, 0.384_236_747),
            (o.dd, -0.147_637_878),
            (o.t, 9.046_111_06),
            (o.tt, -1.932_491_85),
            (r.value, -3.426_932_06),
            (r.d, -0.364_366_650),
            (r.dd, 0.856_063_701),
            (r.t, -5.814_034_35),
            (r.tt, -2.234_407_37),
            (r.dt, -1.121_769_15),
        ] {
            close(found, expected, 5e-9);
        }
        close(o.dt + 1.0, 1.0, 1e-15);
    }

    /// Table 7: pressure, heat at constant volume and entropy.
    #[test]
    fn single_phase() {
        for (temperature, density, pressure, cv, entropy) in [
            (300.0, 1005.308, 20.002_251_5e6, 4.067_983_47e3, 387.405_401),
            (500.0, 4.532, 0.999_938_125e6, 1.669_910_25e3, 6.825_027_25e3),
            (647.0, 358.0, 22.038_475_6e6, 6.183_157_28e3, 4.320_923_07e3),
            (900.0, 52.615, 20.000_069_0e6, 1.935_105_26e3, 6.590_702_25e3),
        ] {
            let state = FLUID.state(density, temperature);
            close(state.pressure, pressure, 3e-9);
            close(state.cv, cv, 3e-9);
            close(state.entropy, entropy, 3e-9);
        }
    }

    /// Table 8: pressure, densities and enthalpies at 275 K, 450 K and 625 K.
    #[test]
    fn saturation() {
        for (temperature, pressure, below, above, liquid, vapour) in [
            (275.0, 698.451_167, 999.887_406, 5.506_649_19e-3, 7.759_722_02e3, 2_504.289_95e3),
            (450.0, 0.932_203_564e6, 890.341_250, 4.812_003_60, 749.161_585e3, 2_774.410_78e3),
            (625.0, 16.908_269_3e6, 567.090_385, 118.290_280, 1_686.269_76e3, 2_550.716_25e3),
        ] {
            let guess = |density: f64| FLUID.state(density, temperature * 1.001);
            let (l, v) =
                FLUID.saturated(pressure, &guess(below * 1.01), &guess(above * 0.99)).unwrap();
            close(l.temperature, temperature, 1e-8);
            close(l.density, below, 1e-8);
            close(v.density, above, 1e-7);
            close(l.energy + pressure / l.density, liquid, 3e-8);
            close(v.energy + pressure / v.density, vapour, 1e-8);
        }
    }

    /// Table 4 of IAPWS R12-08 and table 4 of R15-11.
    #[test]
    fn transport() {
        for (temperature, density, expected) in [
            (298.15, 998.0, 889.735_100e-6),
            (433.15, 1.0, 14.538_324e-6),
            (873.15, 600.0, 77.430_195e-6),
            (1173.15, 400.0, 64.154_608e-6),
        ] {
            close(viscosity(density, temperature), expected, 1e-7);
        }
        for (temperature, density, expected) in [
            (298.15, 0.0, 18.434_188_3e-3),
            (298.15, 998.0, 607.712_868e-3),
            (298.15, 1200.0, 799.038_144e-3),
            (873.15, 0.0, 79.103_465_9e-3),
        ] {
            close(conductivity(density, temperature), expected, 1e-8);
        }
    }
}
