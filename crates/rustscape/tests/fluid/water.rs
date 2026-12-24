//! Water after the published equations, written out here. They make the table of
//! the library and check it.
//!
//! - Density, energy and heat capacity: IAPWS R7-97(2012), region 1
//! - Vapour pressure: IAPWS R7-97(2012), region 4
//! - Viscosity: IAPWS R12-08, without the critical enhancement
//! - Conductivity: IAPWS R15-11, without the critical enhancement

use std::fmt::Write;
use std::path::Path;

use crate::bench::{advance, close, run};

/// Exponents of pressure and temperature, and the coefficient.
const TERMS: [(i32, i32, f64); 34] = [
    (0, -2, 0.146_329_712_131_67),
    (0, -1, -0.845_481_871_691_14),
    (0, 0, -0.375_636_036_720_40e1),
    (0, 1, 0.338_551_691_683_85e1),
    (0, 2, -0.957_919_633_878_72),
    (0, 3, 0.157_720_385_132_28),
    (0, 4, -0.166_164_171_995_01e-1),
    (0, 5, 0.812_146_299_835_68e-3),
    (1, -9, 0.283_190_801_238_04e-3),
    (1, -7, -0.607_063_015_658_74e-3),
    (1, -1, -0.189_900_682_184_19e-1),
    (1, 0, -0.325_297_487_705_05e-1),
    (1, 1, -0.218_417_171_754_14e-1),
    (1, 3, -0.528_383_579_699_30e-4),
    (2, -3, -0.471_843_210_732_67e-3),
    (2, 0, -0.300_017_807_930_26e-3),
    (2, 1, 0.476_613_939_069_87e-4),
    (2, 3, -0.441_418_453_308_46e-5),
    (2, 17, -0.726_949_962_975_94e-15),
    (3, -4, -0.316_796_448_450_54e-4),
    (3, 0, -0.282_707_979_853_12e-5),
    (3, 6, -0.852_051_281_201_03e-9),
    (4, -5, -0.224_252_819_080_00e-5),
    (4, -2, -0.651_712_228_956_01e-6),
    (4, 10, -0.143_417_299_379_24e-12),
    (5, -8, -0.405_169_968_601_17e-6),
    (8, -11, -0.127_343_017_416_41e-8),
    (8, -6, -0.174_248_712_306_34e-9),
    (21, -29, -0.687_621_312_955_31e-18),
    (23, -31, 0.144_783_078_285_21e-19),
    (29, -38, 0.263_357_816_627_95e-22),
    (30, -39, -0.119_476_226_400_71e-22),
    (31, -40, 0.182_280_945_814_04e-23),
    (32, -41, -0.935_370_872_924_58e-25),
];

pub struct Water {
    pub density: f64,
    pub energy: f64,
    pub enthalpy: f64,
    pub heat_capacity: f64,
}

pub fn water(temperature: f64, pressure: f64) -> Water {
    let (pi, tau) = (pressure / 16.53e6, 1386.0 / temperature);
    let (a, b) = (7.1 - pi, tau - 1.222);
    let (mut by_pi, mut by_tau, mut by_tau2) = (0.0, 0.0, 0.0);
    for (i, j, n) in TERMS {
        let (x, y) = (f64::from(i), f64::from(j));
        by_pi -= n * x * a.powi(i - 1) * b.powi(j);
        by_tau += n * a.powi(i) * y * b.powi(j - 1);
        by_tau2 += n * a.powi(i) * y * (y - 1.0) * b.powi(j - 2);
    }
    let gas = 461.526 * temperature;
    let volume = gas / 16.53e6 * by_pi;
    let enthalpy = gas * tau * by_tau;
    Water {
        density: 1.0 / volume,
        energy: enthalpy - pressure * volume,
        enthalpy,
        heat_capacity: -461.526 * tau * tau * by_tau2,
    }
}

fn vapour_pressure(temperature: f64) -> f64 {
    let n = [
        1_167.052_145_276_7,
        -724_213.167_032_06,
        -17.073_846_940_092,
        12_020.824_702_47,
        -3_232_555.032_233_3,
        14.915_108_613_53,
        -4_823.265_736_159_1,
        405_113.405_420_57,
        -0.238_555_575_678_49,
        650.175_348_447_98,
    ];
    let shifted = temperature + n[8] / (temperature - n[9]);
    let quadratic = |k: usize, first: f64| first * shifted * shifted + n[k] * shifted + n[k + 1];
    let (a, b, c) = (quadratic(0, 1.0), quadratic(3, n[2]), quadratic(6, n[5]));
    1e6 * (2.0 * c / (-b + (b * b - 4.0 * a * c).sqrt())).powi(4)
}

fn viscosity(temperature: f64, density: f64) -> f64 {
    let (t, r) = (temperature / 647.096, density / 322.0);
    let thin: f64 =
        (0..).zip([1.677_52, 2.204_62, 0.636_656_4, -0.241_605]).map(|(i, h)| h / t.powi(i)).sum();
    let dense = [
        (0, 0, 0.520_094),
        (1, 0, 0.085_089_5),
        (2, 0, -1.083_74),
        (3, 0, -0.289_555),
        (0, 1, 0.222_531),
        (1, 1, 0.999_115),
        (2, 1, 1.887_97),
        (3, 1, 1.266_13),
        (5, 1, 0.120_573),
        (0, 2, -0.281_378),
        (1, 2, -0.906_851),
        (2, 2, -0.772_479),
        (3, 2, -0.489_837),
        (4, 2, -0.257_04),
        (0, 3, 0.161_913),
        (1, 3, 0.257_399),
        (0, 4, -0.032_537_2),
        (3, 4, 0.069_845_2),
        (4, 5, 0.008_721_02),
        (3, 6, -0.004_356_73),
        (5, 6, -0.000_593_264),
    ];
    let sum: f64 =
        dense.iter().map(|(i, j, h)| h * (1.0 / t - 1.0).powi(*i) * (r - 1.0).powi(*j)).sum();
    1e-6 * 100.0 * t.sqrt() / thin * (r * sum).exp()
}

fn conductivity(temperature: f64, density: f64) -> f64 {
    let (t, r) = (temperature / 647.096, density / 322.0);
    let thin = [2.443_221e-3, 1.323_095e-2, 6.770_357e-3, -3.454_586e-3, 4.096_266e-4];
    let thin: f64 = (0..).zip(thin).map(|(i, l)| l / t.powi(i)).sum();
    let dense = [
        [
            1.603_973_57,
            -0.646_013_523,
            0.111_443_906,
            0.102_997_357,
            -0.050_412_363_4,
            0.006_098_592_58,
        ],
        [
            2.337_718_42,
            -2.788_437_78,
            1.536_161_67,
            -0.463_045_512,
            0.083_282_701_9,
            -0.007_192_012_45,
        ],
        [2.196_505_29, -4.545_807_85, 3.557_772_44, -1.409_449_78, 0.275_418_278, -0.020_593_881_6],
        [-1.210_513_78, 1.608_129_89, -0.621_178_141, 0.071_637_322_4, 0.0, 0.0],
        [-2.720_337, 4.575_863_31, -3.183_692_45, 1.116_834_8, -0.192_683_05, 0.012_913_842],
    ];
    let row = |row: &[f64; 6]| -> f64 { (0..).zip(row).map(|(j, l)| l * (r - 1.0).powi(j)).sum() };
    let sum: f64 = (0..).zip(&dense).map(|(i, l)| (1.0 / t - 1.0).powi(i) * row(l)).sum();
    1e-3 * t.sqrt() / thin * (r * sum).exp()
}

/// The values that the releases give for checking programs.
#[test]
fn the_equations_give_the_published_check_values() {
    for (temperature, pressure, volume, energy, enthalpy, capacity) in [
        (300.0, 3e6, 0.100_215_168e-2, 112.324_818e3, 115.331_273e3, 4.173_012_18e3),
        (300.0, 80e6, 0.971_180_894e-3, 106.448_356e3, 184.142_828e3, 4.010_089_87e3),
        (500.0, 3e6, 0.120_241_800e-2, 971.934_985e3, 975.542_239e3, 4.655_806_82e3),
    ] {
        let found = water(temperature, pressure);
        close(1.0 / found.density, volume, 1e-8);
        close(found.energy, energy, 1e-8);
        close(found.enthalpy, enthalpy, 1e-8);
        close(found.heat_capacity, capacity, 1e-8);
    }
    close(vapour_pressure(300.0), 0.353_658_941e4, 1e-8);
    close(vapour_pressure(500.0), 0.263_889_776e7, 1e-8);
    close(viscosity(298.15, 998.0), 889.735_100e-6, 1e-8);
    close(viscosity(373.15, 1000.0), 307.883_622e-6, 1e-8);
    close(conductivity(298.15, 998.0), 607.712_868e-3, 1e-8);
    close(conductivity(298.15, 1200.0), 799.038_144e-3, 1e-8);
}

const TEMPERATURES: [f64; 21] = [
    273.16, 278.16, 283.16, 288.16, 293.16, 298.16, 303.16, 308.16, 313.16, 318.16, 323.16, 328.16,
    333.16, 338.16, 343.16, 348.16, 353.16, 358.16, 363.16, 368.16, 373.16,
];
const PRESSURES: [f64; 11] = [0.01, 5.0, 10.0, 15.0, 20.0, 25.0, 30.0, 35.0, 40.0, 45.0, 50.0];

fn row(values: &[f64], digits: usize) -> String {
    values.iter().map(|value| format!("{value:.digits$}")).collect::<Vec<_>>().join(", ")
}

fn table(digits: usize, value: impl Fn(f64, f64) -> f64) -> String {
    let line = |t: &f64| row(&PRESSURES.map(|p| value(*t, p * 1e6)), digits);
    TEMPERATURES.iter().map(line).collect::<Vec<_>>().join("; ...\n        ")
}

/// The file of the library with the table.
fn file() -> String {
    let density = |t, p| water(t, p).density;
    let mut text = String::from(
        "function [T, p, rho, u, nu, cp, k, p_vapor, beta, alpha, mu, Pr] = water()
% Tables of liquid water
% Rows belong to temperatures and columns to pressures. Density, specific internal
% energy and specific heat come from region 1 of IAPWS R7-97(2012), the vapour
% pressure from region 4, the viscosity from IAPWS R12-08 without its critical
% enhancement, and the conductivity from IAPWS R15-11 without the same. Below the
% vapour pressure the values continue those of the liquid. The test `water` of the
% crate `rustscape` makes this file: UPDATE_WATER=1 cargo test -p rustscape --test fluid
  definitions
    T = {[273.16, 278.16, 283.16, 288.16, 293.16, 298.16, 303.16, 308.16, 313.16, 318.16, 323.16, 328.16, 333.16, 338.16, 343.16, 348.16, 353.16, 358.16, 363.16, 368.16, 373.16], 'K'};
    p = {[0.01, 5, 10, 15, 20, 25, 30, 35, 40, 45, 50], 'MPa'};
",
    );
    let mut matrix = |name: &str, unit: &str, digits: usize, value: &dyn Fn(f64, f64) -> f64| {
        writeln!(text, "    {name} = {{[{}], '{unit}'}};", table(digits, value)).unwrap();
    };
    matrix("rho", "kg/m^3", 6, &density);
    matrix("u", "J/kg", 3, &|t, p| water(t, p).energy);
    matrix("nu", "mm^2/s", 7, &|t, p| 1e6 * viscosity(t, density(t, p)) / density(t, p));
    matrix("cp", "J/(kg*K)", 4, &|t, p| water(t, p).heat_capacity);
    matrix("k", "W/(m*K)", 7, &|t, p| conductivity(t, density(t, p)));
    writeln!(text, "    p_vapor = {{[{}], 'Pa'}};", row(&TEMPERATURES.map(vapour_pressure), 4))
        .unwrap();
    text + "    [beta, alpha] = foundation.thermal_liquid.slopes(T, p, rho);
    mu = rho.*nu;
    Pr = mu.*cp./k;
  end
end
"
}

/// Makes the file with `UPDATE_WATER=1`, otherwise compares it.
#[test]
fn the_library_has_the_table_of_these_equations() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../rustscape-lang/library/foundation/thermal_liquid/water.scape");
    if std::env::var_os("UPDATE_WATER").is_some() {
        std::fs::write(&path, file()).unwrap();
    }
    let found = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    assert!(found == file(), "run `UPDATE_WATER=1 cargo test -p rustscape --test fluid water`");
}

/// Between the points of the table, against the equations. The page of the library
/// states the largest errors at 1500 such points.
#[test]
fn the_table_is_exact_enough_between_its_points() {
    let mut state = 11_u64;
    let mut random = |low: f64, high: f64| {
        state =
            state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        low + (high - low) * f64::from(u32::try_from(state >> 32).unwrap()) / f64::from(u32::MAX)
    };
    for case in 0..100 {
        let (t, p) = if case == 0 {
            (298.15, 101_325.0)
        } else {
            (random(273.16, 373.16), random(1.1e5, 5e7))
        };
        let sections = format!(
            "  components
    x = foundation.thermal_liquid.elements.constant_volume_chamber(T.value = {{{t}, 'K'}}, p.value = {{{p}, 'Pa'}});
  end
  variables
    nu = {{1, 'm^2/s'}}; cp = {{1, 'J/(kg*K)'}}; k = {{1, 'W/(m*K)'}};
  end
  equations
    nu == foundation.thermal_liquid.property(x.A.T_TLU, x.A.p_TLU, x.A.nu_TLU, x.T, x.p);
    cp == foundation.thermal_liquid.property(x.A.T_TLU, x.A.p_TLU, x.A.cp_TLU, x.T, x.p);
    k == foundation.thermal_liquid.property(x.A.T_TLU, x.A.p_TLU, x.A.k_TLU, x.T, x.p);
  end"
        );
        let mut run = run(&[], &sections);
        advance(&mut run, 0.0);
        let value = |name: &str| run.value(name).unwrap();
        let expected = water(t, p);
        close(value("x.mass") / 1e-3, expected.density, 4e-5);
        // Over 100 K, the energy grows by 419 kJ/kg.
        let error = value("x.energy") / value("x.mass") - expected.energy;
        assert!(error.abs() < 2.0, "{t} K, {p} Pa: {error} J/kg");
        close(value("nu"), viscosity(t, expected.density) / expected.density, 1.5e-3);
        close(value("cp"), expected.heat_capacity, 1e-4);
        close(value("k"), conductivity(t, expected.density), 1e-4);
        if case == 0 {
            // The value that the specification asks for.
            close(value("x.mass") / 1e-3, 997.05, 1e-3);
        }
    }
}
